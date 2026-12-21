//! The window's connections to the daemon: one of the window's own (the list, ending and
//! renaming sessions, looking at one from the list), and one for each pane (the session it
//! shows).

use std::{
    io,
    path::{Path, PathBuf},
    time::Instant,
};

use subline_terminal_proto::{self as proto, Request, env::SessionEnv};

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

    /// What reaches `host` with ssh, run on a thread of its own: why it could not.
    fn reacher(&self, host: &str) -> Box<dyn FnOnce() -> Result<(), String> + Send>;

    /// The connection to `host` let go: it ends once nothing uses it ([`proto::remote::let_go`]).
    fn let_go(&self, host: &str);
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

    fn reacher(&self, host: &str) -> Box<dyn FnOnce() -> Result<(), String> + Send> {
        let host = host.to_owned();
        Box::new(move || proto::remote::reach_quietly(&host))
    }

    fn let_go(&self, host: &str) {
        if let Err(err) = proto::remote::let_go(host) {
            eprintln!("subline-terminal: the connection to {host} is not let go: {err}");
        }
    }
}

/// What opens the connections and how many it has opened, the window's own, and until when
/// they are tried again after the daemon went.
pub(super) struct Conns {
    opener: Opener,
    /// The window's own connection: the list, and what is done to sessions not shown.
    pub(super) window: Conn,
    /// The daemon went and no connection is open: until when they are tried again.
    pub(super) reconnecting: Option<Instant>,
}

struct Opener {
    connector: Box<dyn Connector>,
    made: u64,
}

impl Opener {
    fn open(&mut self, kind: ConnKind, env: &SessionEnv, out: &mut Vec<Effect>) -> io::Result<Conn> {
        let stream = self.connector.connect(kind, env)?;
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
        Ok(Self { opener, window, reconnecting: None })
    }

    /// A pane's connection, its sessions started in `env`: the window is asked to read it.
    pub(super) fn open_pane(&mut self, env: &SessionEnv, out: &mut Vec<Effect>) -> io::Result<Conn> {
        self.opener.open(ConnKind::Pane, env, out)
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

    /// `host` reached with ssh on a thread of its own, what it comes to read as a connection's
    /// (`Effect::Listen`): `Notice::Error` with why it could not, then the end; the end alone
    /// when it was reached.
    pub(super) fn reach(&mut self, host: &str, out: &mut Vec<Effect>) -> io::Result<ConnId> {
        let (ours, mut theirs) = proto::Stream::pair()?;
        let reach = self.opener.connector.reacher(host);
        std::thread::spawn(move || {
            if let Err(why) = reach() {
                let _ = proto::write(&mut theirs, &proto::Notice::Error(why));
            }
        });
        self.opener.made += 1;
        let id = ConnId(self.opener.made);
        out.push(Effect::Listen(id, ours));
        Ok(id)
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
