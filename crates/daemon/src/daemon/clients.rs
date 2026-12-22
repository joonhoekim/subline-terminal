//! The clients: what each looks at, and which of them a session belongs to.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

use alacritty_terminal::{Term, grid::Dimensions, term::TermMode};
#[cfg(doc)]
use subline_terminal_proto::Request;
use subline_terminal_proto::{Notice, Over, Presence, Size};

use super::Daemon;
use crate::{
    dump,
    ids::{ClientId, SessionId},
    program::{Proxy, alt_screen, scrolled},
    screen,
    session::now_ms,
    sync::locked,
    text,
};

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
pub(super) struct Viewport {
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
    pub(super) fn scroll_to(&mut self, offset: usize, above: usize) {
        (self.offset, self.above) = (offset, above);
        (self.seen_scrolled, self.anchor) = (None, None);
    }

    /// The live screen: what it shows is another program's or session's now, or was cleared.
    pub(super) fn follow(&mut self) {
        (self.offset, self.seen_scrolled, self.anchor) = (0, None, None);
    }

    /// Lines joined back or as they wrapped, from the live screen: the place it had counted
    /// the other way.
    pub(super) fn unwrap(&mut self, on: bool) {
        self.unwrapped = on;
        self.follow();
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

pub(super) struct Client {
    pub(super) out: mpsc::Sender<Notice>,
    pub(super) session: Option<SessionId>,
    pub(super) view: Viewport,
    /// The environment the client told, for the sessions it starts.
    pub(super) env: Option<Vec<(std::ffi::OsString, std::ffi::OsString)>>,
    /// The size it last asked for.
    pub(super) size: Option<Size>,
    /// It is sent the sessions whenever they change.
    pub(super) subscribed: bool,
    /// It is a window's, and puts notifications up for the user ([`Request::Notifies`]).
    pub(super) notifies: bool,
    /// It is sent what passes between sessions ([`Notice::Passed`]).
    pub(super) events: bool,
    /// It is told the permissions asked for and over ([`Notice::Asked`]).
    pub(super) permissions: bool,
    /// Set once it asks for the events or the permissions: its notices are not left to wait without end
    /// (`server::writer`).
    paced: Arc<AtomicBool>,
    /// Its window has the keys.
    pub(super) focused: bool,
    /// Somebody is at its window ([`Request::Present`]).
    pub(super) present: Presence,
    /// Its pane can be seen ([`Request::Visible`]).
    pub(super) visible: bool,
    /// The window it is of, as that calls itself ([`Request::Window`]).
    pub(super) window: Option<u64>,
    /// Where the new output of its session begins, as it was last told ([`Notice::New`]).
    new_up: Option<usize>,
    pub(super) feed: Feed,
    /// Milliseconds since the Unix epoch it last typed into its session or was given the keys.
    pub(super) used_ms: u64,
    /// Its process, where the system tells.
    pub(super) pid: Option<u32>,
}

impl Client {
    /// It is sent the sessions and what passes between them, and is held to a pace.
    pub(super) fn take_events(&mut self) {
        (self.subscribed, self.events) = (true, true);
        self.paced.store(true, Ordering::Relaxed);
    }

    /// It is told the permissions asked for and over, and is held to a pace.
    pub(super) fn take_permissions(&mut self) {
        self.permissions = true;
        self.paced.store(true, Ordering::Relaxed);
    }

    /// It shows session `id`.
    pub(super) fn shows(&self, id: SessionId) -> bool {
        self.session == Some(id)
    }

    /// It draws its session's bytes in a terminal of its own, which answers the program and
    /// tells what the bytes tell.
    pub(super) fn draws_bytes(&self) -> bool {
        self.feed == Feed::Bytes
    }
}

impl Daemon {
    /// A client connected, process `pid`, whose notices go to `out`, which is held to a pace once `paced`.
    pub(crate) fn connect(&mut self, client: ClientId, pid: Option<u32>, out: mpsc::Sender<Notice>, paced: Arc<AtomicBool>) {
        let c = Client {
            pid,
            out,
            session: None,
            view: Viewport::default(),
            env: None,
            size: None,
            subscribed: false,
            notifies: false,
            events: false,
            permissions: false,
            paced,
            focused: false,
            present: Presence::default(),
            visible: true,
            window: None,
            new_up: None,
            feed: Feed::Screens,
            used_ms: 0,
        };
        self.clients.insert(client, c);
    }

    pub(crate) fn disconnect(&mut self, client: ClientId) {
        self.away();
        self.unanswered(client);
        for s in &mut self.sessions {
            s.released(client);
        }
        self.leave(client);
        self.clients.remove(&client);
        self.watch_all();
        self.windows_gone();
        self.locks_of_client_gone(client);
        self.permissions_over(Over::Elsewhere, |p| p.client == client);
        self.list_changed();
        self.may_be_away();
    }

    /// Sends the client the screen it looks at.
    pub(super) fn show(&mut self, client: ClientId) {
        let Some(c) = self.clients.get(&client).filter(|c| c.feed == Feed::Screens) else {
            return;
        };
        let Some(s) = c.session.and_then(|id| self.sessions.iter_mut().find(|s| s.id == id)) else {
            return;
        };
        s.seen_ms = now_ms();
        let mut term = s.program.term.lock();
        let pictures = locked(&s.program.pictures);
        let scrolled = scrolled(&mut term, &mut s.program.scrolled);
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
        screen.modes.sgr_pixels = s.program.kept.pixels;
        let by = if view.unwrapped { text::Lines::Joined } else { text::Lines::Rows };
        let new_up = s.returning.up(&term, scrolled, by).filter(|_| c.notifies);
        drop((pictures, term));
        let c = self.clients.get_mut(&client).expect("looked up above");
        c.view.shown(screen.offset, anchor, scrolled);
        if std::mem::replace(&mut c.new_up, new_up) != new_up {
            let _ = c.out.send(Notice::New { up: new_up });
        }
        let _ = c.out.send(Notice::Screen(screen));
    }

    /// What `read` reads from the terminal of the client's session, the default when it shows
    /// none. It is given how the client counts lines: joined when it unwrapped them, outside a
    /// full-screen program.
    pub(super) fn read_term<R: Default>(&self, client: ClientId, read: impl FnOnce(&Term<Proxy>, text::Lines) -> R) -> R {
        let Some(c) = self.clients.get(&client) else { return R::default() };
        let Some(s) = c.session.and_then(|id| self.session(id)) else { return R::default() };
        let term = s.program.term.lock();
        let lines = if c.view.unwrapped && !alt_screen(&term) { text::Lines::Joined } else { text::Lines::Rows };
        read(&term, lines)
    }

    /// The environment `client` told, for the programs it starts.
    pub(super) fn env_of(&self, client: ClientId) -> Option<Vec<(std::ffi::OsString, std::ffi::OsString)>> {
        self.clients.get(&client).and_then(|c| c.env.clone())
    }

    /// `client` used session `id`: it owns it, and the session takes its size.
    pub(super) fn own(&mut self, client: ClientId, id: SessionId) {
        let size = self.clients.get(&client).and_then(|c| c.size);
        let mut seen = false;
        if let Some(s) = self.session_mut(id) {
            s.used_ms = now_ms();
            s.owner = Some(client);
            seen = s.program.seen_what_it_said();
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
    pub(super) fn leave(&mut self, client: ClientId) {
        let Some(id) = self.clients.get(&client).and_then(|c| c.session) else { return };
        if let Some(s) = self.session_mut(id) {
            locked(&s.program.tap).leave(client);
        }
        let other = self.viewers(id).find(|(k, _)| *k != client).map(|(k, c)| (k, c.size));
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
        self.watch(id, Some(client));
        self.show_others(client, id);
    }

    /// Session `id` has the keys while a client showing it (but `leaving`) has them: its
    /// program hears when that changes, if it asked to (mode 1004).
    pub(super) fn refocus(&mut self, id: SessionId, leaving: Option<ClientId>) {
        let focused = self.viewers(id).any(|(k, c)| Some(k) != leaving && c.focused);
        let Some(s) = self.session_mut(id).filter(|s| s.focused != focused) else { return };
        s.focused = focused;
        if s.program.running() && s.program.term.lock().mode().contains(TermMode::FOCUS_IN_OUT) {
            let report: &[u8] = if focused { b"\x1b[I" } else { b"\x1b[O" };
            s.program.write(report.to_vec());
        }
    }

    /// The user can see session `id` while a client showing it (but `leaving`) can be seen and
    /// they are not away: what comes otherwise is new to them when they are back.
    fn watch(&mut self, id: SessionId, leaving: Option<ClientId>) {
        let watched = self.viewers(id).any(|(k, c)| Some(k) != leaving && c.visible) && !self.left_alone();
        let Some(s) = self.session_mut(id).filter(|s| s.watched != watched) else { return };
        s.watched = watched;
        s.looked_at(watched);
        // Nothing the program does shows where the new begins.
        if s.returning.is_back() {
            self.show_each(self.viewers(id).map(|(k, _)| k).collect());
        }
    }

    /// The user came or went.
    pub(super) fn watch_all(&mut self) {
        for id in self.sessions.iter().map(|s| s.id).collect::<Vec<_>>() {
            self.watch(id, None);
        }
    }

    /// The client's pane can be seen from now on, or no longer.
    pub(super) fn visible(&mut self, client: ClientId, on: bool) {
        let Some(c) = self.clients.get_mut(&client) else { return };
        c.visible = on;
        if let Some(id) = c.session {
            self.watch(id, None);
        }
    }

    /// The other windows showing session `id` see its new size even when nothing redraws.
    pub(super) fn show_others(&mut self, client: ClientId, id: SessionId) {
        let others = self.viewers(id).map(|(k, _)| k).filter(|k| *k != client).collect();
        self.show_each(others);
    }

    /// The client shows session `id` from now on; fed its bytes, all of it as it is now and
    /// then its output.
    pub(super) fn attach(&mut self, client: ClientId, id: SessionId, size: Size, feed: Feed) {
        if self.session(id).is_none() {
            return;
        }
        self.leave(client);
        let Some(c) = self.clients.get_mut(&client) else { return };
        (c.size, c.feed, c.session) = (Some(size), feed, None);
        c.view.follow();
        self.own(client, id);
        let (Some(s), Some(c)) = (self.sessions.iter_mut().find(|s| s.id == id), self.clients.get_mut(&client)) else { return };
        s.bell = false;
        s.awaited = s.awaited.saturating_sub(1);
        (c.session, c.new_up) = (Some(id), None);
        let _ = c.out.send(Notice::Attached { name: s.name.clone() });
        // A window's title is the session's from now: the one it showed before had another.
        match feed {
            Feed::Screens => drop(c.out.send(Notice::Title(s.program.title.clone()))),
            Feed::Bytes => {
                let term = s.program.term.lock();
                locked(&s.program.tap).join(client, c.out.clone(), &s.program.dump(&term, dump::For::Client));
            }
        }
        if let Some(code) = s.program.ended() {
            let _ = c.out.send(Notice::Exited(code));
        }
        self.refocus(id, None);
        self.watch(id, None);
        self.show(client);
        self.list_changed();
    }
}
