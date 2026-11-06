//! subline-terminald: keeps terminal sessions alive while no window shows them. Each session is
//! a program on a PTY whose output is read and understood here all the time; a client attached
//! to it gets the screen it looks at and sends what is typed.

mod bytes;
mod dump;
mod event_loop;
mod lines;
mod notes;
#[cfg_attr(windows, path = "pty_windows.rs")]
mod pty;
mod screen;
mod shell;
#[cfg(unix)]
mod upgrade;

#[cfg(unix)]
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::{
    collections::{HashMap, HashSet},
    io,
    sync::{Arc, Mutex, MutexGuard, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use alacritty_terminal::{
    Term,
    event::{Event, EventListener, WindowSize},
    event_loop::Msg,
    grid::{Dimensions, Scroll},
    sync::FairMutex,
    term::{Config, test::TermSize},
    vte::ansi::{Processor, StdSyncHandler},
};
use subline_terminal_proto::{self as proto, Listener, Notice, Request, SessionInfo, Size, Stream};

use crate::event_loop::{EventLoop, EventLoopSender, State as LoopState};

const HISTORY: usize = 10_000;
/// A joined line is shown this many cells wide at most.
const WIDEST: usize = 2000;
/// Output that comes close together is shown once.
const SETTLE: Duration = Duration::from_millis(4);
const FRAME: Duration = Duration::from_millis(16);

/// What a session tells the daemon: its terminal's events, and the notifications its program
/// asked for.
enum Ev {
    Term(Event),
    Found(notes::Found),
}

type Events = mpsc::Sender<(u64, Ev)>;

#[derive(Clone)]
struct Proxy {
    session: u64,
    events: Events,
}

impl EventListener for Proxy {
    fn send_event(&self, event: Event) {
        let _ = self.events.send((self.session, Ev::Term(event)));
    }
}

type Reader = EventLoop<pty::Pty, Proxy>;

struct Session {
    id: u64,
    name: String,
    title: String,
    term: Arc<FairMutex<Term<Proxy>>>,
    /// While the program runs: its reader's channel and thread, its pid and its PTY's master.
    pty: Option<EventLoopSender>,
    reader: Option<JoinHandle<(Reader, LoopState)>>,
    pid: i32,
    fd: pty::Fd,
    size: Size,
    ended: Option<Option<i32>>,
    active_ms: u64,
    /// The colours of the window that last told them, for programs that ask.
    colors: proto::Colors,
    /// The folder the shell said it is in (OSC 7).
    cwd: Option<std::path::PathBuf>,
    /// Lines scrolled into the history so far (see [`scrolled`]).
    scrolled: u64,
    /// Milliseconds since the Unix epoch it was last used (attached, typed into, given the
    /// keys) and last shown to a window.
    used_ms: u64,
    seen_ms: u64,
    /// It rang while no window showed it.
    bell: bool,
    /// The client whose size it has and whose bells, notifications and clipboard it is: the
    /// one that used it last.
    owner: Option<u64>,
    /// The process group in front when last looked, and its program's name unless it is the
    /// shell's.
    front_group: i32,
    front: Option<String>,
    /// The clients that take its output as bytes.
    tap: Arc<Mutex<bytes::Tap>>,
}

impl Session {
    fn info(&self, attached: u32) -> SessionInfo {
        SessionInfo {
            name: self.name.clone(),
            title: self.title.clone(),
            attached,
            ended: self.ended,
            active_ms: self.active_ms,
            used_ms: self.used_ms,
            unseen: self.active_ms > self.seen_ms,
            bell: self.bell,
            cwd: self.folder().map(|p| p.to_string_lossy().into_owned()),
            program: self.front.clone().filter(|_| self.ended.is_none()),
        }
    }

    /// The folder the shell said it is in, else the one it is in.
    fn folder(&self) -> Option<std::path::PathBuf> {
        self.cwd.clone().or_else(|| self.ended.is_none().then(|| pty::cwd_of(self.pid)).flatten())
    }

    /// Looks at who is in front again: whether another program is.
    fn look_in_front(&mut self) -> bool {
        let group = pty::front_group(self.fd);
        if self.ended.is_some() || group == self.front_group {
            return false;
        }
        self.front_group = group;
        let front = pty::front_of(group, self.pid);
        std::mem::replace(&mut self.front, front.clone()) != front
    }

    fn resize(&mut self, size: Size) {
        if size == self.size || size.cols == 0 || size.rows == 0 {
            return;
        }
        self.size = size;
        let mut term = self.term.lock();
        term.resize(TermSize::new(size.cols as usize, size.rows as usize));
        // Output drawn at the old size would muddle a terminal drawing the bytes: all again.
        let mut tap = locked(&self.tap);
        if tap.any() {
            tap.again(&dump::dump(&term, &self.title));
        }
        drop((tap, term));
        self.send(Msg::Resize(window_size(size)));
    }

    fn send(&self, msg: Msg) {
        if let Some(pty) = &self.pty {
            let _ = pty.send(msg);
        }
    }
}

/// Lines the terminal has scrolled up into its history, all told, even once the history is
/// full and the oldest go: the grid's display offset, held at 1 (the grid's own view is not
/// used), is moved on by every line scrolled, and put back after each count.
fn scrolled(term: &mut Term<Proxy>, total: &mut u64) -> u64 {
    let d = term.grid().display_offset();
    *total += d.saturating_sub(1) as u64;
    if d != 1 && term.grid().history_size() > 0 {
        term.scroll_display(Scroll::Bottom);
        term.scroll_display(Scroll::Delta(1));
    }
    *total
}

fn window_size(size: Size) -> WindowSize {
    WindowSize { num_lines: size.rows, num_cols: size.cols, cell_width: size.cell_width, cell_height: size.cell_height }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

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
    /// It draws its session as bytes in a terminal of its own.
    bytes: bool,
}

struct Daemon {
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
}

impl Daemon {
    fn session(&mut self, id: u64) -> Option<&mut Session> {
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    fn by_name(&self, name: &str) -> Option<u64> {
        self.sessions.iter().find(|s| s.name == name).map(|s| s.id)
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

    fn term(&self, id: u64, size: Size) -> Arc<FairMutex<Term<Proxy>>> {
        let proxy = Proxy { session: id, events: self.events.clone() };
        let config = Config { scrolling_history: HISTORY, kitty_keyboard: true, ..Config::default() };
        Arc::new(FairMutex::new(Term::new(config, &TermSize::new(size.cols as usize, size.rows as usize), proxy)))
    }

    /// Starts reading the PTY into the session's terminal.
    fn read(
        &self,
        id: u64,
        term: &Arc<FairMutex<Term<Proxy>>>,
        tap: &Arc<Mutex<bytes::Tap>>,
        mut pty: pty::Pty,
    ) -> io::Result<(EventLoopSender, JoinHandle<(Reader, LoopState)>)> {
        let proxy = Proxy { session: id, events: self.events.clone() };
        let events = self.events.clone();
        pty.found_to(move |found| drop(events.send((id, Ev::Found(found)))));
        let tap = tap.clone();
        let reader = EventLoop::new(term.clone(), proxy, pty, Box::new(move |bytes, held| locked(&tap).parsed(bytes, held)))?;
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
        let pty = pty::Pty::spawn(window_size(size), cwd.as_deref(), &name, env, program)?;
        let id = self.next;
        self.next += 1;
        let (pid, fd) = (pty.pid(), pty.fd());
        let term = self.term(id, size);
        let tap = Arc::default();
        let (sender, reader) = self.read(id, &term, &tap, pty)?;
        self.sessions.push(Session {
            id,
            name,
            title: String::new(),
            term,
            pty: Some(sender),
            reader: Some(reader),
            pid,
            fd,
            size,
            ended: None,
            active_ms: now_ms(),
            colors: proto::Colors::default(),
            cwd: None,
            scrolled: 0,
            used_ms: now_ms(),
            seen_ms: now_ms(),
            bell: false,
            owner: None,
            front_group: 0,
            front: None,
            tap,
        });
        Ok(id)
    }

    /// Becomes `program`, which takes every session over; returns only if it could not.
    #[cfg(unix)]
    fn upgrade(&mut self, program: &std::path::Path) -> io::Error {
        let mut stopped = Vec::new();
        for s in &mut self.sessions {
            s.send(Msg::Shutdown);
            if let Some(reader) = s.reader.take() {
                // The reader owns the PTY: kept, not dropped, so its fd stays open.
                stopped.push(reader.join());
            }
        }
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
                    dump: dump::dump(&s.term.lock(), &s.title),
                })
                .collect(),
            extras: self.sessions.iter().map(|s| upgrade::SavedExtra { id: s.id, used_ms: s.used_ms, seen_ms: s.seen_ms, bell: s.bell }).collect(),
        };
        let err = upgrade::exec(program, &saved, self.listener);
        // Still here: read the PTYs again, through fds of their own.
        let mut revived = Vec::new();
        for (s, stopped) in self.sessions.iter_mut().filter(|s| s.ended.is_none()).zip(stopped) {
            std::mem::forget(stopped);
            // Safety: dup of an fd this process holds open.
            let fd = unsafe { libc::dup(s.fd) };
            if fd < 0 {
                continue;
            }
            // Safety: the fd was just made by dup.
            let Ok(pty) = pty::Pty::adopt(unsafe { OwnedFd::from_raw_fd(fd) }, s.pid) else { continue };
            s.fd = pty.fd();
            revived.push((s.id, s.term.clone(), s.tap.clone(), pty));
        }
        for (id, term, tap, pty) in revived {
            if let Ok((sender, reader)) = self.read(id, &term, &tap, pty)
                && let Some(s) = self.session(id)
            {
                s.pty = Some(sender);
                s.reader = Some(reader);
            }
        }
        err
    }

    /// The sessions an older self left.
    #[cfg(unix)]
    fn resume(&mut self, saved: upgrade::Saved) {
        self.next = saved.next;
        for v in saved.sessions {
            let extra = saved.extras.iter().find(|e| e.id == v.id).cloned();
            let term = self.term(v.id, v.size);
            Processor::<StdSyncHandler>::new().advance(&mut *term.lock(), &v.dump);
            let mut session = Session {
                id: v.id,
                name: v.name,
                title: v.title,
                term,
                pty: None,
                reader: None,
                pid: v.pid,
                fd: v.fd,
                size: v.size,
                ended: v.ended,
                active_ms: v.active_ms,
                colors: proto::Colors::default(),
                cwd: None,
                scrolled: 0,
                used_ms: extra.as_ref().map_or(v.active_ms, |e| e.used_ms),
                seen_ms: extra.as_ref().map_or(v.active_ms, |e| e.seen_ms),
                bell: extra.as_ref().is_some_and(|e| e.bell),
                owner: None,
                front_group: 0,
                front: None,
                tap: Arc::default(),
            };
            if v.fd >= 0 && v.ended.is_none() {
                // Safety: the fd was kept open across the exec for this session alone.
                let pty = pty::Pty::adopt(unsafe { OwnedFd::from_raw_fd(v.fd) }, v.pid);
                match pty.and_then(|pty| self.read(v.id, &session.term, &session.tap, pty)) {
                    Ok((sender, reader)) => {
                        session.pty = Some(sender);
                        session.reader = Some(reader);
                        // A full-screen program draws again when told its size.
                        session.send(Msg::Resize(window_size(v.size)));
                    }
                    Err(_) => session.ended = Some(None),
                }
                if pty::exited(v.pid) {
                    session.ended = Some(None);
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
        let scrolled = scrolled(&mut term, &mut s.scrolled);
        let moved = c.seen_scrolled.map_or(0, |seen| scrolled.saturating_sub(seen) as usize);
        let (mut screen, anchor) = if c.unwrapped && !term.mode().contains(alacritty_terminal::term::TermMode::ALT_SCREEN) {
            let lines = screen::logical(&term);
            let rows = term.grid().screen_lines();
            let up = |l: alacritty_terminal::index::Line| (rows as i32 - 1 - l.0) as usize;
            let offset = match c.anchor.filter(|_| c.offset > 0) {
                Some(a) => lines.iter().filter(|(start, _)| up(*start) < a + moved).count(),
                None => c.offset,
            };
            let screen = screen::unwrapped(&term, &lines, offset, c.above, WIDEST);
            let anchor = (screen.offset > 0).then(|| up(lines[lines.len() - 1 - screen.offset].0));
            (screen, anchor)
        } else {
            let offset = if c.offset > 0 { c.offset + moved } else { 0 };
            (screen::snapshot(&term, offset, c.above), None)
        };
        screen.scrolled = if moved > 0 { screen.offset.saturating_sub(c.offset) } else { 0 };
        drop(term);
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
        c.session
            .and_then(|id| self.sessions.iter().find(|s| s.id == id))
            .is_some_and(|s| !s.term.lock().mode().contains(alacritty_terminal::term::TermMode::ALT_SCREEN))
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
        let owner = self.sessions.iter().find(|s| s.id == id).and_then(|s| s.owner);
        match owner.and_then(|o| self.clients.get(&o)).filter(|c| c.session == Some(id)) {
            Some(c) if c.bytes => {}
            Some(c) => drop(c.out.send(notice)),
            None => self.tell_attached(id, notice),
        }
    }

    /// Whether this daemon answers the program's questions for session `id`: not while a
    /// client drawing it as bytes owns it, whose terminal answers them itself.
    fn answers(&self, id: u64) -> bool {
        let owner = self.sessions.iter().find(|s| s.id == id).and_then(|s| s.owner);
        !owner.and_then(|o| self.clients.get(&o)).is_some_and(|c| c.bytes && c.session == Some(id))
    }

    /// The sessions to the clients that subscribed.
    fn list_changed(&mut self) {
        self.pushed_ms = now_ms();
        let list = self.list();
        for c in self.clients.values().filter(|c| c.subscribed) {
            let _ = c.out.send(Notice::Sessions(list.clone()));
        }
    }

    /// `client` used session `id`: it owns it, and the session takes its size.
    fn own(&mut self, client: u64, id: u64) {
        let size = self.clients.get(&client).and_then(|c| c.size);
        if let Some(s) = self.session(id) {
            s.used_ms = now_ms();
            s.owner = Some(client);
            if let Some(size) = size {
                s.resize(size);
            }
        }
        self.show_others(client, id);
    }

    /// `client` no longer shows its session: another window showing it owns it, at its size.
    fn leave(&mut self, client: u64) {
        let Some(id) = self.clients.get(&client).and_then(|c| c.session) else { return };
        if let Some(s) = self.session(id) {
            locked(&s.tap).leave(client);
        }
        let other = self.clients.iter().find(|(k, c)| **k != client && c.session == Some(id)).map(|(k, c)| (*k, c.size));
        if let Some(s) = self.session(id) {
            s.used_ms = now_ms();
            if s.owner == Some(client) {
                s.owner = other.map(|(k, _)| k);
                if let Some((_, Some(size))) = other {
                    s.resize(size);
                }
            }
        }
        self.show_others(client, id);
    }

    /// The other windows showing session `id` see its new size even when nothing redraws.
    fn show_others(&mut self, client: u64, id: u64) {
        let others: Vec<u64> = self.clients.iter().filter(|(k, c)| **k != client && c.session == Some(id)).map(|(k, _)| *k).collect();
        for k in others {
            self.show(k);
        }
    }

    fn attach(&mut self, client: u64, id: u64, size: Size) {
        if self.session(id).is_none() {
            return;
        }
        self.leave(client);
        if let Some(c) = self.clients.get_mut(&client) {
            c.size = Some(size);
            c.bytes = false;
        }
        self.own(client, id);
        let Some(s) = self.session(id) else { return };
        s.bell = false;
        let (name, ended) = (s.name.clone(), s.ended);
        if let Some(c) = self.clients.get_mut(&client) {
            c.session = Some(id);
            c.offset = 0;
            let _ = c.out.send(Notice::Attached { name });
            if let Some(code) = ended {
                let _ = c.out.send(Notice::Exited { code });
            }
        }
        self.show(client);
        self.list_changed();
    }

    /// Like [`Daemon::attach`], for a client drawing the session as bytes: all of it as it is
    /// now, then its output.
    fn attach_bytes(&mut self, client: u64, id: u64, size: Size) {
        if self.session(id).is_none() {
            return;
        }
        self.leave(client);
        let Some(c) = self.clients.get_mut(&client) else { return };
        (c.size, c.bytes, c.session) = (Some(size), true, None);
        self.own(client, id);
        let Some(s) = self.sessions.iter_mut().find(|s| s.id == id) else { return };
        s.bell = false;
        let (name, ended) = (s.name.clone(), s.ended);
        let Some(c) = self.clients.get_mut(&client) else { return };
        c.session = Some(id);
        let _ = c.out.send(Notice::Attached { name });
        {
            let term = s.term.lock();
            locked(&s.tap).join(client, c.out.clone(), &dump::dump(&term, &s.title));
        }
        if let Some(code) = ended {
            let _ = c.out.send(Notice::Exited { code });
        }
        self.list_changed();
    }

    fn handle(&mut self, client: u64, request: Request) {
        let reply = |d: &Daemon, n: Notice| {
            if let Some(c) = d.clients.get(&client) {
                let _ = c.out.send(n);
            }
        };
        let current = self.clients.get(&client).and_then(|c| c.session);
        match request {
            Request::Hello { .. } => reply(self, Notice::Hello { version: proto::VERSION, build: self.build.clone() }),
            Request::List => reply(self, Notice::Sessions(self.list())),
            Request::New { name, size, cwd } => {
                let name = self.free_name(name.as_deref());
                let env = self.clients.get(&client).and_then(|c| c.env.clone());
                match self.spawn(name, size, cwd, env.as_deref(), None) {
                    Ok(id) => self.attach(client, id, size),
                    Err(err) => reply(self, Notice::Error(format!("could not start a shell: {err}"))),
                }
            }
            Request::Run { name, size, cwd, command } => {
                let program = command
                    .first()
                    .and_then(|p| if cfg!(windows) { std::path::Path::new(p).file_stem() } else { std::path::Path::new(p).file_name() })
                    .map(|n| n.to_string_lossy().into_owned());
                let name = self.free_name(name.as_deref().or(program.as_deref()));
                let env = self.clients.get(&client).and_then(|c| c.env.clone());
                match command.is_empty() {
                    true => reply(self, Notice::Error("nothing to run".into())),
                    false => match self.spawn(name, size, cwd, env.as_deref(), Some(&command)) {
                        Ok(id) => self.attach(client, id, size),
                        Err(err) => reply(self, Notice::Error(format!("could not start {}: {err}", command[0]))),
                    },
                }
            }
            Request::Attach { name, size } => match self.by_name(&name) {
                Some(id) => self.attach(client, id, size),
                None => reply(self, Notice::Error(format!("no session {name}"))),
            },
            Request::AttachBytes { name, size, cwd } => match (self.by_name(&name), cwd) {
                (Some(id), _) => self.attach_bytes(client, id, size),
                (None, Some(cwd)) => {
                    let name = self.free_name(Some(&name));
                    let env = self.clients.get(&client).and_then(|c| c.env.clone());
                    match self.spawn(name, size, Some(cwd), env.as_deref(), None) {
                        Ok(id) => self.attach_bytes(client, id, size),
                        Err(err) => reply(self, Notice::Error(format!("could not start a shell: {err}"))),
                    }
                }
                (None, None) => reply(self, Notice::Error(format!("no session {name}"))),
            },
            Request::Input(bytes) => {
                if let Some(id) = current {
                    self.own(client, id);
                }
                if let Some(s) = current.and_then(|id| self.session(id))
                    && s.ended.is_none()
                {
                    s.send(Msg::Input(bytes.into()));
                }
            }
            Request::Send { name, bytes } => match self.by_name(&name).and_then(|id| self.session(id)) {
                Some(s) if s.ended.is_none() => s.send(Msg::Input(bytes.into())),
                _ => reply(self, Notice::Error(format!("no running session {name}"))),
            },
            // Another window owns the session: its size stays until this one is used.
            Request::Resize(size) => {
                if let Some(c) = self.clients.get_mut(&client) {
                    c.size = Some(size);
                }
                if let Some(s) = current.and_then(|id| self.session(id))
                    && s.owner.is_none_or(|o| o == client)
                {
                    s.resize(size);
                }
                self.show(client);
            }
            Request::Scroll { offset, above } => {
                if let Some(c) = self.clients.get_mut(&client) {
                    c.offset = offset;
                    c.above = above as usize;
                    c.seen_scrolled = None;
                    c.anchor = None;
                }
                self.show(client);
            }
            Request::Unwrap(on) => {
                if let Some(c) = self.clients.get_mut(&client) {
                    (c.unwrapped, c.offset, c.anchor, c.seen_scrolled) = (on, 0, None, None);
                }
                self.show(client);
            }
            Request::Detach => {
                self.leave(client);
                if let Some(c) = self.clients.get_mut(&client) {
                    c.session = None;
                }
                self.list_changed();
            }
            Request::Kill { name } => match self.by_name(&name) {
                Some(id) => {
                    self.kill(id);
                    self.list_changed();
                }
                None => reply(self, Notice::Error(format!("no session {name}"))),
            },
            Request::Rename { from, to } => {
                let to = to.trim().to_owned();
                if to.is_empty() || self.by_name(&to).is_some() {
                    reply(self, Notice::Error(format!("the name {to:?} is taken or empty")));
                } else if let Some(s) = self.sessions.iter_mut().find(|s| s.name == from) {
                    s.name = to.clone();
                    let id = s.id;
                    self.tell_attached(id, Notice::Attached { name: to });
                    self.list_changed();
                } else {
                    reply(self, Notice::Error(format!("no session {from}")));
                }
            }
            Request::Find { query } => {
                let joined = self.joined(client);
                let found = current.and_then(|id| self.sessions.iter().find(|s| s.id == id)).map(|s| lines::find(&s.term.lock(), &query, joined));
                reply(self, Notice::Found(found.unwrap_or_default()));
            }
            Request::History => {
                let joined = self.joined(client);
                let found = current.and_then(|id| self.sessions.iter().find(|s| s.id == id)).map(|s| lines::history(&s.term.lock(), joined));
                reply(self, Notice::History(found.unwrap_or_default()));
            }
            Request::Prompts => {
                let joined = self.joined(client);
                let found = current.and_then(|id| self.sessions.iter().find(|s| s.id == id)).map(|s| lines::prompts(&s.term.lock(), joined));
                reply(self, Notice::Prompts(found.unwrap_or_default()));
            }
            Request::CommandOutput { below } => {
                let joined = self.joined(client);
                let text = current.and_then(|id| self.sessions.iter().find(|s| s.id == id)).map(|s| {
                    let term = s.term.lock();
                    lines::command_output(&term, lines::row_below(&term, below, joined))
                });
                reply(self, Notice::CommandOutput(text.unwrap_or_default()));
            }
            Request::Subscribe => {
                if let Some(c) = self.clients.get_mut(&client) {
                    c.subscribed = true;
                }
                reply(self, Notice::Sessions(self.list()));
            }
            Request::Focus(focused) => {
                if let Some(id) = current.filter(|_| focused) {
                    self.own(client, id);
                    self.list_changed();
                }
            }
            Request::HistoryOf { name } => match self.by_name(&name).and_then(|id| self.sessions.iter().find(|s| s.id == id)) {
                Some(s) => {
                    let found = lines::history(&s.term.lock(), false);
                    reply(self, Notice::History(found));
                }
                None => reply(self, Notice::Error(format!("no session {name}"))),
            },
            Request::CommandOutputOf { name, below } => match self.by_name(&name).and_then(|id| self.sessions.iter().find(|s| s.id == id)) {
                Some(s) => {
                    let text = lines::output_of(&s.term.lock(), below);
                    reply(self, Notice::CommandOutput(text));
                }
                None => reply(self, Notice::Error(format!("no session {name}"))),
            },
            Request::Peek { name, offset, rows } => {
                let screen = self
                    .by_name(&name)
                    .and_then(|id| self.sessions.iter().find(|s| s.id == id))
                    .map(|s| screen::peek(&s.term.lock(), offset, rows.max(1) as usize));
                reply(self, Notice::Peek { name, screen });
            }
            Request::Cwd => {
                let s = current.and_then(|id| self.sessions.iter().find(|s| s.id == id));
                let cwd = s.and_then(|s| s.cwd.clone().or_else(|| pty::cwd_of(s.pid)));
                reply(self, Notice::Cwd(cwd));
            }
            Request::Environment(vars) => {
                let env = vars
                    .iter()
                    .filter_map(|v| {
                        let at = v.iter().position(|&b| b == b'=')?;
                        Some((proto::os_string(&v[..at]), proto::os_string(&v[at + 1..])))
                    })
                    .collect();
                if let Some(c) = self.clients.get_mut(&client) {
                    c.env = Some(env);
                }
            }
            Request::RedrawPrompts => {
                let mut done = proto::Redrawn::default();
                for s in self.sessions.iter_mut().filter(|s| s.ended.is_none()) {
                    let front = pty::in_front(s.fd, s.pid);
                    match lines::newest_prompt(&s.term.lock()) {
                        Some(true) if front => {
                            s.send(Msg::Input(proto::REDRAW.into()));
                            done.now.push(s.name.clone());
                        }
                        Some(_) => done.next.push(s.name.clone()),
                        None => done.without.push(s.name.clone()),
                    }
                }
                reply(self, Notice::Redrawn(done));
            }
            Request::Colors(colors) => {
                if let Some(s) = current.and_then(|id| self.session(id)) {
                    s.colors = colors;
                }
            }
            Request::ClearHistory => {
                if let Some(id) = current {
                    self.clear_history(id);
                }
            }
            // An old window asks for the program this daemon already is: nothing to become.
            Request::Upgrade { program } if proto::stamp(&program) == self.build => {
                reply(self, Notice::Error(format!("already running {}", program.display())));
            }
            #[cfg(unix)]
            Request::Upgrade { program } => {
                let err = self.upgrade(&program);
                reply(self, Notice::Error(format!("could not become {}: {err}", program.display())));
            }
            // Nothing hands a ConPTY over: with none running this daemon ends for the new one,
            // which the client starts once the connection closes.
            #[cfg(windows)]
            Request::Upgrade { .. } => {
                let running: Vec<&str> = self.sessions.iter().filter(|s| s.ended.is_none()).map(|s| s.name.as_str()).collect();
                if running.is_empty() {
                    let _ = std::fs::remove_file(proto::socket_path());
                    std::process::exit(0);
                }
                reply(self, Notice::Error(format!("sessions run on the older subline-terminald ({}): end them for the new one", running.join(", "))));
            }
        }
    }

    /// The history goes; outside a full-screen program the rows above the newest prompt (the
    /// shell in front) or the cursor's row go first, so that line ends up at the top.
    fn clear_history(&mut self, id: u64) {
        let Some(s) = self.session(id) else { return };
        let front = s.ended.is_none() && pty::in_front(s.fd, s.pid);
        let mut term = s.term.lock();
        if !term.mode().contains(alacritty_terminal::term::TermMode::ALT_SCREEN) {
            let cursor = term.grid().cursor.point.line.0;
            let rows = term.grid().screen_lines() as i32;
            let prompt = front.then(|| lines::prompts(&term, false).first().map(|&up| rows - 1 - up as i32)).flatten();
            let top = prompt.filter(|row| (0..=cursor).contains(row)).unwrap_or(cursor);
            if top > 0 {
                Processor::<StdSyncHandler>::new().advance(&mut *term, format!("\x1b[{top}S\x1b[{top}A").as_bytes());
            }
        }
        scrolled(&mut term, &mut s.scrolled);
        Processor::<StdSyncHandler>::new().advance(&mut *term, b"\x1b[3J");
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
        s.send(Msg::Shutdown);
        if s.ended.is_none() {
            pty::hang_up(s.pid);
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

    fn event(&mut self, id: u64, event: Ev, dirty: &mut HashSet<u64>) {
        let attached = self.attached(id);
        let answers = self.answers(id);
        let Some(s) = self.session(id) else { return };
        let event = match event {
            Ev::Term(event) => event,
            Ev::Found(notes::Found::Notify(title, body)) => {
                if attached == 0 {
                    let name = s.name.clone();
                    for c in self.clients.values().filter(|c| c.subscribed) {
                        let _ = c.out.send(Notice::Elsewhere { name: name.clone(), title: title.clone(), body: body.clone() });
                    }
                    return;
                }
                return self.tell_owner(id, Notice::Notify { title, body });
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
            Event::Title(title) => {
                s.title = title.clone();
                self.tell_attached(id, Notice::Title(title));
                self.list_changed();
            }
            Event::ResetTitle => {
                s.title.clear();
                self.tell_attached(id, Notice::Title(String::new()));
                self.list_changed();
            }
            Event::Bell if attached == 0 => {
                s.bell = true;
                self.list_changed();
            }
            Event::Bell => self.tell_owner(id, Notice::Bell),
            Event::PtyWrite(_) | Event::ColorRequest(..) | Event::TextAreaSizeRequest(_) if !answers => {}
            Event::PtyWrite(text) => s.send(Msg::Input(text.into_bytes().into())),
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
                dirty.insert(id);
                self.tell_attached(id, Notice::Exited { code });
                self.list_changed();
            }
            _ => {}
        }
    }
}

/// A panic answering one client leaves the other sessions served, not every thread after it.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Session events, shown to the clients at most once a frame and soon after output settles.
fn pump(daemon: Arc<Mutex<Daemon>>, events: mpsc::Receiver<(u64, Ev)>) {
    let mut dirty = HashSet::new();
    let mut since: Option<Instant> = None;
    loop {
        let wait = match since {
            Some(t) => FRAME.saturating_sub(t.elapsed()).min(SETTLE),
            None => Duration::from_secs(3600),
        };
        match events.recv_timeout(wait) {
            Ok((id, event)) => {
                locked(&daemon).event(id, event, &mut dirty);
                if !dirty.is_empty() {
                    since.get_or_insert_with(Instant::now);
                }
                if since.is_none_or(|t| t.elapsed() < FRAME) {
                    continue;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        let mut d = locked(&daemon);
        let shown: Vec<u64> = d.clients.iter().filter(|(_, c)| c.session.is_some_and(|s| dirty.contains(&s))).map(|(id, _)| *id).collect();
        for client in shown {
            d.show(client);
        }
        dirty.clear();
        since = None;
    }
}

/// Sends a client's notices in order; of screens waiting together only the last goes, and of
/// that only the rows changed since the screen it last sent, when that is all that changed.
fn writer(mut stream: Stream, notices: mpsc::Receiver<Notice>) {
    let mut sent: Option<proto::Screen> = None;
    while let Ok(first) = notices.recv() {
        let mut batch = vec![first];
        batch.extend(notices.try_iter());
        let last_screen = batch.iter().rposition(|n| matches!(n, Notice::Screen(_)));
        // The lines the screens left out were moved by still move the one sent.
        let mut scrolled = 0;
        for (i, notice) in batch.into_iter().enumerate() {
            let notice = match notice {
                Notice::Screen(s) if Some(i) != last_screen => {
                    scrolled += s.scrolled;
                    continue;
                }
                Notice::Screen(mut screen) => {
                    screen.scrolled += std::mem::take(&mut scrolled);
                    let rows = sent.as_ref().and_then(|s| s.rows_to(&screen));
                    sent = Some(screen.clone());
                    match rows {
                        Some(rows) => Notice::Rows(rows),
                        None => Notice::Screen(screen),
                    }
                }
                // Another session's screen comes next: whole.
                n @ Notice::Attached { .. } => {
                    sent = None;
                    n
                }
                n => n,
            };
            if proto::write(&mut stream, &notice).is_err() {
                return;
            }
        }
    }
}

fn serve(daemon: Arc<Mutex<Daemon>>, id: u64, mut stream: Stream) {
    let Ok(out) = stream.try_clone() else { return };
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || writer(out, rx));
    locked(&daemon).clients.insert(
        id,
        Client {
            out: tx,
            session: None,
            offset: 0,
            above: 0,
            seen_scrolled: None,
            unwrapped: false,
            anchor: None,
            env: None,
            size: None,
            subscribed: false,
            bytes: false,
        },
    );
    while let Ok(Some(request)) = proto::read::<Request>(&mut stream) {
        locked(&daemon).handle(id, request);
    }
    let mut d = locked(&daemon);
    d.leave(id);
    d.clients.remove(&id);
    d.list_changed();
}

/// The socket, unless another daemon already answers on it.
fn listen() -> io::Result<Option<Listener>> {
    proto::socket_dir()?;
    let path = proto::socket_path();
    if Stream::connect(&path).is_ok() {
        return Ok(None);
    }
    let _ = std::fs::remove_file(&path);
    Listener::bind(&path).map(Some)
}

fn main() {
    #[cfg(unix)]
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(unix)]
    let resumed = match args.as_slice() {
        [flag, state, listener] if flag == "--resume" => match (state.parse::<RawFd>(), listener.parse::<RawFd>()) {
            (Ok(state), Ok(listener)) => {
                // Safety: the listening socket was kept open across the exec for this.
                Some((upgrade::read_state(state), unsafe { Listener::from_raw_fd(listener) }))
            }
            _ => None,
        },
        _ => None,
    };
    #[cfg(windows)]
    let resumed = None::<(io::Result<std::convert::Infallible>, Listener)>;
    let (saved, listener) = match resumed {
        Some((saved, listener)) => (saved.inspect_err(|e| eprintln!("subline-terminald: the older state: {e}")).ok(), listener),
        None => match listen() {
            Ok(Some(l)) => (None, l),
            Ok(None) => return,
            Err(err) => {
                eprintln!("subline-terminald: {}: {err}", proto::socket_path().display());
                std::process::exit(1);
            }
        },
    };
    #[cfg(unix)]
    pty::set_cloexec(listener.as_raw_fd(), true);
    let build = std::env::current_exe().map(|exe| proto::stamp(&exe)).unwrap_or_default();
    let (events, received) = mpsc::channel();
    let daemon = Arc::new(Mutex::new(Daemon {
        sessions: Vec::new(),
        clients: HashMap::new(),
        next: 1,
        events,
        #[cfg(unix)]
        listener: listener.as_raw_fd(),
        build,
        pushed_ms: 0,
    }));
    #[cfg(unix)]
    if let Some(saved) = saved {
        locked(&daemon).resume(saved);
    }
    #[cfg(windows)]
    let _ = saved;
    {
        let daemon = daemon.clone();
        thread::spawn(move || pump(daemon, received));
    }
    for (id, stream) in (1..).zip(listener.incoming()) {
        let Ok(stream) = stream else { continue };
        let daemon = daemon.clone();
        thread::spawn(move || serve(daemon, id, stream));
    }
}
