//! A session's PTY and its program, held by its master fd and the program's pid only, so that
//! an upgrade can exec a new daemon that takes both over: the program stays this process's
//! child and the fd stays open across the exec.

use std::{
    ffi::CString,
    fs::File,
    io::{self, Read},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
        unix::{net::UnixStream, process::CommandExt},
    },
    path::Path,
    process::{Command, ExitStatus, Stdio},
    sync::Arc,
};

use alacritty_terminal::{
    event::{OnResize, WindowSize},
    tty::{ChildEvent, EventedPty, EventedReadWrite},
};
use polling::{Event, PollMode, Poller};
use signal_hook::{SigId, consts::SIGCHLD, low_level::pipe};

// alacritty_terminal's event loop tells the PTY's two sources apart by these keys.
const READ_WRITE: usize = 0;
const CHILD: usize = 1;

pub struct Pty {
    file: File,
    output: Output,
    pid: i32,
    signals: UnixStream,
    sig_id: SigId,
}

fn winsize(size: WindowSize) -> libc::winsize {
    libc::winsize { ws_row: size.num_lines, ws_col: size.num_cols, ws_xpixel: size.num_cols * size.cell_width, ws_ypixel: size.num_lines * size.cell_height }
}

fn nonblocking(fd: RawFd) {
    // Safety: plain fcntl on an fd this process owns.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
    }
}

/// Whether `fd` closes on exec.
pub fn set_cloexec(fd: RawFd, on: bool) {
    // Safety: plain fcntl on an fd this process owns.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFD);
        let flags = if on { flags | libc::FD_CLOEXEC } else { flags & !libc::FD_CLOEXEC };
        libc::fcntl(fd, libc::F_SETFD, flags);
    }
}

impl Pty {
    /// `$SHELL` (else /bin/sh) on a new PTY, in `cwd` when it is a folder, for session `name`,
    /// with `env` (the asking client's; none: the daemon's own); bash with the terminal's
    /// integration after the user's own start. With `program` (a program and its arguments),
    /// that instead of the shell.
    pub fn spawn(
        size: WindowSize,
        cwd: Option<&Path>,
        name: &str,
        env: Option<&[(std::ffi::OsString, std::ffi::OsString)]>,
        program: Option<&[String]>,
    ) -> io::Result<Self> {
        let (mut master, mut slave) = (0, 0);
        let mut ws = winsize(size);
        // Safety: openpty writes two fds into the integers given.
        if unsafe { libc::openpty(&mut master, &mut slave, std::ptr::null_mut(), std::ptr::null_mut(), &mut ws) } != 0 {
            return Err(io::Error::last_os_error());
        }
        // Safety: both fds were just opened and are owned here.
        let (master, slave) = unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
        set_cloexec(master.as_raw_fd(), true);
        set_cloexec(slave.as_raw_fd(), true);
        // Safety: termios is read and written in place on the master.
        unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(master.as_raw_fd(), &mut t) == 0 {
                t.c_iflag |= libc::IUTF8;
                libc::tcsetattr(master.as_raw_fd(), libc::TCSANOW, &t);
            }
        }
        let var = |key: &str| match env {
            Some(env) => env.iter().find(|(k, _)| k == key).and_then(|(_, v)| v.to_str().map(str::to_owned)),
            None => std::env::var(key).ok(),
        };
        let shell = match program {
            Some([program, ..]) => program.clone(),
            _ => var("SHELL").filter(|s| !s.is_empty()).or_else(login_shell).unwrap_or_else(|| "/bin/sh".into()),
        };
        let mut command = Command::new(&shell);
        if let Some(env) = env {
            command.env_clear().envs(env.iter().cloned());
        }
        if let Some([_, args @ ..]) = program {
            command.args(args);
        } else if Path::new(&shell).file_name().is_some_and(|n| n == "bash")
            && let Some(rc) = bash_rc()
        {
            command.arg("--rcfile").arg(rc);
        }
        if let Some(bin) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("subline-terminal"))).filter(|b| b.is_file()) {
            command.env("SUBLINE_TERMINAL_BIN", bin);
        }
        command.env("SUBLINE_TERMINAL_SESSION", name);
        command
            .stdin(Stdio::from(slave.try_clone()?))
            .stdout(Stdio::from(slave.try_clone()?))
            .stderr(Stdio::from(slave))
            .env("TERM", "xterm-256color")
            .env("COLORTERM", "truecolor")
            .env("TERM_PROGRAM", "subline-terminal")
            .env_remove("XDG_ACTIVATION_TOKEN")
            .env_remove("DESKTOP_STARTUP_ID");
        #[cfg(target_os = "macos")]
        {
            // An app opened from the Dock has launchd's environment: no locale, and its own
            // bundle's variables, which programs in the session would take as theirs.
            if ["LC_ALL", "LC_CTYPE", "LANG"].iter().all(|k| var(k).is_none_or(|v| v.is_empty())) {
                command.env("LANG", macos::utf8_locale());
            }
            command.env_remove("__CFBundleIdentifier").env_remove("XPC_SERVICE_NAME").env_remove("XPC_FLAGS");
        }
        if let Some(cwd) = cwd.filter(|d| d.is_dir()) {
            command.current_dir(cwd);
        }
        // Safety: only async-signal-safe calls between fork and exec.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(io::Error::last_os_error());
                }
                if libc::ioctl(0, libc::TIOCSCTTY as _, 0) == -1 {
                    return Err(io::Error::last_os_error());
                }
                for signal in [libc::SIGCHLD, libc::SIGHUP, libc::SIGINT, libc::SIGQUIT, libc::SIGTERM, libc::SIGALRM, libc::SIGPIPE] {
                    libc::signal(signal, libc::SIG_DFL);
                }
                Ok(())
            });
        }
        let child = command.spawn().map_err(|e| io::Error::new(e.kind(), format!("{shell}: {e}")))?;
        Self::adopt(master, child.id() as i32)
    }

    /// A PTY and program this process already has (after an upgrade's exec).
    pub fn adopt(master: OwnedFd, pid: i32) -> io::Result<Self> {
        nonblocking(master.as_raw_fd());
        let (sender, signals) = UnixStream::pair()?;
        let sig_id = pipe::register(SIGCHLD, sender)?;
        signals.set_nonblocking(true)?;
        let file = File::from(master);
        let output = Output { file: file.try_clone()?, scan: crate::notes::Scan::default(), found: None, raw: Vec::new(), pending: Vec::new() };
        Ok(Self { file, output, pid, signals, sig_id })
    }

    /// Where what the output tells beside the terminal (notifications, the folder) goes.
    pub fn found_to(&mut self, f: impl FnMut(crate::notes::Found) + Send + 'static) {
        self.output.found = Some(Box::new(f));
    }

    pub fn fd(&self) -> RawFd {
        self.file.as_raw_fd()
    }

    pub fn pid(&self) -> i32 {
        self.pid
    }

    /// The program's status if it has ended, reaping it.
    fn try_wait(&self) -> Option<ExitStatus> {
        let mut status = 0;
        // Safety: waitpid on our own child, without blocking.
        match unsafe { libc::waitpid(self.pid, &mut status, libc::WNOHANG) } {
            p if p == self.pid => Some(std::os::unix::process::ExitStatusExt::from_raw(status)),
            _ => None,
        }
    }
}

/// The file bash starts with: the user's ~/.bashrc, then the terminal's integration; written
/// anew by each daemon, next to its socket.
/// What the bash it starts reads before the terminal's part: on macOS what a login bash reads, as
/// Terminal starts one there (a login bash would not read --rcfile); elsewhere ~/.bashrc.
#[cfg(target_os = "macos")]
const BASH_START: &str = "# Written by subline-terminald for the bash it starts: what a login bash reads, then the terminal's part.
[ -f /etc/profile ] && . /etc/profile
if [ -f ~/.bash_profile ]; then . ~/.bash_profile
elif [ -f ~/.bash_login ]; then . ~/.bash_login
elif [ -f ~/.profile ]; then . ~/.profile
fi
";
#[cfg(not(target_os = "macos"))]
const BASH_START: &str = "# Written by subline-terminald for the bash it starts: your own ~/.bashrc, then the terminal's part.
[ -f ~/.bashrc ] && . ~/.bashrc
";

fn bash_rc() -> Option<std::path::PathBuf> {
    let path = subline_terminal_proto::socket_dir().ok()?.join("bash-rc");
    let text = format!("{BASH_START}{}", subline_terminal_proto::BASH);
    if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
        std::fs::write(&path, text).ok()?;
    }
    Some(path)
}

/// The user's shell as the system has it, for when `SHELL` says none.
fn login_shell() -> Option<String> {
    // Safety: getpwuid's record is read at once, before anything else could overwrite it.
    unsafe {
        let entry = libc::getpwuid(libc::getuid());
        if entry.is_null() || (*entry).pw_shell.is_null() {
            return None;
        }
        std::ffi::CStr::from_ptr((*entry).pw_shell).to_str().ok().filter(|s| !s.is_empty()).map(str::to_owned)
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::{CStr, CString, c_char, c_void};

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFLocaleCopyCurrent() -> *const c_void;
        fn CFLocaleGetIdentifier(locale: *const c_void) -> *const c_void;
        fn CFStringGetCString(string: *const c_void, buffer: *mut c_char, size: isize, encoding: u32) -> u8;
        fn CFRelease(object: *const c_void);
    }

    const UTF8: u32 = 0x0800_0100;

    /// The user's locale as a UTF-8 LANG (`ko_KR.UTF-8`), as Terminal sets it; en_US.UTF-8 when
    /// the C library has no such locale.
    pub fn utf8_locale() -> String {
        // Safety: the locale is copied and released here; its identifier is read before that.
        let id = unsafe {
            let locale = CFLocaleCopyCurrent();
            let mut buffer = [0 as c_char; 128];
            let ok = !locale.is_null() && CFStringGetCString(CFLocaleGetIdentifier(locale), buffer.as_mut_ptr(), buffer.len() as isize, UTF8) != 0;
            if !locale.is_null() {
                CFRelease(locale);
            }
            if ok { CStr::from_ptr(buffer.as_ptr()).to_string_lossy().into_owned() } else { String::new() }
        };
        // `en_KR@rg=krzzzz` and the like: the region's preference is not part of a locale name.
        let wanted = format!("{}.UTF-8", id.split('@').next().unwrap_or_default());
        let known = CString::new(wanted.as_str()).is_ok_and(|name| {
            // Safety: newlocale only reads the name; a locale it makes is freed at once.
            unsafe {
                let made = libc::newlocale(libc::LC_CTYPE_MASK, name.as_ptr(), std::ptr::null_mut());
                if !made.is_null() {
                    libc::freelocale(made);
                }
                !made.is_null()
            }
        });
        if known { wanted } else { "en_US.UTF-8".into() }
    }
}

/// The folder a process is in.
#[cfg(target_os = "linux")]
pub fn cwd_of(pid: i32) -> Option<std::path::PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

#[cfg(target_os = "macos")]
pub fn cwd_of(pid: i32) -> Option<std::path::PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    // Safety: proc_pidinfo fills at most the size given of a zeroed struct of plain data.
    let info = unsafe {
        let mut info: libc::proc_vnodepathinfo = std::mem::zeroed();
        let size = std::mem::size_of::<libc::proc_vnodepathinfo>() as libc::c_int;
        if libc::proc_pidinfo(pid, libc::PROC_PIDVNODEPATHINFO, 0, (&raw mut info).cast(), size) != size {
            return None;
        }
        info
    };
    // Safety: vip_path is MAXPATHLEN bytes, NUL-terminated by the kernel.
    let path = unsafe { std::ffi::CStr::from_ptr(info.pvi_cdir.vip_path.as_ptr().cast()) };
    Some(std::path::PathBuf::from(std::ffi::OsStr::from_bytes(path.to_bytes()))).filter(|p| !p.as_os_str().is_empty())
}

/// Whether the program has ended, reaping it when it has.
pub fn exited(pid: i32) -> bool {
    let mut status = 0;
    // Safety: waitpid on our own child, without blocking.
    let r = unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) };
    r == pid || r == -1
}

/// Ends the program: the hang-up a closed terminal sends. Reaped by the next SIGCHLD check, or
/// here when it goes at once.
pub fn hang_up(pid: i32) {
    // Safety: signalling and reaping our own child.
    unsafe {
        libc::kill(pid, libc::SIGHUP);
        let mut status = 0;
        libc::waitpid(pid, &mut status, libc::WNOHANG);
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        signal_hook::low_level::unregister(self.sig_id);
    }
}

/// The program's output as the terminal reads it, looked through by `notes::Scan`.
pub struct Output {
    file: File,
    scan: crate::notes::Scan,
    found: Option<Box<dyn FnMut(crate::notes::Found) + Send>>,
    raw: Vec<u8>,
    /// Scanned and not yet read by the terminal.
    pending: Vec<u8>,
}

impl Read for Output {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        // An escape held back whole leaves nothing to give yet: read on.
        while self.pending.is_empty() {
            self.raw.resize(buf.len().max(1), 0);
            let n = self.file.read(&mut self.raw)?;
            if n == 0 {
                return Ok(0);
            }
            let found = &mut self.found;
            self.scan.feed(&self.raw[..n], &mut self.pending, &mut |f| {
                if let Some(found) = found {
                    found(f);
                }
            });
        }
        let n = buf.len().min(self.pending.len());
        buf[..n].copy_from_slice(&self.pending[..n]);
        self.pending.drain(..n);
        Ok(n)
    }
}

impl EventedReadWrite for Pty {
    type Reader = Output;
    type Writer = File;

    unsafe fn register(&mut self, poll: &Arc<Poller>, mut interest: Event, mode: PollMode) -> io::Result<()> {
        interest.key = READ_WRITE;
        // Safety: both sources live as long as this Pty, which deregisters them first.
        unsafe {
            poll.add_with_mode(&self.file, interest, mode)?;
            poll.add_with_mode(&self.signals, Event::readable(CHILD), PollMode::Level)
        }
    }

    fn reregister(&mut self, poll: &Arc<Poller>, mut interest: Event, mode: PollMode) -> io::Result<()> {
        interest.key = READ_WRITE;
        poll.modify_with_mode(&self.file, interest, mode)?;
        poll.modify_with_mode(&self.signals, Event::readable(CHILD), PollMode::Level)
    }

    fn deregister(&mut self, poll: &Arc<Poller>) -> io::Result<()> {
        poll.delete(&self.file)?;
        poll.delete(&self.signals)
    }

    fn reader(&mut self) -> &mut Output {
        &mut self.output
    }

    fn writer(&mut self) -> &mut File {
        &mut self.file
    }
}

impl EventedPty for Pty {
    fn next_child_event(&mut self) -> Option<ChildEvent> {
        let mut buf = [0u8; 64];
        if self.signals.read(&mut buf).is_err() {
            return None;
        }
        self.try_wait().map(|status| ChildEvent::Exited(Some(status)))
    }
}

impl OnResize for Pty {
    fn on_resize(&mut self, size: WindowSize) {
        let ws = winsize(size);
        // Safety: TIOCSWINSZ reads the struct given.
        unsafe {
            libc::ioctl(self.file.as_raw_fd(), libc::TIOCSWINSZ, &ws as *const _);
        }
    }
}

/// A NUL-free C string of `s`, for exec.
pub fn cstring(s: &std::ffi::OsStr) -> CString {
    CString::new(std::os::unix::ffi::OsStrExt::as_bytes(s).to_vec()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_process_is_found_in_its_folder() {
        let here = std::env::current_dir().unwrap().canonicalize().unwrap();
        assert_eq!(super::cwd_of(std::process::id() as i32).map(|p| p.canonicalize().unwrap()), Some(here));
    }
}
