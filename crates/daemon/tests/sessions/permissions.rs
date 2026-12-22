//! Requests agents' hooks hold for an answer: answered once, by another than their session,
//! and over with the hook, the session, the time, or what the agent reports.

use subline_terminal_proto::{Act, Activity, Decision, Notice, Over, PERMISSION_MS, Pending, Permission, Request, SessionId, Teller, Told};
use subline_terminal_testkit::wait;

use super::helpers::*;

fn asked(session: SessionId, input: &str) -> Permission {
    Permission { session, agent: "claude".into(), tool: "Bash".into(), input: input.into(), always: vec!["always".into()], questions: Vec::new(), cwd: None }
}

/// A hook that holds `asked`: its connection and the request's number.
fn hold(daemon: &Daemon, asked: Permission, for_ms: u64) -> (Client, u64) {
    let mut c = daemon.client();
    c.send(Request::Permission { asked, for_ms, again: None });
    let id = c.until("the request held", |n| match n {
        Notice::AskHeld { id } => Some(*id),
        _ => None,
    });
    (c, id)
}

fn decided(c: &mut Client) -> Option<Decision> {
    c.until("the decision", |n| match n {
        Notice::Decided(d) => Some(d.clone()),
        _ => None,
    })
}

/// A client that watches the requests, there being none.
fn watcher(daemon: &Daemon) -> Client {
    let mut c = daemon.client();
    c.send(Request::Permissions { watch: true });
    assert!(listed(&mut c).is_empty());
    c
}

fn listed(c: &mut Client) -> Vec<Pending> {
    c.until("the requests", |n| match n {
        Notice::Permissions(l) => Some(l.clone()),
        _ => None,
    })
}

fn over(c: &mut Client, id: u64) -> Over {
    c.until("the request over", |n| match n {
        Notice::AskOver { id: i, how } if *i == id => Some(*how),
        _ => None,
    })
}

fn refused(c: &mut Client, request: Request) -> String {
    c.send(request);
    c.until("a refusal", |n| match n {
        Notice::Error(e) => Some(e.clone()),
        _ => None,
    })
}

fn session(daemon: &Daemon, names: &[&str]) -> (Client, Vec<SessionId>) {
    let mut c = daemon.client();
    made(&mut c, names);
    let list = c.sessions();
    let ids = names.iter().map(|n| info_of(&list, n).id).collect();
    (c, ids)
}

#[test]
fn a_request_is_answered_once_and_not_by_its_own_session() {
    let daemon = start("ask_once");
    let (mut c, ids) = session(&daemon, &["agent", "other"]);
    let mut watch = watcher(&daemon);
    let (mut hook, id) = hold(&daemon, asked(ids[0], "{}"), 60_000);
    let seen = watch.until("the request told", |n| match n {
        Notice::Asked(p) => Some(p.clone()),
        _ => None,
    });
    assert_eq!((seen.id, seen.name.as_str(), seen.asked.tool.as_str()), (id, "agent", "Bash"));
    assert_eq!(info_of(&c.sessions(), "agent").permissions, [id]);

    let answer = |decision, from| Request::Answer { id, decision, from };
    assert!(refused(&mut c, answer(Decision::Allow, Some(ids[0]))).contains("another has to"));
    assert!(refused(&mut c, answer(Decision::Always(3), None)).contains("lasting"), "it stays held");
    c.send(answer(Decision::Deny("not now".into()), Some(ids[1])));
    assert_eq!(decided(&mut hook), Some(Decision::Deny("not now".into())));
    assert_eq!(over(&mut watch, id), Over::Denied);
    assert!(refused(&mut c, answer(Decision::Allow, None)).contains(&format!("no request {id}")));
    assert!(info_of(&c.sessions(), "agent").permissions.is_empty());
}

#[test]
fn a_request_goes_with_its_hook_its_time_and_its_session() {
    let daemon = start("ask_over");
    // A program that writes nothing: only the time wakes the daemon.
    let mut c = daemon.client();
    make(&mut c, Some("agent"), vec!["sleep".into(), "60".into()]);
    let ids = [info_of(&c.sessions(), "agent").id];
    let mut watch = watcher(&daemon);
    let (hook, id) = hold(&daemon, asked(ids[0], "{}"), 60_000);
    drop(hook);
    assert_eq!(over(&mut watch, id), Over::Elsewhere);
    let (mut hook, id) = hold(&daemon, asked(ids[0], "{}"), 1500);
    assert_eq!((decided(&mut hook), over(&mut watch, id)), (None, Over::Expired));
    let (mut hook, id) = hold(&daemon, asked(ids[0], "{}"), 60_000);
    c.send(Request::numbered(ids[0], Act::Kill));
    assert_eq!((decided(&mut hook), over(&mut watch, id)), (None, Over::Ended));
    let gone = Request::Permission { asked: asked(ids[0], "{}"), for_ms: 1, again: None };
    assert!(refused(&mut c, gone).contains("no session"));
}

#[test]
fn an_agent_that_goes_on_is_done_with_its_requests() {
    let daemon = start("ask_went_on");
    let (mut c, ids) = session(&daemon, &["agent"]);
    let (mut first, _) = hold(&daemon, asked(ids[0], "1"), 60_000);
    let (mut second, id) = hold(&daemon, asked(ids[0], "2"), 60_000);
    c.send(Request::PermissionsOver { session: ids[0], only: Some(("Bash".into(), "1".into())) });
    assert_eq!(decided(&mut first), None);
    assert_eq!(info_of(&c.sessions(), "agent").permissions, [id], "the one beside it stays");
    c.send(Request::PermissionsOver { session: ids[0], only: None });
    assert_eq!(decided(&mut second), None);
}

#[test]
fn an_agent_that_reports_it_no_longer_waits_has_its_answer() {
    let daemon = start("ask_reported");
    let (mut c, ids) = session(&daemon, &["agent"]);
    let (mut hook, id) = hold(&daemon, asked(ids[0], "{}"), 60_000);
    let report = |c: &mut Client, state: &str| {
        c.send(Request::numbered(ids[0], Act::Send { bytes: printf(&daemon, &format!("\\e]7501;state={state}\\a")), from: None }))
    };
    let state = |c: &mut Client, state| {
        wait("the state reported", || info_of(&c.sessions(), "agent").status.is_some_and(|s| s.state == state).then_some(()));
    };
    report(&mut c, "working");
    state(&mut c, Activity::Busy);
    assert_eq!(info_of(&c.sessions(), "agent").permissions, [id], "reported late: from before it asked");
    report(&mut c, "blocked");
    state(&mut c, Activity::Waiting);
    // A hook that tells the same is no report of the agent's own.
    let told = Told { status: Some((Activity::Busy, String::new())), by: Teller::Hook, dir: None, agent: None, taken: false, background: None };
    c.send(Request::numbered(ids[0], Act::SetStatus(told)));
    assert_eq!(info_of(&c.sessions(), "agent").permissions, [id]);
    report(&mut c, "working");
    assert_eq!(decided(&mut hook), None);

    // It reports before its hook runs, and the hook tells the same before it asks.
    report(&mut c, "blocked");
    state(&mut c, Activity::Waiting);
    let told = Told { status: Some((Activity::Waiting, String::new())), by: Teller::Hook, dir: None, agent: None, taken: false, background: None };
    c.send(Request::numbered(ids[0], Act::SetStatus(told)));
    let (mut hook, _) = hold(&daemon, asked(ids[0], "{}"), 60_000);
    report(&mut c, "working");
    assert_eq!(decided(&mut hook), None);
}

#[test]
fn a_request_held_on_after_a_hot_restart_is_the_one_it_was() {
    let daemon = start("ask_again");
    let (mut c, ids) = session(&daemon, &["agent"]);
    let mut watch = watcher(&daemon);
    let (first, id) = hold(&daemon, asked(ids[0], "{}"), PERMISSION_MS);
    drop(first);
    over(&mut watch, id);
    let again = |id, for_ms| Request::Permission { asked: asked(ids[0], "{}"), for_ms, again: Some(id) };
    let mut hook = daemon.client();
    hook.send(again(id, PERMISSION_MS - 60_000));
    let seen = watch.until("the request told again", |n| match n {
        Notice::Asked(p) if p.until_ms - p.since_ms == PERMISSION_MS => Some(p.clone()),
        _ => None,
    });
    assert_eq!(seen.id, id);
    // That it waits, it reported to the daemon before.
    c.send(Request::numbered(ids[0], Act::Send { bytes: printf(&daemon, "\\e]7501;state=working\\a"), from: None }));
    assert_eq!(decided(&mut hook), None);
    assert!(refused(&mut daemon.client(), again(1 << 40, 60_000)).contains("no request"), "another daemon's number, whose sessions are others");
}

#[test]
fn a_request_too_large_to_show_whole_is_not_held() {
    let daemon = start("ask_large");
    let (mut c, ids) = session(&daemon, &["agent"]);
    let large = Request::Permission { asked: asked(ids[0], &"x".repeat(300 << 10)), for_ms: 60_000, again: None };
    assert!(refused(&mut c, large).contains("too large"));
    assert!(info_of(&c.sessions(), "agent").permissions.is_empty());
}
