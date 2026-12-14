//! Locks taken by name: who holds them and who waits, in the order they asked, let go when the
//! connection that asked closes or the session it asked from ends, and kept through a hot
//! restart.

use subline_terminal_proto::{Act, LockInfo, Locker, Notice, Request, SessionId};
use subline_terminal_testkit::wait;

use super::helpers::*;

/// A new connection that asks for the lock `name`: it, whether it holds the lock, and who does.
fn ask(daemon: &Daemon, name: &str, token: u64, session: Option<SessionId>) -> (Client, bool, Locker) {
    let mut c = daemon.client();
    let (held, holder) = ask_on(&mut c, name, token, session);
    (c, held, holder)
}

fn ask_on(c: &mut Client, name: &str, token: u64, session: Option<SessionId>) -> (bool, Locker) {
    c.send(Request::Lock { name: name.into(), token, session, pid: token as u32, command: format!("run {token}") });
    c.until("the lock's answer", |n| match n {
        Notice::Lock { name: n, held, holder } if n == name => Some((*held, holder.clone())),
        _ => None,
    })
}

/// `c` is told it took the lock `name`.
fn taken(c: &mut Client, name: &str) {
    c.until("the lock taken", |n| matches!(n, Notice::Lock { name: n, held: true, .. } if n == name).then_some(()));
}

fn locks(c: &mut Client) -> Vec<LockInfo> {
    c.send(Request::Locks);
    c.until("the locks", |n| match n {
        Notice::Locks(l) => Some(l.clone()),
        _ => None,
    })
}

fn names(locks: &[LockInfo]) -> Vec<&str> {
    locks.iter().map(|l| l.name.as_str()).collect()
}

#[test]
fn waiters_take_a_lock_in_the_order_they_asked_when_the_one_before_closes() {
    let daemon = start("lock_order");
    let (first, held, holder) = ask(&daemon, "bench", 1, None);
    assert!(held);
    assert_eq!((holder.pid, holder.command.as_str(), holder.session), (1, "run 1", None));
    let (mut second, held, holder) = ask(&daemon, "bench", 2, None);
    assert!(!held);
    assert_eq!(holder.pid, 1, "told who holds it");
    let (mut third, held, _) = ask(&daemon, "bench", 3, None);
    assert!(!held);
    let (_other, held, _) = ask(&daemon, "other", 4, None);
    assert!(held, "another name is another lock");

    let mut look = daemon.client();
    let listed = locks(&mut look);
    assert_eq!(names(&listed), ["bench", "other"]);
    assert_eq!(listed[0].waiters.iter().map(|w| w.pid).collect::<Vec<_>>(), [2, 3]);

    drop(first);
    taken(&mut second, "bench");
    drop(second);
    taken(&mut third, "bench");
    assert_eq!(locks(&mut look)[0].holder.pid, 3);
    drop(third);
    wait("the lock nobody holds gone", || (names(&locks(&mut look)) == ["other"]).then_some(()));
}

#[test]
fn a_session_shows_the_locks_its_programs_hold_and_wait_for_until_it_ends() {
    let daemon = start("lock_session");
    let mut c = daemon.client();
    made(&mut c, &["holder", "waiter"]);
    let list = c.sessions();
    let (holder_id, waiter_id) = (info_of(&list, "holder").id, info_of(&list, "waiter").id);
    let (_held, ..) = ask(&daemon, "bench", 1, Some(holder_id));
    let (mut waits, ..) = ask(&daemon, "bench", 2, Some(waiter_id));
    let (_outside, ..) = ask(&daemon, "bench", 3, Some(SessionId(999)));

    let list = c.sessions();
    let held = &info_of(&list, "holder").locks;
    assert_eq!((held.len(), held[0].name.as_str(), held[0].holder.as_ref()), (1, "bench", None), "it holds it");
    let waiting = &info_of(&list, "waiter").locks;
    assert_eq!(waiting[0].holder.as_ref().and_then(|h| h.session), Some(holder_id), "it waits, and is told for whom");
    assert_eq!(locks(&mut c)[0].waiters[1].session, None, "a session that is not there is none");

    c.send(Request::numbered(holder_id, Act::Kill));
    taken(&mut waits, "bench");
    let list = c.sessions();
    assert_eq!(info_of(&list, "waiter").locks[0].holder, None, "it holds it now");

    c.send(Request::numbered(waiter_id, Act::Kill));
    waits.until("told the session ended", |n| matches!(n, Notice::Error(e) if e.contains("ended")).then_some(()));
    assert_eq!(locks(&mut c)[0].holder.pid, 3, "what the session held passed on");
}

#[cfg(unix)]
#[test]
fn a_lock_goes_over_a_hot_restart_and_is_taken_back_by_its_token() {
    let daemon = start("lock_hot_restart");
    let (_held, ..) = ask(&daemon, "bench", 11, None);
    let (_waits, ..) = ask(&daemon, "bench", 12, None);
    let mut a = daemon.client();
    hot_restart(&daemon, &mut a);

    let mut look = daemon.client();
    let over = locks(&mut look);
    assert_eq!((over[0].holder.pid, over[0].waiters.len()), (11, 1), "kept while their clients come back");
    let mut stranger = daemon.client();
    assert!(!ask_on(&mut stranger, "bench", 13, None).0, "one that did not hold it waits");
    let mut holder = daemon.client();
    let (held, who) = ask_on(&mut holder, "bench", 11, None);
    assert!(held, "the holder holds it still");
    assert_eq!(who.pid, 11);
    let mut waiter = daemon.client();
    assert!(!ask_on(&mut waiter, "bench", 12, None).0);
    drop(holder);
    taken(&mut waiter, "bench");
    assert_eq!(locks(&mut look)[0].waiters.iter().map(|w| w.pid).collect::<Vec<_>>(), [13], "it waited in its place");
}
