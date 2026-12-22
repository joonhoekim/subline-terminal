//! Sessions and the daemon from their start to their end: what a session is named and runs, how
//! it and its programs end, the daemon a client starts, and the one that ends for a newer one on
//! Windows.

use std::process::Command;
#[cfg(target_os = "linux")]
use std::time::Duration;

#[cfg(windows)]
use subline_terminal_proto::Stream;
use subline_terminal_proto::{self as proto, Act, Exit, Notice, Request, env::SessionEnv};
use subline_terminal_testkit::{reinstall, remove, scratch, wait};

use super::helpers::*;

/// The names of the sessions, in the list's order.
fn names(c: &mut Client) -> Vec<String> {
    c.sessions().into_iter().map(|s| s.name).collect()
}

#[test]
fn a_name_taken_is_numbered_and_an_unnamed_shell_gets_a_free_name() {
    let daemon = start("names");
    let mut a = daemon.client();
    made(&mut a, &["x"]);
    make(&mut a, Some("x"), Vec::new());
    make(&mut a, None, Vec::new());
    let sessions = names(&mut a);
    assert_eq!(sessions[..2], ["x", "x-1"]);
    assert_eq!(proto::names::free(1, |n| n != sessions[2]).unwrap(), [sessions[2].as_str()]);
}

#[test]
fn a_session_whose_program_ended_stays_listed_with_its_code() {
    let daemon = start("ended-listed");
    let mut a = attached_to_program(&daemon, "s");
    a.send(Request::Input(line("exit 3", "exit 3")));
    a.until("the exit", |n| matches!(n, Notice::Exited(Exit { code: Some(3) })).then_some(()));
    assert_eq!(info_of(&a.sessions(), "s").ended, Some(Exit { code: Some(3) }));
}

/// The lists told of session `s` after `a` typed `exit` into it: how it ended, then that it is gone.
fn ends_and_goes(daemon: &Daemon, mut a: Client, code: i32) {
    let mut watcher = daemon.client();
    let listed = |n: &Notice| if let Notice::Sessions(list) = n { Some(list.iter().find(|s| s.name == "s").cloned()) } else { None };
    watcher.send(Request::Subscribe);
    watcher.until("subscribed while s is running", |n| listed(n)?.filter(|s| s.ended.is_none()));
    let exit = format!("exit {code}");
    a.send(Request::Input(line(&exit, &exit)));
    a.until("the exit", |n| matches!(n, Notice::Exited(Exit { code: Some(c) }) if *c == code).then_some(()));
    let ended = watcher.until("the end in the list", |n| listed(n)?.map_or(Some(None), |s| s.ended.map(Some)));
    assert_eq!(ended, Some(Exit { code: Some(code) }), "told before it goes");
    watcher.until("the list without it", |n| listed(n)?.is_none().then_some(()));
}

#[test]
fn a_shell_that_ends_while_it_is_shown_leaves_the_list_whatever_its_code() {
    let daemon = start("shell-goes");
    let a = attached(&daemon, "s");
    ends_and_goes(&daemon, a, 3);
}

#[test]
fn a_program_that_ends_with_0_while_it_is_shown_leaves_the_list() {
    let daemon = start("program-goes");
    let a = attached_to_program(&daemon, "s");
    ends_and_goes(&daemon, a, 0);
}

#[test]
fn a_session_that_ends_with_0_while_none_shows_it_stays_listed() {
    let daemon = start("unseen-stays");
    let mut a = attached(&daemon, "s");
    a.send(Request::Detach);
    a.send(Request::named("s", Act::Send { bytes: line("exit 0", "exit 0"), from: None }));
    let ended = wait("the end", || info_of(&a.sessions(), "s").ended);
    assert_eq!(ended, Exit { code: Some(0) });
    a.send(Request::Attach { name: "s".into(), size: SIZE });
    a.until("its end, told to the one that opens it", |n| matches!(n, Notice::Exited(Exit { code: Some(0) })).then_some(()));
    assert!(info_of(&a.sessions(), "s").ended.is_some(), "opened, it stays");
}

#[test]
fn a_session_ended_leaves_the_list_and_one_renamed_keeps_its_place() {
    let daemon = start("ended-renamed");
    let mut a = daemon.client();
    made(&mut a, &["x", "y", "z"]);
    a.send(Request::named("x", Act::Kill));
    a.send(Request::named("y", Act::Rename { to: "main".into(), numbered: false }));
    assert_eq!(names(&mut a), ["main", "z"]);
}

#[cfg(unix)]
#[test]
fn a_daemon_keeps_nothing_its_starter_had_open() {
    use std::{
        io::Read,
        os::fd::{AsRawFd, FromRawFd},
    };
    let mut ends = [0; 2];
    // Safety: pipe writes two fds into the integers given.
    assert_eq!(unsafe { libc::pipe(ends.as_mut_ptr()) }, 0);
    // Safety: both were just opened and are owned here.
    let (mut read, write) = unsafe { (std::fs::File::from_raw_fd(ends[0]), std::fs::File::from_raw_fd(ends[1])) };
    // Safety: plain fcntl on an fd this process owns.
    unsafe { libc::fcntl(read.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) };
    // Neither end closes on exec: the daemon is started with both.
    let daemon = start("inherited");
    let _shell = attached(&daemon, "s");
    drop(write);
    // The pipe ends once nothing has it open to write: not the daemon, nor its session's shell.
    wait("the end of the pipe the daemon was started with", || matches!(read.read(&mut [0]), Ok(0)).then_some(()));
}

#[test]
fn an_ended_program_leaves_the_mouse_to_the_window() {
    let daemon = start("ended-mouse");
    let mut a = daemon.client();
    let command = ["sh", "-c", "printf '\\033[?1002h\\033[?1006h\\033[?2004hgone'; exit 3"].map(String::from).to_vec();
    a.send(new_session(None, command));
    a.until("the exit", |n| matches!(n, Notice::Exited(Exit { code: Some(3) })).then_some(()));
    a.send(Request::Attach { name: "sh".into(), size: SIZE });
    let modes = a.until("the screen", |n| match n {
        Notice::Screen(s) if s.text().iter().any(|l| l.contains("gone")) => Some(s.modes),
        _ => None,
    });
    assert!(!modes.mouse && !modes.bracketed_paste, "{modes:?}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_daemon_with_nothing_to_do_sleeps() {
    let daemon = start("idle");
    let _a = attached(&daemon, "idle");
    let before = at_rest(daemon.child.id());
    // What is counted is what it does in a time with nothing to do: the time is slept.
    std::thread::sleep(Duration::from_secs(2));
    let after = woken(daemon.child.id());
    // A thread that ended takes its switches with it: not below none.
    let (woke, ticks) = (after.0.saturating_sub(before.0), after.1 - before.1);
    assert!(woke <= 6 && ticks <= 3, "woken {woke} times, {ticks} ticks of CPU in 2 s");
}

#[cfg(target_os = "linux")]
#[test]
fn a_daemon_sleeps_while_a_program_lives_on_with_its_terminal_closed_and_reads_it_once_it_is_open_again() {
    let daemon = start("closed");
    let mut a = daemon.client();
    let (closed, open) = (daemon.dir.join("closed"), daemon.dir.join("open"));
    // The program closes the terminal, says so, and opens it again when told to.
    let script = format!(
        "t=$(tty); exec <&- >&- 2>&-; : > {}; while [ ! -e {} ]; do sleep 0.1; done; exec > \"$t\"; echo back; sleep 30",
        closed.display(),
        open.display()
    );
    make(&mut a, Some("c"), ["sh".into(), "-c".into(), script].to_vec());
    wait("the terminal closed", || closed.exists().then_some(()));
    // The time to count in is slept.
    let before = woken(daemon.child.id());
    std::thread::sleep(Duration::from_secs(2));
    let after = woken(daemon.child.id());
    let ticks = after.1 - before.1;
    assert!(ticks <= 5, "{ticks} ticks of CPU in 2 s");
    std::fs::write(&open, "").unwrap();
    a.until_text("back");
}

#[cfg(unix)]
#[test]
fn ending_a_session_ends_a_program_that_ignores_the_hang_up() {
    if !has_bash() {
        return;
    }
    let daemon = start("kill");
    let mut a = attached(&daemon, "x");
    let pid_file = daemon.dir.join("pid");
    a.send(Request::Input(format!("bash -c 'trap \"\" HUP; echo $$ > {}; exec sleep 30'\n", pid_file.display()).into_bytes()));
    let pid = wait("the program's pid", || std::fs::read_to_string(&pid_file).ok().and_then(|p| p.trim().parse::<i32>().ok()));
    a.send(Request::named("x", Act::Kill));
    let alive = |pid: i32| Command::new("kill").args(["-0", &pid.to_string()]).stderr(std::process::Stdio::null()).status().unwrap().success();
    wait("the program to end", || (!alive(pid)).then_some(()));
}

#[test]
fn a_session_runs_a_program_of_its_own_named_after_it() {
    let daemon = start("run");
    let mut a = daemon.client();
    #[cfg(unix)]
    let (command, sleep, named) =
        (["sh", "-c", "printf 'ran-%s\\n' \"$0\"; exit 4", "here"].map(String::from).to_vec(), vec!["/bin/sh".into(), "-c".into(), "sleep 30".into()], "sh");
    #[cfg(windows)]
    let (command, sleep, named) = (
        ["cmd", "/c", "echo ran-here& exit 4"].map(String::from).to_vec(),
        vec![system("cmd.exe").display().to_string(), "/c".into(), "ping -n 30 127.0.0.1 >nul".into()],
        "cmd",
    );
    a.send(new_session(None, command.clone()));
    a.until("attached", |n| matches!(n, Notice::Attached { name } if name == named).then_some(()));
    let (mut shown, mut exited) = (false, false);
    a.until("the output and the exit", |n| {
        shown |= matches!(n, Notice::Screen(s) if s.text().iter().any(|l| l == "ran-here"));
        exited |= matches!(n, Notice::Exited(Exit { code: Some(4) }));
        (shown && exited).then_some(())
    });

    a.send(new_session(None, sleep));
    a.until("attached", |n| matches!(n, Notice::Attached { name } if *name == format!("{named}-1")).then_some(()));
    a.send(new_session(None, vec!["/nowhere/at-all".into()]));
    a.until("the error", |n| matches!(n, Notice::Error(e) if e.contains("at-all")).then_some(()));
    let names: Vec<String> = a.sessions().into_iter().map(|s| s.name).collect();
    assert_eq!(names, [named.to_owned(), format!("{named}-1")], "a program that did not start leaves no session");
}

/// A session the user saw end leaves the list, and the one who had it made did not see it.
#[test]
fn a_session_made_for_nobody_to_show_stays_when_its_program_ends_at_once() {
    let daemon = start("made");
    let mut a = daemon.client();
    let command = if cfg!(windows) { ["cmd", "/c", "exit 0"] } else { ["sh", "-c", "exit 0"] }.map(String::from).to_vec();
    // The connection stays, with nothing said on it after: shown by it, the session would go.
    a.send(Request::Make { name: Some("at-once".into()), size: SIZE, cwd: None, command });
    let made = a.until("made", |n| match n {
        Notice::Made { id, name } => Some((*id, name.clone())),
        _ => None,
    });
    let mut b = daemon.client();
    let ended = wait("its end", || b.sessions().into_iter().find(|s| s.ended.is_some()));
    assert_eq!((ended.id, ended.name, ended.ended), (made.0, made.1, Some(Exit { code: Some(0) })));
    // The list its end was told in is followed by the one without it, where it goes.
    assert_eq!(b.sessions().len(), 1);
}

#[test]
fn a_client_starts_the_daemon_which_stays() {
    let dir = scratch("subline-terminal-start");
    let sock = dir.join("sock");
    // The daemon is in a session of its own: it ends with this test also when that fails.
    #[cfg(target_os = "linux")]
    let _fence = subline_terminal_testkit::fence::Fence::around("SUBLINE_TERMINAL_SOCKET", &sock);
    // Safety: this test alone reads these, before any thread of its own starts.
    unsafe {
        std::env::set_var("SUBLINE_TERMINAL_SOCKET", &sock);
        std::env::set_var("SUBLINE_TERMINALD", env!("CARGO_BIN_EXE_subline-terminald"));
    }
    let first = proto::client::connect_or_start(&SessionEnv::default()).expect("started and answered");
    drop(first);
    proto::client::connect(&SessionEnv::default()).expect("still there after its client went");
    #[cfg(unix)]
    a_window_finds_the_client_of_a_daemon_installed_elsewhere(&dir);
    #[cfg(windows)]
    a_newer_daemon_starts_where_none_runs(&dir);
    end_daemons_on(&sock);
    remove(&dir);
}

/// Hot restarted into a build in a folder of its own (as nix installs each), the daemon is another
/// client's: the one on PATH beside it, which an old window becomes.
#[cfg(unix)]
fn a_window_finds_the_client_of_a_daemon_installed_elsewhere(dir: &std::path::Path) {
    let (old, new) = (dir.join("old/subline-terminal"), dir.join("new"));
    std::fs::create_dir_all(&new).unwrap();
    let path = std::ffi::OsString::from(&new);
    let path = Some(path.as_os_str());
    assert_eq!(proto::client::client_of_running_daemon(&old, path), None, "no client beside it on PATH");
    let daemon = new.join("subline-terminald");
    for name in ["subline-terminal", "subline-terminald"] {
        reinstall(env!("CARGO_BIN_EXE_subline-terminald").as_ref(), &new.join(name));
    }
    assert_eq!(proto::client::client_of_running_daemon(&old, path), None, "the daemon running is this client's own");
    let mut stream = proto::Stream::connect(proto::paths::socket_path()).unwrap();
    proto::write(&mut stream, &Request::HotRestart { program: daemon.clone() }).unwrap();
    wait("the daemon to become the other", || {
        let build = proto::client::hello(proto::Stream::connect(proto::paths::socket_path()).ok()?, &SessionEnv::default()).ok()?.1;
        (build == proto::program::stamp(&daemon)).then_some(())
    });
    let client = new.join("subline-terminal").canonicalize().unwrap();
    assert_eq!(proto::client::client_of_running_daemon(&old, path), Some(client.clone()));
    assert_eq!(proto::client::client_of_running_daemon(&client, path), None, "that client is this one");
}

/// On Windows (no hot restart): a client of a newer daemon ends the one running when no session runs
/// on it and starts its own; when one runs, it keeps the one running.
#[cfg(windows)]
fn a_newer_daemon_starts_where_none_runs(dir: &std::path::Path) {
    let build = || proto::client::hello(proto::Stream::connect(proto::paths::socket_path()).unwrap(), &SessionEnv::default()).ok().unwrap().1;
    let newer = dir.join("newer").join("subline-terminald.exe");
    std::fs::create_dir_all(newer.parent().unwrap()).unwrap();
    reinstall(env!("CARGO_BIN_EXE_subline-terminald").as_ref(), &newer);
    assert_ne!(build(), proto::program::stamp(&newer));
    // Safety: as above.
    unsafe { std::env::set_var("SUBLINE_TERMINALD", &newer) };
    let mut a = proto::client::connect_or_start(&SessionEnv::default()).expect("the newer one");
    assert_eq!(build(), proto::program::stamp(&newer), "the older one ended for it");

    proto::write(&mut a, &new_session(Some("busy"), Vec::new())).unwrap();
    while !matches!(proto::read::<Notice>(&mut a).unwrap(), Some(Notice::Attached { .. })) {}
    // Safety: as above.
    unsafe { std::env::set_var("SUBLINE_TERMINALD", env!("CARGO_BIN_EXE_subline-terminald")) };
    let b = proto::client::connect_or_start(&SessionEnv::default()).expect("the one running, of the same protocol");
    drop(b);
    assert_eq!(build(), proto::program::stamp(&newer), "kept while a session runs");
    proto::write(&mut a, &Request::named("busy", Act::Kill)).unwrap();
    while !matches!(proto::read::<Notice>(&mut a).unwrap(), Some(Notice::Exited { .. })) {}
}

#[cfg(unix)]
#[test]
fn a_program_that_ends_with_input_unread_is_seen_to_end() {
    let daemon = start("unread");
    let mut a = daemon.client();
    let go = fifo(&daemon, "go");
    let script = format!("stty raw -echo; echo rdy; read x < '{}'; exit 3", go.display());
    a.send(new_session(None, ["sh".into(), "-c".into(), script].to_vec()));
    a.until_text("rdy");
    a.send(Request::Input(vec![b'q'; 60000]));
    // Answered after the input on the same connection: the daemon has it.
    a.sessions();
    std::io::Write::write_all(&mut reader_of(&go), b"x\n").unwrap();
    a.until("the exit", |n| matches!(n, Notice::Exited(Exit { code: Some(3) })).then_some(()));
}

#[cfg(unix)]
#[test]
fn a_program_in_the_shells_own_group_that_ignores_the_hang_up_ends_too() {
    let daemon = start("kill-group");
    let mut a = daemon.client();
    let pid_file = daemon.dir.join("pid");
    // The program tells its pid once it ignores the hang-up, and is sleep from then on.
    let script = format!("(trap '' HUP; exec sh -c 'echo $$ > {}; exec sleep 30') & wait", pid_file.display());
    a.send(new_session(Some("r"), ["sh".into(), "-c".into(), script].to_vec()));
    let pid = wait("the program's pid", || std::fs::read_to_string(&pid_file).ok().and_then(|p| p.trim().parse::<i32>().ok()));
    a.send(Request::named("r", Act::Kill));
    let alive = || Command::new("kill").args(["-0", &pid.to_string()]).stderr(std::process::Stdio::null()).status().unwrap().success();
    wait("the program to end", || (!alive()).then_some(()));
}

#[cfg(windows)]
#[test]
fn on_windows_a_hot_restart_ends_a_daemon_only_when_no_session_runs() {
    let mut daemon = start("no-hot-restart");
    let mut a = attached(&daemon, "running");
    a.send(Request::HotRestart { program: env!("CARGO_BIN_EXE_subline-terminald").into() });
    a.until("the refusal", |n| matches!(n, Notice::Error(e) if e.starts_with("already running")).then_some(()));
    a.send(Request::HotRestart { program: "newer".into() });
    a.until("the refusal", |n| matches!(n, Notice::Error(e) if e.contains("running")).then_some(()));
    a.send(Request::Input(line("", "exit")));
    a.until("the exit", |n| matches!(n, Notice::Exited { .. }).then_some(()));
    a.send(Request::HotRestart { program: "newer".into() });
    wait("the connection to close", || match proto::read::<Notice>(&mut a.stream) {
        Ok(None) => Some(()),
        Err(e) if !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Some(()),
        _ => None,
    });
    wait("the daemon to end", || daemon.child.try_wait().unwrap());
    assert!(!daemon.dir.join("sock").exists(), "its socket gone");
    // Its socket left behind (as a daemon killed leaves it), the next one starts all the same.
    let child = Command::new(env!("CARGO_BIN_EXE_subline-terminald")).env("SUBLINE_TERMINAL_SOCKET", daemon.dir.join("sock")).spawn().unwrap();
    daemon.child = child;
    wait("the socket", || daemon.dir.join("sock").exists().then_some(()));
    daemon.child.kill().unwrap();
    daemon.child.wait().unwrap();
    assert!(daemon.dir.join("sock").exists(), "left behind");
    daemon.child = Command::new(env!("CARGO_BIN_EXE_subline-terminald")).env("SUBLINE_TERMINAL_SOCKET", daemon.dir.join("sock")).spawn().unwrap();
    wait("a daemon on it", || Stream::connect(daemon.dir.join("sock")).ok());
}

/// Sessions done to by number: one renamed and another given its old name in between are not
/// mixed up, and a name taken gets the next free one at once.
#[cfg(unix)]
#[test]
fn a_session_done_to_by_its_number_is_that_one_whatever_names_change_in_between() {
    let daemon = start("of-session");
    let mut a = attached(&daemon, "teammate");
    let id = info_of(&a.sessions(), "teammate").id;
    let mut cli = daemon.client();
    // Another client renames it, and a new session takes its old name.
    cli.send(Request::named("teammate", Act::Rename { to: "moved".into(), numbered: false }));
    cli.sessions();
    let _other = attached(&daemon, "teammate");
    // Text of no bytes is nothing typed: what is typed after it arrives.
    cli.send(Request::numbered(id, Act::Send { bytes: Vec::new(), from: None }));
    cli.send(Request::numbered(id, Act::Send { bytes: b"echo sent-$((6*7))\n".to_vec(), from: None }));
    a.until_text("sent-42");
    cli.send(Request::numbered(id, Act::Rename { to: "teammate".into(), numbered: true }));
    cli.send(Request::numbered(id, Act::Rename { to: "teammate".into(), numbered: true }));
    let list = cli.sessions();
    assert_eq!(info_of(&list, "teammate-1").id, id, "taken: the next free name, once");
    assert_ne!(info_of(&list, "teammate").id, id);
    let command = ["sh", "-c", "echo in-$(pwd); exec sh"].map(String::from).to_vec();
    cli.send(Request::numbered(id, Act::Respawn { command, cwd: Some("/".into()) }));
    a.until("the new program in the folder given", |n| match n {
        Notice::Screen(s) => s.text().iter().any(|l| l == "in-/").then_some(()),
        _ => None,
    });
    cli.send(Request::numbered(id, Act::Kill));
    let list = cli.sessions();
    assert!(list.iter().all(|s| s.id != id), "{list:?}");
    assert!(list.iter().any(|s| s.name == "teammate"), "the other one stays");
    cli.send(Request::numbered(id, Act::Kill));
    cli.until("gone", |n| matches!(n, Notice::Error(e) if e == &format!("no session numbered {id}")).then_some(()));
}
