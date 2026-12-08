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
    answers, dump,
    event_loop::{EventLoop, EventLoopSender, State as LoopState},
    ids::{ClientId, SessionId, Source, Ticket},
    layouts::KeptLayouts,
    pictures::Pictures,
    pty, scan, screen,
    session::{self, Ev, Events, Message, Proxy, Reader, Session, alt_screen, feed, now_ms, scrolled, window_size},
    sync::locked,
    tap, text,
};

const HISTORY: usize = 10_000;
/// A joined line is shown this many cells wide at most.
const WIDEST: usize = 2000;

/// How a client is shown its session.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Feed {
    /// The screen it looks at, in cells.
    Screens,
    /// The output as bytes, which it draws in a terminal of its own.
    Bytes,
}

/// Where a client looks in its session's lines.
#[derive(Default)]
struct Viewport {
    /// How many lines up from the bottom it looks; 0 is the live screen.
    offset: usize,
    /// How many lines above that it is sent too.
    above: usize,
    /// The session's lines scrolled away when it was last shown, to keep a view back in the
    /// history still; none when it just asked for a place.
    seen_scrolled: Option<u64>,
    /// Wrapped lines are shown joined back, and counted as one.
    unwrapped: bool,
    /// With the lines joined, the row (up from the bottom) the lowest line shown starts on, to
    /// keep a view back in the history still.
    anchor: Option<usize>,
}

impl Viewport {
    /// The place the client asked for.
    fn scroll_to(&mut self, offset: usize, above: usize) {
        (self.offset, self.above) = (offset, above);
        (self.seen_scrolled, self.anchor) = (None, None);
    }

    /// The live screen: what it shows is another program's or session's now, or was cleared.
    fn to_bottom(&mut self) {
        (self.offset, self.seen_scrolled, self.anchor) = (0, None, None);
    }

    /// Lines joined back or as they wrapped, from the live screen: the place it had counted
    /// the other way.
    fn unwrap(&mut self, on: bool) {
        self.unwrapped = on;
        self.to_bottom();
    }

    /// How many lines the session scrolled away since it was last shown, `scrolled` being all
    /// it has so far.
    fn moved(&self, scrolled: u64) -> usize {
        self.seen_scrolled.map_or(0, |seen| scrolled.saturating_sub(seen) as usize)
    }

    /// It was shown `offset` up, the session having scrolled `scrolled` lines away so far.
    fn shown(&mut self, offset: usize, anchor: Option<usize>, scrolled: u64) {
        (self.offset, self.anchor, self.seen_scrolled) = (offset, anchor, Some(scrolled));
    }
}

struct Client {
    out: mpsc::Sender<Notice>,
    session: Option<SessionId>,
    view: Viewport,
    /// The environment the client told, for the sessions it starts.
    env: Option<Vec<(std::ffi::OsString, std::ffi::OsString)>>,
    /// The size it last asked for.
    size: Option<Size>,
    /// It is sent the sessions whenever they change.
    subscribed: bool,
    /// Its window has the keys.
    focused: bool,
    feed: Feed,
    /// Milliseconds since the Unix epoch it last typed into its session or was given the keys.
    used_ms: u64,
}

pub(crate) struct Daemon {
    sessions: Vec<Session>,
    clients: HashMap<ClientId, Client>,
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
    upgrade_to: Option<(std::path::PathBuf, ClientId)>,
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
    pub(crate) fn connect(&mut self, client: ClientId, out: mpsc::Sender<Notice>) {
        let c =
            Client { out, session: None, view: Viewport::default(), env: None, size: None, subscribed: false, focused: false, feed: Feed::Screens, used_ms: 0 };
        self.clients.insert(client, c);
    }

    pub(crate) fn disconnect(&mut self, client: ClientId) {
        self.unanswered(client);
        self.leave(client);
        self.clients.remove(&client);
        self.list_changed();
    }

    /// The clients showing the sessions in `changed` are sent their screens.
    pub(crate) fn show_changed(&mut self, changed: &HashSet<SessionId>) {
        let shown: Vec<ClientId> = self.clients.iter().filter(|(_, c)| c.session.is_some_and(|s| changed.contains(&s))).map(|(id, _)| *id).collect();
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

    fn session(&self, id: SessionId) -> Option<&Session> {
        self.sessions.iter().find(|s| s.id == id)
    }

    fn session_mut(&mut self, id: SessionId) -> Option<&mut Session> {
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    fn named(&self, name: &str) -> Option<&Session> {
        self.sessions.iter().find(|s| s.name == name)
    }

    fn by_name(&self, name: &str) -> Option<SessionId> {
        self.named(name).map(|s| s.id)
    }

    fn attached(&self, id: SessionId) -> u32 {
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
    fn term(&self, source: Source, size: Size) -> Arc<FairMutex<Term<Proxy>>> {
        let proxy = Proxy { source, events: self.events.clone() };
        let config = Config { scrolling_history: HISTORY, kitty_keyboard: true, ..Config::default() };
        Arc::new(FairMutex::new(Term::new(config, &TermSize::new(size.cols as usize, size.rows as usize), proxy)))
    }

    /// Starts reading the PTY into the session's terminal, its events coming with `source`.
    fn read(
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

    fn spawn(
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

    /// Sends the client the screen it looks at.
    fn show(&mut self, client: ClientId) {
        let Some(c) = self.clients.get(&client).filter(|c| c.feed == Feed::Screens) else {
            return;
        };
        let Some(s) = c.session.and_then(|id| self.sessions.iter_mut().find(|s| s.id == id)) else {
            return;
        };
        s.seen_ms = now_ms();
        let mut term = s.term.lock();
        let pictures = locked(&s.pictures);
        let scrolled = scrolled(&mut term, &mut s.scrolled);
        let view = &c.view;
        let moved = view.moved(scrolled);
        let (mut screen, anchor) = if view.unwrapped && !alt_screen(&term) {
            let lines = screen::logical(&term);
            let rows = term.grid().screen_lines();
            let up = |l: alacritty_terminal::index::Line| (rows as i32 - 1 - l.0) as usize;
            let offset = match view.anchor.filter(|_| view.offset > 0) {
                Some(a) => lines.iter().filter(|(start, _)| up(*start) < a + moved).count(),
                None => view.offset,
            };
            let screen = screen::unwrapped(&term, &lines, offset, view.above, WIDEST, &pictures);
            let anchor = (screen.offset > 0).then(|| up(lines[lines.len() - 1 - screen.offset].0));
            (screen, anchor)
        } else {
            let offset = if view.offset > 0 { view.offset + moved } else { 0 };
            (screen::snapshot(&term, offset, view.above, &pictures), None)
        };
        screen.scrolled = if moved > 0 { screen.offset.saturating_sub(view.offset) } else { 0 };
        screen.modes.sgr_pixels = s.kept.pixels;
        drop((pictures, term));
        let c = self.clients.get_mut(&client).expect("looked up above");
        c.view.shown(screen.offset, anchor, scrolled);
        let _ = c.out.send(Notice::Screen(screen));
    }

    /// How the client counts lines: joined when it unwrapped them, outside a full-screen program.
    fn counts(&self, client: ClientId) -> text::Lines {
        let unwrapped = self.clients.get(&client).is_some_and(|c| c.view.unwrapped);
        let session = self.clients.get(&client).and_then(|c| c.session).and_then(|id| self.session(id));
        match session {
            Some(s) if unwrapped && !alt_screen(&s.term.lock()) => text::Lines::Joined,
            _ => text::Lines::Rows,
        }
    }

    /// To the clients showing session `id`; of those drawing it as bytes, only what the bytes
    /// do not tell.
    fn tell_attached(&self, id: SessionId, notice: Notice) {
        let told = !matches!(notice, Notice::Attached { .. } | Notice::Exited { .. });
        for c in self.clients.values().filter(|c| c.session == Some(id) && !(c.feed == Feed::Bytes && told)) {
            let _ = c.out.send(notice.clone());
        }
    }

    /// To the window that owns the session, else to every window showing it; nowhere when a
    /// client drawing it as bytes owns it (its terminal had the bytes).
    fn tell_owner(&self, id: SessionId, notice: Notice) {
        let owner = self.session(id).and_then(|s| s.owner);
        match owner.and_then(|o| self.clients.get(&o)).filter(|c| c.session == Some(id)) {
            Some(c) if c.feed == Feed::Bytes => {}
            Some(c) => drop(c.out.send(notice)),
            None => self.tell_attached(id, notice),
        }
    }

    /// Whether this daemon answers the program's questions for session `id`: not while a
    /// client drawing it as bytes owns it, whose terminal answers them itself.
    fn answers(&self, id: SessionId) -> bool {
        let owner = self.session(id).and_then(|s| s.owner);
        !owner.and_then(|o| self.clients.get(&o)).is_some_and(|c| c.feed == Feed::Bytes && c.session == Some(id))
    }

    /// Session `id` takes `size`, and its program is told in band if it asked to be (2048).
    fn resize(&mut self, id: SessionId, size: Size) {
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
    fn move_session(&mut self, id: SessionId, before: Option<SessionId>) -> bool {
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
    fn own(&mut self, client: ClientId, id: SessionId) {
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
    fn leave(&mut self, client: ClientId) {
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
    fn refocus(&mut self, id: SessionId, leaving: Option<ClientId>) {
        let focused = self.clients.iter().any(|(k, c)| Some(*k) != leaving && c.session == Some(id) && c.focused);
        let Some(s) = self.session_mut(id).filter(|s| s.focused != focused) else { return };
        s.focused = focused;
        if s.ended.is_none() && s.term.lock().mode().contains(TermMode::FOCUS_IN_OUT) {
            let report: &[u8] = if focused { b"\x1b[I" } else { b"\x1b[O" };
            s.send(Msg::Input(report.to_vec().into()));
        }
    }

    /// The other windows showing session `id` see its new size even when nothing redraws.
    fn show_others(&mut self, client: ClientId, id: SessionId) {
        let others: Vec<ClientId> = self.clients.iter().filter(|(k, c)| **k != client && c.session == Some(id)).map(|(k, _)| *k).collect();
        for k in others {
            self.show(k);
        }
    }

    /// The client shows session `id` from now on; fed its bytes, all of it as it is now and
    /// then its output.
    fn attach(&mut self, client: ClientId, id: SessionId, size: Size, feed: Feed) {
        if self.session(id).is_none() {
            return;
        }
        self.leave(client);
        let Some(c) = self.clients.get_mut(&client) else { return };
        (c.size, c.feed, c.session) = (Some(size), feed, None);
        c.view.to_bottom();
        self.own(client, id);
        let (Some(s), Some(c)) = (self.sessions.iter_mut().find(|s| s.id == id), self.clients.get_mut(&client)) else { return };
        s.bell = false;
        c.session = Some(id);
        let _ = c.out.send(Notice::Attached { name: s.name.clone() });
        // A window's title is the session's from now: the one it showed before had another.
        match feed {
            Feed::Screens => drop(c.out.send(Notice::Title(s.title.clone()))),
            Feed::Bytes => {
                let term = s.term.lock();
                locked(&s.tap).join(client, c.out.clone(), &s.dump(&term, dump::For::Client));
            }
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
    fn clear_history(&mut self, id: SessionId) {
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
    fn kill(&mut self, id: SessionId) {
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
    fn respawn(&mut self, client: ClientId, id: SessionId, program: Option<&[String]>, cwd: Option<std::path::PathBuf>) -> io::Result<()> {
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

    /// An event of the terminal or reader `source` ([`Session::source`]): none of a session's
    /// now (its program replaced, or it is gone) is dropped.
    pub(crate) fn event(&mut self, source: Source, event: Ev, dirty: &mut HashSet<SessionId>) {
        let Some(id) = self.sessions.iter().find(|s| s.source == source).map(|s| s.id) else { return };
        let attached = self.attached(id);
        let answers = self.answers(id);
        let Some(s) = self.session_mut(id) else { return };
        let event = match event {
            Ev::Term(event) => event,
            Ev::Answer(answer) => {
                if answers {
                    s.send(Msg::Input(answer.into_bytes().into()));
                }
                return;
            }
            Ev::Found(scan::Found::Notify(title, body)) => {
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
            Ev::Found(scan::Found::Mode(mode, on)) => {
                s.kept.set(mode, on);
                if mode == 2048 && on && answers {
                    s.send(Msg::Input(answers::resized(s.size).into_bytes().into()));
                }
                dirty.insert(id);
                return;
            }
            Ev::Found(scan::Found::Reset) => {
                s.kept = answers::Kept::default();
                dirty.insert(id);
                return;
            }
            Ev::Found(scan::Found::Ask(ask)) => {
                if answers {
                    let text = match ask {
                        scan::Ask::Scheme => answers::scheme(s.colors.dark()),
                        scan::Ask::Version => answers::version(),
                        scan::Ask::Status => answers::status(),
                        scan::Ask::CellSize => answers::cell_size(s.size),
                        scan::Ask::Caps(names) => answers::caps(&names),
                        scan::Ask::Setting(setting) => answers::setting(&setting, &s.term.lock()),
                    };
                    s.send(Msg::Input(text.into_bytes().into()));
                }
                return;
            }
            Ev::Found(scan::Found::Progress(progress)) => {
                // The program that says it may have just come in front: looked at before, not
                // after, when what it said would go with the one that left.
                let front = s.look_in_front();
                if s.progress != progress || front {
                    s.progress = progress;
                    self.list_changed();
                }
                return;
            }
            Ev::Found(scan::Found::Ended(status, ms)) => {
                // Shorter than any window would tell of.
                if ms < 1000 {
                    return;
                }
                let command = text::history(&s.term.lock(), text::Lines::Rows).into_iter().next().map(|c| c.text).unwrap_or_default();
                let notice = Notice::CommandEnded { name: s.name.clone(), command, status, ms };
                if attached == 0 {
                    for c in self.clients.values().filter(|c| c.subscribed) {
                        let _ = c.out.send(notice.clone());
                    }
                    return;
                }
                return self.tell_owner(id, notice);
            }
            Ev::Found(scan::Found::Told(told)) => {
                s.tell(told.state.map(|state| (state, told.note)));
                if let Some(percent) = told.progress {
                    s.progress = Some(proto::Progress { kind: proto::ProgressKind::Normal, percent });
                }
                self.list_changed();
                return;
            }
            Ev::Found(scan::Found::Cwd(path)) => {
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
