//! What every platform's window does the same way around its view: the daemon's notices read
//! on a thread of their own, a program of the desktop's run apart from the window, and the
//! tests' questions answered (`probe`).

pub mod probe;

/// A new window's size, logical pixels, before the desktop gives it another.
pub const DEFAULT_SIZE: (u32, u32) = (900, 560);
/// The smallest a window is made, logical pixels.
pub const MIN_SIZE: (u32, u32) = (200, 120);

use std::{
    io,
    path::{Path, PathBuf},
    process::Command,
};

use subline_terminal_proto::{self as proto, Notice};

use crate::view::{ConnId, View};

/// Reads the daemon's notices on connection `link` on a thread of its own (`Effect::Listen`).
/// Each goes to `deliver`, then `None` once the connection closed or the daemon went; `deliver`
/// is called on that thread, and takes them to where the view is (`View::heard`).
pub fn listen(link: ConnId, mut stream: proto::Stream, deliver: impl Fn(ConnId, Option<Notice>) + Send + 'static) {
    std::thread::spawn(move || {
        while let Ok(Some(notice)) = proto::read::<Notice>(&mut stream) {
            deliver(link, Some(notice));
        }
        deliver(link, None);
    });
}

/// Starts `command` on its own: the window does not wait for it, and a thread takes its end so
/// that it does not stay behind as a zombie.
pub fn spawn_detached(command: &mut Command) -> io::Result<()> {
    let mut child = command.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Runs the program a setting names for a link or a file (`Effect::Run`): `words` are the
/// program and its arguments. What kept it from starting is said on `view`'s line.
pub fn open_with(view: &mut View, setting: &str, words: &[String]) {
    if let Err(why) = started(setting, words) {
        view.failed(why);
    }
}

/// As [`open_with`]: what kept the program from starting, in words.
fn started(setting: &str, words: &[String]) -> Result<(), String> {
    let Some((program, args)) = words.split_first() else { return Ok(()) };
    // Windows' own search finds .exe alone: `code` is code.cmd.
    let found = proto::program::which(std::path::Path::new(program), std::env::var_os("PATH").as_deref()).unwrap_or_else(|| program.into());
    spawn_detached(Command::new(found).args(args)).map_err(|err| format!("{setting}: {program}: {err}"))
}

/// The command that opens a new window of `program` (this one) on `args` (`Effect::NewWindow`),
/// in `cwd` when given, its token aside; the platform adds what its system needs and starts it apart.
pub fn new_window(program: &Path, args: Vec<String>, cwd: Option<PathBuf>) -> Command {
    let mut new = Command::new(program);
    new.args(args);
    if let Some(cwd) = cwd {
        new.current_dir(cwd);
    }
    new
}

/// The command that opens a window of `program` (this one) on `host`'s daemon (`remote HOST`),
/// or with none, on this machine's whatever machine this window is on
/// (`Effect::OpenMachine`); the platform adds what its system needs and starts it apart.
pub fn machine_window(program: &Path, host: Option<&str>) -> Command {
    let mut new = Command::new(program);
    match host {
        Some(host) => new.args(["remote", host]),
        None => new.env_remove(proto::remote::VAR),
    };
    new
}

/// `terminal.log` beside the socket, to append to: the stderr of a window that macOS or Windows
/// opened without a terminal. Moved to `terminal.log.old` once it passed a megabyte.
#[cfg(any(windows, target_os = "macos"))]
pub fn terminal_log() -> io::Result<std::fs::File> {
    proto::paths::socket_dir()?;
    let path = proto::paths::window_log();
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > proto::log::LIMIT) {
        let _ = std::fs::rename(&path, proto::log::older(&path));
    }
    std::fs::OpenOptions::new().create(true).append(true).open(path)
}

/// A window's errors and panics are kept from here on. On Linux they go to `terminal.log` as
/// well as to stderr, which a window opened from a launcher has nobody reading. On macOS and
/// Windows the stderr of such a window is that file.
pub fn start_log() {
    #[cfg(not(any(windows, target_os = "macos")))]
    proto::log::start(proto::paths::window_log());
    #[cfg(any(windows, target_os = "macos"))]
    {
        use std::io::IsTerminal;
        if !std::io::stderr().is_terminal() {
            // The usual message may quote what a session shows.
            std::panic::set_hook(Box::new(|info| {
                eprintln!("subline-terminal: {}\n{}", proto::log::panicked(info), std::backtrace::Backtrace::force_capture());
            }));
        }
    }
}

/// What went wrong in a window, on stderr and in its log.
pub fn error(words: &str) {
    proto::log::error("subline-terminal", words);
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::process::Stdio;
    use std::sync::mpsc;

    use subline_terminal_proto::{self as proto, Notice};

    use super::*;

    #[test]
    fn the_notices_are_delivered_in_order_and_then_the_end() {
        let (mut daemon, window) = proto::Stream::pair().unwrap();
        let (heard, hears) = mpsc::channel();
        listen(ConnId::numbered(7), window, move |link, notice| drop(heard.send((link, notice))));
        proto::write(&mut daemon, &Notice::Title("one".into())).unwrap();
        proto::write(&mut daemon, &Notice::Bell).unwrap();
        drop(daemon);
        let got: Vec<(ConnId, Option<Notice>)> = hears.iter().collect();
        assert_eq!(got, [(ConnId::numbered(7), Some(Notice::Title("one".into()))), (ConnId::numbered(7), Some(Notice::Bell)), (ConnId::numbered(7), None)]);
    }

    #[test]
    fn what_kept_a_settings_program_from_starting_is_said_with_the_setting_and_the_program() {
        let said = started("open.file", &["/no/such/editor".into(), "/a.rs".into()]).unwrap_err();
        assert!(said.starts_with("open.file: /no/such/editor: "), "{said}");
        assert_eq!(started("open.file", &[]), Ok(()), "no program named, nothing to run");
        #[cfg(unix)]
        assert_eq!(started("open.url", &["true".into(), "https://x.org".into()]), Ok(()), "found on the PATH");
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_cannot_be_started_is_an_error_and_one_that_can_is_not_waited_for() {
        assert!(spawn_detached(&mut Command::new("/no/such/program/here")).is_err());
        let started = std::time::Instant::now();
        // It outlives the test: the test's own output is not left open with it.
        spawn_detached(Command::new("sh").args(["-c", "sleep 2"]).stdout(Stdio::null()).stderr(Stdio::null())).unwrap();
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }
}
