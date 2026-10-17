//! subline-terminald: keeps terminal sessions alive while no window shows them. Each session is
//! a program on a PTY whose output is read and understood here all the time; a client attached
//! to it gets the screen it looks at and sends what is typed.

mod screen;

use std::{
    collections::{HashMap, HashSet},
    io,
    os::unix::net::{UnixListener, UnixStream},
    sync::{Arc, Mutex, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use alacritty_terminal::{
    Term,
    event::{Event, EventListener, WindowSize},
    event_loop::{EventLoop, EventLoopSender, Msg, State as LoopState},
    sync::FairMutex,
    term::{Config, test::TermSize},
    tty,
};
use subline_terminal_proto::{self as proto, Notice, Request, SessionInfo, Size};

const HISTORY: usize = 10_000;
/// Output that comes close together is shown once.
const SETTLE: Duration = Duration::from_millis(4);
const FRAME: Duration = Duration::from_millis(16);

#[derive(Clone)]
struct Proxy {
    session: u64,
    events: mpsc::Sender<(u64, Event)>,
}

impl EventListener for Proxy {
    fn send_event(&self, event: Event) {
        let _ = self.events.send((self.session, event));
    }
}

type Pty = EventLoop<tty::Pty, Proxy>;

struct Session {
    id: u64,
    name: String,
    title: String,
    term: Arc<FairMutex<Term<Proxy>>>,
    pty: EventLoopSender,
    reader: Option<JoinHandle<(Pty, LoopState)>>,
    size: Size,
    ended: Option<Option<i32>>,
    active_ms: u64,
}

impl Session {
    fn info(&self, attached: u32) -> SessionInfo {
        SessionInfo {
            name: self.name.clone(),
            title: self.title.clone(),
            attached,
            ended: self.ended,
            active_ms: self.active_ms,
        }
    }

    fn resize(&mut self, size: Size) {
        if size == self.size || size.cols == 0 || size.rows == 0 {
            return;
        }
        self.size = size;
        self.term
            .lock()
            .resize(TermSize::new(size.cols as usize, size.rows as usize));
        let _ = self.pty.send(Msg::Resize(window_size(size)));
    }
}

fn window_size(size: Size) -> WindowSize {
    WindowSize {
        num_lines: size.rows,
        num_cols: size.cols,
        cell_width: size.cell_width,
        cell_height: size.cell_height,
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

struct Client {
    out: mpsc::Sender<Notice>,
    session: Option<u64>,
    offset: usize,
}

struct Daemon {
    sessions: Vec<Session>,
    clients: HashMap<u64, Client>,
    next: u64,
    events: mpsc::Sender<(u64, Event)>,
}

impl Daemon {
    fn session(&mut self, id: u64) -> Option<&mut Session> {
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    fn by_name(&self, name: &str) -> Option<u64> {
        self.sessions.iter().find(|s| s.name == name).map(|s| s.id)
    }

    fn attached(&self, id: u64) -> u32 {
        self.clients
            .values()
            .filter(|c| c.session == Some(id))
            .count() as u32
    }

    fn list(&self) -> Vec<SessionInfo> {
        self.sessions
            .iter()
            .map(|s| s.info(self.attached(s.id)))
            .collect()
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

    fn spawn(
        &mut self,
        name: String,
        size: Size,
        cwd: Option<std::path::PathBuf>,
    ) -> io::Result<u64> {
        let id = self.next;
        self.next += 1;
        let options = tty::Options {
            shell: None,
            working_directory: cwd.filter(|d| d.is_dir()),
            drain_on_exit: true,
            env: HashMap::from([
                ("TERM".into(), "xterm-256color".into()),
                ("COLORTERM".into(), "truecolor".into()),
            ]),
        };
        let pty = tty::new(&options, window_size(size), id)?;
        let proxy = Proxy {
            session: id,
            events: self.events.clone(),
        };
        let config = Config {
            scrolling_history: HISTORY,
            ..Config::default()
        };
        let term = Arc::new(FairMutex::new(Term::new(
            config,
            &TermSize::new(size.cols as usize, size.rows as usize),
            proxy.clone(),
        )));
        let reader = EventLoop::new(term.clone(), proxy, pty, true, false)?;
        let sender = reader.channel();
        let reader = reader.spawn();
        self.sessions.push(Session {
            id,
            name,
            title: String::new(),
            term,
            pty: sender,
            reader: Some(reader),
            size,
            ended: None,
            active_ms: now_ms(),
        });
        Ok(id)
    }

    /// Sends the client the screen it looks at.
    fn show(&self, client: u64) {
        let Some(c) = self.clients.get(&client) else {
            return;
        };
        let Some(s) = c
            .session
            .and_then(|id| self.sessions.iter().find(|s| s.id == id))
        else {
            return;
        };
        let screen = screen::snapshot(&s.term.lock(), c.offset);
        let _ = c.out.send(Notice::Screen(screen));
    }

    fn tell_attached(&self, id: u64, notice: Notice) {
        for c in self.clients.values().filter(|c| c.session == Some(id)) {
            let _ = c.out.send(notice.clone());
        }
    }

    fn attach(&mut self, client: u64, id: u64, size: Size) {
        let Some(s) = self.session(id) else { return };
        s.resize(size);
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
    }

    fn handle(&mut self, client: u64, request: Request) {
        let reply = |d: &Daemon, n: Notice| {
            if let Some(c) = d.clients.get(&client) {
                let _ = c.out.send(n);
            }
        };
        let current = self.clients.get(&client).and_then(|c| c.session);
        match request {
            Request::Hello { .. } => reply(
                self,
                Notice::Hello {
                    version: proto::VERSION,
                },
            ),
            Request::List => reply(self, Notice::Sessions(self.list())),
            Request::New { name, size, cwd } => {
                let name = self.free_name(name.as_deref());
                match self.spawn(name, size, cwd) {
                    Ok(id) => self.attach(client, id, size),
                    Err(err) => reply(
                        self,
                        Notice::Error(format!("could not start a shell: {err}")),
                    ),
                }
            }
            Request::Attach { name, size } => match self.by_name(&name) {
                Some(id) => self.attach(client, id, size),
                None => reply(self, Notice::Error(format!("no session {name}"))),
            },
            Request::Input(bytes) => {
                if let Some(s) = current.and_then(|id| self.session(id))
                    && s.ended.is_none()
                {
                    let _ = s.pty.send(Msg::Input(bytes.into()));
                }
            }
            Request::Resize(size) => {
                if let Some(s) = current.and_then(|id| self.session(id)) {
                    s.resize(size);
                }
                self.show(client);
            }
            Request::Scroll { offset } => {
                if let Some(c) = self.clients.get_mut(&client) {
                    c.offset = offset;
                }
                self.show(client);
            }
            Request::Detach => {
                if let Some(c) = self.clients.get_mut(&client) {
                    c.session = None;
                }
            }
            Request::Kill { name } => match self.by_name(&name) {
                Some(id) => self.kill(id),
                None => reply(self, Notice::Error(format!("no session {name}"))),
            },
            Request::Rename { from, to } => {
                let to = to.trim().to_owned();
                if to.is_empty() || self.by_name(&to).is_some() {
                    reply(
                        self,
                        Notice::Error(format!("the name {to:?} is taken or empty")),
                    );
                } else if let Some(s) = self.sessions.iter_mut().find(|s| s.name == from) {
                    s.name = to.clone();
                    let id = s.id;
                    self.tell_attached(id, Notice::Attached { name: to });
                } else {
                    reply(self, Notice::Error(format!("no session {from}")));
                }
            }
        }
    }

    /// Ends the program (the PTY hangs up when its reader goes) and forgets the session.
    fn kill(&mut self, id: u64) {
        let Some(i) = self.sessions.iter().position(|s| s.id == id) else {
            return;
        };
        let mut s = self.sessions.remove(i);
        let _ = s.pty.send(Msg::Shutdown);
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

    fn event(&mut self, id: u64, event: Event, dirty: &mut HashSet<u64>) {
        let Some(s) = self.session(id) else { return };
        match event {
            Event::Wakeup => {
                s.active_ms = now_ms();
                dirty.insert(id);
            }
            Event::Title(title) => {
                s.title = title.clone();
                self.tell_attached(id, Notice::Title(title));
            }
            Event::ResetTitle => {
                s.title.clear();
                self.tell_attached(id, Notice::Title(String::new()));
            }
            Event::Bell => self.tell_attached(id, Notice::Bell),
            Event::PtyWrite(text) => {
                let _ = s.pty.send(Msg::Input(text.into_bytes().into()));
            }
            Event::TextAreaSizeRequest(format) => {
                let text = format(window_size(s.size));
                let _ = s.pty.send(Msg::Input(text.into_bytes().into()));
            }
            Event::ChildExit(status) => {
                let code = status.code();
                s.ended = Some(code);
                dirty.insert(id);
                self.tell_attached(id, Notice::Exited { code });
            }
            _ => {}
        }
    }
}

/// Session events, shown to the clients at most once a frame and soon after output settles.
fn pump(daemon: Arc<Mutex<Daemon>>, events: mpsc::Receiver<(u64, Event)>) {
    let mut dirty = HashSet::new();
    let mut since: Option<Instant> = None;
    loop {
        let wait = match since {
            Some(t) => FRAME.saturating_sub(t.elapsed()).min(SETTLE),
            None => Duration::from_secs(3600),
        };
        match events.recv_timeout(wait) {
            Ok((id, event)) => {
                daemon.lock().unwrap().event(id, event, &mut dirty);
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
        let d = daemon.lock().unwrap();
        let shown: Vec<u64> = d
            .clients
            .iter()
            .filter(|(_, c)| c.session.is_some_and(|s| dirty.contains(&s)))
            .map(|(id, _)| *id)
            .collect();
        for client in shown {
            d.show(client);
        }
        dirty.clear();
        since = None;
    }
}

/// Sends a client's notices in order; of screens waiting together only the last goes.
fn writer(mut stream: UnixStream, notices: mpsc::Receiver<Notice>) {
    while let Ok(first) = notices.recv() {
        let mut batch = vec![first];
        batch.extend(notices.try_iter());
        let last_screen = batch.iter().rposition(|n| matches!(n, Notice::Screen(_)));
        for (i, notice) in batch.iter().enumerate() {
            if matches!(notice, Notice::Screen(_)) && Some(i) != last_screen {
                continue;
            }
            if proto::write(&mut stream, notice).is_err() {
                return;
            }
        }
    }
}

fn serve(daemon: Arc<Mutex<Daemon>>, id: u64, mut stream: UnixStream) {
    let Ok(out) = stream.try_clone() else { return };
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || writer(out, rx));
    daemon.lock().unwrap().clients.insert(
        id,
        Client {
            out: tx,
            session: None,
            offset: 0,
        },
    );
    while let Ok(Some(request)) = proto::read::<Request>(&mut stream) {
        daemon.lock().unwrap().handle(id, request);
    }
    daemon.lock().unwrap().clients.remove(&id);
}

/// The socket, unless another daemon already answers on it.
fn listen() -> io::Result<Option<UnixListener>> {
    proto::socket_dir()?;
    let path = proto::socket_path();
    if UnixStream::connect(&path).is_ok() {
        return Ok(None);
    }
    let _ = std::fs::remove_file(&path);
    UnixListener::bind(&path).map(Some)
}

fn main() {
    let listener = match listen() {
        Ok(Some(l)) => l,
        Ok(None) => return,
        Err(err) => {
            eprintln!(
                "subline-terminald: {}: {err}",
                proto::socket_path().display()
            );
            std::process::exit(1);
        }
    };
    let (events, received) = mpsc::channel();
    let daemon = Arc::new(Mutex::new(Daemon {
        sessions: Vec::new(),
        clients: HashMap::new(),
        next: 1,
        events,
    }));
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
