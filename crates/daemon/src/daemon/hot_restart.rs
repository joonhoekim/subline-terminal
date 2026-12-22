//! A hot restart: the daemon becomes a newer one that takes every session over, and takes over
//! what an older one left.

use std::{
    collections::HashSet,
    sync::{Mutex, mpsc},
    thread::JoinHandle,
    time::{Duration, Instant},
};

use alacritty_terminal::{event::Event, event_loop::Msg};
use subline_terminal_proto::{Exit, Locker, Notice};

use super::{Daemon, beside};
use crate::{
    hot_restart::{self, SavedLock, SavedLocker},
    ids::{ClientId, SessionId, Ticket},
    layouts::KeptLayouts,
    locks::{CLAIM_MS, Entry, Lock, Locks},
    program::{Ev, Message},
    scan,
    session::{Session, now_ms},
    sync::locked,
};

/// How long the windows that showed a session are waited for: as long as a window tries to
/// connect again before it closes.
const BACK_MS: u64 = 10_000;

impl Daemon {
    /// What is to end before the hot restart asked for, when one is.
    pub(crate) fn hot_restart_waits_for(&mut self) -> Option<Vec<JoinHandle<()>>> {
        self.hot_restart_into.is_some().then(|| {
            // What holds the machine awake is this process's child, which the exec would leave
            // unwaited for: the new daemon holds it anew.
            self.ending.extend(self.awake.let_go());
            self.ending.extend(self.pushes.stop());
            std::mem::take(&mut self.ending)
        })
    }

    /// The hot restart asked for, ahead of the events still waiting.
    pub(crate) fn hot_restart_asked(&mut self, events: &mpsc::Receiver<Message>, dirty: &mut HashSet<SessionId>) {
        if let Some((program, client)) = self.hot_restart_into.take() {
            self.hot_restart(&program, client, events, dirty);
        }
    }

    /// Becomes `program`, which takes every session over; tells `client` if it could not.
    fn hot_restart(&mut self, program: &std::path::Path, client: ClientId, events: &mpsc::Receiver<Message>, dirty: &mut HashSet<SessionId>) {
        for s in &mut self.sessions {
            s.let_go();
        }
        self.stop_readers();
        self.take_in_what_is_owed(events, dirty);
        let err = hot_restart::exec(program, self.saved(), self.listener);
        self.revive_readers();
        for push in self.pushes.go_on() {
            self.push_ended(push);
        }
        self.reply(client, Notice::Error(format!("could not become {}: {err}", program.display())));
    }

    /// Every reader stops and is kept, with the PTY it owns, so that the PTY's fd stays open
    /// for the new daemon.
    fn stop_readers(&mut self) {
        // All told first: each may read on a little for the rest of an escape.
        for s in &self.sessions {
            s.program.send(Msg::Shutdown);
        }
        let lost: Vec<SessionId> = self.sessions.iter_mut().filter_map(|s| (!s.program.stop()).then_some(s.id)).collect();
        for id in lost {
            self.tell_attached(id, Notice::Exited(Exit { code: None }));
        }
    }

    /// What the readers told as they stopped (a title, a notification) is in what goes over.
    /// Of a backlog too long to take in, only the programs' ends (they were reaped, and tell
    /// no more) and their questions (they wait for the answers).
    fn take_in_what_is_owed(&mut self, events: &mpsc::Receiver<Message>, dirty: &mut HashSet<SessionId>) {
        let by = Instant::now() + Duration::from_millis(200);
        for message in events.try_iter() {
            let Message::Event(source, event) = message else { continue };
            let owed = matches!(
                event,
                Ev::Term(Event::ChildExit(_) | Event::PtyWrite(_) | Event::ColorRequest(..) | Event::TextAreaSizeRequest(_))
                    | Ev::Answer(_)
                    | Ev::Found(scan::Found::Ask(_))
            );
            if owed || Instant::now() < by {
                self.event(source, event, dirty);
            }
        }
    }

    /// What the new daemon is handed: every session as it stands, with what was typed or
    /// answered and not taken by its program yet.
    fn saved(&mut self) -> hot_restart::Saved {
        let shown: Vec<u32> = self.sessions.iter().map(|s| self.attached(s.id)).collect();
        let sessions = side_by_side(self.sessions.iter_mut().zip(shown).collect(), |(s, shown)| s.saved(shown));
        let locks = self.locks.saved().iter().map(saved_lock).collect();
        hot_restart::Saved {
            next: self.next,
            tickets: self.waiting.last_ticket().0,
            layouts: self.layouts.saved(),
            sessions,
            locks,
            pushes: self.pushes.unsent(),
        }
    }

    /// Still here: the PTYs are read again. One that cannot be stays stopped, its PTY open.
    fn revive_readers(&mut self) {
        for s in &mut self.sessions {
            if let Err(err) = s.program.revive(&self.events) {
                crate::error(&format!("reading session {} again: {err}", s.name));
            }
        }
    }

    /// The sessions an older self left.
    pub(crate) fn take_over(&mut self, saved: hot_restart::Saved) {
        self.next = saved.next;
        self.layouts = KeptLayouts::from_saved(saved.layouts);
        self.waiting = beside::Waiting::after(Ticket(saved.tickets));
        let locks = saved.locks.into_iter().map(lock_of).collect();
        self.locks = Locks::taken_over(locks, now_ms() + CLAIM_MS);
        let (events, history) = (&self.events, self.settings.now().history);
        let taken = side_by_side(saved.sessions, |saved| {
            let mut session = Session::taken_over(saved, events);
            session.program.keep_history(history);
            session
        });
        self.sessions.extend(taken);
        for message in saved.pushes {
            self.pushes.add(message, None);
        }
        self.awaited_until = Some(now_ms() + BACK_MS);
        // Whoever was at a window is until it had the time to say so again.
        self.here_ms = now_ms();
        self.tidy_tree();
    }
}

/// What `work` makes of each of `items`, in their order, on as many threads as the machine has
/// processors: a long history takes a while to write out and to read, and the windows wait for
/// all of them and close when that is too long.
fn side_by_side<T: Send, R: Send>(items: Vec<T>, work: impl Fn(T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, usize::from).min(items.len());
    let waiting = Mutex::new(items.into_iter().enumerate());
    let next = || locked(&waiting).next();
    let run = || std::iter::from_fn(&next).map(|(at, item)| (at, work(item))).collect::<Vec<_>>();
    let mut done = std::thread::scope(|scope| {
        let others: Vec<_> = (0..threads).map(|_| scope.spawn(run)).collect();
        others.into_iter().flat_map(|t| t.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect::<Vec<_>>()
    });
    done.sort_by_key(|(at, _)| *at);
    done.into_iter().map(|(_, made)| made).collect()
}

/// A lock as it goes over.
fn saved_lock(lock: &Lock) -> SavedLock {
    let locker = |e: &Entry| SavedLocker {
        token: e.token,
        session: e.who.session.map(|s| s.0),
        pid: e.who.pid,
        command: e.who.command.clone(),
        since_ms: e.who.since_ms,
    };
    SavedLock { name: lock.name.clone(), holder: locker(&lock.holder), waiters: lock.waiters.iter().map(locker).collect() }
}

/// A lock an older daemon handed over, with no client yet.
fn lock_of(saved: SavedLock) -> Lock {
    let entry = |l: SavedLocker| Entry {
        client: None,
        token: l.token,
        who: Locker { session: l.session.map(SessionId), pid: l.pid, command: l.command, since_ms: l.since_ms },
        claim_by: None,
    };
    Lock { name: saved.name, holder: entry(saved.holder), waiters: saved.waiters.into_iter().map(entry).collect() }
}

#[cfg(test)]
mod tests {
    use super::side_by_side;

    #[test]
    fn what_is_done_side_by_side_keeps_its_order() {
        assert_eq!(side_by_side((0..100).collect(), |n: u32| n * 2), (0..100).map(|n| n * 2).collect::<Vec<_>>());
        assert!(side_by_side(Vec::<u32>::new(), |n| n).is_empty());
    }
}
