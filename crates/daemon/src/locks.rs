//! The locks clients take by name (`subline-terminal lock`): who holds each, and who waits for
//! it in the order they asked. A lock is in the table only while someone holds it.

use std::collections::VecDeque;

use subline_terminal_proto::{LockInfo, Locker, SessionLock};

use crate::ids::{ClientId, SessionId};

/// How long a lock handed over in a hot restart waits for the client that held or waited for
/// it to ask again, in milliseconds: then it is let go.
#[cfg(unix)]
pub(crate) const CLAIM_MS: u64 = 10_000;

/// One that holds a lock or waits for it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Entry {
    /// The connection that asked; none for one handed over that has not asked again.
    pub client: Option<ClientId>,
    /// The asker's own number, by which it takes back its place after a hot restart.
    pub token: u64,
    pub who: Locker,
    /// For one handed over: when it is let go unless its client asks again.
    pub claim_by: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Lock {
    pub name: String,
    pub holder: Entry,
    pub waiters: VecDeque<Entry>,
}

/// What [`Locks::ask`] did.
#[derive(Debug, PartialEq)]
pub(crate) struct Asked {
    pub held: bool,
    pub holder: Locker,
}

#[derive(Default)]
pub(crate) struct Locks(Vec<Lock>);

impl Locks {
    /// `entry` asks for the lock `name`: it takes back the place of one handed over with its
    /// token, else holds the lock when nobody does, else waits behind the rest.
    pub(crate) fn ask(&mut self, name: &str, mut entry: Entry, now: u64) -> Asked {
        for lock in self.0.iter_mut().filter(|l| l.name == name) {
            let mine = |e: &Entry| e.client.is_none() && e.token == entry.token;
            let place = std::iter::once(&mut lock.holder).chain(lock.waiters.iter_mut()).find(|e| mine(e));
            if let Some(e) = place {
                (e.client, e.claim_by) = (entry.client, None);
                let held = lock.holder.client == entry.client;
                return Asked { held, holder: lock.holder.who.clone() };
            }
        }
        entry.who.since_ms = now;
        match self.0.iter_mut().find(|l| l.name == name) {
            Some(lock) => {
                lock.waiters.push_back(entry);
                Asked { held: false, holder: lock.holder.who.clone() }
            }
            None => {
                let holder = entry.who.clone();
                self.0.push(Lock { name: name.to_owned(), holder: entry, waiters: VecDeque::new() });
                Asked { held: true, holder }
            }
        }
    }

    /// Those `gone` says no longer hold or wait: each lock they held passes to the first
    /// waiter left, or goes. The clients that took a lock by it, and the lock's name.
    pub(crate) fn drop_where(&mut self, gone: impl Fn(&Entry) -> bool, now: u64) -> Vec<(ClientId, String)> {
        let mut taken = Vec::new();
        self.0.retain_mut(|lock| {
            lock.waiters.retain(|e| !gone(e));
            if !gone(&lock.holder) {
                return true;
            }
            let Some(mut next) = lock.waiters.pop_front() else { return false };
            next.who.since_ms = now;
            if let Some(client) = next.client {
                taken.push((client, lock.name.clone()));
            }
            lock.holder = next;
            true
        });
        taken
    }

    /// Those that asked on `client`'s connection, gone.
    pub(crate) fn client_gone(&mut self, client: ClientId, now: u64) -> Vec<(ClientId, String)> {
        self.drop_where(|e| e.client == Some(client), now)
    }

    /// Those that asked from session `id`, gone: it ended.
    pub(crate) fn session_gone(&mut self, id: SessionId, now: u64) -> Vec<(ClientId, String)> {
        self.drop_where(|e| e.who.session == Some(id), now)
    }

    /// Those handed over whose clients did not ask again in time, gone.
    pub(crate) fn unclaimed_gone(&mut self, now: u64) -> Vec<(ClientId, String)> {
        self.drop_where(|e| e.claim_by.is_some_and(|by| by <= now), now)
    }

    /// When the next of those handed over is to be let go, when one is waited for.
    pub(crate) fn claim_due(&self) -> Option<u64> {
        self.entries().filter_map(|(_, e)| e.claim_by).min()
    }

    /// The clients asking from session `id`.
    pub(crate) fn clients_of(&self, id: SessionId) -> Vec<ClientId> {
        self.entries().filter(|(_, e)| e.who.session == Some(id)).filter_map(|(_, e)| e.client).collect()
    }

    fn entries(&self) -> impl Iterator<Item = (&Lock, &Entry)> {
        self.0.iter().flat_map(|l| std::iter::once((l, &l.holder)).chain(l.waiters.iter().map(move |e| (l, e))))
    }

    /// The locks session `id` holds or waits for.
    pub(crate) fn of_session(&self, id: SessionId) -> Vec<SessionLock> {
        self.entries()
            .filter(|(_, e)| e.who.session == Some(id))
            .map(|(l, e)| {
                let holds = std::ptr::eq(e, &l.holder);
                SessionLock { name: l.name.clone(), since_ms: e.who.since_ms, holder: (!holds).then(|| l.holder.who.clone()) }
            })
            .collect()
    }

    pub(crate) fn infos(&self) -> Vec<LockInfo> {
        let mut all: Vec<LockInfo> = self
            .0
            .iter()
            .map(|l| LockInfo { name: l.name.clone(), holder: l.holder.who.clone(), waiters: l.waiters.iter().map(|e| e.who.clone()).collect() })
            .collect();
        all.sort_by(|a, b| a.name.cmp(&b.name));
        all
    }

    /// The locks as they go over in a hot restart.
    #[cfg(unix)]
    pub(crate) fn saved(&self) -> Vec<Lock> {
        self.0.clone()
    }

    /// The locks an older daemon handed over, each held or waited for until `claim_by` for its
    /// client to ask again.
    #[cfg(unix)]
    pub(crate) fn taken_over(locks: Vec<Lock>, claim_by: u64) -> Self {
        let unclaimed = |e: &mut Entry| (e.client, e.claim_by) = (None, Some(claim_by));
        let mut locks = locks;
        for lock in &mut locks {
            unclaimed(&mut lock.holder);
            lock.waiters.iter_mut().for_each(unclaimed);
        }
        Self(locks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(client: u64, session: Option<u64>) -> Entry {
        Entry {
            client: Some(ClientId(client)),
            token: client * 100,
            who: Locker { session: session.map(SessionId), pid: client as u32, command: format!("cmd {client}"), since_ms: 0 },
            claim_by: None,
        }
    }

    #[test]
    fn waiters_take_a_lock_in_the_order_they_asked() {
        let mut locks = Locks::default();
        assert!(locks.ask("bench", entry(1, Some(1)), 10).held);
        let second = locks.ask("bench", entry(2, Some(2)), 20);
        assert!(!second.held);
        assert_eq!(second.holder.pid, 1, "the waiter is told who holds it");
        assert!(!locks.ask("bench", entry(3, None), 30).held);
        assert!(locks.ask("other", entry(4, None), 30).held, "another name is another lock");
        assert_eq!(locks.client_gone(ClientId(1), 40), [(ClientId(2), "bench".to_owned())]);
        assert_eq!(locks.client_gone(ClientId(2), 50), [(ClientId(3), "bench".to_owned())]);
        let bench = &locks.infos()[0];
        assert_eq!((bench.holder.pid, bench.holder.since_ms), (3, 50), "held from when it took it");
        assert!(locks.client_gone(ClientId(3), 60).is_empty());
        assert_eq!(locks.infos().iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["other"], "a lock nobody holds is not kept");
    }

    #[test]
    fn a_waiter_that_leaves_loses_its_place() {
        let mut locks = Locks::default();
        locks.ask("bench", entry(1, None), 0);
        locks.ask("bench", entry(2, None), 0);
        locks.ask("bench", entry(3, None), 0);
        assert!(locks.client_gone(ClientId(2), 0).is_empty());
        assert_eq!(locks.client_gone(ClientId(1), 0), [(ClientId(3), "bench".to_owned())]);
    }

    #[test]
    fn a_session_that_ends_lets_go_of_what_its_programs_held() {
        let mut locks = Locks::default();
        locks.ask("a", entry(1, Some(7)), 0);
        locks.ask("a", entry(2, Some(8)), 0);
        locks.ask("b", entry(3, None), 0);
        locks.ask("b", entry(4, Some(7)), 0);
        assert_eq!(locks.clients_of(SessionId(7)), [ClientId(1), ClientId(4)]);
        assert_eq!(locks.of_session(SessionId(7)).iter().map(|l| (l.name.as_str(), l.holder.is_some())).collect::<Vec<_>>(), [("a", false), ("b", true)]);
        assert_eq!(locks.session_gone(SessionId(7), 5), [(ClientId(2), "a".to_owned())]);
        assert_eq!(locks.of_session(SessionId(8))[0].since_ms, 5);
        assert!(locks.infos()[1].waiters.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_lock_handed_over_is_taken_back_by_its_token_or_let_go() {
        let mut before = Locks::default();
        before.ask("bench", entry(1, None), 0);
        before.ask("bench", entry(2, None), 0);
        before.ask("bench", entry(3, None), 0);
        let mut locks = Locks::taken_over(before.saved(), 1000);
        assert_eq!(locks.claim_due(), Some(1000));
        let back = locks.ask("bench", Entry { client: Some(ClientId(9)), ..entry(3, None) }, 500);
        assert!(!back.held, "it waits where it waited");
        assert_eq!(back.holder.pid, 1);
        let holder = locks.ask("bench", Entry { client: Some(ClientId(8)), ..entry(1, None) }, 500);
        assert!(holder.held, "the holder holds it still");
        let stranger = locks.ask("bench", Entry { token: 5, ..entry(4, None) }, 500);
        assert!(!stranger.held, "another token waits at the end");
        // The second never asked again: let go, and nothing passes, as the first holds it.
        assert!(locks.unclaimed_gone(999).is_empty());
        assert_eq!(locks.claim_due(), Some(1000));
        assert!(locks.unclaimed_gone(1000).is_empty());
        assert_eq!(locks.claim_due(), None);
        assert_eq!(locks.client_gone(ClientId(8), 1100), [(ClientId(9), "bench".to_owned())]);
    }
}
