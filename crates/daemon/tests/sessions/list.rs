//! The list of sessions and what it tells of each: its title, progress, status, last lines,
//! folder and program in front, and its place among the others.

#[cfg(unix)]
use std::process::Command;

use subline_terminal_proto::{self as proto, Act, Notice, Request, SessionId};
use subline_terminal_testkit::wait;

use super::helpers::*;

#[cfg(unix)]
#[test]
fn a_spinner_turning_in_a_title_does_not_send_the_list_again() {
    let daemon = start("title-spinner");
    let fifo = daemon.dir.join("never");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let mut a = attached(&daemon, "s");
    let mut watcher = daemon.client();
    watcher.send(Request::Subscribe);
    // The shell waits by itself: a sleep would be another program in front each time, and the
    // list goes again for that.
    let wait = "read -t 0.02 -u 3";
    let spin = format!(
        "exec 3<>{}; for i in 1 2 3 4 5 6 7 8 9 10; do printf '\\033]2;\\342\\227\\220 work\\007'; {wait}; printf '\\033]2;\\342\\227\\221 work\\007'; {wait}; done; printf '\\033]2;over\\007'\n",
        fifo.display()
    );
    a.send(Request::Input(spin.into_bytes()));
    let mut lists = 0;
    watcher.until("the last title", |n| match n {
        Notice::Sessions(list) => {
            lists += usize::from(list[0].title == "work");
            (list[0].title == "over").then_some(())
        }
        _ => None,
    });
    assert!(lists < 8, "{lists} lists for one title");
}

#[test]
fn a_programs_progress_is_in_the_list_while_it_says() {
    let daemon = start("progress");
    let mut watcher = daemon.client();
    watcher.send(Request::Subscribe);
    let mut a = attached(&daemon, "a");
    a.send(Request::Input(printf(&daemon, "\\e]9;4;1;40\\a")));
    let at = proto::Progress { kind: proto::ProgressKind::Normal, percent: 40 };
    watcher.until("the progress", |n| matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.progress == Some(at))).then_some(()));
    a.send(Request::Input(printf(&daemon, "\\e]9;4;0\\a")));
    watcher.until("taken away", |n| matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.name == "a" && s.progress.is_none())).then_some(()));
}

#[test]
fn what_a_program_says_it_is_doing_is_the_sessions_status() {
    let daemon = start("said");
    let mut watcher = daemon.client();
    watcher.send(Request::Subscribe);
    let mut a = attached(&daemon, "a");
    let mut says = |a: &mut Client, body: &str, state: Option<proto::Activity>, note: &str| {
        a.send(Request::Input(printf(&daemon, &format!("\\e]7501;{body}\\a"))));
        watcher.until(body, |n| match n {
            Notice::Sessions(s) => {
                s.iter().find(|s| s.name == "a").filter(|s| s.status.as_ref().map(|st| (st.state, st.note.as_str())) == state.map(|st| (st, note))).map(|_| ())
            }
            _ => None,
        });
    };
    says(&mut a, "state=working:msg=YnVpbGRpbmc", Some(proto::Activity::Busy), "building");
    says(&mut a, "state=blocked:kind=permission", Some(proto::Activity::Waiting), "permission");
    says(&mut a, "state=clear", None, "");
}

/// The typing that has a program say the next thing is such a use.
#[test]
fn a_session_said_to_be_done_is_so_until_it_is_used_again() {
    let daemon = start("said-done");
    let mut a = attached(&daemon, "a");
    let mut watcher = daemon.client();
    watcher.send(Request::Subscribe);
    let mut until = |state| {
        watcher.until("the state", |n| matches!(n, Notice::Sessions(s) if s[0].status.as_ref().is_some_and(|st| st.state == state)).then_some(()));
    };
    a.send(Request::Input(printf(&daemon, "\\e]7501;state=done\\a")));
    until(proto::Activity::Done);
    // Another that says idle (a hook as the turn ends) does not take that away.
    let mut c = daemon.client();
    let id = c.sessions()[0].id;
    c.send(Request::numbered(id, Act::SetStatus(proto::Told::status(Some((proto::Activity::Idle, String::new()))))));
    assert_eq!(c.sessions()[0].status.as_ref().map(|st| st.state), Some(proto::Activity::Done));
    a.send(Request::Input(b" ".to_vec()));
    until(proto::Activity::Idle);
}

#[test]
fn the_list_has_a_sessions_last_lines_and_what_its_program_says_they_are() {
    let daemon = start("tail");
    let mut a = attached(&daemon, "a");
    let mut b = daemon.client();
    b.send(Request::Subscribe);
    a.send(Request::Input(printf(&daemon, "one\\ntwo\\n")));
    // Told to the subscribers though nothing else about the session changed.
    let shown = |n: &Notice| matches!(n, Notice::Sessions(s) if s[0].tail.iter().any(|l| l == "two")).then_some(());
    b.until("the end of its output", shown);
    let mut c = daemon.client();
    let id = c.sessions()[0].id;
    c.send(Request::numbered(id, Act::Say((1..=6).map(|n| format!("said {n}")).collect())));
    assert_eq!(c.sessions()[0].tail, ["said 3", "said 4", "said 5", "said 6"], "the last of what its program says");
    c.send(Request::numbered(id, Act::Say(Vec::new())));
    assert!(c.sessions()[0].tail.iter().any(|l| l == "two"), "its screen's again");
    c.send(Request::numbered(SessionId(id.0 + 100), Act::Say(vec!["x".into()])));
    c.until("refused", |n| matches!(n, Notice::Error(_)).then_some(()));
}

#[test]
fn a_session_moves_in_the_list_and_stays_there() {
    let daemon = start("move");
    let _held: Vec<_> = ["a", "b", "c"].iter().map(|name| attached(&daemon, name)).collect();
    let mut c = daemon.client();
    let names = |c: &mut Client| c.sessions().iter().map(|s| s.name.clone()).collect::<Vec<_>>();
    let id = |c: &mut Client, name: &str| c.sessions().iter().find(|s| s.name == name).expect("the session").id;
    let (a, b, last) = (id(&mut c, "a"), id(&mut c, "b"), id(&mut c, "c"));
    let mut watching = daemon.client();
    watching.send(Request::Subscribe);
    c.send(Request::numbered(last, Act::Move { before: Some(a) }));
    watching.until("the new order told", |n| matches!(n, Notice::Sessions(s) if s[0].name == "c").then_some(()));
    assert_eq!(names(&mut c), ["c", "a", "b"]);
    c.send(Request::numbered(last, Act::Move { before: None }));
    assert_eq!(names(&mut c), ["a", "b", "c"], "to the end");
    c.send(Request::numbered(b, Act::Move { before: Some(b) }));
    c.until("before itself is refused", |n| matches!(n, Notice::Error(_)).then_some(()));
    c.send(Request::numbered(b, Act::Move { before: Some(SessionId(last.0 + 100)) }));
    c.until("before one not there is refused", |n| matches!(n, Notice::Error(_)).then_some(()));
    assert_eq!(names(&mut c), ["a", "b", "c"]);
    c.send(Request::numbered(b, Act::Move { before: Some(a) }));
    let _late = attached(&daemon, "d");
    assert_eq!(names(&mut c), ["b", "a", "c", "d"], "a new one comes after them all");
}

#[test]
fn a_window_hears_of_every_change_and_of_sessions_no_window_shows() {
    let daemon = start("subscribe");
    let mut watcher = daemon.client();
    watcher.send(Request::Notifies);
    watcher.send(Request::Subscribe);
    watcher.until("the sessions at once", |n| matches!(n, Notice::Sessions(s) if s.is_empty()).then_some(()));
    let mut a = attached(&daemon, "a");
    watcher.until("a made", |n| matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.name == "a" && s.attached == 1)).then_some(()));
    a.send(Request::Detach);
    watcher.until("a left", |n| matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.name == "a" && s.attached == 0)).then_some(()));
    a.send(Request::named("a", Act::Send { bytes: line("echo out", "echo out"), from: None }));
    watcher.until("output no window saw", |n| matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.name == "a" && s.unseen)).then_some(()));
    a.send(Request::named("a", Act::Send { bytes: printf(&daemon, "\\a\\e]9;done\\a"), from: None }));
    let (mut bell, mut told) = (false, false);
    watcher.until("the bell kept and told elsewhere", |n| {
        bell |= matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.name == "a" && s.bell));
        told |= matches!(n, Notice::Elsewhere { name, body, .. } if name == "a" && body == "done");
        (bell && told).then_some(())
    });
    a.send(Request::Attach { name: "a".into(), size: SIZE });
    watcher.until("seen and the bell gone once shown", |n| {
        matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.name == "a" && !s.bell && s.attached == 1)).then_some(())
    });
    a.send(Request::named("a", Act::Rename { to: "b".into(), numbered: false }));
    watcher.until("renamed", |n| matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.name == "b")).then_some(()));
    a.send(Request::named("b", Act::Kill));
    watcher.until("ended", |n| matches!(n, Notice::Sessions(s) if s.is_empty()).then_some(()));
}

#[cfg(unix)]
#[test]
fn the_list_tells_the_shells_folder_and_the_program_in_front() {
    let daemon = start("front");
    let mut watcher = daemon.client();
    watcher.send(Request::Subscribe);
    let mut a = attached(&daemon, "a");
    let dir = std::fs::canonicalize(std::env::temp_dir()).unwrap();
    a.send(Request::Input(format!("cd {}\n", dir.display()).into_bytes()));
    a.send(Request::Input(b"sh -c 'echo ready; sleep 1; echo again; sleep 5'\n".to_vec()));
    let in_front = watcher.until("sh in front", |n| match n {
        Notice::Sessions(s) => s.iter().find(|s| s.name == "a" && s.program.is_some()).cloned(),
        _ => None,
    });
    // macOS's /bin/sh execs bash.
    assert!(matches!(in_front.program.as_deref(), Some("sh" | "bash" | "sleep")), "{in_front:?}");
    assert_eq!(in_front.cwd.as_deref(), Some(dir.to_str().unwrap()));
    a.send(Request::Input(vec![3]));
    watcher.until("the shell back in front", |n| matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.name == "a" && s.program.is_none())).then_some(()));
}

#[cfg(unix)]
#[test]
fn the_list_tells_the_program_one_in_front_became() {
    let daemon = start("front-became");
    let mut watcher = daemon.client();
    watcher.send(Request::Subscribe);
    let mut a = attached(&daemon, "a");
    a.send(Request::Input(b"sh -c 'echo ready; read x; exec cat'\n".to_vec()));
    watcher.until("sh in front", |n| matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.name == "a" && s.program.is_some())).then_some(()));
    // The first line is for sh's read; cat writes the second, as the program it is by then.
    // Its name is not always cat's (one program of many names), and never the shell's: sh,
    // or the bash macOS's /bin/sh runs.
    a.send(Request::Input(b"go\nmore\n".to_vec()));
    watcher.until("cat in front, of the same group", |n| {
        let cat = |s: &proto::SessionInfo| s.name == "a" && s.program.as_deref().is_some_and(|p| !matches!(p, "sh" | "bash"));
        matches!(n, Notice::Sessions(s) if s.iter().any(cat)).then_some(())
    });
}

/// The shell as the list names it when it is the program a session was started with: its
/// command's file name, whatever its process is named (macOS's /bin/sh execs bash).
fn is_the_shell_program(s: &proto::SessionInfo) -> bool {
    s.program.as_deref() == Some(if cfg!(windows) { "cmd" } else { "sh" })
}

#[test]
fn a_session_started_with_a_program_has_it_in_front_while_it_runs_and_one_started_with_the_shell_has_none() {
    let daemon = start("started-with");
    let _shell = attached(&daemon, "shell");
    let mut c = daemon.client();
    make(&mut c, Some("run"), vec![shell_program()]);
    let list = c.sessions();
    assert!(is_the_shell_program(&info_of(&list, "run")), "named from its start: {list:?}");
    assert_eq!(info_of(&list, "shell").program, None, "a shell at its prompt");
    c.until_text("$");
    c.send(Request::Input(line("echo wr''ote", "echo wr^ote")));
    c.until_text("wrote");
    let list = c.sessions();
    assert!(is_the_shell_program(&info_of(&list, "run")), "looked at as it wrote, and not by its process's name: {list:?}");
    c.send(Request::Input(line("exit 3", "exit 3")));
    c.until("the exit", |n| matches!(n, Notice::Exited(_)).then_some(()));
    let ended = info_of(&c.sessions(), "run");
    assert_eq!((ended.program, ended.ended.is_some()), (None, true));
}

#[cfg(unix)]
#[test]
fn another_program_in_front_of_the_one_a_session_was_started_with_is_named_while_it_is() {
    let daemon = start("started-with-front");
    let mut watcher = daemon.client();
    watcher.send(Request::Subscribe);
    let mut c = daemon.client();
    c.send(new_session(Some("run"), vec![SHELL.into()]));
    c.until_text("$");
    let named = |watcher: &mut Client, what: &str, is: fn(&proto::SessionInfo) -> bool| {
        watcher.until(what, |n| matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.name == "run" && is(s))).then_some(()));
    };
    // cat writes the line back as the program in front. Its name is not always cat's (one
    // program of many names), and never the shell's, nor the bash macOS's /bin/sh runs.
    c.send(Request::Input(b"cat\n".to_vec()));
    c.send(Request::Input(b"more\n".to_vec()));
    named(&mut watcher, "cat in front", |s| s.program.as_deref().is_some_and(|p| !matches!(p, "sh" | "bash")));
    c.send(Request::Input(vec![4]));
    named(&mut watcher, "the program itself in front again", is_the_shell_program);
}

/// What `hook claude` tells.
fn hooked(state: proto::Activity, dir: &str, transcript: &str) -> Act {
    let agent = Some((Some(transcript.to_owned()), Some(format!("claude --resume {transcript}"))));
    Act::SetStatus(proto::Told { status: Some((state, String::new())), by: proto::Teller::Hook, dir: Some(dir.into()), agent, taken: false, background: None })
}

/// A shell `a`, and a client with its number.
fn told_of(daemon: &Daemon) -> (Client, Client, SessionId) {
    let a = attached(daemon, "a");
    let mut c = daemon.client();
    let id = c.sessions()[0].id;
    (a, c, id)
}

#[test]
fn the_list_has_who_told_the_status_the_folder_said_and_the_agents_conversation() {
    let daemon = start("told");
    let (_a, mut c, id) = told_of(&daemon);
    let before = info_of(&c.sessions(), "a");
    assert_eq!((before.told, before.dir.as_deref(), before.hook_ms, before.agents.len()), (None, None, None, 0));
    c.send(Request::numbered(id, hooked(proto::Activity::Busy, "/r/wt", "t0")));
    let s = info_of(&c.sessions(), "a");
    let told = s.told.expect("told");
    assert_eq!((told.by, s.dir.as_deref()), (proto::Teller::Hook, Some("/r/wt")));
    assert_eq!(told.changed_ms, s.status.as_ref().unwrap().since_ms);
    assert!(s.hook_ms.is_some());
    assert_eq!(
        (s.agents[0].transcript.as_deref(), s.agents[0].resume.as_deref(), s.agents[0].cwd.as_deref()),
        (Some("t0"), Some("claude --resume t0"), Some("/r/wt"))
    );
}

#[test]
fn a_state_told_again_keeps_when_it_came_and_what_is_not_told_stays_until_it_is_taken_back() {
    let daemon = start("told-again");
    let (_a, mut c, id) = told_of(&daemon);
    c.send(Request::numbered(id, hooked(proto::Activity::Busy, "/r/wt", "t0")));
    let s = info_of(&c.sessions(), "a");
    c.send(Request::numbered(id, Act::SetStatus(proto::Told::status(Some((proto::Activity::Busy, "x".into()))))));
    let again = info_of(&c.sessions(), "a");
    assert_eq!(again.told.map(|t| (t.by, t.changed_ms)), Some((proto::Teller::Command, s.told.unwrap().changed_ms)), "the same state, told again");
    assert_eq!((again.dir.as_deref(), again.hook_ms), (Some("/r/wt"), s.hook_ms), "what was not told stays");
    c.send(Request::numbered(id, Act::Say(vec!["said".into()])));
    let said = info_of(&c.sessions(), "a");
    assert!(said.said_ms.is_some_and(|ms| ms >= said.told.unwrap().changed_ms));
    c.send(Request::numbered(id, Act::SetStatus(proto::Told::status(None))));
    let cleared = info_of(&c.sessions(), "a");
    assert_eq!((cleared.told, cleared.dir), (None, None), "said nothing again");
    assert_eq!(cleared.agents.len(), 1, "the conversation is the session's");
}

#[test]
fn the_list_has_the_last_five_agent_conversations_newest_first_each_once() {
    let daemon = start("told-agents");
    let (_a, mut c, id) = told_of(&daemon);
    for transcript in ["t0", "t1", "t2", "t3", "t4", "t5", "t6", "t3"] {
        c.send(Request::numbered(id, hooked(proto::Activity::Busy, "/r/wt", transcript)));
    }
    let agents: Vec<_> = info_of(&c.sessions(), "a").agents.into_iter().map(|a| a.transcript.unwrap()).collect();
    assert_eq!(agents, ["t3", "t6", "t5", "t4", "t2"]);
}

#[test]
fn a_prompt_taken_is_the_program_in_fronts_and_not_known_of_the_next() {
    let daemon = start("taken");
    let (mut a, mut c, id) = told_of(&daemon);
    let taken = |c: &mut Client| info_of(&c.sessions(), "a").taken_ms;
    c.send(Request::numbered(id, Act::SetStatus(proto::Told::status(Some((proto::Activity::Busy, String::new()))))));
    assert_eq!(taken(&mut c), None, "the status command is no hook");
    c.send(Request::numbered(id, hooked(proto::Activity::Idle, "/r", "t0")));
    assert_eq!(taken(&mut c), Some(0), "a hook tells of it, and of no prompt");
    let prompt =
        proto::Told { status: Some((proto::Activity::Busy, String::new())), by: proto::Teller::Hook, dir: None, agent: None, taken: true, background: None };
    c.send(Request::numbered(id, Act::SetStatus(prompt)));
    let at = taken(&mut c);
    assert!(at.is_some_and(|ms| ms > 0));
    c.send(Request::numbered(id, hooked(proto::Activity::Done, "/r", "t0")));
    assert_eq!(taken(&mut c), at, "when it took one stays");
    // Another program in front, which writes: no hook told of that one.
    a.send(Request::Input(line("cat", "more")));
    a.send(Request::Input(b"seen\n".to_vec()));
    wait("the next program in front", || taken(&mut c).is_none().then_some(()));
}
