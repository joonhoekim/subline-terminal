//! `attach --here`: a session drawn by the terminal this command runs in (VS Code's, any other),
//! from the bytes the daemon sends; what is typed there goes to the session. Closing that
//! terminal leaves the session running.

#[cfg(unix)]
pub fn run(name: &str, create: bool) -> Result<i32, Box<dyn std::error::Error>> {
    unix::run(name, create)
}

#[cfg(not(unix))]
pub fn run(_: &str, _: bool) -> Result<i32, Box<dyn std::error::Error>> {
    Err("attach --here is not here on Windows yet: open a window with attach NAME".into())
}

#[cfg(unix)]
mod unix {
    use std::{
        io::{Read, Write},
        sync::{
            Arc, Mutex, OnceLock,
            atomic::{AtomicI32, Ordering},
        },
        time::{Duration, Instant},
    };

    use subline_terminal_proto::{self as proto, Notice, Request, Size, Stream};

    /// How the terminal was before raw, put back at the end.
    static SAVED: OnceLock<libc::termios> = OnceLock::new();
    static WINCH: AtomicI32 = AtomicI32::new(-1);

    fn size() -> Size {
        // Safety: TIOCGWINSZ writes the struct given.
        let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
        unsafe { libc::ioctl(0, libc::TIOCGWINSZ, &mut ws) };
        let (cols, rows) = (ws.ws_col.max(1), ws.ws_row.max(1));
        Size { cols, rows, cell_width: ws.ws_xpixel / cols, cell_height: ws.ws_ypixel / rows }
    }

    fn raw() -> std::io::Result<()> {
        // Safety: tcgetattr and tcsetattr on stdin, with a struct of their own.
        unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(0, &mut t) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            let _ = SAVED.set(t);
            libc::cfmakeraw(&mut t);
            if libc::tcsetattr(0, libc::TCSANOW, &t) != 0 {
                return Err(std::io::Error::last_os_error());
            }
        }
        Ok(())
    }

    /// Puts the terminal back and ends with `code`.
    fn finish(code: i32, error: Option<String>) -> ! {
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(proto::RESET.as_bytes());
        let _ = out.flush();
        if let Some(t) = SAVED.get() {
            // Safety: puts back what tcgetattr gave.
            unsafe { libc::tcsetattr(0, libc::TCSANOW, t) };
        }
        if let Some(e) = error {
            eprintln!("\r\nsubline-terminal: {e}");
        }
        std::process::exit(code)
    }

    extern "C" fn on_winch(_: libc::c_int) {
        let fd = WINCH.load(Ordering::Relaxed);
        // Safety: write is async-signal-safe; the pipe stays open.
        unsafe { libc::write(fd, b"w".as_ptr().cast(), 1) };
    }

    /// The pipe a new size of the terminal is told on.
    fn winch() -> std::io::Result<std::fs::File> {
        let mut fds = [0; 2];
        // Safety: pipe fills the two fds; the handler only writes to one.
        unsafe {
            if libc::pipe(fds.as_mut_ptr()) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            WINCH.store(fds[1], Ordering::Relaxed);
            libc::signal(libc::SIGWINCH, on_winch as *const () as libc::sighandler_t);
            Ok(std::os::fd::FromRawFd::from_raw_fd(fds[0]))
        }
    }

    /// Attached to `name` as bytes (made in `cwd` when given and missing); its name, as it may
    /// be told another.
    fn attach(mut stream: Stream, name: &str, cwd: Option<std::path::PathBuf>) -> Result<(Stream, String), String> {
        let sent = proto::write(&mut stream, &Request::Environment(proto::env::environment()))
            .and_then(|_| proto::write(&mut stream, &Request::AttachBytes { name: name.to_owned(), size: size(), cwd }));
        sent.map_err(|e| e.to_string())?;
        loop {
            match proto::read::<Notice>(&mut stream) {
                Ok(Some(Notice::Attached { name })) => return Ok((stream, name)),
                Ok(Some(Notice::Error(e))) => return Err(e),
                Ok(Some(_)) => {}
                Ok(None) => return Err("the daemon hung up".into()),
                Err(e) => return Err(e.to_string()),
            }
        }
    }

    pub fn run(name: &str, create: bool) -> Result<i32, Box<dyn std::error::Error>> {
        // Safety: isatty only looks.
        if unsafe { libc::isatty(0) } == 0 {
            return Err("attach --here wants a terminal on stdin".into());
        }
        subline_terminal_core::config::Config::load().0.for_sessions();
        let cwd = create.then(|| std::env::current_dir().ok()).flatten();
        let (stream, mut name) = attach(proto::client::connect_or_start()?, name, cwd)?;
        let writer = Arc::new(Mutex::new(stream.try_clone()?));
        let mut winch = winch()?;
        raw()?;

        let send = {
            let writer = writer.clone();
            move |request: &Request| drop(proto::write(&mut *writer.lock().unwrap(), request))
        };
        {
            let send = send.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                loop {
                    match std::io::stdin().lock().read(&mut buf) {
                        Ok(0) | Err(_) => finish(0, None),
                        Ok(n) => typed(&buf[..n]).iter().for_each(&send),
                    }
                }
            });
        }
        {
            let send = send.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 64];
                while winch.read(&mut buf).is_ok_and(|n| n > 0) {
                    send(&Request::Resize(size()));
                }
            });
        }

        let mut stream = stream;
        let out = std::io::stdout();
        loop {
            match proto::read::<Notice>(&mut stream) {
                Ok(Some(Notice::Bytes(bytes))) => {
                    let mut out = out.lock();
                    if out.write_all(&bytes).and_then(|_| out.flush()).is_err() {
                        finish(0, None);
                    }
                }
                Ok(Some(Notice::Exited { code })) => finish(code.unwrap_or(0), None),
                Ok(Some(Notice::Attached { name: renamed })) => name = renamed,
                Ok(Some(Notice::Error(e))) => finish(1, Some(e)),
                Ok(Some(_)) => {}
                // The daemon went (an upgrade): attached again when it is back.
                Ok(None) | Err(_) => {
                    let deadline = Instant::now() + Duration::from_secs(10);
                    let again = loop {
                        match proto::client::connect().map_err(|e| e.to_string()).and_then(|s| attach(s, &name, None)) {
                            Ok(again) => break again,
                            Err(e) if Instant::now() > deadline => finish(1, Some(format!("the daemon did not come back: {e}"))),
                            Err(_) => std::thread::sleep(Duration::from_millis(100)),
                        }
                    };
                    (stream, name) = again;
                    *writer.lock().unwrap() = stream.try_clone()?;
                }
            }
        }
    }

    /// What was typed, as requests. The terminal's focus reports (the session asked for them
    /// with mode 1004, passed on) go as `Focus`: as input they would take the session.
    fn typed(bytes: &[u8]) -> Vec<Request> {
        let mut requests = Vec::new();
        let mut rest = bytes;
        while let Some(at) = rest.windows(3).position(|w| w == b"\x1b[I" || w == b"\x1b[O") {
            if at > 0 {
                requests.push(Request::Input(rest[..at].to_vec()));
            }
            requests.push(Request::Focus(rest[at + 2] == b'I'));
            rest = &rest[at + 3..];
        }
        if !rest.is_empty() {
            requests.push(Request::Input(rest.to_vec()));
        }
        requests
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn focus_reports_typed_go_as_focus() {
            assert_eq!(typed(b"ls\r"), [Request::Input(b"ls\r".to_vec())]);
            assert_eq!(typed(b"a\x1b[Ob\x1b[I"), [Request::Input(b"a".to_vec()), Request::Focus(false), Request::Input(b"b".to_vec()), Request::Focus(true)]);
            assert_eq!(typed(b"\x1b[1;5D"), [Request::Input(b"\x1b[1;5D".to_vec())], "other keys stay");
        }
    }
}
