//! Hot restart: the daemon becomes another build of itself, and the sessions go on with all that
//! is theirs. A Windows daemon cannot: it ends for a newer one when no session runs (`lifecycle`).

use std::{
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};

use subline_terminal_proto::{self as proto, Notice, Request, Screen};
use subline_terminal_testkit::{reinstall, wait};

use super::helpers::*;

#[test]
fn an_upgrade_keeps_the_sessions_running() {
    let daemon = Daemon::start("upgrade");
    let mut a = daemon.client();
    a.send(Request::New { name: Some("keep".into()), size: SIZE, cwd: None });
    a.send(Request::Input(b"echo before-$$\n".to_vec()));
    // The output's line, not the command's.
    let pid_line = a.until("the echo", |n| match n {
        Notice::Screen(s) => s.text().into_iter().find(|l| l.starts_with("before-")),
        _ => None,
    });
    // Asked to become the program it is, it stays; another install of it, it becomes.
    a.send(Request::Upgrade { program: env!("CARGO_BIN_EXE_subline-terminald").into() });
    a.until("the refusal", |n| matches!(n, Notice::Error(e) if e.starts_with("already running")).then_some(()));
    upgrade(&daemon, &mut a);

    let mut b = daemon.client();
    let list = b.sessions();
    assert_eq!((list.len(), list[0].name.as_str(), list[0].ended), (1, "keep", None));
    b.send(Request::Attach { name: "keep".into(), size: SIZE });
    b.until_text(&pid_line);
    b.send(Request::Input(b"echo after-$$\n".to_vec()));
    b.until_text(&pid_line.replace("before", "after"));
    b.send(Request::Input(b"exit 4\n".to_vec()));
    b.until("the exit", |n| matches!(n, Notice::Exited { code: Some(4) }).then_some(()));
}

#[test]
fn an_upgrade_in_the_middle_of_an_escape_or_a_character_keeps_all_of_it() {
    let daemon = Daemon::start("upgrade-midway");
    let fifo = daemon.dir.join("go");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let mut a = attached(&daemon, "keep");
    // Half a title and half of "é"; the rest once the upgrade is asked for.
    a.send(Request::Input(
        format!(
            "printf 'mark%s\\n' ed; printf '\\033]2;ti\\303'; read x < {0}; sleep 0.05; printf '\\251tle\\007'; printf '%s%s\\n' -af ter\n",
            fifo.display()
        )
        .into_bytes(),
    ));
    a.until_text("marked");
    std::thread::sleep(Duration::from_millis(200));
    let program = daemon.dir.join("subline-terminald");
    reinstall(env!("CARGO_BIN_EXE_subline-terminald").as_ref(), &program);
    a.send(Request::Upgrade { program });
    std::fs::write(&fifo, "x\n").unwrap();
    wait("the connection to close", || match proto::read::<Notice>(&mut a.stream) {
        Ok(None) => Some(()),
        Err(e) if !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Some(()),
        _ => None,
    });
    let mut b = daemon.client();
    b.send(Request::Attach { name: "keep".into(), size: SIZE });
    b.until_text("-after");
    let screen = b.screen.as_ref().unwrap().text();
    assert!(screen.iter().any(|l| l.trim_end() == "-after"), "no rest of the escape as text: {screen:?}");
    assert_eq!(b.sessions()[0].title, "ti\u{e9}tle");
}

#[test]
fn a_session_made_after_an_upgrade_has_no_other_sessions_terminal() {
    let daemon = Daemon::start("upgrade-fds");
    let mut a = attached(&daemon, "kept");
    upgrade(&daemon, &mut a);
    let mut b = attached(&daemon, "made");
    b.send(Request::Input(b"for f in 3 4 5 6 7 8 9; do if (: <&$f) 2>/dev/null; then printf 'has%s\\n' -$f; fi; done; printf 'all%s\\n' -told\n".to_vec()));
    b.until_text("all-told");
    let screen = b.screen.as_ref().unwrap().text();
    assert!(!screen.iter().any(|l| l.starts_with("has-")), "{screen:?}");
}

#[test]
fn an_upgrade_that_fails_leaves_the_sessions_as_they_were() {
    let daemon = Daemon::start("upgrade-fails");
    let mut ended = attached(&daemon, "ended");
    ended.send(Request::Input(b"exit\n".to_vec()));
    ended.until("the exit", |n| matches!(n, Notice::Exited { .. }).then_some(()));
    let mut a = attached(&daemon, "a");
    let mut b = attached(&daemon, "b");
    a.send(Request::Upgrade { program: daemon.dir.join("nothing-here") });
    a.until("the refusal", |n| matches!(n, Notice::Error(e) if e.starts_with("could not become")).then_some(()));
    for (c, word) in [(&mut a, "one"), (&mut b, "two")] {
        c.send(Request::Input(format!("printf 'still-%s\\n' {word}\n").into_bytes()));
        c.until_text(&format!("still-{word}"));
    }
}

/// `program` ends with 3 while the upgrade to `to` waits for another session's escape.
fn ends_as_the_readers_stop(daemon: &Daemon, to: PathBuf) {
    let mut a = mid_escape(daemon);
    let fifo = daemon.dir.join("go");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let mut b = daemon.client();
    let command = ["sh".into(), "-c".into(), format!("read x < {}; exit 3", fifo.display())].to_vec();
    b.send(Request::Run { name: Some("b".into()), size: SIZE, cwd: None, command });
    b.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    std::thread::sleep(Duration::from_millis(300));
    a.send(Request::Upgrade { program: to });
    std::thread::sleep(Duration::from_millis(60));
    std::fs::write(&fifo, "x\n").unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let mut c = daemon.client();
    wait("its status", || c.sessions().iter().any(|s| s.name == "b" && s.ended == Some(Some(3))).then_some(()));
}

#[test]
fn a_program_that_ends_as_the_readers_stop_ends_with_its_status() {
    let daemon = Daemon::start("upgrade-end");
    let program = daemon.dir.join("subline-terminald");
    reinstall(env!("CARGO_BIN_EXE_subline-terminald").as_ref(), &program);
    ends_as_the_readers_stop(&daemon, program);
    let daemon = Daemon::start("upgrade-end-fails");
    ends_as_the_readers_stop(&daemon, daemon.dir.join("nothing-here"));
}

#[test]
fn each_client_that_asks_for_an_upgrade_that_fails_is_told() {
    let daemon = Daemon::start("upgrade-two");
    let mut a = mid_escape(&daemon);
    let mut b = daemon.client();
    for c in [&mut a, &mut b] {
        c.send(Request::Upgrade { program: daemon.dir.join("nothing-here") });
    }
    for c in [&mut a, &mut b] {
        c.until("the refusal", |n| matches!(n, Notice::Error(_)).then_some(()));
    }
}

#[test]
fn an_upgrade_does_not_wait_behind_a_flood_of_events() {
    let daemon = Daemon::start("upgrade-flood");
    let mut a = attached(&daemon, "calm");
    let mut f = daemon.client();
    f.send(Request::Run {
        name: Some("flood".into()),
        size: SIZE,
        cwd: None,
        command: ["sh", "-c", "exec yes \"$(printf '\\007\\007\\007\\007\\007\\007\\007\\007')\""].map(String::from).to_vec(),
    });
    f.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    f.send(Request::Detach);
    std::thread::sleep(Duration::from_millis(1500));
    let started = Instant::now();
    upgrade(&daemon, &mut a);
    assert!(started.elapsed() < Duration::from_secs(4), "{:?}", started.elapsed());
    let mut c = daemon.client();
    c.send(Request::Kill { name: "flood".into() });
    assert_eq!(c.sessions().len(), 1);
}

/// All of what was typed comes to a program that reads it only after the upgrade to `to`.
fn typed_is_read_after(daemon: &Daemon, to: PathBuf) {
    let mut a = attached(daemon, "x");
    let out = daemon.dir.join("out");
    a.send(Request::Input(format!("stty raw -echo; echo rdy-$((1+1)); sleep 1.5; exec cat > {}\n", out.display()).into_bytes()));
    a.until_text("rdy-2");
    a.send(Request::Input(vec![b'q'; 60000]));
    std::thread::sleep(Duration::from_millis(200));
    a.send(Request::Upgrade { program: to });
    wait("all that was typed", || std::fs::metadata(&out).is_ok_and(|m| m.len() == 60000).then_some(()));
    assert!(std::fs::read(&out).unwrap().iter().all(|b| *b == b'q'));
}

#[test]
fn what_was_typed_and_not_read_yet_goes_through_an_upgrade() {
    let daemon = Daemon::start("upgrade-typed");
    let program = daemon.dir.join("subline-terminald");
    reinstall(env!("CARGO_BIN_EXE_subline-terminald").as_ref(), &program);
    typed_is_read_after(&daemon, program);
    let daemon = Daemon::start("upgrade-typed-fails");
    typed_is_read_after(&daemon, daemon.dir.join("nothing-here"));
}

#[test]
fn a_session_ended_just_before_an_upgrade_is_ended_all_the_same() {
    let daemon = Daemon::start("upgrade-kill");
    let (mut a, mut z) = (attached(&daemon, "x"), attached(&daemon, "z"));
    let pid_file = daemon.dir.join("pid");
    a.send(Request::Input(format!("bash -c 'trap \"\" HUP; echo $$ > {}; exec sleep 30'\n", pid_file.display()).into_bytes()));
    let pid = wait("the program's pid", || std::fs::read_to_string(&pid_file).ok().and_then(|p| p.trim().parse::<i32>().ok()));
    z.send(Request::Kill { name: "x".into() });
    upgrade(&daemon, &mut z);
    let alive = || Command::new("kill").args(["-0", &pid.to_string()]).stderr(std::process::Stdio::null()).status().unwrap().success();
    wait("the program to end", || (!alive()).then_some(()));
}

#[test]
fn failed_upgrades_leave_no_fds_behind() {
    let daemon = Daemon::start("upgrade-fd-count");
    let mut a = attached(&daemon, "a");
    let mut b = attached(&daemon, "b");
    let count = || {
        let out = Command::new("lsof").args(["-n", "-P", "-p", &daemon.child.id().to_string()]).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).lines().count())
    };
    let Some(before) = count() else {
        eprintln!("skipped: no lsof");
        return;
    };
    for _ in 0..3 {
        a.send(Request::Upgrade { program: daemon.dir.join("nothing-here") });
        a.until("the refusal", |n| matches!(n, Notice::Error(e) if e.starts_with("could not become")).then_some(()));
    }
    b.send(Request::Input(b"echo go-$((1+1))\n".to_vec()));
    b.until_text("go-2");
    assert!(count().unwrap() <= before + 2, "{before} then {:?}", count());
}

/// Where the first wait for the rest runs out: a picture's command cut in two.
#[test]
fn an_upgrade_in_the_middle_of_a_picture_keeps_it() {
    let daemon = Daemon::start("upgrade-picture-cut");
    let fifo = daemon.dir.join("go");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let mut a = attached(&daemon, "keep");
    let (head, tail) = RED_GREEN.split_at(4);
    a.send(Request::Input(
        format!(
            "printf 'mark%s\\n' ed; printf '\\033_Ga=T,f=32,s=2,v=1,i=5,c=2,q=2;{head}'; read x < {}; sleep 0.05; printf '{tail}\\033\\\\\\n'\n",
            fifo.display()
        )
        .into_bytes(),
    ));
    a.until_text("marked");
    std::thread::sleep(Duration::from_millis(200));
    let program = daemon.dir.join("subline-terminald");
    reinstall(env!("CARGO_BIN_EXE_subline-terminald").as_ref(), &program);
    a.send(Request::Upgrade { program });
    std::fs::write(&fifo, "x\n").unwrap();
    wait("the connection to close", || match proto::read::<Notice>(&mut a.stream) {
        Ok(None) => Some(()),
        Err(e) if !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Some(()),
        _ => None,
    });
    let mut b = daemon.client();
    b.send(Request::Attach { name: "keep".into(), size: SIZE });
    pictures(&mut b, "the picture", |i| !i.is_empty());
}

#[test]
fn after_an_upgrade_the_program_in_front_draws_again() {
    let daemon = Daemon::start("upgrade-redraw");
    let mut a = attached(&daemon, "keep");
    a.send(Request::Input(b"bash -c \"trap 'printf w%sd\\\\\\\\n inche' WINCH; printf 'tr%s\\\\\\\\n' apped; while :; do sleep 0.1; done\"\n".to_vec()));
    a.until_text("trapped");
    upgrade(&daemon, &mut a);
    let mut b = daemon.client();
    b.send(Request::Attach { name: "keep".into(), size: SIZE });
    b.until_text("winched");
}

#[test]
fn an_upgrade_draws_what_a_synchronized_update_holds() {
    let daemon = Daemon::start("upgrade-sync");
    let fifo = daemon.dir.join("go");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let mut a = attached(&daemon, "keep");
    a.send(Request::Input(format!("read x < {0}; printf '\\033[?2026hin-%s' sync; sleep 5\n", fifo.display()).into_bytes()));
    std::thread::sleep(Duration::from_millis(200));
    std::fs::write(&fifo, "x\n").unwrap();
    // Before the update's own time runs out.
    std::thread::sleep(Duration::from_millis(30));
    upgrade(&daemon, &mut a);
    let mut b = daemon.client();
    b.send(Request::Attach { name: "keep".into(), size: SIZE });
    b.until_text("in-sync");
}

#[test]
fn kept_layouts_go_over_an_upgrade() {
    let daemon = Daemon::start("layouts-upgrade");
    let mut a = daemon.client();
    made(&mut a, &["a", "b"]);
    a.send(Request::KeepLayouts(vec![layout(&["a", "b"], 1)]));
    a.send(Request::KeepLayouts(vec![layout(&["b", "a"], 0)]));
    upgrade(&daemon, &mut a);
    let mut b = daemon.client();
    assert_eq!(b.take_layouts(), [layout(&["b", "a"], 0)]);
    assert_eq!(b.take_layouts(), [layout(&["a", "b"], 1)]);
    assert!(b.take_layouts().is_empty());
}

/// A daemon of an earlier build (`$OLD_BUILD`: the folder with its subline-terminald) hands its
/// sessions to this one, in the state as that build writes it: one from the first published
/// state on, whose fields this one reads and whose missing ones it takes as their defaults.
#[test]
fn an_older_daemon_upgrades_to_this_one_with_no_layouts_kept_and_nothing_beside() {
    let Some(old) = std::env::var_os("OLD_BUILD").map(PathBuf::from) else {
        eprintln!("skipped: no $OLD_BUILD");
        return;
    };
    let daemon = Daemon::start_program("layouts-older", &old.join("subline-terminald"));
    let mut a = daemon.client_of_any_version();
    // Requests every protocol has, in the same places.
    a.send(Request::New { name: Some("kept".into()), size: SIZE, cwd: None });
    a.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    a.send(Request::Input(b"echo from-the-old-$((6*7))\n".to_vec()));
    a.until_text("from-the-old-42");
    upgrade(&daemon, &mut a);
    let mut b = daemon.client();
    let list = b.sessions();
    assert_eq!(list.iter().map(|s| (s.name.as_str(), s.beside)).collect::<Vec<_>>(), [("kept", None)]);
    assert!(b.take_layouts().is_empty());
    b.send(Request::Attach { name: "kept".into(), size: SIZE });
    b.until_text("from-the-old-42");
    b.send(Request::KeepLayouts(vec![layout(&["kept", "kept"], 0)]));
    assert_eq!(b.take_layouts().len(), 1);
}

#[test]
fn the_order_sessions_were_moved_to_goes_through_an_upgrade() {
    let daemon = Daemon::start("move-upgrade");
    let _held: Vec<_> = ["a", "b", "c"].iter().map(|name| attached(&daemon, name)).collect();
    let mut c = daemon.client();
    let list = c.sessions();
    c.send(Request::Move { id: list[2].id, before: Some(list[0].id) });
    assert_eq!(c.sessions()[0].name, "c");
    upgrade(&daemon, &mut c);
    let names: Vec<String> = daemon.client().sessions().into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["c", "a", "b"]);
}

#[test]
fn an_upgrade_keeps_the_pictures() {
    let daemon = Daemon::start("upgrade-pictures");
    let mut a = attached(&daemon, "keep");
    a.send(Request::Input(
        format!("printf '\\033_Ga=t,f=32,s=2,v=1,i=5,q=2;{BLUE_WHITE}\\033\\\\\\033_Ga=T,f=32,s=2,v=1,i=5,c=2,q=2;{RED_GREEN}\\033\\\\\\n'\n").into_bytes(),
    ));
    let before = pictures(&mut a, "the picture", |i| i == [proto::ImageRef { id: 5, version: 2, width: 2, height: 1, cols: 2, rows: 1 }]);
    upgrade(&daemon, &mut a);

    let mut b = daemon.client();
    b.send(Request::Attach { name: "keep".into(), size: SIZE });
    let after = pictures(&mut b, "the picture again", |i| !i.is_empty());
    assert_eq!(after.images, before.images);
    let cells = |s: &Screen| s.cells.iter().filter(|c| c.c == proto::IMAGE_CELL).cloned().collect::<Vec<_>>();
    assert_eq!((cells(&after).len(), cells(&after)), (2, cells(&before)));
    assert_eq!(picture(&mut b, 5), (2, 2, 1, vec![255, 0, 0, 255, 0, 255, 0, 255]));
    b.send(Request::Input(format!("printf '\\033_Ga=t,f=32,s=2,v=1,i=5,q=2;{BLUE_WHITE}\\033\\\\'\n").into_bytes()));
    pictures(&mut b, "a version after those before", |i| i == [proto::ImageRef { id: 5, version: 3, width: 2, height: 1, cols: 2, rows: 1 }]);
}

#[test]
fn what_a_session_is_beside_and_the_tickets_go_over_an_upgrade() {
    let daemon = Daemon::start("beside-upgrade");
    let mut a = attached(&daemon, "lead");
    let lead = info_of(&a.sessions(), "lead").id;
    let cli = run_beside(&daemon, lead, "worker");
    let (_, _, before) = told_to_show(&mut a);
    drop(cli);
    upgrade(&daemon, &mut a);
    let mut b = daemon.client();
    assert_eq!(info_of(&b.sessions(), "worker").beside, Some(lead));
    b.send(Request::Attach { name: "lead".into(), size: SIZE });
    b.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    let mut cli = daemon.client();
    cli.send(Request::ShowBeside { of: lead, name: "worker".into(), focus: false });
    let (_, _, after) = told_to_show(&mut b);
    assert!(after > before, "{after} after {before}");
    // The window come back answers what it was told before: no answer to this one.
    b.send(Request::Shown { ticket: before, result: Err("old".into()) });
    b.send(Request::Shown { ticket: after, result: Ok(()) });
    assert_eq!(shown(&mut cli).1, Ok(()));
    b.send(Request::Kill { name: "lead".into() });
    assert_eq!(info_of(&b.sessions(), "worker").beside, None, "the session it was beside gone");
}

/// A daemon handed a state it cannot read (one of a build from before the state's first
/// published shape) starts with no session, on the same socket, and the programs of the
/// sessions it could not take over are hung up on.
#[test]
fn a_daemon_handed_a_state_it_cannot_read_starts_clean_and_ends_the_programs() {
    use std::os::unix::fs::PermissionsExt;

    let daemon = Daemon::start("upgrade-unreadable");
    let mut a = attached(&daemon, "lost");
    a.send(Request::Input(b"echo pid-$$-\n".to_vec()));
    let pid = a.until("the shell's pid", |n| match n {
        Notice::Screen(s) => s.text().iter().find_map(|l| Some(l.strip_prefix("pid-")?.strip_suffix('-')?.to_owned())),
        _ => None,
    });
    let alive = |pid: &str| Command::new("kill").args(["-0", pid]).stderr(std::process::Stdio::null()).status().unwrap().success();
    assert!(alive(&pid));
    // The new daemon as the exec starts it, but with an empty file for the state.
    let (script, empty) = (daemon.dir.join("unreadable"), daemon.dir.join("empty"));
    std::fs::write(&empty, "").unwrap();
    let real = env!("CARGO_BIN_EXE_subline-terminald");
    std::fs::write(&script, format!("#!/bin/sh\nexec '{real}' --resume 9 \"$3\" 9<'{}'\n", empty.display())).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    a.send(Request::Upgrade { program: script });
    wait("the connection to close", || match proto::read::<Notice>(&mut a.stream) {
        Ok(None) => Some(()),
        Err(e) if !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Some(()),
        _ => None,
    });
    let mut b = daemon.client();
    assert!(b.sessions().is_empty(), "no session taken over");
    wait("the program to be hung up on", || (!alive(&pid)).then_some(()));
    let mut c = attached(&daemon, "new");
    c.send(Request::Input(b"echo works-$((6*7))\n".to_vec()));
    c.until_text("works-42");
}
