//! What the user is told of the states sessions come to, and which client is told it.

use super::helpers::*;
use subline_terminal_proto::{Act, Activity, Notice, Request, SessionId, Told};

fn say(client: &mut Client, id: SessionId, state: Activity, note: &str) {
    client.send(Request::numbered(id, Act::SetStatus(Told::status(Some((state, note.into()))))));
}

/// A window's own connection.
fn window(daemon: &Daemon) -> Client {
    let mut client = daemon.client();
    client.send(Request::Notifies);
    client.send(Request::Subscribe);
    client.until("the sessions", |n| matches!(n, Notice::Sessions(_)).then_some(()));
    client
}

/// A pane of a window, showing a new session `name`.
fn pane(daemon: &Daemon, name: &str) -> (Client, SessionId) {
    let mut client = attached(daemon, name);
    client.send(Request::Notifies);
    let id = id_of(&mut client, name);
    (client, id)
}

fn id_of(client: &mut Client, name: &str) -> SessionId {
    client.send(Request::List);
    client.until("the session listed", |n| if let Notice::Sessions(s) = n { s.iter().find(|s| s.name == name).map(|s| s.id) } else { None })
}

/// The next state told: the session, the state, the note and whether it is a worker.
fn told(client: &mut Client) -> (String, Activity, String, bool) {
    client.until("a state told", |n| {
        if let Notice::State { name, state, note, worker, .. } = n { Some((name.clone(), *state, note.clone(), *worker)) } else { None }
    })
}

fn states(client: &Client) -> usize {
    client.notices.iter().filter(|n| matches!(n, Notice::State { .. })).count()
}

#[test]
fn a_state_no_pane_shows_is_told_to_one_window_alone() {
    let daemon = start("state-one");
    let (mut a, id) = pane(&daemon, "a");
    let (mut first, mut second) = (window(&daemon), window(&daemon));
    a.send(Request::Detach);
    say(&mut a, id, Activity::Waiting, "which one?");
    assert_eq!(told(&mut second), ("a".into(), Activity::Waiting, "which one?".into(), false));
    // The list asked for after it is all the other was sent.
    let before = first.notices.len();
    first.send(Request::Locks);
    first.until("the locks", |n| matches!(n, Notice::Locks(_)).then_some(()));
    assert!(first.notices.len() > before);
    assert_eq!(states(&first), 0);
}

#[test]
fn a_state_goes_to_the_pane_that_shows_the_session_unless_it_is_looked_at() {
    let daemon = start("state-pane");
    let mut other = window(&daemon);
    let (mut a, id) = pane(&daemon, "a");
    a.send(Request::Focus(true));
    say(&mut a, id, Activity::Waiting, "seen");
    // Another session's state, told later, tells that the first one's time has gone.
    let (mut b, second) = pane(&daemon, "b");
    say(&mut b, second, Activity::Waiting, "not seen");
    assert_eq!(told(&mut b).0, "b");
    a.send(Request::Focus(false));
    say(&mut a, id, Activity::Busy, "");
    say(&mut a, id, Activity::Done, "three files");
    assert_eq!(told(&mut a), ("a".into(), Activity::Done, "three files".into(), false));
    other.send(Request::Locks);
    other.until("the locks", |n| matches!(n, Notice::Locks(_)).then_some(()));
    assert_eq!((states(&a), states(&other)), (1, 0));
}

#[test]
fn a_state_the_program_told_itself_is_not_told_again() {
    let daemon = start("state-itself");
    let (mut a, id) = pane(&daemon, "a");
    let (mut b, second) = pane(&daemon, "b");
    a.send(Request::Input(printf(&daemon, "\\033]9;mine\\007")));
    a.until("its own", |n| matches!(n, Notice::Notify { body, .. } if body == "mine").then_some(()));
    say(&mut a, id, Activity::Waiting, "");
    say(&mut b, second, Activity::Waiting, "");
    assert_eq!(told(&mut b).0, "b");
    a.send(Request::Locks);
    a.until("the locks", |n| matches!(n, Notice::Locks(_)).then_some(()));
    assert_eq!(states(&a), 0);
}

#[test]
fn a_session_another_session_started_is_told_as_a_worker() {
    let daemon = start("state-worker");
    let (mut lead, parent) = pane(&daemon, "lead");
    let (mut worker, started) = pane(&daemon, "worker");
    let (mut split, own) = pane(&daemon, "split");
    let mut window = window(&daemon);
    // A program lists the one, the user's window the other.
    let mut program = daemon.client();
    program.send(Request::numbered(started, Act::SetParent(Some(parent))));
    window.send(Request::numbered(own, Act::SetParent(Some(parent))));
    let both = |n: &Notice| matches!(n, Notice::Sessions(s) if s.iter().filter(|s| s.parent == Some(parent)).count() == 2).then_some(());
    window.until("both listed there", both);
    say(&mut lead, started, Activity::Error, "");
    say(&mut lead, own, Activity::Error, "");
    assert_eq!(told(&mut worker), ("worker".into(), Activity::Error, String::new(), true));
    assert_eq!(told(&mut split), ("split".into(), Activity::Error, String::new(), false));
}

#[test]
fn a_session_to_be_raised_is_asked_of_the_pane_that_shows_it_or_of_who_asks() {
    let daemon = start("raise");
    let (mut a, id) = pane(&daemon, "a");
    let mut asks = window(&daemon);
    asks.send(Request::Raise { id, token: Some("leave".into()) });
    let token = a.until("told to come up", |n| if let Notice::Raise { token } = n { Some(token.clone()) } else { None });
    assert_eq!(token.as_deref(), Some("leave"));
    a.send(Request::Detach);
    a.sessions();
    asks.send(Request::Raise { id, token: Some("more".into()) });
    let unshown = asks.until("told that none shows it", |n| if let Notice::Unshown { name, token } = n { Some((name.clone(), token.clone())) } else { None });
    assert_eq!(unshown, ("a".into(), Some("more".into())));
    asks.send(Request::Raise { id: SessionId(999), token: None });
    asks.until("no such session", |n| matches!(n, Notice::Error(_)).then_some(()));
}

#[test]
fn a_muted_session_and_those_under_it_are_told_only_in_the_list() {
    let daemon = start("state-muted");
    let mut w = window(&daemon);
    let (mut a, id) = pane(&daemon, "a");
    let (mut b, under) = pane(&daemon, "b");
    let (mut c, other) = pane(&daemon, "c");
    a.send(Request::numbered(under, Act::SetParent(Some(id))));
    a.send(Request::numbered(id, Act::Mute(true)));
    assert!(info_of(&a.sessions(), "a").muted);
    say(&mut a, id, Activity::Waiting, "muted");
    say(&mut b, under, Activity::Waiting, "under it");
    b.send(Request::Input(printf(&daemon, "\\033]9;note\\007\\a")));
    b.until("the bell in the list", |_| Some(()));
    say(&mut c, other, Activity::Waiting, "told");
    assert_eq!(told(&mut c).2, "told");
    let list = b.sessions();
    assert_eq!(info_of(&list, "b").status.unwrap().state, Activity::Waiting, "the list still says it");
    let heard = |n: &Notice| matches!(n, Notice::State { .. } | Notice::Notify { .. } | Notice::Elsewhere { .. } | Notice::Bell);
    w.sessions();
    assert!(![&a, &b, &w].iter().any(|c| c.notices.iter().any(heard)));

    a.send(Request::numbered(id, Act::Mute(false)));
    a.sessions();
    say(&mut b, under, Activity::Busy, "");
    say(&mut b, under, Activity::Waiting, "again");
    assert_eq!(told(&mut b).2, "again");
}
