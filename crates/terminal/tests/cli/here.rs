//! `attach --here`: a session drawn in the terminal the command runs in.

use std::process::Child;

use subline_terminal_testkit::{daemon::Daemon, poll, wait};

use crate::helpers::{Cli, hot_restart, start};

/// `subline-terminal ARGS` in a PTY of the test's own, as the program a terminal runs.
struct Here {
    child: Child,
    master: std::fs::File,
    out: std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
}

impl Here {
    fn start(daemon: &Daemon, args: &[&str], cols: u16, rows: u16) -> Self {
        use std::os::{fd::FromRawFd, unix::process::CommandExt};
        let (mut master, mut slave) = (0, 0);
        let mut ws = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
        // Safety: openpty fills the two fds.
        assert_eq!(unsafe { libc::openpty(&mut master, &mut slave, std::ptr::null_mut(), std::ptr::null_mut(), &raw mut ws) }, 0);
        // Safety: both were just opened here.
        let (master, slave) = unsafe { (std::fs::File::from_raw_fd(master), std::fs::File::from_raw_fd(slave)) };
        let mut command = daemon.cli(args);
        command.current_dir(&daemon.dir).stdin(slave.try_clone().unwrap()).stdout(slave.try_clone().unwrap()).stderr(slave);
        // Safety: setsid, TIOCSCTTY and signal only, between fork and exec: the PTY becomes its
        // terminal, which tells it a new size, and a hang-up ends it as a terminal's program
        // even when the tests run with it ignored (under nohup).
        unsafe {
            command.pre_exec(|| {
                libc::setsid();
                libc::ioctl(0, libc::TIOCSCTTY as _, 0);
                libc::signal(libc::SIGHUP, libc::SIG_DFL);
                Ok(())
            });
        }
        let child = command.spawn().unwrap();
        let out = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut reader = master.try_clone().unwrap();
        let o = out.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = std::io::Read::read(&mut reader, &mut buf) {
                if n == 0 {
                    break;
                }
                o.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        });
        Self { child, master, out }
    }

    fn type_in(&mut self, text: &str) {
        std::io::Write::write_all(&mut self.master, text.as_bytes()).unwrap();
    }

    fn until(&self, text: &str) {
        self.until_out(&format!("{text:?}"), |out| out.contains(text));
    }

    /// Waits for what the command wrote to pass `f`.
    fn until_out(&self, what: &str, f: impl Fn(&str) -> bool) {
        poll(what, || {
            let out = String::from_utf8_lossy(&self.out.lock().unwrap()).into_owned();
            if f(&out) { Ok(()) } else { Err(format!("{out:?}")) }
        });
    }

    fn resize(&self, cols: u16, rows: u16) {
        use std::os::fd::AsRawFd;
        let ws = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
        // Safety: TIOCSWINSZ reads the struct given.
        unsafe { libc::ioctl(self.master.as_raw_fd(), libc::TIOCSWINSZ, &ws) };
    }

    fn wait(&mut self) -> Option<i32> {
        wait("the command to end", || self.child.try_wait().unwrap()).code()
    }
}

#[test]
fn attach_here_needs_a_terminal_and_a_session() {
    let daemon = start("here-none");
    daemon.run(&["new", "-d", "h"]).unwrap();
    assert!(daemon.run(&["attach", "--here", "h"]).is_err(), "not in a terminal");
    let mut here = Here::start(&daemon, &["attach", "--here", "nope"], 80, 24);
    assert_ne!(here.wait(), Some(0), "no such session");
}

#[test]
fn attach_here_draws_a_session_at_the_size_of_the_terminal_it_runs_in() {
    let daemon = start("here");
    let mut here = Here::start(&daemon, &["attach", "--here", "--create", "h"], 80, 24);
    here.type_in("echo here-$((6*7))\n");
    here.until("here-42");
    assert!(daemon.run(&["ls"]).unwrap().starts_with("h\tattached (1)"));
    here.type_in("stty size\n");
    here.until("24 80");
    here.resize(50, 10);
    // The session takes the size a moment after the terminal has it: the shell waits for it.
    here.type_in("until [ \"$(stty size)\" = \"$((5+5)) 50\" ]; do sleep 0.05; done; stty size\n");
    here.until("10 50");
}

#[test]
fn a_session_outlives_the_terminal_it_was_drawn_in_and_is_drawn_in_the_next() {
    let daemon = start("here-outlives");
    let mut here = Here::start(&daemon, &["attach", "--here", "--create", "h"], 80, 24);
    here.type_in("echo here-$((6*7))\n");
    here.until("here-42");
    // The terminal closes.
    // Safety: kill takes a pid and a signal; the pid is the child's, which this test still holds.
    unsafe { libc::kill(here.child.id() as i32, libc::SIGHUP) };
    here.wait();
    poll("the session left", || {
        let ls = daemon.run(&["ls"]).unwrap();
        if ls.starts_with("h\tdetached") { Ok(()) } else { Err(ls) }
    });
    Here::start(&daemon, &["attach", "--here", "h"], 80, 24).until("here-42");
}

#[test]
fn attach_here_attaches_again_after_a_hot_restart() {
    let daemon = start("here-restart");
    let mut here = Here::start(&daemon, &["attach", "--here", "--create", "h"], 80, 24);
    here.until("$");
    hot_restart(&daemon);
    here.until_out("attached again", |out| out.matches("\x1b[3J").count() >= 2);
    here.type_in("echo up-$((6*7))\n");
    here.until("up-42");
}

#[test]
fn attach_here_ends_as_the_session_did_and_leaves_the_terminal_as_it_was() {
    let daemon = start("here-ends");
    let mut here = Here::start(&daemon, &["attach", "--here", "--create", "h"], 80, 24);
    here.type_in("exit 3\n");
    assert_eq!(here.wait(), Some(3));
    here.until("\x1b[?25h\x1b[0 q\x1b[0m");
}
