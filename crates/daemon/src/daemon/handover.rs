//! An upgrade: the daemon becomes a newer one that takes every session over, and takes over
//! what an older one left.

use std::{
    collections::HashSet,
    os::fd::{FromRawFd, OwnedFd},
    sync::mpsc,
    thread::JoinHandle,
    time::{Duration, Instant},
};

use alacritty_terminal::{event::Event, event_loop::Msg};
use subline_terminal_proto::Notice;

use super::{Daemon, beside};
use crate::{
    answers, dump,
    ids::{ClientId, SessionId, Source, Ticket},
    layouts::KeptLayouts,
    program::{Ev, Message, Program, feed},
    pty, scan,
    session::Session,
    sync::locked,
    upgrade,
};

impl Daemon {
    /// What is to end before the upgrade asked for, when one is.
    pub(crate) fn upgrade_waits_for(&mut self) -> Option<Vec<JoinHandle<()>>> {
        self.upgrade_to.is_some().then(|| std::mem::take(&mut self.ending))
    }

    /// The upgrade asked for, ahead of the events still waiting.
    pub(crate) fn upgrade_asked(&mut self, events: &mpsc::Receiver<Message>, dirty: &mut HashSet<SessionId>) {
        if let Some((program, client)) = self.upgrade_to.take() {
            self.upgrade(&program, client, events, dirty);
        }
    }

    /// Becomes `program`, which takes every session over; tells `client` if it could not.
    fn upgrade(&mut self, program: &std::path::Path, client: ClientId, events: &mpsc::Receiver<Message>, dirty: &mut HashSet<SessionId>) {
        self.stop_readers();
        self.take_in_what_is_owed(events, dirty);
        let err = upgrade::exec(program, self.saved(), self.listener);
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
            self.tell_attached(id, Notice::Exited { code: None });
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
    fn saved(&mut self) -> upgrade::Saved {
        let sessions = self.sessions.iter_mut().map(|s| {
            let unsent = s.program.unsent().to_vec();
            let (pid, fd) = s.program.process().unwrap_or((-1, -1));
            let program = &s.program;
            upgrade::SavedSession {
                id: s.id.0,
                name: s.name.clone(),
                title: program.title.clone(),
                size: s.size,
                ended: program.ended(),
                active_ms: s.active_ms,
                pid,
                fd,
                dump: program.dump(&program.term.lock(), dump::For::Daemon),
                used_ms: s.used_ms,
                seen_ms: s.seen_ms,
                bell: s.bell,
                status: program.status.clone(),
                pictures: Some(upgrade::SavedPictures::of(&locked(&program.pictures))),
                unsent,
                beside: s.beside.map(|of| of.0),
            }
        });
        upgrade::Saved { next: self.next, sessions: sessions.collect(), layouts: self.layouts.saved(), tickets: self.waiting.last_ticket().0 }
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
    pub(crate) fn resume(&mut self, saved: upgrade::Saved) {
        self.next = saved.next;
        self.layouts = KeptLayouts::from_saved(saved.layouts);
        self.waiting = beside::Waiting::after(Ticket(saved.tickets));
        for v in saved.sessions {
            let id = SessionId(v.id);
            // One that ran is ended, how unknown, unless its PTY is read again below.
            let mut program = Program::ended_with(Source::of(id), v.size, &self.events, v.ended.flatten());
            feed(&mut program.term.lock(), &v.dump);
            program.kept = answers::Kept::in_dump(&v.dump);
            if let Some(pictures) = v.pictures {
                let mut kept = locked(&program.pictures);
                let cell = kept.cell;
                *kept = pictures.restored();
                kept.cell = cell;
            }
            (program.title, program.status) = (v.title, v.status);
            if v.ended.is_none() && v.fd >= 0 {
                // Safety: the fd was kept open across the exec for this session alone.
                let master = unsafe { OwnedFd::from_raw_fd(v.fd) };
                // Reaped by the older self, which did not say so: the fd is let go.
                if !pty::reaped(v.pid) && pty::Pty::adopt(master, v.pid).and_then(|pty| program.read(pty, &self.events)).is_ok() {
                    // A full-screen program draws again: the dump is not all it set.
                    pty::size_changed(v.fd);
                    if !v.unsent.is_empty() {
                        program.write(v.unsent);
                    }
                }
            }
            let mut session = Session::new(id, v.name, v.size, program);
            (session.active_ms, session.used_ms, session.seen_ms) = (v.active_ms, v.used_ms, v.seen_ms);
            (session.bell, session.beside) = (v.bell, v.beside.map(SessionId));
            session.look_at_tail();
            self.sessions.push(session);
        }
    }
}
