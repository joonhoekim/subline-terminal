//! What passes between two sessions: the windows that show the one it passed to are told, by
//! the name of the one it came from.

use subline_terminal_proto::{Act, MessageKind, Notice, Request, SessionId};

use super::helpers::*;

/// The messages `c` was told of so far, after all the daemon did before: who from, and the kind.
fn messages(c: &mut Client) -> Vec<(String, MessageKind)> {
    c.sessions();
    c.notices
        .iter()
        .filter_map(|n| match n {
            Notice::Message { from, kind } => Some((from.clone(), *kind)),
            _ => None,
        })
        .collect()
}

#[test]
fn what_a_program_in_one_session_types_into_another_is_told_to_the_windows_that_show_the_other() {
    let daemon = start("messages-typed");
    let mut lead = attached(&daemon, "lead");
    let mut worker = attached(&daemon, "worker");
    let mut second = daemon.client();
    second.send(Request::Attach { name: "worker".into(), size: SIZE });
    second.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    let mut here = daemon.client();
    here.send(Request::AttachBytes { name: "worker".into(), size: SIZE, cwd: None });
    here.until("the bytes", |n| matches!(n, Notice::Bytes(_)).then_some(()));
    let from = info_of(&lead.sessions(), "lead").id;

    let mut cli = daemon.client();
    cli.send(Request::named("worker", Act::Send { bytes: line("echo got-$((6*7))", "echo got-42"), from: Some(from) }));
    cli.sessions();
    worker.until_line("got-42");
    let typed = vec![("lead".to_owned(), MessageKind::Typed)];
    assert_eq!(messages(&mut worker), typed);
    assert_eq!(messages(&mut second), typed, "every window that shows the receiver");
    assert_eq!(messages(&mut lead), [], "not the sender's window");
    assert_eq!(messages(&mut here), [], "not a client that draws it as bytes");
    assert_eq!(messages(&mut cli), [], "not the client that asked");
}

#[test]
fn a_send_from_no_session_from_the_session_itself_or_into_one_ended_is_no_message() {
    let daemon = start("messages-none");
    let mut lead = attached(&daemon, "lead");
    let mut worker = attached(&daemon, "worker");
    let list = lead.sessions();
    let (from, to) = (info_of(&list, "lead").id, info_of(&list, "worker").id);

    let mut cli = daemon.client();
    cli.send(Request::named("worker", Act::Send { bytes: line("echo outside", "echo outside"), from: None }));
    cli.send(Request::named("worker", Act::Send { bytes: line("echo own", "echo own"), from: Some(to) }));
    cli.send(Request::named("worker", Act::Send { bytes: line("echo gone", "echo gone"), from: Some(SessionId(999)) }));
    cli.sessions();
    worker.until_line("gone");
    assert_eq!(messages(&mut worker), [], "typed, and nothing told");

    worker.send(Request::Input(line("exit", "exit")));
    worker.until("the end", |n| matches!(n, Notice::Exited(_)).then_some(()));
    cli.send(Request::named("worker", Act::Send { bytes: b"late".to_vec(), from: Some(from) }));
    cli.until("refused", |n| matches!(n, Notice::Error(e) if e == "session worker has ended").then_some(()));
    assert_eq!(messages(&mut worker), [], "refused, and nothing told");
}

#[test]
fn what_a_program_in_one_session_read_of_another_is_told_to_the_windows_that_show_the_reader() {
    let daemon = start("messages-read");
    let mut lead = attached(&daemon, "lead");
    let mut worker = attached(&daemon, "worker");
    let list = lead.sessions();
    let (by, of) = (info_of(&list, "lead").id, info_of(&list, "worker").id);

    let mut cli = daemon.client();
    cli.send(Request::named("worker", Act::Read { by }));
    cli.send(Request::numbered(of, Act::Read { by }));
    assert_eq!(messages(&mut cli), [], "not answered");
    let read = ("worker".to_owned(), MessageKind::Read);
    assert_eq!(messages(&mut lead), [read.clone(), read], "the reader's window, by the name of the session read");
    assert_eq!(messages(&mut worker), [], "not the window of the session read");

    // What a command asks on its way is not a read.
    cli.send(Request::named("worker", Act::Peek { offset: 0, rows: 1 }));
    cli.send(Request::named("worker", Act::History));
    cli.send(Request::named("worker", Act::CommandOutput { below: 0 }));
    cli.send(Request::named("lead", Act::Read { by }));
    cli.send(Request::named("worker", Act::Read { by: SessionId(999) }));
    cli.sessions();
    assert_eq!(messages(&mut lead).len(), 2, "nor a read of the session itself, nor by a session that is not there");
    assert_eq!(messages(&mut worker), []);
    cli.send(Request::named("nope", Act::Read { by }));
    cli.until("no such session", |n| matches!(n, Notice::Error(e) if e == "no session nope").then_some(()));
}
