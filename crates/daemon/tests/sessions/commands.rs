//! The commands typed at a shell's marked prompts: their history, their output, and the end of
//! one that ran long.

#[cfg(unix)]
use subline_terminal_proto::Act;
use subline_terminal_proto::{Notice, Request};
use subline_terminal_testkit::wait;

use super::helpers::*;

/// A bash session `b` made by the client given back, which is attached to it.
#[cfg(unix)]
fn bash_b(daemon: &Daemon) -> Client {
    let mut a = daemon.client();
    a.send(Request::Environment(bash_env(daemon, &[])));
    make(&mut a, Some("b"), Vec::new());
    a
}

#[cfg(unix)]
#[test]
fn a_command_that_ran_a_while_is_told_of_when_it_ends() {
    if !bash_marks_commands() {
        return;
    }
    let daemon = start("ended");
    let mut a = bash_b(&daemon);
    a.send(Request::Input(b"true\nsleep 1.5; false\n".to_vec()));
    let (command, status, ms) = a.until("the end of the long one", |n| match n {
        Notice::CommandEnded { name, command, status, ms } if name == "b" => Some((command.clone(), *status, *ms)),
        _ => None,
    });
    assert_eq!((command.as_str(), status), ("sleep 1.5; false", Some(1)), "not the short one before it");
    assert!((1000..10_000).contains(&ms), "the second or more it is told after, in milliseconds: {ms}");
}

#[cfg(unix)]
#[test]
fn with_no_window_on_the_session_a_long_commands_end_is_told_to_a_window() {
    if !bash_marks_commands() {
        return;
    }
    let daemon = start("ended-elsewhere");
    let mut a = bash_b(&daemon);
    a.send(Request::Detach);
    // Answered after the detach on the same connection: the daemon has it.
    a.sessions();
    let mut b = daemon.client();
    b.send(Request::Notifies);
    b.send(Request::Subscribe);
    b.send(Request::named("b", Act::Send { bytes: b"sleep 1.4\n".to_vec(), from: None }));
    b.until("told elsewhere", |n| matches!(n, Notice::CommandEnded { command, .. } if command == "sleep 1.4").then_some(()));
}

#[cfg(unix)]
#[test]
fn a_sessions_commands_and_their_output_are_read_without_attaching() {
    if !has_bash() {
        return;
    }
    let daemon = start("history-of");
    let mut a = bash_b(&daemon);
    a.send(Request::Detach);
    // Answered after the detach on the same connection: the daemon has it.
    a.sessions();
    let mut b = daemon.client();
    b.send(Request::named("b", Act::Send { bytes: b"echo one; echo two\ntrue\nfalse\n".to_vec(), from: None }));
    let history = wait("three commands done", || {
        b.send(Request::named("b", Act::History));
        let h = b.until("the history", |n| match n {
            Notice::History(h) => Some(h.clone()),
            _ => None,
        });
        (h.len() == 3 && h.iter().all(|c| c.done)).then_some(h)
    });
    let ended: Vec<_> = history.iter().map(|c| (c.text.as_str(), c.status)).collect();
    assert_eq!(ended, [("false", Some(1)), ("true", Some(0)), ("echo one; echo two", Some(0))], "the newest first");
    let mut output = |below| {
        b.send(Request::named("b", Act::CommandOutput { below }));
        b.until("the output", |n| match n {
            Notice::CommandOutput(t) => Some(t.clone()),
            _ => None,
        })
    };
    assert_eq!(output(history[2].line), "one\ntwo");
    assert_eq!(output(history[1].line), "", "true's own");
    assert!(!daemon.client().sessions().iter().any(|s| s.attached > 0), "reading attaches nothing");
    b.send(Request::named("nothing", Act::History));
    b.until("no session", |n| matches!(n, Notice::Error(e) if e.contains("nothing")).then_some(()));
}

#[cfg(unix)]
#[test]
fn a_prompt_wider_than_the_window_is_one_prompt_and_its_commands_are_read_without_it() {
    if !has_bash() {
        return;
    }
    let daemon = start("wide-prompt");
    let rc = format!("PS1='{}$ '\n", "w".repeat(SIZE.cols as usize + 8));
    let mut a = bash_session(&daemon, &bash().to_string_lossy(), &rc, "b", "w$");
    a.send(Request::Input(b"echo one\nfalse\n".to_vec()));
    let history = wait("two commands done", || {
        a.send(Request::History);
        let h = a.until("the history", |n| match n {
            Notice::History(h) => Some(h.clone()),
            _ => None,
        });
        (h.len() >= 2 && h.iter().all(|c| c.done)).then_some(h)
    });
    let ended: Vec<_> = history.iter().map(|c| (c.text.as_str(), c.status)).collect();
    assert_eq!(ended, [("false", Some(1)), ("echo one", Some(0))], "each once, and not the prompt's last row with it");
    a.send(Request::Prompts);
    let prompts = a.until("the prompts", |n| match n {
        Notice::Prompts(p) => Some(p.clone()),
        _ => None,
    });
    assert_eq!(prompts.len(), 3, "the rows a prompt wraps on to are not prompts: {prompts:?}");
}

#[test]
fn the_history_has_the_commands_typed_and_how_each_ended() {
    let daemon = start("history");
    let mut a = attached(&daemon, "a");
    a.send(Request::Input(printf(
        &daemon,
        "\\e]133;A\\a$ \\e]133;B\\amake\\r\\n\\e]133;C\\aboom\\r\\n\\e]133;D;2\\a\\e]133;A\\a$ \\e]133;B\\als -l\\r\\n\\e]133;C\\a",
    )));
    let history = wait("the history", || {
        a.send(Request::History);
        let h = a.until("the history", |n| match n {
            Notice::History(h) => Some(h.clone()),
            _ => None,
        });
        (h.len() == 2).then_some(h)
    });
    assert_eq!((history[0].text.as_str(), history[0].done), ("ls -l", false), "running: {history:?}");
    assert_eq!((history[1].text.as_str(), history[1].status, history[1].done), ("make", Some(2), true));
    assert!(history[1].ms.is_some() && history[1].line > history[0].line);
}
