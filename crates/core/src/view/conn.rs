//! The window's connections to the daemon: one of the window's own (the list, ending and
//! renaming sessions, looking at one from the list), and one for each pane (the session it
//! shows).

use std::{
    io,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    time::{Instant, SystemTime},
};

use subline_terminal_proto::{
    self as proto, Request,
    env::SessionEnv,
    remote::{
        Again, Refusal, Signs,
        ask::Talk,
        files::{self, Folders, Found, Miss},
        ports::{self, Ports},
        upload::{self, Content, Progress, Trouble},
    },
};

use super::Effect;

/// A connection's number, never taken again in the window: what a connection that went tells
/// is told apart from what the one in its place does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConnId(u64);

impl ConnId {
    #[cfg(test)]
    pub(crate) fn numbered(number: u64) -> Self {
        Self(number)
    }
}

/// Which connection is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnKind {
    Window,
    Pane,
}

/// What a window asks of the machine it is on, another or this one.
#[derive(Debug, Clone, PartialEq)]
pub enum FarAsk {
    /// [`files::find`].
    Find {
        cwd: Option<String>,
        tries: Vec<String>,
        limit: Option<u64>,
    },
    /// [`files::folders`].
    Folders(String),
    /// [`files::top`].
    Top {
        cwd: Option<String>,
    },
    /// [`ports::forward`], not held.
    Forward {
        port: u16,
        local: u16,
    },
    Stop(u16),
}

/// What came of a [`FarAsk`], in the same order.
#[derive(Debug, Clone, PartialEq)]
pub enum FarCame {
    Found(Result<Found, Miss>),
    Folders(Result<Folders, Miss>),
    Top(Result<String, Miss>),
    Forwarded(Result<u16, String>),
    Stopped(Result<(), String>),
}

/// `ask` put to `host`, or to this machine, which has no ports to open.
fn far(host: Option<&str>, ask: FarAsk, progress: &Progress) -> FarCame {
    match (ask, host) {
        (FarAsk::Folders(path), host) => FarCame::Folders(files::folders(host, path)),
        (FarAsk::Find { cwd, tries, limit }, Some(host)) => FarCame::Found(files::find(host, cwd, tries, limit, progress)),
        (FarAsk::Top { cwd }, Some(host)) => FarCame::Top(files::top(host, cwd)),
        (FarAsk::Forward { port, local }, Some(host)) => FarCame::Forwarded(ports::forward(host, port, local, false).map(|(local, _)| local)),
        (FarAsk::Stop(port), Some(host)) => FarCame::Stopped(ports::stop(host, port)),
        (FarAsk::Find { .. }, None) => FarCame::Found(Err(Miss::Missing)),
        (FarAsk::Top { .. }, None) => FarCame::Top(Err(Miss::Missing)),
        (FarAsk::Forward { .. }, None) => FarCame::Forwarded(Err(String::new())),
        (FarAsk::Stop(_), None) => FarCame::Stopped(Err(String::new())),
    }
}

/// What opens the window's connections (`View::new`'s).
pub trait Connector {
    /// A connection whose sessions are started in `env`.
    fn connect(&mut self, kind: ConnKind, env: &SessionEnv) -> io::Result<proto::Stream>;

    /// When the daemon went for another build's: that build's client, to take the window's
    /// place, when it is not `own`.
    fn client_of_running_daemon(&self, own: &Path) -> Option<PathBuf>;

    /// The machine whose daemon the window is on, when it is another
    /// ([`proto::remote::host`]).
    fn machine(&self) -> Option<String>;

    /// The machines a window may be opened on, not the window's own.
    fn machines(&self) -> Vec<String>;

    /// What reaches `host` with ssh, which asks through `talk`, run on a thread of its own: why
    /// it could not.
    fn reacher(&self, host: &str, talk: Talk) -> Box<dyn FnOnce() -> Result<(), String> + Send>;

    /// The connection to `host` let go: it ends once nothing uses it ([`proto::remote::let_go`]).
    fn let_go(&self, host: &str);

    /// What opens `count` connections to `host`'s daemon again after they were lost, run on a
    /// thread of its own; with `talk` when the user asked for it, who then may be asked in turn.
    /// One that knows this machine alone refuses.
    fn attacher(&self, host: &str, _count: usize, _talk: Option<Talk>) -> Box<dyn FnOnce() -> Result<Again, Refusal> + Send> {
        let refusal = Refusal::Failed(format!("{host} is not attached to from here"));
        Box::new(move || Err(refusal))
    }

    /// What tells cheaply that `host` may be reached again.
    fn signs(&self, _host: &str) -> Signs {
        Signs::default()
    }

    /// What copies files to `host`, run on a thread of its own ([`upload::send`]).
    fn sender(&self, host: &str, _files: Vec<Content>, _limit: u64, _progress: Arc<Progress>) -> Box<dyn FnOnce() -> Result<Vec<String>, Trouble> + Send> {
        let trouble = Trouble::Refused(String::new(), format!("{host} is not attached to from here"));
        Box::new(move || Err(trouble))
    }

    /// What puts `ask` to `host`, or to this machine, run on a thread of its own.
    fn asker(&self, host: Option<String>, ask: FarAsk, progress: Arc<Progress>) -> Box<dyn FnOnce() -> FarCame + Send> {
        Box::new(move || far(host.as_deref(), ask, &progress))
    }

    /// The ports of `host`, when they changed since `seen` ([`ports::changed`]).
    fn ports(&self, host: &str, seen: &mut Option<(SystemTime, u64)>) -> Option<Ports> {
        ports::changed(host, seen)
    }
}

/// The daemon of a window on the desktop: the window's connection starts it when none answers
/// and hot restarts it when it is another build's; the panes' connect to the one it found.
pub struct Daemon;

impl Connector for Daemon {
    fn connect(&mut self, kind: ConnKind, env: &SessionEnv) -> io::Result<proto::Stream> {
        match kind {
            ConnKind::Window => proto::client::connect_or_start(env),
            ConnKind::Pane => proto::client::connect(env),
        }
    }

    fn client_of_running_daemon(&self, own: &Path) -> Option<PathBuf> {
        proto::client::client_of_running_daemon(own, std::env::var_os("PATH").as_deref())
    }

    fn machine(&self) -> Option<String> {
        proto::remote::host()
    }

    fn machines(&self) -> Vec<String> {
        crate::machines::known(proto::remote::host().as_deref())
    }

    fn reacher(&self, host: &str, talk: Talk) -> Box<dyn FnOnce() -> Result<(), String> + Send> {
        let host = host.to_owned();
        Box::new(move || proto::remote::reach_from_window(&host, &talk))
    }

    fn let_go(&self, host: &str) {
        if let Err(err) = proto::remote::let_go(host) {
            crate::window::error(&format!("the connection to {host} is not let go: {err}"));
        }
    }

    fn attacher(&self, host: &str, count: usize, talk: Option<Talk>) -> Box<dyn FnOnce() -> Result<Again, Refusal> + Send> {
        let host = host.to_owned();
        Box::new(move || proto::remote::attach(&host, count, talk.as_ref()))
    }

    fn signs(&self, host: &str) -> Signs {
        Signs::of(host)
    }

    fn sender(&self, host: &str, files: Vec<Content>, limit: u64, progress: Arc<Progress>) -> Box<dyn FnOnce() -> Result<Vec<String>, Trouble> + Send> {
        let host = host.to_owned();
        Box::new(move || upload::send(&host, &files, limit, &progress))
    }
}

/// What opens the connections and how many it has opened, the window's own, and until when
/// they are tried again after the daemon went.
pub(super) struct Conns {
    opener: Opener,
    /// The window's own connection: the list, and what is done to sessions not shown.
    pub(super) window: Conn,
    /// This machine's daemon went and no connection is open: until when they are tried again.
    /// Another machine's is `View::lost`'s.
    pub(super) reconnecting: Option<Instant>,
    /// Why no connection can be opened now: another machine's daemon is not attached to.
    pub(super) cut: Option<String>,
}

struct Opener {
    connector: Box<dyn Connector>,
    made: u64,
}

impl Opener {
    fn open(&mut self, kind: ConnKind, env: &SessionEnv, out: &mut Vec<Effect>) -> io::Result<Conn> {
        let stream = self.connector.connect(kind, env)?;
        self.hold(stream, out)
    }

    fn hold(&mut self, stream: proto::Stream, out: &mut Vec<Effect>) -> io::Result<Conn> {
        let reader = stream.try_clone()?;
        self.made += 1;
        let id = ConnId(self.made);
        out.push(Effect::Listen(id, reader));
        Ok(Conn { id, stream: Some(stream) })
    }
}

impl Conns {
    /// The window's connection opened by `connector`, its sessions started in `env`: the
    /// window is asked to read it.
    pub(super) fn new(connector: Box<dyn Connector>, env: &SessionEnv, out: &mut Vec<Effect>) -> io::Result<Self> {
        let mut opener = Opener { connector, made: 0 };
        let window = opener.open(ConnKind::Window, env, out)?;
        Ok(Self { opener, window, reconnecting: None, cut: None })
    }

    /// A pane's connection, its sessions started in `env`: the window is asked to read it.
    pub(super) fn open_pane(&mut self, env: &SessionEnv, out: &mut Vec<Effect>) -> io::Result<Conn> {
        // Not tried: it would hold the window up for as long as ssh takes to give up.
        match &self.cut {
            Some(why) => Err(io::Error::other(why.clone())),
            None => self.opener.open(ConnKind::Pane, env, out),
        }
    }

    /// The connections opened again ([`Connector::attacher`]) taken: the first is the window's,
    /// the others the panes'. The window is asked to read them.
    pub(super) fn adopt(&mut self, streams: Vec<proto::Stream>, out: &mut Vec<Effect>) -> io::Result<Vec<Conn>> {
        let before = out.len();
        let held = streams.into_iter().map(|stream| self.opener.hold(stream, out)).collect::<io::Result<Vec<_>>>();
        let mut held = held.inspect_err(|_| out.truncate(before))?.into_iter();
        self.window = held.next().ok_or_else(|| io::Error::other("no connection was opened"))?;
        Ok(held.collect())
    }

    pub(super) fn ask_far(&mut self, host: Option<String>, ask: FarAsk, progress: Arc<Progress>, out: &mut Vec<Effect>) -> io::Result<Apart<FarCame>> {
        self.apart(|connector, _| connector.asker(host, ask, progress), out)
    }

    pub(super) fn ports(&self, host: &str, seen: &mut Option<(SystemTime, u64)>) -> Option<Ports> {
        self.opener.connector.ports(host, seen)
    }

    pub(super) fn signs(&self, host: &str) -> Signs {
        self.opener.connector.signs(host)
    }

    pub(super) fn attach_again(&mut self, host: &str, panes: usize, asked: bool, out: &mut Vec<Effect>) -> io::Result<Apart<Result<Again, Refusal>>> {
        self.apart(|connector, talk| connector.attacher(host, panes + 1, asked.then_some(talk)), out)
    }

    pub(super) fn send_files(
        &mut self,
        host: &str,
        files: Vec<Content>,
        limit: u64,
        progress: Arc<Progress>,
        out: &mut Vec<Effect>,
    ) -> io::Result<Apart<Result<Vec<String>, Trouble>>> {
        self.apart(|connector, _| connector.sender(host, files, limit, progress), out)
    }

    /// `work` done with a connection of its own, on a thread of its own.
    pub(super) fn with_daemon<T: Send + 'static>(
        &mut self,
        env: &SessionEnv,
        work: impl FnOnce(&mut proto::Stream) -> T + Send + 'static,
        out: &mut Vec<Effect>,
    ) -> io::Result<Apart<T>> {
        if let Some(why) = &self.cut {
            return Err(io::Error::other(why.clone()));
        }
        let mut daemon = self.opener.connector.connect(ConnKind::Pane, env)?;
        self.apart(|_, _| Box::new(move || work(&mut daemon)), out)
    }

    /// The work `of` gives, done on a thread of its own. The window hears its end as a
    /// connection's (`Effect::Listen`), and what it came to is there then; a `Notice::Bell`
    /// before it is a question of ssh's come or gone ([`Apart::talk`]).
    pub(super) fn apart<T: Send + 'static>(
        &mut self,
        of: impl FnOnce(&dyn Connector, Talk) -> Box<dyn FnOnce() -> T + Send>,
        out: &mut Vec<Effect>,
    ) -> io::Result<Apart<T>> {
        let (ours, theirs) = proto::Stream::pair()?;
        let bell = std::sync::Mutex::new(theirs.try_clone()?);
        let talk = Talk::new(move || {
            if let Ok(mut bell) = bell.lock() {
                let _ = proto::write(&mut *bell, &proto::Notice::Bell);
            }
        });
        let work = of(&*self.opener.connector, talk.clone());
        let (gives, comes) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = gives.send(work());
            // Not dropped alone: the bell holds it too.
            let _ = theirs.shutdown(std::net::Shutdown::Both);
        });
        self.opener.made += 1;
        let id = ConnId(self.opener.made);
        out.push(Effect::Listen(id, ours));
        Ok(Apart { id, comes, talk })
    }

    /// The window's connection opened again and `panes` more, their sessions started in `env`:
    /// all of them, or none (and nothing for the window to read) when one could not be opened.
    pub(super) fn reopen(&mut self, panes: usize, env: &SessionEnv, out: &mut Vec<Effect>) -> io::Result<Vec<Conn>> {
        let before = out.len();
        let mut all = || -> io::Result<(Conn, Vec<Conn>)> {
            let window = self.opener.open(ConnKind::Window, env, out)?;
            let panes = (0..panes).map(|_| self.opener.open(ConnKind::Pane, env, out)).collect::<io::Result<_>>()?;
            Ok((window, panes))
        };
        match all() {
            Ok((window, panes)) => {
                self.window = window;
                Ok(panes)
            }
            Err(err) => {
                out.truncate(before);
                Err(err)
            }
        }
    }

    pub(super) fn client_of_running_daemon(&self, own: &Path) -> Option<PathBuf> {
        self.opener.connector.client_of_running_daemon(own)
    }

    pub(super) fn machine(&self) -> Option<String> {
        self.opener.connector.machine()
    }

    pub(super) fn machines(&self) -> Vec<String> {
        self.opener.connector.machines()
    }

    pub(super) fn let_go(&self, host: &str) {
        self.opener.connector.let_go(host);
    }

    /// `host` reached with ssh on a thread of its own: why it could not be.
    pub(super) fn reach(&mut self, host: &str, out: &mut Vec<Effect>) -> io::Result<Apart<Result<(), String>>> {
        self.apart(|connector, talk| connector.reacher(host, talk), out)
    }
}

/// Work on a thread of its own: the number its end is heard under, and what it came to.
pub(super) struct Apart<T> {
    pub(super) id: ConnId,
    comes: mpsc::Receiver<T>,
    /// What its ssh asks.
    pub(super) talk: Talk,
}

impl<T> Apart<T> {
    /// What it came to, once its end was heard; none when it ended without.
    pub(super) fn came(&self) -> Option<T> {
        self.comes.try_recv().ok()
    }
}

/// A connection to the daemon, or one closed: what is sent on it then goes nowhere.
pub(super) struct Conn {
    id: ConnId,
    stream: Option<proto::Stream>,
}

impl Conn {
    /// Whether `id` is this connection's while it is open.
    pub(super) fn is(&self, id: ConnId) -> bool {
        self.id == id && self.stream.is_some()
    }

    /// The connection awaiting a session switch.
    pub(super) fn id(&self) -> ConnId {
        self.id
    }

    pub(super) fn send(&mut self, request: &Request) {
        // A daemon gone (a hot restart) is the reader's to tell: `View::conn_ended` connects again.
        if let Some(stream) = &mut self.stream {
            let _ = proto::write(stream, request);
        }
    }

    pub(super) fn is_open(&self) -> bool {
        self.stream.is_some()
    }

    /// Closed: its reader ends, and what it read is no longer this window's.
    pub(super) fn close(&mut self) {
        if let Some(stream) = self.stream.take() {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
    }
}

impl Drop for Conn {
    /// A reader owns another descriptor for this socket. A host can remove its terminal while
    /// the process stays up, so dropping the writer alone cannot end the reader.
    fn drop(&mut self) {
        self.close();
    }
}
