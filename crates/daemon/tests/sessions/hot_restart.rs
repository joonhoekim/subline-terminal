//! Hot restart: the daemon becomes another build of itself, and the sessions go on with all that
//! is theirs. A Windows daemon cannot: it ends for a newer one when no session runs (`lifecycle`).

use std::{
    io::Write,
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};

use subline_terminal_proto::{self as proto, Act, Exit, Notice, Request, Screen};
use subline_terminal_testkit::wait;

use super::helpers::*;

#[test]
fn a_hot_restart_keeps_the_sessions_running() {
    let daemon = start("hot-restart");
    let mut a = daemon.client();
    a.send(new_session(Some("keep"), Vec::new()));
    a.send(Request::Input(b"echo before-$$\n".to_vec()));
    // The output's line, not the command's.
    let pid_line = a.until("the echo", |n| match n {
        Notice::Screen(s) => s.text().into_iter().find(|l| l.starts_with("before-")),
        _ => None,
    });
    // Asked to become the program it is, it stays; another install of it, it becomes.
    a.send(Request::HotRestart { program: env!("CARGO_BIN_EXE_subline-terminald").into() });
    a.until("the refusal", |n| matches!(n, Notice::Error(e) if e.starts_with("already running")).then_some(()));
    hot_restart(&daemon, &mut a);

    let mut b = daemon.client();
    let list = b.sessions();
    assert_eq!((list.len(), list[0].name.as_str(), list[0].ended), (1, "keep", None));
    assert_eq!(list[0].pid.map(|pid| format!("before-{pid}")), Some(pid_line.clone()), "the same process");
    b.send(Request::Attach { name: "keep".into(), size: SIZE });
    b.until_text(&pid_line);
    b.send(Request::Input(b"echo after-$$\n".to_vec()));
    b.until_text(&pid_line.replace("before", "after"));
    b.send(Request::Input(b"exit 4\n".to_vec()));
    b.until("the exit", |n| matches!(n, Notice::Exited(Exit { code: Some(4) })).then_some(()));
}

#[test]
fn a_hot_restart_in_the_middle_of_an_escape_or_a_character_keeps_all_of_it() {
    let daemon = start("hot-restart-midway");
    let fifo = fifo(&daemon, "go");
    let mut a = attached(&daemon, "keep");
    // Half a title and half of "é", in one write with the mark before them (as `mid_escape`
    // has it); the rest once the hot restart is asked for.
    a.send(Request::Input(
        format!("printf 'mark%s\\033]2;ti\\303' ed; read x < {0}; sleep 0.05; printf '\\251tle\\007'; printf '%s%s\\n' -af ter\n", fifo.display()).into_bytes(),
    ));
    a.until_text("marked");
    a.send(Request::HotRestart { program: installed(&daemon) });
    reader_of(&fifo).write_all(b"x\n").unwrap();
    assert_eq!(hot_restart_over(&mut a), None);
    let mut b = daemon.client();
    b.send(Request::Attach { name: "keep".into(), size: SIZE });
    b.until_text("-after");
    let screen = b.screen.as_ref().unwrap().text();
    assert!(screen.iter().any(|l| l.trim_end() == "marked-after"), "no rest of the escape as text: {screen:?}");
    assert_eq!(b.sessions()[0].title, "ti\u{e9}tle", "{screen:?}");
}

#[test]
fn a_session_made_after_a_hot_restart_has_no_other_sessions_terminal() {
    let daemon = start("hot-restart-fds");
    let mut a = attached(&daemon, "kept");
    hot_restart(&daemon, &mut a);
    let mut b = attached(&daemon, "made");
    b.send(Request::Input(b"for f in 3 4 5 6 7 8 9; do if (: <&$f) 2>/dev/null; then printf 'has%s\\n' -$f; fi; done; printf 'all%s\\n' -told\n".to_vec()));
    b.until_text("all-told");
    let screen = b.screen.as_ref().unwrap().text();
    assert!(!screen.iter().any(|l| l.starts_with("has-")), "{screen:?}");
}

#[test]
fn a_hot_restart_that_fails_leaves_the_sessions_as_they_were() {
    let daemon = start("hot-restart-fails");
    let mut ended = attached(&daemon, "ended");
    ended.send(Request::Input(b"exit\n".to_vec()));
    ended.until("the exit", |n| matches!(n, Notice::Exited { .. }).then_some(()));
    let mut a = attached(&daemon, "a");
    let mut b = attached(&daemon, "b");
    a.send(Request::HotRestart { program: daemon.dir.join("nothing-here") });
    a.until("the refusal", |n| matches!(n, Notice::Error(e) if e.starts_with("could not become")).then_some(()));
    for (c, word) in [(&mut a, "one"), (&mut b, "two")] {
        c.send(Request::Input(format!("printf 'still-%s\\n' {word}\n").into_bytes()));
        c.until_text(&format!("still-{word}"));
    }
}

/// `program` ends with 3 while the hot restart to `to` waits for another session's escape.
fn ends_as_the_readers_stop(daemon: &Daemon, to: PathBuf) {
    let mut a = mid_escape(daemon);
    let fifo = fifo(daemon, "go");
    let mut b = daemon.client();
    let command = ["sh".into(), "-c".into(), format!("read x < {}; exit 3", fifo.display())].to_vec();
    make(&mut b, Some("b"), command);
    let mut go = reader_of(&fifo);
    a.send(Request::HotRestart { program: to });
    // Nothing tells that the daemon has begun to wait for the escape: it does not answer
    // while it waits. It has by now, and waits longer than this.
    std::thread::sleep(Duration::from_millis(60));
    go.write_all(b"x\n").unwrap();
    hot_restart_over(&mut a);
    let mut c = daemon.client();
    wait("its status", || c.sessions().iter().any(|s| s.name == "b" && s.ended == Some(Exit { code: Some(3) })).then_some(()));
}

#[test]
fn a_program_that_ends_as_the_readers_stop_ends_with_its_status() {
    let daemon = start("hot-restart-end");
    ends_as_the_readers_stop(&daemon, installed(&daemon));
}

#[test]
fn a_program_that_ends_as_the_readers_stop_for_a_hot_restart_that_fails_ends_with_its_status() {
    let daemon = start("hot-restart-end-fails");
    ends_as_the_readers_stop(&daemon, daemon.dir.join("nothing-here"));
}

#[test]
fn each_client_that_asks_for_a_hot_restart_that_fails_is_told() {
    let daemon = start("hot-restart-two");
    let mut a = mid_escape(&daemon);
    let mut b = daemon.client();
    for c in [&mut a, &mut b] {
        c.send(Request::HotRestart { program: daemon.dir.join("nothing-here") });
    }
    for c in [&mut a, &mut b] {
        c.until("the refusal", |n| matches!(n, Notice::Error(_)).then_some(()));
    }
}

#[test]
fn a_hot_restart_does_not_wait_behind_a_flood_of_events() {
    let daemon = start("hot-restart-flood");
    let mut a = attached(&daemon, "calm");
    // What one takes here and now with no flood, and as much history to hand over as a flood
    // leaves. A copy of the program is not a part of it.
    a.send(Request::Input(b"seq 1 20000\n".to_vec()));
    a.until_line("20000");
    let calm = {
        let program = installed(&daemon);
        let started = Instant::now();
        hot_restart_into(program, &mut a);
        a = daemon.client();
        started.elapsed()
    };
    let program = installed(&daemon);
    let mut f = daemon.client();
    f.send(Request::New {
        name: Some("flood".into()),
        size: SIZE,
        cwd: None,
        command: ["sh", "-c", "exec yes \"$(printf '\\007\\007\\007\\007\\007\\007\\007\\007')\""].map(String::from).to_vec(),
    });
    f.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    f.send(Request::Detach);
    // How many events wait to be read cannot be asked: the flood is given this long to outrun
    // the daemon.
    std::thread::sleep(Duration::from_millis(1500));
    let started = Instant::now();
    hot_restart_into(program, &mut a);
    let mut c = daemon.client();
    let took = started.elapsed();
    eprintln!("a hot restart in a flood: {took:?}, with none: {calm:?}");
    assert!(took < Duration::from_secs(2) + calm * 4, "{took:?}, and {calm:?} without a flood");
    c.send(Request::named("flood", Act::Kill));
    assert_eq!(c.sessions().len(), 1);
}

/// What the user typed and did not send, a hot restart later: `send --enter` still does not
/// join a line to it, and once it is sent there is none.
#[test]
fn a_draft_is_still_known_after_a_hot_restart() {
    let daemon = start("hot-restart-draft");
    let mut a = attached(&daemon, "x");
    let held = |c: &mut Client| {
        c.send(Request::named("x", Act::Hold { unless_draft: true }));
        let held = c.until("whether it is held", |n| match n {
            Notice::Held { taken, draft } => Some((*taken, *draft)),
            _ => None,
        });
        c.send(Request::named("x", Act::Release));
        held
    };
    a.send(Request::Input(b"echo mine".to_vec()));
    assert_eq!(held(&mut a), (false, true));
    hot_restart(&daemon, &mut a);
    let mut b = daemon.client();
    assert_eq!(held(&mut b), (false, true), "typed before it");
    b.send(Request::Attach { name: "x".into(), size: SIZE });
    b.until_text("$ echo mine");
    assert_eq!(held(&mut b), (false, true), "the same program is in front");
    b.send(Request::Input(b"\r".to_vec()));
    b.until_line("mine");
    assert_eq!(held(&mut b), (true, false), "sent");
}

/// All of what was typed comes to a program that reads it only after the hot restart to `to`.
fn typed_is_read_after(daemon: &Daemon, to: PathBuf) {
    let mut a = attached(daemon, "x");
    let (go, out) = (fifo(daemon, "go"), daemon.dir.join("out"));
    a.send(Request::Input(format!("stty raw -echo; echo rdy-$((1+1)); read x < {}; exec cat > {}\n", go.display(), out.display()).into_bytes()));
    a.until_text("rdy-2");
    a.send(Request::Input(vec![b'q'; 60000]));
    // How much of it the reader has written to the PTY, which takes only a part, cannot be
    // asked: it is given this long to write what fits.
    std::thread::sleep(Duration::from_millis(200));
    a.send(Request::HotRestart { program: to });
    hot_restart_over(&mut a);
    reader_of(&go).write_all(b"x\n").unwrap();
    wait("all that was typed", || std::fs::metadata(&out).is_ok_and(|m| m.len() == 60000).then_some(()));
    assert!(std::fs::read(&out).unwrap().iter().all(|b| *b == b'q'));
}

#[test]
fn what_was_typed_and_not_read_yet_goes_through_a_hot_restart() {
    let daemon = start("hot-restart-typed");
    typed_is_read_after(&daemon, installed(&daemon));
}

#[test]
fn what_was_typed_and_not_read_yet_is_there_after_a_hot_restart_that_fails() {
    let daemon = start("hot-restart-typed-fails");
    typed_is_read_after(&daemon, daemon.dir.join("nothing-here"));
}

#[test]
fn a_session_ended_just_before_a_hot_restart_is_ended_all_the_same() {
    if !has_bash() {
        return;
    }
    let daemon = start("hot-restart-kill");
    let (mut a, mut z) = (attached(&daemon, "x"), attached(&daemon, "z"));
    let pid_file = daemon.dir.join("pid");
    a.send(Request::Input(format!("bash -c 'trap \"\" HUP; echo $$ > {}; exec sleep 30'\n", pid_file.display()).into_bytes()));
    let pid = wait("the program's pid", || std::fs::read_to_string(&pid_file).ok().and_then(|p| p.trim().parse::<i32>().ok()));
    z.send(Request::named("x", Act::Kill));
    hot_restart(&daemon, &mut z);
    let alive = || Command::new("kill").args(["-0", &pid.to_string()]).stderr(std::process::Stdio::null()).status().unwrap().success();
    wait("the program to end", || (!alive()).then_some(()));
}

#[test]
fn failed_hot_restarts_leave_no_fds_behind() {
    let daemon = start("hot-restart-fd-count");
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
        a.send(Request::HotRestart { program: daemon.dir.join("nothing-here") });
        a.until("the refusal", |n| matches!(n, Notice::Error(e) if e.starts_with("could not become")).then_some(()));
    }
    b.send(Request::Input(b"echo go-$((1+1))\n".to_vec()));
    b.until_text("go-2");
    assert!(count().unwrap() <= before + 2, "{before} then {:?}", count());
}

/// Where the first wait for the rest runs out: a picture's command cut in two.
#[test]
fn a_hot_restart_in_the_middle_of_a_picture_keeps_it() {
    let daemon = start("hot-restart-picture-cut");
    let fifo = fifo(&daemon, "go");
    let mut a = attached(&daemon, "keep");
    let (head, tail) = RED_GREEN.split_at(4);
    a.send(Request::Input(
        format!("printf 'mark%s\\033_Ga=T,f=32,s=2,v=1,i=5,c=2,q=2;{head}' ed; read x < {}; sleep 0.05; printf '{tail}\\033\\\\\\n'\n", fifo.display())
            .into_bytes(),
    ));
    a.until_text("marked");
    a.send(Request::HotRestart { program: installed(&daemon) });
    reader_of(&fifo).write_all(b"x\n").unwrap();
    assert_eq!(hot_restart_over(&mut a), None);
    let mut b = daemon.client();
    b.send(Request::Attach { name: "keep".into(), size: SIZE });
    pictures(&mut b, "the picture", |i| !i.is_empty());
}

/// The program writes nothing, so that nothing has the daemon look at who is in front: its
/// name is the one handed over.
#[test]
fn a_session_started_with_a_program_has_it_in_front_after_a_hot_restart() {
    let daemon = start("hot-restart-started-with");
    let mut a = attached(&daemon, "shell");
    a.send(new_session(Some("run"), vec!["sleep".into(), "60".into()]));
    a.until("attached", |n| matches!(n, Notice::Attached { name } if name == "run").then_some(()));
    assert_eq!(info_of(&a.sessions(), "run").program.as_deref(), Some("sleep"));
    hot_restart(&daemon, &mut a);
    let list = daemon.client().sessions();
    assert_eq!(info_of(&list, "run").program.as_deref(), Some("sleep"));
    assert_eq!(info_of(&list, "shell").program, None);
}

#[test]
fn what_a_program_told_of_itself_goes_over_a_hot_restart() {
    let daemon = start("hot-restart-told");
    let mut a = attached(&daemon, "s");
    let id = info_of(&a.sessions(), "s").id;
    let agent = Some((Some("/t.jsonl".to_owned()), Some("claude --resume a".to_owned())));
    let told = proto::Told {
        status: Some((proto::Activity::Busy, "x".into())),
        by: proto::Teller::Hook,
        dir: Some("/r/wt".into()),
        agent,
        taken: true,
        background: None,
    };
    a.send(Request::numbered(id, Act::SetStatus(told)));
    a.send(Request::numbered(id, Act::Say(vec!["said".into()])));
    let before = info_of(&a.sessions(), "s");
    assert!(before.told.is_some() && before.said_ms.is_some() && before.taken_ms.is_some_and(|ms| ms > 0));
    hot_restart(&daemon, &mut a);
    let after = info_of(&daemon.client().sessions(), "s");
    assert_eq!((after.status, after.told, after.dir), (before.status, before.told, before.dir));
    assert_eq!((after.said_ms, after.hook_ms, after.agents, after.taken_ms), (before.said_ms, before.hook_ms, before.agents, before.taken_ms));
}

#[test]
fn the_work_a_program_waits_for_stays_while_it_rests_and_over_a_hot_restart() {
    use proto::Activity::{Busy, Done, Idle};
    let daemon = start("hot-restart-background");
    let mut a = attached(&daemon, "s");
    let id = info_of(&a.sessions(), "s").id;
    let tell = |c: &mut Client, state, background: Option<&str>| {
        let background = background.map(str::to_owned);
        let told = proto::Told { by: proto::Teller::Hook, background, ..proto::Told::status(Some((state, String::new()))) };
        c.send(Request::numbered(id, Act::SetStatus(told)));
        info_of(&c.sessions(), "s").background
    };
    assert_eq!(tell(&mut a, Done, Some("make")).as_deref(), Some("make"));
    assert_eq!(tell(&mut a, Idle, None).as_deref(), Some("make"), "a reminder that it rests tells nothing of it");
    hot_restart(&daemon, &mut a);
    let mut a = daemon.client();
    assert_eq!(info_of(&a.sessions(), "s").background.as_deref(), Some("make"));
    assert_eq!(tell(&mut a, Busy, None), None);
    assert_eq!(tell(&mut a, Busy, Some("make")), None, "only at rest");
    assert_eq!(tell(&mut a, Idle, None), None, "gone with the turn after it");
    assert_eq!(tell(&mut a, Done, Some("make")).as_deref(), Some("make"));
    assert_eq!(tell(&mut a, Done, Some("")), None);
}

#[test]
fn a_session_a_window_showed_is_listed_as_shown_until_the_window_is_back() {
    let daemon = start("hot-restart-shown");
    drop(attached(&daemon, "unshown"));
    let mut a = attached(&daemon, "shown");
    let shown = |c: &mut Client| ["shown", "unshown"].map(|name| info_of(&c.sessions(), name).attached);
    wait("the window gone", || (shown(&mut a) == [1, 0]).then_some(()));
    hot_restart(&daemon, &mut a);
    let mut b = daemon.client();
    assert_eq!(shown(&mut b), [1, 0], "the window is not back yet");
    // Again before it is back: it is still waited for.
    hot_restart(&daemon, &mut b);
    let mut b = daemon.client();
    assert_eq!(shown(&mut b), [1, 0], "through a second one");
    let mut back = daemon.client();
    back.send(Request::Attach { name: "shown".into(), size: SIZE });
    back.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    assert_eq!(shown(&mut b), [1, 0], "back, it is counted once");
    drop(back);
    wait("the window closed", || (shown(&mut b) == [0, 0]).then_some(()));
}

#[test]
fn a_window_that_does_not_come_back_is_not_waited_for_without_end() {
    let daemon = start("hot-restart-not-back");
    let mut a = attached(&daemon, "shown");
    hot_restart(&daemon, &mut a);
    let mut b = daemon.client();
    b.send(Request::Subscribe);
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        assert!(Instant::now() < until, "still listed as shown");
        if let Ok(Some(Notice::Sessions(list))) = proto::read::<Notice>(&mut b.stream)
            && info_of(&list, "shown").attached == 0
        {
            break;
        }
    }
}

#[test]
fn after_a_hot_restart_the_program_in_front_draws_again() {
    if !has_bash() {
        return;
    }
    let daemon = start("hot-restart-redraw");
    let mut a = attached(&daemon, "keep");
    a.send(Request::Input(b"bash -c \"trap 'printf w%sd\\\\\\\\n inche' WINCH; printf 'tr%s\\\\\\\\n' apped; while :; do sleep 0.1; done\"\n".to_vec()));
    a.until_text("trapped");
    hot_restart(&daemon, &mut a);
    let mut b = daemon.client();
    b.send(Request::Attach { name: "keep".into(), size: SIZE });
    b.until_text("winched");
}

#[test]
fn a_hot_restart_draws_what_a_synchronized_update_holds() {
    let daemon = start("hot-restart-sync");
    let mut a = attached(&daemon, "keep");
    // The mark and the update's start are one write (as `mid_escape` has it): the hot restart is
    // asked for as soon as the mark shows, before the update's own time runs out.
    a.send(Request::Input(b"printf 'mark%s\\033[?2026hin-%s' ed sync; sleep 5\n".to_vec()));
    a.until_text("marked");
    hot_restart(&daemon, &mut a);
    let mut b = daemon.client();
    b.send(Request::Attach { name: "keep".into(), size: SIZE });
    b.until_text("in-sync");
}

#[test]
fn kept_layouts_go_over_a_hot_restart() {
    let daemon = start("layouts-hot-restart");
    let mut a = daemon.client();
    made(&mut a, &["a", "b"]);
    a.send(Request::KeepLayouts(vec![layout(&["a", "b"], 1)]));
    a.send(Request::KeepLayouts(vec![layout(&["b", "a"], 0)]));
    hot_restart(&daemon, &mut a);
    let mut b = daemon.client();
    assert_eq!(take_layouts(&mut b), [layout(&["b", "a"], 0)]);
    assert_eq!(take_layouts(&mut b), [layout(&["a", "b"], 1)]);
    assert!(take_layouts(&mut b).is_empty());
}

/// A daemon of an earlier build (`$OLD_BUILD`: the folder with its subline-terminald) hands its
/// sessions to this one, in the state as that build writes it: one from the first published
/// state on, whose fields this one reads and whose missing ones it takes as their defaults.
#[test]
fn an_older_daemon_hot_restarts_into_this_one_with_no_layouts_kept_and_nothing_beside() {
    let Some(old) = std::env::var_os("OLD_BUILD").map(PathBuf::from) else {
        eprintln!("skipped: no $OLD_BUILD");
        return;
    };
    let daemon = start_program("layouts-older", &old.join("subline-terminald"));
    let mut a = daemon.client_of_any_version();
    // Requests every protocol has, in the same places.
    make(&mut a, Some("kept"), Vec::new());
    a.send(Request::Input(b"echo from-the-old-$((6*7))\n".to_vec()));
    a.until_text("from-the-old-42");
    hot_restart(&daemon, &mut a);
    let mut b = daemon.client();
    let list = b.sessions();
    assert_eq!(list.iter().map(|s| (s.name.as_str(), s.parent)).collect::<Vec<_>>(), [("kept", None)]);
    assert!(take_layouts(&mut b).is_empty());
    b.send(Request::Attach { name: "kept".into(), size: SIZE });
    b.until_text("from-the-old-42");
    b.send(Request::KeepLayouts(vec![layout(&["kept", "kept"], 0)]));
    assert_eq!(take_layouts(&mut b).len(), 1);
}

#[test]
fn the_order_sessions_were_moved_to_goes_through_a_hot_restart() {
    let daemon = start("move-hot-restart");
    let _held: Vec<_> = ["a", "b", "c"].iter().map(|name| attached(&daemon, name)).collect();
    let mut c = daemon.client();
    let list = c.sessions();
    c.send(Request::numbered(list[2].id, Act::Move { before: Some(list[0].id) }));
    assert_eq!(c.sessions()[0].name, "c");
    hot_restart(&daemon, &mut c);
    let names: Vec<String> = daemon.client().sessions().into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["c", "a", "b"]);
}

#[test]
fn a_hot_restart_keeps_the_pictures() {
    let daemon = start("hot-restart-pictures");
    let mut a = attached(&daemon, "keep");
    a.send(Request::Input(
        format!("printf '\\033_Ga=t,f=32,s=2,v=1,i=5,q=2;{BLUE_WHITE}\\033\\\\\\033_Ga=T,f=32,s=2,v=1,i=5,c=2,q=2;{RED_GREEN}\\033\\\\\\n'\n").into_bytes(),
    ));
    let before = pictures(&mut a, "the picture", |i| i == [proto::ImageRef { id: 5, version: 2, width: 2, height: 1, cols: 2, rows: 1 }]);
    hot_restart(&daemon, &mut a);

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
fn a_sessions_parent_its_folding_and_the_tickets_go_over_a_hot_restart() {
    let daemon = start("beside-hot-restart");
    let mut a = attached(&daemon, "lead");
    let lead = info_of(&a.sessions(), "lead").id;
    let cli = run_beside(&daemon, lead, "worker");
    let (_, _, before) = told_to_show(&mut a);
    drop(cli);
    a.send(Request::named("lead", Act::Fold(true)));
    assert!(info_of(&a.sessions(), "lead").folded);
    hot_restart(&daemon, &mut a);
    let mut b = daemon.client();
    let list = b.sessions();
    assert_eq!((info_of(&list, "worker").parent, info_of(&list, "lead").folded), (Some(lead), true));
    b.send(Request::Attach { name: "lead".into(), size: SIZE });
    b.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    let mut cli = daemon.client();
    cli.send(Request::named("worker", Act::ShowBeside { of: lead, focus: false, place: None }));
    let (_, _, after) = told_to_show(&mut b);
    assert!(after > before, "{after:?} after {before:?}");
    // The window come back answers what it was told before: no answer to this one.
    b.send(Request::Shown { ticket: before, result: Err("old".into()) });
    b.send(Request::Shown { ticket: after, result: Ok(()) });
    assert_eq!(shown(&mut cli).1, Ok(()));
    b.send(Request::named("lead", Act::Kill));
    let list = b.sessions();
    assert_eq!(info_of(&list, "worker").parent, None, "the session it was under gone");
}

/// A daemon handed a state it cannot read (one of a build from before the state's first
/// published shape) starts with no session, on the same socket, and the programs of the
/// sessions it could not take over are hung up on.
#[test]
fn a_daemon_handed_a_state_it_cannot_read_starts_clean_and_ends_the_programs() {
    use std::os::unix::fs::PermissionsExt;

    let daemon = start("hot-restart-unreadable");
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
    a.send(Request::HotRestart { program: script });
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
