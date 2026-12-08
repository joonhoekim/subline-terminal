//! The sessions: started, sized, moved, cleared, ended, and given another program.

use std::{
    io,
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
};

use alacritty_terminal::{
    Term,
    event_loop::Msg,
    grid::Dimensions,
    sync::FairMutex,
    term::{Config, test::TermSize},
};
use subline_terminal_proto::{Notice, Size};

use super::Daemon;
use crate::{
    answers, dump,
    event_loop::{EventLoop, EventLoopSender, State as LoopState},
    ids::{ClientId, SessionId, Source},
    pictures::Pictures,
    pty,
    session::{Ev, Message, Proxy, Reader, Session, alt_screen, feed, scrolled, window_size},
    sync::locked,
    tap, text,
};

const HISTORY: usize = 10_000;

impl Daemon {
    /// A terminal whose events come with `source` ([`Session::source`]).
    pub(super) fn term(&self, source: Source, size: Size) -> Arc<FairMutex<Term<Proxy>>> {
        let proxy = Proxy { source, events: self.events.clone() };
        let config = Config { scrolling_history: HISTORY, kitty_keyboard: true, ..Config::default() };
        Arc::new(FairMutex::new(Term::new(config, &TermSize::new(size.cols as usize, size.rows as usize), proxy)))
    }

    /// Starts reading the PTY into the session's terminal, its events coming with `source`.
    pub(super) fn read(
        &self,
        source: Source,
        term: &Arc<FairMutex<Term<Proxy>>>,
        tap: &Arc<Mutex<tap::Tap>>,
        pictures: &Arc<Mutex<Pictures>>,
        mut pty: pty::Pty,
    ) -> io::Result<(EventLoopSender, JoinHandle<(Reader, LoopState)>)> {
        let proxy = Proxy { source, events: self.events.clone() };
        let events = self.events.clone();
        pty.found_to(move |found| drop(events.send(Message::Event(source, Ev::Found(found)))));
        let (tap, pictures, events) = (tap.clone(), pictures.clone(), self.events.clone());
        let parsed = Box::new(move |bytes: &[u8], held| locked(&tap).parsed(bytes, held));
        let graphics = Box::new(move |term: &mut Term<Proxy>, body: &[u8]| {
            if let Some(answer) = locked(&pictures).command(term, body) {
                let _ = events.send(Message::Event(source, Ev::Answer(answer)));
            }
        });
        let reader = EventLoop::new(term.clone(), proxy, pty, parsed, graphics)?;
        let sender = reader.channel();
        Ok((sender, reader.spawn()))
    }

    pub(super) fn spawn(
        &mut self,
        name: String,
        size: Size,
        cwd: Option<std::path::PathBuf>,
        env: Option<&[(std::ffi::OsString, std::ffi::OsString)]>,
        program: Option<&[String]>,
    ) -> io::Result<SessionId> {
        let id = SessionId(self.next);
        let pty = pty::Pty::spawn(window_size(size), cwd.as_deref(), &name, id.0, env, program)?;
        self.next += 1;
        let (pid, fd) = (pty.pid(), pty.fd());
        let term = self.term(Source::of(id), size);
        let mut session = Session::new(id, name, term, size, pid, fd);
        let (sender, reader) = self.read(Source::of(id), &session.term, &session.tap, &session.pictures, pty)?;
        (session.pty, session.reader) = (Some(sender), Some(reader));
        self.sessions.push(session);
        Ok(id)
    }

    /// Session `id` takes `size`, and its program is told in band if it asked to be (2048).
    pub(super) fn resize(&mut self, id: SessionId, size: Size) {
        let answers = self.answers(id);
        if let Some(s) = self.session_mut(id)
            && s.resize(size)
            && s.kept.resize
            && answers
        {
            s.send(Msg::Input(answers::resized(size).into_bytes().into()));
        }
    }

    /// Session `id` taken to just before session `before` in the list, or to its end. False
    /// when either is not there.
    pub(super) fn move_session(&mut self, id: SessionId, before: Option<SessionId>) -> bool {
        let Some(from) = self.sessions.iter().position(|s| s.id == id) else { return false };
        if before.is_some_and(|b| b == id || self.session(b).is_none()) {
            return false;
        }
        let session = self.sessions.remove(from);
        let to = before.and_then(|b| self.sessions.iter().position(|s| s.id == b)).unwrap_or(self.sessions.len());
        self.sessions.insert(to, session);
        true
    }

    /// The history goes; outside a full-screen program the rows above the newest prompt (the
    /// shell in front) or the cursor's row go first, so that line ends up at the top.
    pub(super) fn clear_history(&mut self, id: SessionId) {
        let Some(s) = self.session_mut(id) else { return };
        let front = s.ended.is_none() && pty::in_front(s.fd, s.pid);
        let mut term = s.term.lock();
        if !alt_screen(&term) {
            let cursor = term.grid().cursor.point.line.0;
            let rows = term.grid().screen_lines() as i32;
            let prompt = front.then(|| text::prompts(&term, text::Lines::Rows).first().map(|&up| rows - 1 - up as i32)).flatten();
            let top = prompt.filter(|row| (0..=cursor).contains(row)).unwrap_or(cursor);
            if top > 0 {
                feed(&mut term, format!("\x1b[{top}S\x1b[{top}A").as_bytes());
            }
        }
        scrolled(&mut term, &mut s.scrolled);
        feed(&mut term, b"\x1b[3J");
        drop(term);
        let clients: Vec<ClientId> = self.clients.iter().filter(|(_, c)| c.session == Some(id)).map(|(&k, _)| k).collect();
        for client in clients {
            if let Some(c) = self.clients.get_mut(&client) {
                c.view.to_bottom();
            }
            self.show(client);
        }
    }

    /// Ends the program (the PTY hangs up when its reader goes) and forgets the session.
    pub(super) fn kill(&mut self, id: SessionId) {
        let Some(i) = self.sessions.iter().position(|s| s.id == id) else {
            return;
        };
        let mut s = self.sessions.remove(i);
        self.layouts.removed(&s.name);
        for other in self.sessions.iter_mut().filter(|o| o.beside == Some(id)) {
            other.beside = None;
        }
        s.send(Msg::Shutdown);
        if s.ended.is_none() {
            self.ending.retain(|t| !t.is_finished());
            self.ending.extend(pty::hang_up(s.pid, s.fd));
        }
        if let Some(reader) = s.reader.take() {
            thread::spawn(move || drop(reader.join()));
        }
        if s.ended.is_none() {
            self.tell_attached(id, Notice::Exited { code: None });
        }
        for c in self.clients.values_mut().filter(|c| c.session == Some(id)) {
            c.session = None;
        }
    }

    /// Session `id`'s program ended, untold, and `program` (else the shell) started in its
    /// place in `cwd` (else its folder), in `client`'s environment: the same number, name, size
    /// and what it is beside, on an empty screen. The windows showing it start over on that
    /// screen.
    pub(super) fn respawn(&mut self, client: ClientId, id: SessionId, program: Option<&[String]>, cwd: Option<std::path::PathBuf>) -> io::Result<()> {
        let env = self.clients.get(&client).and_then(|c| c.env.clone());
        let Some(s) = self.session(id) else { return Ok(()) };
        let (name, size, cwd) = (s.name.clone(), s.size, cwd.or_else(|| s.folder()));
        let pty = pty::Pty::spawn(window_size(size), cwd.as_deref(), &name, id.0, env.as_deref(), program)?;
        let source = Source(self.next);
        self.next += 1;
        let term = self.term(source, size);
        let s = self.sessions.iter_mut().find(|s| s.id == id).expect("looked up above");
        s.send(Msg::Shutdown);
        if s.ended.is_none() {
            self.ending.retain(|t| !t.is_finished());
            self.ending.extend(pty::hang_up(s.pid, s.fd));
        }
        // Let go of off this thread, as closing a PTY may wait. What the old reader still tells
        // comes with the old source and is dropped, and it parses into the old terminal, tap
        // and pictures, which no client has from now on.
        if let Some(reader) = s.reader.take() {
            thread::spawn(move || drop(reader.join()));
        }
        s.pty = None;
        (s.source, s.term, s.pid, s.fd) = (source, term, pty.pid(), pty.fd());
        (s.ended, s.scrolled, s.front_group, s.front) = (None, 0, 0, None);
        (s.status, s.progress, s.kept) = (None, None, answers::Kept::default());
        s.title.clear();
        s.pictures = Arc::new(Mutex::new(Pictures::of_cells((size.cell_width, size.cell_height))));
        let tap = locked(&s.tap).hand_over(&s.dump(&s.term.lock(), dump::For::Client));
        s.tap = Arc::new(Mutex::new(tap));
        let (term, tap, pictures) = (s.term.clone(), s.tap.clone(), s.pictures.clone());
        let started = self.read(source, &term, &tap, &pictures, pty);
        let s = self.session_mut(id).expect("looked up above");
        match started {
            Ok((sender, reader)) => (s.pty, s.reader) = (Some(sender), Some(reader)),
            Err(_) => s.ended = Some(None),
        }
        let shown: Vec<ClientId> = self.clients.iter().filter(|(_, c)| c.session == Some(id)).map(|(&k, _)| k).collect();
        self.tell_attached(id, Notice::Attached { name });
        self.tell_attached(id, Notice::Title(String::new()));
        for client in shown {
            if let Some(c) = self.clients.get_mut(&client) {
                c.view.to_bottom();
            }
            self.show(client);
        }
        if self.session(id).is_some_and(|s| s.ended.is_some()) {
            self.tell_attached(id, Notice::Exited { code: None });
        }
        self.list_changed();
        Ok(())
    }
}
