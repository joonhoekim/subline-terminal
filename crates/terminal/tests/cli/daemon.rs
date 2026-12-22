//! The daemon a client starts, and `daemon status` and `daemon restart` of daemons of other
//! protocols.

#[cfg(windows)]
use std::time::Duration;
use std::{path::Path, process::Command};

use subline_terminal_testkit::output;
#[cfg(windows)]
use subline_terminal_testkit::{daemon::shell, remove, scratch};
#[cfg(unix)]
use subline_terminal_testkit::{reinstall, wait};

use crate::helpers::{Cli, daemon_program, start, terminal, text};

/// The daemon a client starts holds nothing of the client's: a shell reading the client's output
/// through a pipe sees it end with the client.
#[cfg(windows)]
#[test]
fn a_daemon_started_leaves_the_output_of_its_client_to_end() {
    let dir = scratch("subline-terminal-cli-started");
    let built = Path::new(env!("CARGO_BIN_EXE_subline-terminal")).with_file_name("subline-terminald.exe");
    let program = dir.join("subline-terminald.exe");
    std::fs::copy(&built, &program).unwrap();
    let mut client = terminal()
        .args(["new", "-d", "piped"])
        .env("SUBLINE_TERMINAL_SOCKET", dir.join("sock"))
        .env("XDG_CONFIG_HOME", &dir)
        .env("SUBLINE_TERMINALD", &program)
        .env("SHELL", shell())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = client.stdout.take().unwrap();
    let (sent, read) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = std::io::Read::read_to_string(&mut out, &mut text);
        let _ = sent.send(text);
    });
    let text = read.recv_timeout(Duration::from_secs(20));
    let _ = client.wait();
    let _ = terminal().args(["kill", "piped"]).env("SUBLINE_TERMINAL_SOCKET", dir.join("sock")).env("XDG_CONFIG_HOME", &dir).output();
    let stop = format!(
        "Get-CimInstance Win32_Process | Where-Object ExecutablePath -eq '{}' | ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force }}",
        program.display()
    );
    let _ = Command::new("powershell.exe").args(["-NoProfile", "-Command", &stop]).status();
    remove(&dir);
    assert_eq!(text, Ok("piped\n".into()), "the output ended with the client");
}

/// A daemon from before the first published protocol has no message a client could ask it to
/// hot restart with: the commands say so and how to end it, and send it nothing but a hello.
#[test]
fn a_daemon_from_before_the_first_published_protocol_is_named_with_how_to_end_it() {
    use subline_terminal_proto::{self as proto, Request, compat::BASELINE};
    use subline_terminal_testkit::stub_daemon;

    let dir = subline_terminal_testkit::Scratch::new("cli-unpublished");
    let socket = dir.join("sock");
    let listener = proto::Listener::bind(&socket).unwrap();
    let (asked, was_asked) = std::sync::mpsc::channel();
    std::thread::spawn(move || stub_daemon::serve(listener, stub_daemon::UNPUBLISHED, |request| asked.send(request).unwrap()));
    let run = |args: &[&str]| {
        let mut command = terminal();
        command.args(args).env("SUBLINE_TERMINAL_SOCKET", &socket).env("SUBLINE_TERMINALD", daemon_program());
        output(&mut command)
    };
    let before = stub_daemon::UNPUBLISHED;
    for args in [&["ls"][..], &["ls", "--json"], &["new", "-d", "s"], &["kill", "s"], &["daemon", "restart"]] {
        let out = run(args);
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {said}");
        assert!(out.stdout.is_empty(), "{args:?}");
        assert!(
            said.contains(&format!("(pid {}) speaks protocol {before}, from before the first published one ({BASELINE})", std::process::id())),
            "{args:?}: {said}"
        );
        assert!(
            said.contains("its sessions end with it: `subline-terminal daemon restart --end-sessions` ends it and starts this version's"),
            "{args:?}: {said}"
        );
        assert!(!said.contains("run this again"), "it reads the same when an install ran the command: {said}");
    }
    let checked = run(&["daemon", "status"]);
    assert_eq!(checked.status.code(), Some(12), "{}", String::from_utf8_lossy(&checked.stderr));
    assert_eq!(String::from_utf8_lossy(&checked.stdout), format!("incompatible protocol={before} pid={}\n", std::process::id()));
    let asked: Vec<Request> = was_asked.try_iter().collect();
    assert!(!asked.is_empty() && asked.iter().all(|r| matches!(r, Request::Hello { .. })), "{asked:?}");
}

/// How `command` ended, its output and its error.
fn checked(command: &mut Command) -> (Option<i32>, String, String) {
    let out = output(command);
    (out.status.code(), text(&out.stdout), text(&out.stderr))
}

#[test]
fn daemon_status_where_no_daemon_runs_says_so_and_starts_none() {
    let nowhere = subline_terminal_testkit::Scratch::new("cli-check-none");
    let mut none = terminal();
    none.args(["daemon", "status"]).env("SUBLINE_TERMINAL_SOCKET", nowhere.join("sock")).env("SUBLINE_TERMINALD", daemon_program());
    assert_eq!(checked(&mut none), (Some(10), "none\n".into(), String::new()));
    assert!(!nowhere.join("sock").exists(), "no daemon was started to ask");
}

#[test]
fn daemon_status_tells_the_protocol_process_and_build_of_this_versions_daemon() {
    let daemon = start("check");
    let (code, said, err) = checked(&mut daemon.cli(&["daemon", "status"]));
    assert_eq!((code, err.as_str()), (Some(0), ""), "{said}");
    let same =
        format!("same protocol={} pid={} build=", subline_terminal_proto::VERSION, if cfg!(unix) { daemon.child.id().to_string() } else { "unknown".into() });
    assert!(if cfg!(unix) { said.starts_with(&same) } else { said.starts_with("same protocol=") } && said.trim_end().len() > same.len(), "{said}");
}

/// Another install of the daemon is on disk: `daemon restart` hot restarts into it, and
/// `daemon status` only tells that it would.
#[cfg(unix)]
#[test]
fn daemon_status_leaves_a_daemon_that_can_be_hot_restarted_and_daemon_restart_does_it() {
    let daemon = start("check-restartable");
    assert_eq!(daemon.run(&["new", "-d", "kept"]).unwrap(), "kept\n");
    let program = daemon.dir.join("subline-terminald-new");
    reinstall(&daemon.program, &program);
    let of_new = |args: &[&str]| checked(daemon.cli(args).env("SUBLINE_TERMINALD", &program));
    let restartable = (Some(11), format!("restartable protocol={} pid={}\n", subline_terminal_proto::VERSION, daemon.child.id()), String::new());
    for _ in 0..2 {
        assert_eq!(of_new(&["daemon", "status"]), restartable);
    }
    assert!(daemon.run(&["ls"]).unwrap().starts_with("kept\t"));
    assert_eq!(of_new(&["daemon", "restart"]).0, Some(0));
    let (code, said, _) = of_new(&["daemon", "status"]);
    assert_eq!(code, Some(0), "hot restarted: {said}");
    assert!(of_new(&["ls"]).1.starts_with("kept\t"), "the session went on");
}

/// `$SUBLINE_TERMINALD` may name a build of another protocol. The daemon that became it was
/// restarted, so `daemon restart` ends well; a command that needs an answer fails and says that
/// the sessions go on. Once it runs, it is not restarted into itself.
#[cfg(unix)]
#[test]
fn a_daemon_that_became_a_build_of_another_protocol_is_told_as_restarted_and_left_be() {
    use subline_terminal_proto::{self as proto, Notice, Request, VERSION};

    let dir = subline_terminal_testkit::Scratch::new("cli-became");
    let socket = dir.join("sock");
    let listener = proto::Listener::bind(&socket).unwrap();
    let (asked, was_asked) = std::sync::mpsc::channel();
    let build = proto::program::stamp(&daemon_program());
    std::thread::spawn(move || {
        let mut running = "before".to_owned();
        for mut stream in listener.incoming().flatten() {
            while let Ok(Some(request)) = proto::read::<Request>(&mut stream) {
                match request {
                    Request::Hello { .. } => proto::write(&mut stream, &Notice::Hello { version: VERSION - 1, build: running.clone() }).unwrap(),
                    Request::HotRestart { .. } => {
                        running.clone_from(&build);
                        asked.send(()).unwrap();
                        break;
                    }
                    other => panic!("{other:?}"),
                }
            }
        }
    });
    let run = |args: &[&str]| checked(terminal().args(args).env("SUBLINE_TERMINAL_SOCKET", &socket).env("SUBLINE_TERMINALD", daemon_program()));
    let (code, _, said) = run(&["daemon", "restart"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("was hot restarted into") && said.contains("its sessions go on"), "{said}");
    for args in [&["new", "-d"][..], &["daemon", "restart"], &["status", "--of", "x"], &["ls", "--watch"]] {
        let (code, out, said) = run(args);
        assert_eq!((code, out.as_str()), (Some(1), ""), "{args:?}: {said}");
        assert!(said.contains(&format!("version {} and this subline-terminal {VERSION}", VERSION - 1)), "{args:?}: {said}");
        assert!(!said.contains("restarted"), "{args:?}: {said}");
    }
    assert_eq!(was_asked.try_iter().count(), 1);
}

/// `daemon restart --end-sessions` ends a daemon that cannot hand its sessions over, the process
/// that answered on the socket, and starts this version's; `daemon restart` alone leaves it
/// running.
#[cfg(unix)]
#[test]
fn daemon_restart_end_sessions_ends_a_daemon_from_before_the_first_published_protocol_and_starts_this_one() {
    use std::os::unix::process::ExitStatusExt;
    use subline_terminal_testkit::stub_daemon;

    let dir = subline_terminal_testkit::Scratch::new("cli-end-sessions");
    let socket = dir.join("sock");
    let mut old = Command::new(stub_daemon::program(Path::new(env!("CARGO_BIN_EXE_subline-terminal")))).arg(&socket).spawn().unwrap();
    wait("the old daemon's socket", || socket.exists().then_some(()));
    let run = |args: &[&str]| {
        let mut command = terminal();
        command.args(args).env("SUBLINE_TERMINAL_SOCKET", &socket).env("SUBLINE_TERMINALD", daemon_program()).env("XDG_CONFIG_HOME", &*dir).env("HOME", &*dir);
        checked(&mut command)
    };

    assert_eq!(run(&["daemon", "status"]), (Some(12), format!("incompatible protocol={} pid={}\n", stub_daemon::UNPUBLISHED, old.id()), String::new()));
    let (code, _, said) = run(&["daemon", "restart"]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("daemon restart --end-sessions"), "{said}");
    assert_eq!(old.try_wait().unwrap(), None, "it runs on until it is asked to be ended");

    let (code, said, err) = run(&["daemon", "restart", "--end-sessions"]);
    // This version's daemon, which the command started, is the test's to end.
    let started = subline_terminal_proto::Stream::connect(&socket).ok().and_then(|s| subline_terminal_proto::client::peer_pid(&s));
    let ended = wait("the old daemon to end", || old.try_wait().unwrap());
    let now = run(&["daemon", "status"]);
    let again = run(&["daemon", "restart", "--end-sessions"]);
    if let Some(pid) = started.filter(|pid| *pid != old.id()) {
        // Safety: signals the daemon on this test's socket.
        unsafe { libc::kill(pid as i32, libc::SIGKILL) };
    }
    assert_eq!((code, err.as_str()), (Some(0), ""), "{said}");
    assert_eq!(said, format!("ended the subline-terminald running (pid {}) and its sessions\n", old.id()));
    assert_eq!(ended.signal(), Some(libc::SIGTERM), "the old daemon was ended");
    assert_eq!(now.0, Some(0), "this version's daemon runs: {now:?}");
    assert_eq!(again, (Some(0), String::new(), String::new()), "a daemon of this version is not ended");
}
