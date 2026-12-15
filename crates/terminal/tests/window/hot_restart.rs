//! Hot restart seen from the window: the daemon becomes another build and the window goes on,
//! and a window installed anew becomes the new program.

use subline_terminal_testkit::{output, reinstall};

use super::rig::{Rig, Win};

#[test]
fn the_window_comes_back_after_the_daemon_hot_restarts() {
    let Some(mut rig) = Rig::start("hot-restart").map(Rig::with_programs_installed) else { return };
    let win = rig.open(&["new", "hot-restart"]);
    win.until("the prompt", Win::at_prompt);
    rig.type_text("echo before\n");
    win.until("the echo", |s| Win::has_line(s, "before"));
    let pid = rig.daemon_pid().expect("the daemon");
    // Another install: a new file in its place, as `install` does.
    let program = rig.dir.join("bin/subline-terminald");
    let copy = rig.dir.join("copy");
    std::fs::copy(&program, &copy).unwrap();
    reinstall(&copy, &program);
    rig.cli(&["daemon", "restart"]);
    rig.type_text("echo after\n");
    win.until("typing on", |s| Win::has_line(s, "before") && Win::has_line(s, "after"));
    assert_eq!(rig.daemon_pid(), Some(pid), "the same process");
}

/// A daemon of an earlier build (`$OLD_BUILD`: the folder with its subline-terminal and
/// subline-terminald) hands its sessions to this one, whatever the protocol.
#[test]
fn an_older_daemon_hot_restarts_into_this_one_keeping_its_sessions() {
    let Some(old) = std::env::var_os("OLD_BUILD").map(std::path::PathBuf::from) else {
        eprintln!("skipped: no $OLD_BUILD");
        return;
    };
    let Some(mut rig) = Rig::start("oldnew").map(Rig::with_programs_installed) else { return };
    let program = rig.dir.join("bin/subline-terminald");
    std::fs::copy(old.join("subline-terminald"), &program).unwrap();
    let win = rig.open_with(&old.join("subline-terminal"), &["new", "kept"]);
    win.until("the prompt", Win::at_prompt);
    rig.type_text("echo from-the-old-one\n");
    win.until("the echo", |s| Win::has_line(s, "from-the-old-one"));
    let pid = rig.daemon_pid().unwrap();
    reinstall(&std::path::Path::new(env!("CARGO_BIN_EXE_subline-terminal")).with_file_name("subline-terminald"), &program);
    rig.cli(&["daemon", "restart"]);
    assert_eq!(rig.daemon_pid(), Some(pid));
    let again = rig.open(&["attach", "kept"]);
    again.until("the same session", |s| Win::has_line(s, "from-the-old-one"));
    rig.type_text("echo on\n");
    again.until("typing on", |s| Win::has_line(s, "on"));

    // The other way, with the window's program installed anew too: the window becomes the
    // program now on disk and attaches again.
    drop((win, again));
    let window = rig.dir.join("bin/subline-terminal");
    std::fs::copy(env!("CARGO_BIN_EXE_subline-terminal"), &window).unwrap();
    let mut later = rig.open_with(&window, &["attach", "kept"]);
    later.until("attached", |s| Win::has_line(s, "on"));
    for (from, to) in [(old.join("subline-terminald"), &program), (old.join("subline-terminal"), &window)] {
        reinstall(&from, to);
    }
    let out = output(rig.command(&window).args(["daemon", "restart"]));
    // A build that knows to leave a daemon of a newer protocol be (from protocol 17 on) does.
    if !out.status.success() {
        assert!(String::from_utf8_lossy(&out.stderr).contains("newer"), "{}", String::from_utf8_lossy(&out.stderr));
        rig.cli(&["send", "kept", "echo still-new\r"]);
        later.until("the window on the newer daemon", |s| Win::has_line(s, "still-new"));
        return;
    }
    let out = output(rig.command(&window).args(["send", "kept", "echo after-both\r"]));
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    later.until("the window back, on the old build", |s| Win::has_line(s, "after-both"));
    assert!(!later.gone(), "the same process, become the other program");
}
