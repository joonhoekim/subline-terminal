//! A daemon of the test's own, on a socket in a folder of its own, and clients that speak its
//! protocol.

use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::Mutex,
    time::{Duration, Instant},
};

#[cfg(windows)]
use subline_terminal_proto::Act;
use subline_terminal_proto::{self as proto, Notice, Request, Screen, SessionInfo, Stream};

use crate::{WITHIN, remove, scratch, scratch_path, wait};

/// The shell the daemon's sessions run unless a test asks for another: sh, or cmd on Windows.
pub fn shell() -> PathBuf {
    #[cfg(unix)]
    return "/bin/sh".into();
    #[cfg(windows)]
    return system("cmd.exe");
}

/// `program` in Windows' own folder.
#[cfg(windows)]
pub fn system(program: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").expect("SystemRoot")).join("System32").join(program)
}

/// The folders of the daemons [`Daemon::start`] made that run now. Tests of one binary run
/// together: a second daemon of the same name would empty the first's folder, its socket too.
static FOLDERS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// A daemon running, ended and its folder removed when this is dropped: also when the test
/// panics.
pub struct Daemon {
    pub child: Child,
    /// The folder of its own: its sessions' home and the settings' folder, with the socket
    /// `sock` in it when [`Daemon::start`] made it.
    pub dir: PathBuf,
    /// The program it was started as.
    pub program: PathBuf,
    socket: PathBuf,
}

impl Daemon {
    /// `program` started in a new folder named after `name`, once its socket is there.
    pub fn start(name: &str, program: &Path) -> Self {
        Self::start_with(name, program, |_| {})
    }

    /// As [`Daemon::start`], with what `more` adds to the daemon's environment.
    pub fn start_with(name: &str, program: &Path, more: impl FnOnce(&mut Command)) -> Self {
        let name = format!("subline-terminal-{name}");
        {
            let mut folders = FOLDERS.lock().unwrap_or_else(|e| e.into_inner());
            let dir = scratch_path(&name);
            assert!(!folders.contains(&dir), "a daemon runs in {} already: each test names its own", dir.display());
            folders.push(dir);
        }
        let dir = scratch(&name);
        let mut command = Command::new(program);
        command.env("XDG_CONFIG_HOME", &dir).env("SHELL", shell()).env("HOME", &dir);
        more(&mut command);
        let socket = dir.join("sock");
        Self::spawn(dir, socket, &mut command)
    }

    /// `command` started as the daemon on `socket`, once the socket is there. The folder `dir`
    /// is the caller's, made already, and removed with the daemon.
    pub fn spawn(dir: PathBuf, socket: PathBuf, command: &mut Command) -> Self {
        let child = command.env("SUBLINE_TERMINAL_SOCKET", &socket).spawn().unwrap();
        let daemon = Self { child, dir, program: command.get_program().into(), socket };
        wait("the socket", || daemon.socket.exists().then_some(()));
        daemon
    }

    /// This daemon, when it speaks the protocol the tests are built with. A test binary does not
    /// have cargo build the daemon of another package again: one left from before a change of the
    /// protocol is named here, rather than by every test that fails on it.
    pub fn of_this_protocol(self) -> Self {
        let client = self.client_of_any_version();
        if let Some(Notice::Hello { version, .. }) = client.notices.last()
            && let Some(why) = another_protocol(&self.program, *version)
        {
            panic!("{why}");
        }
        self
    }

    pub fn socket(&self) -> &Path {
        &self.socket
    }

    /// `PROGRAM ARGS` as a client of this daemon, with its settings and outside its sessions.
    pub fn command(&self, program: impl AsRef<OsStr>, args: &[&str]) -> Command {
        let mut command = Command::new(program);
        command
            .args(args)
            .env("SUBLINE_TERMINAL_SOCKET", &self.socket)
            .env("XDG_CONFIG_HOME", &self.dir)
            .env("SUBLINE_TERMINALD", &self.program)
            .env("SHELL", shell())
            .env_remove(proto::env::ID_VAR)
            .env_remove(proto::env::NAME_VAR);
        command
    }

    /// A client the daemon greeted with this build's protocol.
    pub fn client(&self) -> Client {
        let client = self.client_of_any_version();
        assert!(matches!(client.notices.last(), Some(Notice::Hello { version, .. }) if *version == proto::VERSION), "{:?}", client.notices.last());
        client
    }

    /// A client of a daemon of whatever protocol: to an older one it may send only what that
    /// one knows too.
    pub fn client_of_any_version(&self) -> Client {
        Client::connect(&self.socket)
    }
}

/// What is wrong with the daemon `program` that speaks `version`, when it is not the tests' own.
fn another_protocol(program: &Path, version: u32) -> Option<String> {
    (version != proto::VERSION).then(|| {
        format!(
            "{} speaks protocol {version}, the tests {}: it is from an earlier build. `cargo build -p subline-terminald` builds it again",
            program.display(),
            proto::VERSION
        )
    })
}

impl Drop for Daemon {
    fn drop(&mut self) {
        // A Windows daemon killed leaves its sessions' programs running: they are ended first.
        #[cfg(windows)]
        if let Ok(mut c) = Stream::connect(&self.socket) {
            let _ = c.set_read_timeout(Some(Duration::from_secs(2)));
            let _ = proto::write(&mut c, &Request::List);
            while let Ok(Some(n)) = proto::read::<Notice>(&mut c) {
                if let Notice::Sessions(list) = n {
                    for s in list {
                        let _ = proto::write(&mut c, &Request::named(s.name, Act::Kill));
                    }
                    break;
                }
            }
            // Their consoles close as the readers go.
            std::thread::sleep(Duration::from_millis(300));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        remove(&self.dir);
        FOLDERS.lock().unwrap_or_else(|e| e.into_inner()).retain(|dir| *dir != self.dir);
    }
}

/// A connection to a daemon that said hello, with all it was told since.
pub struct Client {
    pub stream: Stream,
    /// The screen shown last, the rows sent since applied to it.
    pub screen: Option<Screen>,
    /// Every notice read, in order; rows are kept as the screen they make.
    pub notices: Vec<Notice>,
}

impl Client {
    /// Connects to the daemon on `socket`, as soon as it listens, and waits for its greeting.
    pub fn connect(socket: &Path) -> Self {
        // The socket file is there between bind and listen.
        let mut stream = wait("the daemon listening", || Stream::connect(socket).ok());
        stream.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        proto::write(&mut stream, &Request::Hello { version: proto::VERSION }).unwrap();
        let mut client = Self { stream, screen: None, notices: Vec::new() };
        client.until("hello", |n| matches!(n, Notice::Hello { .. }).then_some(()));
        client
    }

    pub fn send(&mut self, request: Request) {
        proto::write(&mut self.stream, &request).unwrap();
    }

    /// Reads notices until `f` finds what it waits for in one of them, for up to [`WITHIN`].
    pub fn until<T>(&mut self, what: &str, mut f: impl FnMut(&Notice) -> Option<T>) -> T {
        let deadline = Instant::now() + WITHIN;
        loop {
            match proto::read::<Notice>(&mut self.stream) {
                Ok(Some(n)) => {
                    let n = match n {
                        Notice::Rows(rows) => {
                            let mut screen = self.screen.clone().expect("rows of a screen sent before");
                            assert!(screen.apply(rows), "rows that fit");
                            Notice::Screen(screen)
                        }
                        n => n,
                    };
                    if let Notice::Screen(s) = &n {
                        self.screen = Some(s.clone());
                    }
                    let found = f(&n);
                    self.notices.push(n);
                    if let Some(v) = found {
                        return v;
                    }
                }
                Ok(None) => panic!("the daemon hung up waiting for {what}"),
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                Err(e) => panic!("{e} waiting for {what}"),
            }
            assert!(Instant::now() < deadline, "timed out waiting for {what}; last screen {:?}", self.screen.as_ref().map(Screen::text));
        }
    }

    /// Reads notices until a screen has `text` in one of its lines.
    pub fn until_text(&mut self, text: &str) {
        self.until(text, |n| match n {
            Notice::Screen(s) => s.text().iter().any(|l| l.contains(text)).then_some(()),
            _ => None,
        });
    }

    /// Reads notices until a screen has a line that is `text`: what a program printed on a line
    /// of its own, and not the line typed that has it print so.
    pub fn until_line(&mut self, text: &str) {
        self.until(text, |n| match n {
            Notice::Screen(s) => s.text().iter().any(|l| l == text).then_some(()),
            _ => None,
        });
    }

    /// The sessions as the daemon lists them now: after all this client asked before.
    pub fn sessions(&mut self) -> Vec<SessionInfo> {
        self.send(Request::List);
        self.until("the list", |n| match n {
            Notice::Sessions(s) => Some(s.clone()),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_daemon_of_another_protocol_is_named_with_how_to_build_it() {
        let program = Path::new("target/debug/subline-terminald");
        assert_eq!(another_protocol(program, proto::VERSION), None);
        let why = another_protocol(program, proto::VERSION - 1).unwrap();
        assert!(why.starts_with("target/debug/subline-terminald speaks protocol ") && why.contains("cargo build -p subline-terminald"), "{why}");
    }
}
