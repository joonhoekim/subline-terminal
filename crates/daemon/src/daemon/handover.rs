//! An upgrade: the daemon becomes a newer one that takes every session over, and takes over
//! what an older one left.

use std::{
    collections::{HashMap, HashSet},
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
    pty, scan,
    session::{Ev, Message, Session, feed},
    sync::locked,
    upgrade,
};

impl Daemon {
    /// What is to end before the upgrade asked for, when one is.
    #[cfg(unix)]
    pub(crate) fn upgrade_waits_for(&mut self) -> Option<Vec<JoinHandle<()>>> {
        self.upgrade_to.is_some().then(|| std::mem::take(&mut self.ending))
    }

    /// The upgrade asked for, ahead of the events still waiting.
    #[cfg(unix)]
    pub(crate) fn upgrade_asked(&mut self, events: &mpsc::Receiver<Message>, dirty: &mut HashSet<SessionId>) {
        if let Some((program, client)) = self.upgrade_to.take() {
            self.upgrade(&program, client, events, dirty);
        }
    }

    /// Becomes `program`, which takes every session over; tells `client` if it could not.
    #[cfg(unix)]
    fn upgrade(&mut self, program: &std::path::Path, client: ClientId, events: &mpsc::Receiver<Message>, dirty: &mut HashSet<SessionId>) {
        let mut stopped = Vec::new();
        // All told first: each may read on a little for the rest of an escape.
        for s in &self.sessions {
            s.send(Msg::Shutdown);
        }
        for s in &mut self.sessions {
            if let Some(reader) = s.reader.take() {
                // The reader owns the PTY: kept, not dropped, so its fd stays open.
                stopped.push((s.id, reader.join()));
            }
        }
        // What they told as they stopped (a title, a notification) is in what goes over.
        // Of a backlog too long to take in, the programs' ends (they were reaped, and tell no more)
        // and their questions (they wait for the answers).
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
        // Typed or answered, and not taken by the program yet.
        let mut unsent: HashMap<SessionId, Vec<u8>> = HashMap::new();
        for (id, stopped) in &mut stopped {
            if let Ok((reader, state)) = stopped {
                unsent.insert(*id, reader.unsent(state));
            }
        }
        let saved = upgrade::Saved {
            next: self.next,
            sessions: self
                .sessions
                .iter()
                .map(|s| upgrade::SavedSession {
                    id: s.id.0,
                    name: s.name.clone(),
                    title: s.title.clone(),
                    size: s.size,
                    ended: s.ended,
                    active_ms: s.active_ms,
                    pid: if s.ended.is_none() { s.pid } else { -1 },
                    fd: if s.ended.is_none() { s.fd } else { -1 },
                    dump: s.dump(&s.term.lock(), dump::For::Daemon),
                    used_ms: s.used_ms,
                    seen_ms: s.seen_ms,
                    bell: s.bell,
                    status: s.status.clone(),
                    pictures: Some(upgrade::SavedPictures::of(&locked(&s.pictures))),
                    unsent: unsent.get(&s.id).cloned().unwrap_or_default(),
                    beside: s.beside.map(|of| of.0),
                })
                .collect(),
            layouts: self.layouts.saved(),
            tickets: self.waiting.last_ticket().0,
        };
        let err = upgrade::exec(program, saved, self.listener);
        // Still here: read the PTYs again, through fds of their own.
        let mut revived = Vec::new();
        for (id, stopped) in stopped {
            let Some(s) = self.sessions.iter_mut().find(|s| s.id == id && s.ended.is_none()) else { continue };
            // Safety: dup of an fd this process holds open.
            let fd = unsafe { libc::dup(s.fd) };
            if fd < 0 {
                // Kept open: closed, the program would be hung up on.
                std::mem::forget(stopped);
                continue;
            }
            drop(stopped);
            // Safety: the fd was just made by dup.
            let Ok(pty) = pty::Pty::adopt(unsafe { OwnedFd::from_raw_fd(fd) }, s.pid) else { continue };
            s.fd = pty.fd();
            revived.push((s.id, s.source, s.term.clone(), s.tap.clone(), s.pictures.clone(), pty));
        }
        for (id, source, term, tap, pictures, pty) in revived {
            if let Ok((sender, reader)) = self.read(source, &term, &tap, &pictures, pty)
                && let Some(s) = self.session_mut(id)
            {
                s.pty = Some(sender);
                s.reader = Some(reader);
                if let Some(bytes) = unsent.remove(&id).filter(|bytes| !bytes.is_empty()) {
                    s.send(Msg::Input(bytes.into()));
                }
            }
        }
        self.reply(client, Notice::Error(format!("could not become {}: {err}", program.display())));
    }

    /// The sessions an older self left.
    #[cfg(unix)]
    pub(crate) fn resume(&mut self, saved: upgrade::Saved) {
        self.next = saved.next;
        self.layouts = KeptLayouts::from_saved(saved.layouts);
        self.waiting = beside::Waiting::after(Ticket(saved.tickets));
        for v in saved.sessions {
            let id = SessionId(v.id);
            let term = self.term(Source::of(id), v.size);
            feed(&mut term.lock(), &v.dump);
            let kept = answers::Kept::in_dump(&v.dump);
            let pictures = v.pictures.map(upgrade::SavedPictures::restored).unwrap_or_default();
            let mut session = Session::new(id, v.name, term, v.size, v.pid, v.fd);
            let cell = std::mem::replace(&mut *locked(&session.pictures), pictures).cell;
            locked(&session.pictures).cell = cell;
            session.kept = kept;
            (session.title, session.ended, session.active_ms) = (v.title, v.ended, v.active_ms);
            (session.used_ms, session.seen_ms, session.bell) = (v.used_ms, v.seen_ms, v.bell);
            (session.status, session.beside) = (v.status, v.beside.map(SessionId));
            session.look_at_tail();
            if v.fd >= 0 && v.ended.is_none() && pty::reaped(v.pid) {
                session.ended = Some(None);
                // Safety: the fd was kept open across the exec for this session alone.
                drop(unsafe { OwnedFd::from_raw_fd(v.fd) });
            } else if v.fd >= 0 && v.ended.is_none() {
                // Safety: the fd was kept open across the exec for this session alone.
                let pty = pty::Pty::adopt(unsafe { OwnedFd::from_raw_fd(v.fd) }, v.pid);
                match pty.and_then(|pty| self.read(Source::of(id), &session.term, &session.tap, &session.pictures, pty)) {
                    Ok((sender, reader)) => {
                        session.pty = Some(sender);
                        session.reader = Some(reader);
                        // A full-screen program draws again: the dump is not all it set.
                        pty::size_changed(v.fd);
                        if !v.unsent.is_empty() {
                            session.send(Msg::Input(v.unsent.into()));
                        }
                    }
                    Err(_) => session.ended = Some(None),
                }
            }
            self.sessions.push(session);
        }
    }
}
