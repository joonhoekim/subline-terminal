//! A hot restart: the daemon becomes a newer one that takes every session over, and takes over
//! what an older one left.

use std::{
    collections::HashSet,
    os::fd::{FromRawFd, OwnedFd},
    sync::mpsc,
    thread::JoinHandle,
    time::{Duration, Instant},
};

use alacritty_terminal::{event::Event, event_loop::Msg};
use subline_terminal_proto::{Exit, Notice};

use super::{Daemon, beside};
use crate::{
    answers, dump, hot_restart,
    ids::{ClientId, SessionId, Source, Ticket},
    layouts::KeptLayouts,
    program::{Ev, Message, Program, feed},
    pty, scan,
    session::Session,
    sync::locked,
};

impl Daemon {
    /// What is to end before the hot restart asked for, when one is.
    pub(crate) fn hot_restart_waits_for(&mut self) -> Option<Vec<JoinHandle<()>>> {
        self.hot_restart_into.is_some().then(|| std::mem::take(&mut self.ending))
    }

    /// The hot restart asked for, ahead of the events still waiting.
    pub(crate) fn hot_restart_asked(&mut self, events: &mpsc::Receiver<Message>, dirty: &mut HashSet<SessionId>) {
        if let Some((program, client)) = self.hot_restart_into.take() {
            self.hot_restart(&program, client, events, dirty);
        }
    }

    /// Becomes `program`, which takes every session over; tells `client` if it could not.
    fn hot_restart(&mut self, program: &std::path::Path, client: ClientId, events: &mpsc::Receiver<Message>, dirty: &mut HashSet<SessionId>) {
        self.stop_readers();
        self.take_in_what_is_owed(events, dirty);
        let err = hot_restart::exec(program, self.saved(), self.listener);
        self.revive_readers();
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
        let sessions = self.sessions.iter_mut().map(|s| {
            let life = match s.program.process() {
                Some((pid, fd)) => hot_restart::SavedLife::Running { pid, fd, unsent: s.program.unsent().to_vec() },
                None => hot_restart::SavedLife::Ended(s.program.ended().and_then(|exit| exit.code)),
            };
            let program = &s.program;
            hot_restart::SavedSession {
                id: s.id.0,
                name: s.name.clone(),
                size: s.size,
                parent: s.parent.map(|of| of.0),
                folded: s.folded,
                cwd: s.cwd.clone(),
                active_ms: s.active_ms,
                used_ms: s.used_ms,
                seen_ms: s.seen_ms,
                notified_ms: s.notified_ms,
                bell: s.bell,
                program: hot_restart::SavedProgram {
                    title: program.title.clone(),
                    dump: program.dump(&program.term.lock(), dump::For::Daemon),
                    status: program.status.clone(),
                    said: program.said.clone(),
                    pictures: hot_restart::SavedPictures::of(&locked(&program.pictures)),
                    life,
                    started_with: program.started_with.clone(),
                },
            }
        });
        hot_restart::Saved { next: self.next, tickets: self.waiting.last_ticket().0, layouts: self.layouts.saved(), sessions: sessions.collect() }
    }

    /// Still here: the PTYs are read again. One that cannot be stays stopped, its PTY open.
    fn revive_readers(&mut self) {
        for s in &mut self.sessions {
            if let Err(err) = s.program.revive(&self.events) {
                eprintln!("subline-terminald: reading session {} again: {err}", s.name);
            }
        }
    }

    /// The sessions an older self left.
    pub(crate) fn take_over(&mut self, saved: hot_restart::Saved) {
        self.next = saved.next;
        self.layouts = KeptLayouts::from_saved(saved.layouts);
        self.waiting = beside::Waiting::after(Ticket(saved.tickets));
        for v in saved.sessions {
            let (id, saved) = (SessionId(v.id), v.program);
            let ended = match saved.life {
                hot_restart::SavedLife::Ended(code) => code,
                // Ended, how unknown, unless its PTY is read again below.
                hot_restart::SavedLife::Running { .. } => None,
            };
            let mut program = Program::ended_with(Source::of(id), v.size, &self.events, ended);
            feed(&mut program.term.lock(), &saved.dump);
            program.kept = answers::Kept::in_dump(&saved.dump);
            let cell = std::mem::replace(&mut *locked(&program.pictures), saved.pictures.restored()).cell;
            locked(&program.pictures).cell = cell;
            (program.title, program.status, program.said) = (saved.title, saved.status, saved.said);
            program.started_with(saved.started_with);
            if let hot_restart::SavedLife::Running { pid, fd, unsent } = saved.life {
                // Safety: the fd was kept open across the exec for this session alone.
                let master = unsafe { OwnedFd::from_raw_fd(fd) };
                // Reaped by the daemon before, which did not say so: the fd is let go.
                if !pty::reaped(pid) && pty::Pty::adopt(master, pid).and_then(|pty| program.read(pty, &self.events)).is_ok() {
                    // A full-screen program draws again: the dump is not all it set.
                    pty::size_changed(fd);
                    if !unsent.is_empty() {
                        program.write(unsent);
                    }
                }
            }
            let mut session = Session::new(id, v.name, v.size, program);
            (session.active_ms, session.used_ms, session.seen_ms, session.notified_ms) = (v.active_ms, v.used_ms, v.seen_ms, v.notified_ms);
            (session.bell, session.parent, session.folded, session.cwd) = (v.bell, v.parent.map(SessionId), v.folded, v.cwd);
            session.look_at_tail();
            self.sessions.push(session);
        }
        self.tidy_tree();
    }
}
