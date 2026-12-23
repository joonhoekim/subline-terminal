//! `logs`, and what the daemon and a window leave there.

use subline_terminal_testkit::Scratch;
#[cfg(unix)]
use subline_terminal_testkit::output;

#[cfg(unix)]
use super::helpers::daemon_program;
use super::helpers::{said, terminal};

#[test]
fn logs_names_both_files_and_shows_the_last_lines() {
    let dir = Scratch::new("cli-logs");
    let logs = |args: &[&str]| said(terminal().arg("logs").args(args).env("SUBLINE_TERMINAL_SOCKET", dir.join("sock")));
    let none = logs(&[]).unwrap();
    assert!(none.contains("daemon.log") && none.contains("terminal.log") && none.matches("no errors written").count() == 2, "{none}");
    assert_eq!(std::fs::read_dir(&*dir).unwrap().count(), 0, "looking makes nothing");
    std::fs::write(dir.join("daemon.log"), "one\ntwo \x1b[2J\nthree\n").unwrap();
    let last = logs(&["-n", "2"]).unwrap();
    assert!(!last.contains("one") && last.contains("  two  [2J\n  three\n"), "{last}");
    assert!(logs(&["-n", "x"]).unwrap_err().contains("usage: subline-terminal logs"));
}

/// The second time the folder of the socket is a file: nothing to listen on, and nowhere to say
/// so.
#[cfg(unix)]
#[test]
fn a_daemon_that_cannot_listen_says_so_in_its_log_and_ends_the_same_without_one() {
    let dir = Scratch::new("cli-logs-daemon");
    let start = |socket: std::path::PathBuf| {
        let mut daemon = std::process::Command::new(daemon_program());
        output(daemon.env("SUBLINE_TERMINAL_SOCKET", socket))
    };
    // Longer than a socket's path may be.
    let long = start(dir.join("s".repeat(150)));
    assert_eq!(long.status.code(), Some(1), "{long:?}");
    let log = std::fs::read_to_string(dir.join("daemon.log")).unwrap();
    assert!(log.contains("ssss: "), "{log}");
    std::fs::write(dir.join("file"), "").unwrap();
    let nowhere = start(dir.join("file/sock"));
    assert_eq!(nowhere.status.code(), Some(1), "{nowhere:?}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_window_that_cannot_open_says_why_in_its_log() {
    let dir = Scratch::new("cli-logs-window");
    let mut window = terminal();
    window.args(["new", "x"]).env("SUBLINE_TERMINAL_SOCKET", dir.join("sock")).env("XDG_CONFIG_HOME", &*dir);
    window.env("XDG_RUNTIME_DIR", &*dir).env("WAYLAND_DISPLAY", "none-here").env_remove("WAYLAND_SOCKET").env("SUBLINE_TERMINALD", "/no/such/daemon");
    let said = said(&mut window).unwrap_err();
    let log = std::fs::read_to_string(dir.join("terminal.log")).unwrap();
    // The last line: without a session bus, one before it says that the desktop's mode is not known.
    let why = said.trim().lines().last().unwrap().strip_prefix("subline-terminal: ").unwrap();
    assert!(log.trim_end().ends_with(why), "{said}\n{log}");
}
