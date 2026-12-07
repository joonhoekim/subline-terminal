//! The sessions and the clients, and what a client's requests and a session's events do to them.

mod beside;
mod requests;

#[cfg(unix)]
use std::os::fd::{FromRawFd, OwnedFd, RawFd};
#[cfg(unix)]
use std::time::{Duration, Instant};
use std::{
    collections::{HashMap, HashSet},
    io,
    sync::{Arc, Mutex, mpsc},
    thread::{self, JoinHandle},
};

use alacritty_terminal::{
    Term,
    event::Event,
    event_loop::Msg,
    grid::Dimensions,
    sync::FairMutex,
    term::{Config, TermMode, test::TermSize},
};
use subline_terminal_proto::{self as proto, Notice, SessionInfo, Size};

#[cfg(unix)]
use crate::upgrade;
use crate::{
    asks, bytes,
    event_loop::{EventLoop, EventLoopSender, State as LoopState},
    layouts::KeptLayouts,
    lines, notes,
    pictures::Pictures,
    pty, screen,
    server::locked,
    session::{self, Ev, Events, Proxy, Reader, Session, alt_screen, feed, now_ms, scrolled, window_size},
};

const HISTORY: usize = 10_000;
/// A joined line is shown this many cells wide at most.
const WIDEST: usize = 2000;

struct Client {
    out: mpsc::Sender<Notice>,
    session: Option<u64>,
    offset: usize,
    above: usize,
    /// The session's lines scrolled away when this client was last shown it, to keep a view
    /// back in the history still; none when it just asked for a place.
    seen_scrolled: Option<u64>,
    /// Shown with wrapped lines joined back; then the row (up from the bottom) the lowest line
    /// shown starts on, to keep a view back in the history still.
    unwrapped: bool,
    anchor: Option<usize>,
    /// The environment the client told, for the sessions it starts.
    env: Option<Vec<(std::ffi::OsString, std::ffi::OsString)>>,
    /// The size it last asked for.
    size: Option<Size>,
    /// It is sent the sessions whenever they change.
    subscribed: bool,
    /// Its window has the keys.
    focused: bool,
    /// It draws its session as bytes in a terminal of its own.
    bytes: bool,
    /// Milliseconds since the Unix epoch it last typed into its session or was given the keys.
    used_ms: u64,
}

pub(crate) struct Daemon {
    sessions: Vec<Session>,
    clients: HashMap<u64, Client>,
    next: u64,
    events: Events,
    #[cfg(unix)]
    listener: RawFd,
    /// The program file as it was when this daemon started, for clients to tell an older one.
    build: String,
    /// When the sessions were last sent to the subscribers, milliseconds since the Unix epoch.
    pushed_ms: u64,
    /// A session's last lines changed since: the sessions are to be sent again.
    stale: bool,
    /// The install to become, and the client that asked: done where the events are read, so
    /// that what the readers tell as they stop is taken in before.
    #[cfg(unix)]
    upgrade_to: Option<(std::path::PathBuf, u64)>,
    /// The programs of sessions ended, being waited out.
    ending: Vec<JoinHandle<()>>,
    /// The layouts of windows that closed.
    layouts: KeptLayouts,
    /// The sessions asked to be shown beside another, until the window told answers.
    waiting: beside::Waiting,
}

impl Daemon {
    pub(crate) fn new(events: Events, #[cfg(unix)] listener: RawFd, build: String) -> Self {
        Self {
            sessions: Vec::new(),
            clients: HashMap::new(),
            next: 1,
            events,
            #[cfg(unix)]
            listener,
            build,
            pushed_ms: 0,
            stale: false,
            #[cfg(unix)]
            upgrade_to: None,
            ending: Vec::new(),
            layouts: KeptLayouts::default(),
            waiting: beside::Waiting::default(),
        }
    }

    /// A client connected, whose notices go to `out`.
    pub(crate) fn connect(&mut self, client: u64, out: mpsc::Sender<Notice>) {
        let c = Client {
            out,
            session: None,
            offset: 0,
            above: 0,
            seen_scrolled: None,
            unwrapped: false,
            anchor: None,
            env: None,
            size: None,
            subscribed: false,
            focused: false,
            bytes: false,
            used_ms: 0,
        };
        self.clients.insert(client, c);
    }

    pub(crate) fn disconnect(&mut self, client: u64) {
        self.unanswered(client);
        self.leave(client);
        self.clients.remove(&client);
        self.list_changed();
    }

    /// The clients showing the sessions in `changed` are sent their screens.
    pub(crate) fn show_changed(&mut self, changed: &HashSet<u64>) {
        let shown: Vec<u64> = self.clients.iter().filter(|(_, c)| c.session.is_some_and(|s| changed.contains(&s))).map(|(id, _)| *id).collect();
        for client in shown {
            self.show(client);
        }
        for s in self.sessions.iter_mut().filter(|s| changed.contains(&s.id)) {
            self.stale |= s.look_at_tail() && s.said.is_none();
        }
    }

    /// The sessions sent again when their last lines changed since, a second after they were
    /// last sent at the soonest (output that goes on changes them with every line): how long
    /// until then, when that is not yet.
    pub(crate) fn list_due(&mut self) -> Option<std::time::Duration> {
        const APART: u64 = 1000;
        if !self.stale {
            return None;
        }
        let since = now_ms().saturating_sub(self.pushed_ms);
        if since < APART {
            return Some(std::time::Duration::from_millis(APART - since));
        }
        self.list_changed();
        None
    }

    fn session(&self, id: u64) -> Option<&Session> {
        self.sessions.iter().find(|s| s.id == id)
    }

    fn session_mut(&mut self, id: u64) -> Option<&mut Session> {
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    fn named(&self, name: &str) -> Option<&Session> {
        self.sessions.iter().find(|s| s.name == name)
    }

    fn by_name(&self, name: &str) -> Option<u64> {
        self.named(name).map(|s| s.id)
    }

    fn attached(&self, id: u64) -> u32 {
        self.clients.values().filter(|c| c.session == Some(id)).count() as u32
    }

    fn list(&self) -> Vec<SessionInfo> {
        self.sessions.iter().map(|s| s.info(self.attached(s.id))).collect()
    }

    /// `wanted` if free and not empty, else the first free number.
    fn free_name(&self, wanted: Option<&str>) -> String {
        if let Some(name) = wanted.map(str::trim).filter(|n| !n.is_empty())
            && self.by_name(name).is_none()
        {
            return name.to_owned();
        }
        let base = wanted.map(str::trim).filter(|n| !n.is_empty());
        (1..)
            .map(|n| match base {
                Some(b) => format!("{b}-{n}"),
                None => n.to_string(),
            })
            .find(|n| self.by_name(n).is_none())
            .expect("a free name")
    }

    /// A terminal whose events come with `source` ([`Session::source`]).
    fn term(&self, source: u64, size: Size) -> Arc<FairMutex<Term<Proxy>>> {
        let proxy = Proxy { session: source, events: self.events.clone() };
        let config = Config { scrolling_history: HISTORY, kitty_keyboard: true, ..Config::default() };
        Arc::new(FairMutex::new(Term::new(config, &TermSize::new(size.cols as usize, size.rows as usize), proxy)))
    }

    /// Starts reading the PTY into the session's terminal, its events coming with `source`.
    fn read(
        &self,
        source: u64,
        term: &Arc<FairMutex<Term<Proxy>>>,
        tap: &Arc<Mutex<bytes::Tap>>,
        pictures: &Arc<Mutex<Pictures>>,
        mut pty: pty::Pty,
    ) -> io::Result<(EventLoopSender, JoinHandle<(Reader, LoopState)>)> {
        let proxy = Proxy { session: source, events: self.events.clone() };
        let events = self.events.clone();
        pty.found_to(move |found| drop(events.send((source, Ev::Found(found)))));
        let (tap, pictures, events) = (tap.clone(), pictures.clone(), self.events.clone());
        let parsed = Box::new(move |bytes: &[u8], held| locked(&tap).parsed(bytes, held));
        let graphics = Box::new(move |term: &mut Term<Proxy>, body: &[u8]| {
            if let Some(answer) = locked(&pictures).command(term, body) {
                let _ = events.send((source, Ev::Answer(answer)));
            }
        });
        let reader = EventLoop::new(term.clone(), proxy, pty, parsed, graphics)?;
        let sender = reader.channel();
        Ok((sender, reader.spawn()))
    }

    fn spawn(
        &mut self,
        name: String,
        size: Size,
        cwd: Option<std::path::PathBuf>,
        env: Option<&[(std::ffi::OsString, std::ffi::OsString)]>,
        program: Option<&[String]>,
    ) -> io::Result<u64> {
        let id = self.next;
        let pty = pty::Pty::spawn(window_size(size), cwd.as_deref(), &name, id, env, program)?;
        self.next += 1;
        let (pid, fd) = (pty.pid(), pty.fd());
        let term = self.term(id, size);
        let mut session = Session::new(id, name, term, size, pid, fd);
        let (sender, reader) = self.read(id, &session.term, &session.tap, &session.pictures, pty)?;
        (session.pty, session.reader) = (Some(sender), Some(reader));
        self.sessions.push(session);
        Ok(id)
    }

    /// What is to end before the upgrade asked for, when one is.
    #[cfg(unix)]
    pub(crate) fn upgrade_waits_for(&mut self) -> Option<Vec<JoinHandle<()>>> {
        self.upgrade_to.is_some().then(|| std::mem::take(&mut self.ending))
    }

    /// The upgrade asked for, ahead of the events still waiting.
    #[cfg(unix)]
    pub(crate) fn upgrade_asked(&mut self, events: &mpsc::Receiver<(u64, Ev)>, dirty: &mut HashSet<u64>) {
        if let Some((program, client)) = self.upgrade_to.take() {
            self.upgrade(&program, client, events, dirty);
        }
    }

    /// Becomes `program`, which takes every session over; tells `client` if it could not.
    #[cfg(unix)]
    fn upgrade(&mut self, program: &std::path::Path, client: u64, events: &mpsc::Receiver<(u64, Ev)>, dirty: &mut HashSet<u64>) {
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
        for (id, event) in events.try_iter() {
            let owed = matches!(
                event,
                Ev::Term(Event::ChildExit(_) | Event::PtyWrite(_) | Event::ColorRequest(..) | Event::TextAreaSizeRequest(_))
                    | Ev::Answer(_)
                    | Ev::Found(notes::Found::Ask(_))
            );
            if owed || Instant::now() < by {
                self.event(id, event, dirty);
            }
        }
        // Typed or answered, and not taken by the program yet.
        let mut unsent = Vec::new();
        for (id, stopped) in &mut stopped {
            if let Ok((reader, state)) = stopped {
                unsent.push((*id, reader.unsent(state)));
            }
        }
        unsent.retain(|(_, bytes)| !bytes.is_empty());
        let saved = upgrade::Saved {
            next: self.next,
            sessions: self
                .sessions
                .iter()
                .map(|s| upgrade::SavedSession {
                    id: s.id,
                    name: s.name.clone(),
                    title: s.title.clone(),
                    size: s.size,
                    ended: s.ended,
                    active_ms: s.active_ms,
                    pid: if s.ended.is_none() { s.pid } else { -1 },
                    fd: if s.ended.is_none() { s.fd } else { -1 },
                    dump: s.dump(&s.term.lock(), false),
                })
                .collect(),
            extras: self.sessions.iter().map(|s| upgrade::SavedExtra { id: s.id, used_ms: s.used_ms, seen_ms: s.seen_ms, bell: s.bell }).collect(),
            statuses: self
                .sessions
                .iter()
                .filter_map(|s| s.status.as_ref().map(|(status, group)| upgrade::SavedStatus { id: s.id, status: status.clone(), group: *group }))
                .collect(),
            pictures: self.sessions.iter().map(|s| upgrade::SavedPictures::of(s.id, &locked(&s.pictures))).collect(),
            unsent,
            layouts: self.layouts.saved(),
            beside: self.sessions.iter().filter_map(|s| Some((s.id, s.beside?))).collect(),
            tickets: self.waiting.last_ticket(),
        };
        let err = upgrade::exec(program, &saved, self.listener);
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
                if let Some((_, bytes)) = saved.unsent.iter().find(|(u, _)| *u == id) {
                    s.send(Msg::Input(bytes.clone().into()));
                }
            }
        }
        self.reply(client, Notice::Error(format!("could not become {}: {err}", program.display())));
    }

    /// The sessions an older self left.
    #[cfg(unix)]
    pub(crate) fn resume(&mut self, mut saved: upgrade::Saved) {
        self.next = saved.next;
        self.layouts = KeptLayouts::from_saved(std::mem::take(&mut saved.layouts));
        self.waiting = beside::Waiting::after(saved.tickets);
        for v in saved.sessions {
            let extra = saved.extras.iter().find(|e| e.id == v.id).cloned();
            let term = self.term(v.id, v.size);
            feed(&mut term.lock(), &v.dump);
            let kept = asks::Kept::in_dump(&v.dump);
            let pictures = saved.pictures.iter().position(|p| p.id == v.id).map(|i| saved.pictures.swap_remove(i).restored()).unwrap_or_default();
            let mut session = Session::new(v.id, v.name, term, v.size, v.pid, v.fd);
            let cell = std::mem::replace(&mut *locked(&session.pictures), pictures).cell;
            locked(&session.pictures).cell = cell;
            session.kept = kept;
            (session.title, session.ended, session.active_ms) = (v.title, v.ended, v.active_ms);
            session.used_ms = extra.as_ref().map_or(v.active_ms, |e| e.used_ms);
            session.seen_ms = extra.as_ref().map_or(v.active_ms, |e| e.seen_ms);
            session.bell = extra.as_ref().is_some_and(|e| e.bell);
            session.status = saved.statuses.iter().find(|a| a.id == v.id).map(|a| (a.status.clone(), a.group));
            session.beside = saved.beside.iter().find(|(id, _)| *id == v.id).map(|(_, of)| *of);
            session.look_at_tail();
            if v.fd >= 0 && v.ended.is_none() && pty::reaped(v.pid) {
                session.ended = Some(None);
                // Safety: the fd was kept open across the exec for this session alone.
                drop(unsafe { OwnedFd::from_raw_fd(v.fd) });
            } else if v.fd >= 0 && v.ended.is_none() {
                // Safety: the fd was kept open across the exec for this session alone.
                let pty = pty::Pty::adopt(unsafe { OwnedFd::from_raw_fd(v.fd) }, v.pid);
                match pty.and_then(|pty| self.read(v.id, &session.term, &session.tap, &session.pictures, pty)) {
                    Ok((sender, reader)) => {
                        session.pty = Some(sender);
                        session.reader = Some(reader);
                        // A full-screen program draws again: the dump is not all it set.
                        pty::size_changed(v.fd);
                        if let Some(i) = saved.unsent.iter().position(|(id, _)| *id == v.id) {
                            session.send(Msg::Input(saved.unsent.swap_remove(i).1.into()));
                        }
                    }
                    Err(_) => session.ended = Some(None),
                }
            }
            self.sessions.push(session);
        }
    }

    /// Sends the client the screen it looks at.
    fn show(&mut self, client: u64) {
        let Some(c) = self.clients.get(&client).filter(|c| !c.bytes) else {
            return;
        };
        let Some(s) = c.session.and_then(|id| self.sessions.iter_mut().find(|s| s.id == id)) else {
            return;
        };
        s.seen_ms = now_ms();
        let mut term = s.term.lock();
        let pictures = locked(&s.pictures);
        let scrolled = scrolled(&mut term, &mut s.scrolled);
        let moved = c.seen_scrolled.map_or(0, |seen| scrolled.saturating_sub(seen) as usize);
        let (mut screen, anchor) = if c.unwrapped && !alt_screen(&term) {
            let lines = screen::logical(&term);
            let rows = term.grid().screen_lines();
            let up = |l: alacritty_terminal::index::Line| (rows as i32 - 1 - l.0) as usize;
            let offset = match c.anchor.filter(|_| c.offset > 0) {
                Some(a) => lines.iter().filter(|(start, _)| up(*start) < a + moved).count(),
                None => c.offset,
            };
            let screen = screen::unwrapped(&term, &lines, offset, c.above, WIDEST, &pictures);
            let anchor = (screen.offset > 0).then(|| up(lines[lines.len() - 1 - screen.offset].0));
            (screen, anchor)
        } else {
            let offset = if c.offset > 0 { c.offset + moved } else { 0 };
            (screen::snapshot(&term, offset, c.above, &pictures), None)
        };
        screen.scrolled = if moved > 0 { screen.offset.saturating_sub(c.offset) } else { 0 };
        screen.modes.sgr_pixels = s.kept.pixels;
        drop((pictures, term));
        let c = self.clients.get_mut(&client).expect("looked up above");
        c.anchor = anchor;
        c.offset = screen.offset;
        c.seen_scrolled = Some(scrolled);
        let _ = c.out.send(Notice::Screen(screen));
    }

    /// Whether the client counts in joined lines (it unwrapped them, outside a full-screen
    /// program).
    fn joined(&self, client: u64) -> bool {
        let Some(c) = self.clients.get(&client).filter(|c| c.unwrapped) else { return false };
        c.session.and_then(|id| self.session(id)).is_some_and(|s| !alt_screen(&s.term.lock()))
    }

    /// To the clients showing session `id`; of those drawing it as bytes, only what the bytes
    /// do not tell.
    fn tell_attached(&self, id: u64, notice: Notice) {
        let told = !matches!(notice, Notice::Attached { .. } | Notice::Exited { .. });
        for c in self.clients.values().filter(|c| c.session == Some(id) && !(c.bytes && told)) {
            let _ = c.out.send(notice.clone());
        }
    }

    /// To the window that owns the session, else to every window showing it; nowhere when a
    /// client drawing it as bytes owns it (its terminal had the bytes).
    fn tell_owner(&self, id: u64, notice: Notice) {
        let owner = self.session(id).and_then(|s| s.owner);
        match owner.and_then(|o| self.clients.get(&o)).filter(|c| c.session == Some(id)) {
            Some(c) if c.bytes => {}
            Some(c) => drop(c.out.send(notice)),
            None => self.tell_attached(id, notice),
        }
    }

    /// Whether this daemon answers the program's questions for session `id`: not while a
    /// client drawing it as bytes owns it, whose terminal answers them itself.
    fn answers(&self, id: u64) -> bool {
        let owner = self.session(id).and_then(|s| s.owner);
        !owner.and_then(|o| self.clients.get(&o)).is_some_and(|c| c.bytes && c.session == Some(id))
    }

    /// Session `id` takes `size`, and its program is told in band if it asked to be (2048).
    fn resize(&mut self, id: u64, size: Size) {
        let answers = self.answers(id);
        if let Some(s) = self.session_mut(id)
            && s.resize(size)
            && s.kept.resize
            && answers
        {
            s.send(Msg::Input(asks::resized(size).into_bytes().into()));
        }
    }

    /// Session `id` taken to just before session `before` in the list, or to its end. False
    /// when either is not there.
    fn move_session(&mut self, id: u64, before: Option<u64>) -> bool {
        let Some(from) = self.sessions.iter().position(|s| s.id == id) else { return false };
        if before.is_some_and(|b| b == id || self.session(b).is_none()) {
            return false;
        }
        let session = self.sessions.remove(from);
        let to = before.and_then(|b| self.sessions.iter().position(|s| s.id == b)).unwrap_or(self.sessions.len());
        self.sessions.insert(to, session);
        true
    }

    /// The sessions to the clients that subscribed.
    fn list_changed(&mut self) {
        self.pushed_ms = now_ms();
        self.stale = false;
        let list = self.list();
        for c in self.clients.values().filter(|c| c.subscribed) {
            let _ = c.out.send(Notice::Sessions(list.clone()));
        }
    }

    /// `client` used session `id`: it owns it, and the session takes its size.
    fn own(&mut self, client: u64, id: u64) {
        let size = self.clients.get(&client).and_then(|c| c.size);
        let mut seen = false;
        if let Some(s) = self.session_mut(id) {
            s.used_ms = now_ms();
            s.owner = Some(client);
            seen = s.seen_what_it_said();
        }
        if seen {
            self.list_changed();
        }
        if let Some(size) = size {
            self.resize(id, size);
        }
        self.show_others(client, id);
    }

    /// `client` no longer shows its session: another window showing it owns it, at its size.
    fn leave(&mut self, client: u64) {
        let Some(id) = self.clients.get(&client).and_then(|c| c.session) else { return };
        if let Some(s) = self.session_mut(id) {
            locked(&s.tap).leave(client);
        }
        let other = self.clients.iter().find(|(k, c)| **k != client && c.session == Some(id)).map(|(k, c)| (*k, c.size));
        let mut size = None;
        if let Some(s) = self.session_mut(id) {
            s.used_ms = now_ms();
            if s.owner == Some(client) {
                s.owner = other.map(|(k, _)| k);
                size = other.and_then(|(_, size)| size);
            }
        }
        if let Some(size) = size {
            self.resize(id, size);
        }
        self.refocus(id, Some(client));
        self.show_others(client, id);
    }

    /// Session `id` has the keys while a client showing it (but `leaving`) has them: its
    /// program hears when that changes, if it asked to (mode 1004).
    fn refocus(&mut self, id: u64, leaving: Option<u64>) {
        let focused = self.clients.iter().any(|(k, c)| Some(*k) != leaving && c.session == Some(id) && c.focused);
        let Some(s) = self.session_mut(id).filter(|s| s.focused != focused) else { return };
        s.focused = focused;
        if s.ended.is_none() && s.term.lock().mode().contains(TermMode::FOCUS_IN_OUT) {
            let report: &[u8] = if focused { b"\x1b[I" } else { b"\x1b[O" };
            s.send(Msg::Input(report.to_vec().into()));
        }
    }

    /// The other windows showing session `id` see its new size even when nothing redraws.
    fn show_others(&mut self, client: u64, id: u64) {
        let others: Vec<u64> = self.clients.iter().filter(|(k, c)| **k != client && c.session == Some(id)).map(|(k, _)| *k).collect();
        for k in others {
            self.show(k);
        }
    }

    /// The client shows session `id` from now on; drawing it as `bytes`, all of it as it is
    /// now and then its output.
    fn attach(&mut self, client: u64, id: u64, size: Size, bytes: bool) {
        if self.session(id).is_none() {
            return;
        }
        self.leave(client);
        let Some(c) = self.clients.get_mut(&client) else { return };
        (c.size, c.bytes, c.session, c.offset) = (Some(size), bytes, None, 0);
        self.own(client, id);
        let (Some(s), Some(c)) = (self.sessions.iter_mut().find(|s| s.id == id), self.clients.get_mut(&client)) else { return };
        s.bell = false;
        c.session = Some(id);
        let _ = c.out.send(Notice::Attached { name: s.name.clone() });
        // A window's title is the session's from now: the one it showed before had another.
        if !bytes {
            let _ = c.out.send(Notice::Title(s.title.clone()));
        }
        if bytes {
            let term = s.term.lock();
            locked(&s.tap).join(client, c.out.clone(), &s.dump(&term, true));
        }
        if let Some(code) = s.ended {
            let _ = c.out.send(Notice::Exited { code });
        }
        self.refocus(id, None);
        self.show(client);
        self.list_changed();
    }

    /// The history goes; outside a full-screen program the rows above the newest prompt (the
    /// shell in front) or the cursor's row go first, so that line ends up at the top.
    fn clear_history(&mut self, id: u64) {
        let Some(s) = self.session_mut(id) else { return };
        let front = s.ended.is_none() && pty::in_front(s.fd, s.pid);
        let mut term = s.term.lock();
        if !alt_screen(&term) {
            let cursor = term.grid().cursor.point.line.0;
            let rows = term.grid().screen_lines() as i32;
            let prompt = front.then(|| lines::prompts(&term, false).first().map(|&up| rows - 1 - up as i32)).flatten();
            let top = prompt.filter(|row| (0..=cursor).contains(row)).unwrap_or(cursor);
            if top > 0 {
                feed(&mut term, format!("\x1b[{top}S\x1b[{top}A").as_bytes());
            }
        }
        scrolled(&mut term, &mut s.scrolled);
        feed(&mut term, b"\x1b[3J");
        drop(term);
        let clients: Vec<u64> = self.clients.iter().filter(|(_, c)| c.session == Some(id)).map(|(&k, _)| k).collect();
        for client in clients {
            if let Some(c) = self.clients.get_mut(&client) {
                (c.offset, c.anchor, c.seen_scrolled) = (0, None, None);
            }
            self.show(client);
        }
    }

    /// Ends the program (the PTY hangs up when its reader goes) and forgets the session.
    fn kill(&mut self, id: u64) {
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
    fn respawn(&mut self, client: u64, id: u64, program: Option<&[String]>, cwd: Option<std::path::PathBuf>) -> io::Result<()> {
        let env = self.clients.get(&client).and_then(|c| c.env.clone());
        let Some(s) = self.session(id) else { return Ok(()) };
        let (name, size, cwd) = (s.name.clone(), s.size, cwd.or_else(|| s.folder()));
        let pty = pty::Pty::spawn(window_size(size), cwd.as_deref(), &name, id, env.as_deref(), program)?;
        let source = self.next;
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
        (s.status, s.progress, s.kept) = (None, None, asks::Kept::default());
        s.title.clear();
        s.pictures = Arc::new(Mutex::new(Pictures::of_cells((size.cell_width, size.cell_height))));
        let tap = locked(&s.tap).hand_over(&s.dump(&s.term.lock(), true));
        s.tap = Arc::new(Mutex::new(tap));
        let (term, tap, pictures) = (s.term.clone(), s.tap.clone(), s.pictures.clone());
        let started = self.read(source, &term, &tap, &pictures, pty);
        let s = self.session_mut(id).expect("looked up above");
        match started {
            Ok((sender, reader)) => (s.pty, s.reader) = (Some(sender), Some(reader)),
            Err(_) => s.ended = Some(None),
        }
        let shown: Vec<u64> = self.clients.iter().filter(|(_, c)| c.session == Some(id)).map(|(&k, _)| k).collect();
        self.tell_attached(id, Notice::Attached { name });
        self.tell_attached(id, Notice::Title(String::new()));
        for client in shown {
            if let Some(c) = self.clients.get_mut(&client) {
                (c.offset, c.anchor, c.seen_scrolled) = (0, None, None);
            }
            self.show(client);
        }
        if self.session(id).is_some_and(|s| s.ended.is_some()) {
            self.tell_attached(id, Notice::Exited { code: None });
        }
        self.list_changed();
        Ok(())
    }

    /// An event of the terminal or reader `source` ([`Session::source`]): none of a session's
    /// now (its program replaced, or it is gone) is dropped.
    pub(crate) fn event(&mut self, source: u64, event: Ev, dirty: &mut HashSet<u64>) {
        let Some(id) = self.sessions.iter().find(|s| s.source == source).map(|s| s.id) else { return };
        let attached = self.attached(id);
        let answers = self.answers(id);
        let Some(s) = self.session_mut(id) else { return };
        let event = match event {
            Ev::Term(event) => event,
            #[cfg(unix)]
            Ev::Wake => return,
            Ev::Answer(answer) => {
                if answers {
                    s.send(Msg::Input(answer.into_bytes().into()));
                }
                return;
            }
            Ev::Found(notes::Found::Notify(title, body)) => {
                s.notified_ms = now_ms();
                let name = s.name.clone();
                self.list_changed();
                if attached == 0 {
                    for c in self.clients.values().filter(|c| c.subscribed) {
                        let _ = c.out.send(Notice::Elsewhere { name: name.clone(), title: title.clone(), body: body.clone() });
                    }
                    return;
                }
                return self.tell_owner(id, Notice::Notify { title, body });
            }
            Ev::Found(notes::Found::Mode(mode, on)) => {
                s.kept.set(mode, on);
                if mode == 2048 && on && answers {
                    s.send(Msg::Input(asks::resized(s.size).into_bytes().into()));
                }
                dirty.insert(id);
                return;
            }
            Ev::Found(notes::Found::Reset) => {
                s.kept = asks::Kept::default();
                dirty.insert(id);
                return;
            }
            Ev::Found(notes::Found::Ask(ask)) => {
                if answers {
                    let text = match ask {
                        notes::Ask::Scheme => asks::scheme(s.colors.dark()),
                        notes::Ask::Version => asks::version(),
                        notes::Ask::Status => asks::status(),
                        notes::Ask::CellSize => asks::cell_size(s.size),
                        notes::Ask::Caps(names) => asks::caps(&names),
                        notes::Ask::Setting(setting) => asks::setting(&setting, &s.term.lock()),
                    };
                    s.send(Msg::Input(text.into_bytes().into()));
                }
                return;
            }
            Ev::Found(notes::Found::Progress(progress)) => {
                // The program that says it may have just come in front: looked at before, not
                // after, when what it said would go with the one that left.
                let front = s.look_in_front();
                if s.progress != progress || front {
                    s.progress = progress;
                    self.list_changed();
                }
                return;
            }
            Ev::Found(notes::Found::Ended(status, ms)) => {
                // Shorter than any window would tell of.
                if ms < 1000 {
                    return;
                }
                let command = lines::history(&s.term.lock(), false).into_iter().next().map(|c| c.text).unwrap_or_default();
                let notice = Notice::CommandEnded { name: s.name.clone(), command, status, ms };
                if attached == 0 {
                    for c in self.clients.values().filter(|c| c.subscribed) {
                        let _ = c.out.send(notice.clone());
                    }
                    return;
                }
                return self.tell_owner(id, notice);
            }
            Ev::Found(notes::Found::Told(told)) => {
                s.tell(told.state.map(|state| (state, told.note)));
                if let Some(percent) = told.progress {
                    s.progress = Some(proto::Progress { kind: proto::ProgressKind::Normal, percent });
                }
                self.list_changed();
                return;
            }
            Ev::Found(notes::Found::Cwd(path)) => {
                if s.cwd.as_ref() != Some(&path) {
                    s.cwd = Some(path);
                    self.list_changed();
                }
                return;
            }
        };
        match event {
            Event::Wakeup => {
                let was_unseen = s.active_ms > s.seen_ms;
                s.active_ms = now_ms();
                dirty.insert(id);
                let front = s.look_in_front();
                // Output newly unseen, another program in front, or a while since the list
                // went: the list again.
                if (!was_unseen && attached == 0) || front || now_ms() > self.pushed_ms + 5000 {
                    self.list_changed();
                }
            }
            // The window's title as the program set it; the list's without the spinner some
            // animate at its start (Claude Code's turns every second), which would change it each turn.
            Event::Title(title) => {
                let listed = session::listed_title(&title).to_owned();
                let changed = s.title != listed;
                s.title = listed;
                self.tell_attached(id, Notice::Title(title));
                if changed {
                    self.list_changed();
                }
            }
            Event::ResetTitle => {
                s.title.clear();
                self.tell_attached(id, Notice::Title(String::new()));
                self.list_changed();
            }
            Event::Bell if attached == 0 => {
                (s.bell, s.notified_ms) = (true, now_ms());
                self.list_changed();
            }
            Event::Bell => {
                s.notified_ms = now_ms();
                self.tell_owner(id, Notice::Bell);
                self.list_changed();
            }
            Event::PtyWrite(_) | Event::ColorRequest(..) | Event::TextAreaSizeRequest(_) if !answers => {}
            Event::PtyWrite(text) => s.send(Msg::Input(s.kept.report(text).into_bytes().into())),
            Event::ColorRequest(index, format) => {
                let set = s.term.lock().colors()[index];
                let c = &s.colors;
                let rgb = match set {
                    Some(rgb) => [rgb.r, rgb.g, rgb.b],
                    None if index < 256 => c.indexed(index as u8),
                    None if index == 257 => c.background,
                    None if index == 258 => c.cursor,
                    None => c.foreground,
                };
                let text = format(alacritty_terminal::vte::ansi::Rgb { r: rgb[0], g: rgb[1], b: rgb[2] });
                s.send(Msg::Input(text.into_bytes().into()));
            }
            Event::ClipboardStore(_, text) => self.tell_owner(id, Notice::Clipboard(text)),
            Event::TextAreaSizeRequest(format) => {
                let text = format(window_size(s.size));
                s.send(Msg::Input(text.into_bytes().into()));
            }
            Event::ChildExit(status) => {
                let code = status.code();
                s.ended = Some(code);
                // Left to the window: clicks and drags select on what stays, not go to the program.
                feed(&mut s.term.lock(), b"\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1005l\x1b[?1006l\x1b[?1004l\x1b[?2004l");
                s.status = None;
                s.progress = None;
                dirty.insert(id);
                self.tell_attached(id, Notice::Exited { code });
                self.list_changed();
            }
            _ => {}
        }
    }
}
