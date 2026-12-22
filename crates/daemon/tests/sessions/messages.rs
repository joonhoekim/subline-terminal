//! What passes between two sessions: the windows that show the one it passed to are told, by
//! the name of the one it came from, and the clients that asked for the events by numbers.

use subline_terminal_proto::{Act, MessageKind, Notice, Request, SessionId};

use subline_terminal_testkit::wait;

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
    let mut worker = attached_to_program(&daemon, "worker");
    let list = lead.sessions();
    let (from, to) = (info_of(&list, "lead").id, info_of(&list, "worker").id);

    let mut cli = daemon.client();
    // One line at a time: a line typed ahead of the prompt has its output printed after it.
    for (word, from) in [("outside", None), ("own", Some(to)), ("gone", Some(SessionId(999)))] {
        let echo = format!("echo {word}");
        cli.send(Request::named("worker", Act::Send { bytes: line(&echo, &echo), from }));
        worker.until_line(word);
    }
    assert_eq!(messages(&mut worker), [], "typed, and nothing told");

    worker.send(Request::Input(line("exit 3", "exit 3")));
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

/// `Act::Hold` asked of session "s" by `c`: whether it was taken, and whether there is a draft.
fn hold(c: &mut Client, unless_draft: bool) -> (bool, bool) {
    c.send(Request::named("s", Act::Hold { unless_draft }));
    c.until("the hold", |n| match n {
        Notice::Held { taken, draft } => Some((*taken, *draft)),
        _ => None,
    })
}

#[test]
fn what_others_type_waits_while_a_client_holds_the_session() {
    let daemon = start("hold");
    let mut user = attached(&daemon, "s");
    let (mut one, mut two) = (daemon.client(), daemon.client());

    assert_eq!(hold(&mut one, false), (true, false));
    assert_eq!(hold(&mut two, false), (false, false), "another holds it");
    user.send(Request::Input(line("echo theirs", "echo theirs")));
    user.sessions();
    one.send(Request::named("s", Act::Send { bytes: line("echo ours", "echo ours"), from: None }));
    user.until_line("ours");
    let screen = user.screen.as_ref().unwrap().text().join("\n");
    assert!(!screen.contains("theirs"), "not before the hold ends: {screen}");
    one.send(Request::named("s", Act::Release));
    user.until_line("theirs");

    assert_eq!(hold(&mut one, false), (true, false));
    two.send(Request::named("s", Act::Release));
    assert_eq!(hold(&mut two, false), (false, false), "only the one that holds it ends it");
    user.send(Request::Input(line("echo later", "echo later")));
    drop(one);
    user.until_line("later");
    wait("the hold of a connection gone to end", || hold(&mut two, false).0.then_some(()));
    // One that is not let go ends by itself.
    user.send(Request::Input(line("echo first", "echo first")));
    wait("the hold to run out", || hold(&mut user, false).0.then_some(()));
    user.until_line("first");
}

#[test]
fn a_hold_is_not_taken_over_the_users_draft_when_it_is_asked_not_to() {
    let daemon = start("draft");
    let mut user = attached(&daemon, "s");
    let mut one = daemon.client();
    user.send(Request::Input(b"echo unse".to_vec()));
    user.sessions();
    assert_eq!(hold(&mut one, true), (false, true));
    one.send(Request::named("s", Act::Send { bytes: b"nt".to_vec(), from: None }));
    assert_eq!(hold(&mut one, false), (true, true), "unless it does not mind");
    one.send(Request::named("s", Act::Release));
    user.send(Request::Input(b"\r".to_vec()));
    user.until_line("unsent");
    assert_eq!(hold(&mut one, true), (true, false), "it was sent");
}

#[test]
fn text_a_program_pasted_is_a_draft_until_it_is_sent() {
    let daemon = start("draft-pasted");
    let mut user = attached(&daemon, "s");
    let (mut one, mut two) = (daemon.client(), daemon.client());
    let act = |c: &mut Client, act| {
        c.send(Request::named("s", act));
        c.sessions();
    };
    let clear = Act::Send { bytes: b"\x15".to_vec(), from: None };
    for pasted in [Act::Send { bytes: b"\x1b[200~echo a\x1b[201~".to_vec(), from: None }, Act::Paste { bytes: b"echo a".to_vec(), from: None }] {
        act(&mut one, pasted.clone());
        assert_eq!(hold(&mut two, true), (false, true), "{pasted:?}");
        act(&mut one, clear.clone());
        assert_eq!(hold(&mut two, true), (true, false));
        act(&mut two, Act::Release);
    }
    act(&mut one, Act::Paste { bytes: b"echo pas".to_vec(), from: None });
    user.send(Request::Input(b"ted\r".to_vec()));
    user.until_line("pasted");
    assert_eq!(hold(&mut two, true), (true, false), "the user sent it");
}

#[cfg(unix)]
#[test]
fn keys_that_answer_a_question_or_drive_a_full_screen_program_are_no_draft() {
    use subline_terminal_proto::Activity;

    let daemon = start("no-draft");
    let mut user = attached(&daemon, "s");
    let mut one = daemon.client();
    let status = |c: &mut Client, state| {
        c.send(Request::named("s", Act::SetStatus(subline_terminal_proto::Told::status(state))));
        c.sessions();
    };
    status(&mut one, Some((Activity::Waiting, String::new())));
    user.send(Request::Input(b"y".to_vec()));
    user.sessions();
    assert_eq!(hold(&mut one, true), (true, false), "an answer");
    one.send(Request::named("s", Act::Release));
    status(&mut one, None);
    user.send(Request::Input(b"\x15".to_vec()));

    // The text is in pieces, so that the line typed is not taken for what it prints.
    user.send(Request::Input(line("printf '\\033[?1049hfu%s\\n' ll; read _; printf '\\033[?1049l'", "x")));
    user.until_text("full");
    user.send(Request::Input(b"j".to_vec()));
    user.sessions();
    assert_eq!(hold(&mut one, true), (true, false), "a full-screen program's key");
}

/// What `c`, which asked for the events, was told passed so far, after all the daemon did
/// before: from, to, and the kind.
fn passed(c: &mut Client) -> Vec<(SessionId, SessionId, MessageKind)> {
    c.sessions();
    c.notices
        .iter()
        .filter_map(|n| match n {
            Notice::Passed { from, to, kind, ms } => (*ms > 0).then_some((*from, *to, *kind)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_clients_that_asked_for_the_events_are_told_all_that_passes_between_sessions() {
    let daemon = start("messages-events");
    let mut c = daemon.client();
    made(&mut c, &["lead", "worker"]);
    let list = c.sessions();
    let (lead, worker) = (info_of(&list, "lead").id, info_of(&list, "worker").id);
    let mut events = daemon.client();
    events.send(Request::Events);
    events.until("the sessions", |n| matches!(n, Notice::Sessions(_)).then_some(()));
    let mut subscriber = daemon.client();
    subscriber.send(Request::Subscribe);

    let mut cli = daemon.client();
    cli.send(Request::numbered(worker, Act::Send { bytes: b"echo hi\r".to_vec(), from: Some(lead) }));
    cli.send(Request::numbered(worker, Act::Read { by: lead }));
    cli.send(Request::numbered(worker, Act::Read { by: worker }));
    cli.sessions();
    events.until("what was read", |n| matches!(n, Notice::Passed { kind: MessageKind::Read, .. }).then_some(()));
    assert_eq!(passed(&mut events), [(lead, worker, MessageKind::Typed), (worker, lead, MessageKind::Read)], "whoever shows them; not one to itself");
    assert_eq!(passed(&mut subscriber), [], "only to those that asked");
    assert_eq!(passed(&mut c), []);
}

#[test]
fn a_client_that_asked_for_the_events_and_reads_too_slowly_is_told_so_and_sent_no_more() {
    let daemon = start("messages-behind");
    let mut c = daemon.client();
    made(&mut c, &["lead", "worker"]);
    let list = c.sessions();
    let (lead, worker) = (info_of(&list, "lead").id, info_of(&list, "worker").id);
    let mut slow = daemon.client();
    slow.send(Request::Events);
    let mut cli = daemon.client();
    for _ in 0..20_000 {
        cli.send(Request::numbered(worker, Act::Read { by: lead }));
    }
    cli.sessions();
    let behind = slow.until("the error", |n| match n {
        Notice::Error(e) => Some(e.clone()),
        _ => None,
    });
    assert!(behind.starts_with("fell behind"), "{behind}");
    let read = slow.notices.iter().filter(|n| matches!(n, Notice::Passed { .. })).count();
    assert!(read < 20_000, "what waited was dropped: {read}");
    assert_eq!(c.sessions().len(), 2, "the daemon goes on");
}
