//! The window's connections to the daemon: one of the window's own (the list, ending and
//! renaming sessions, looking at one from the list), and one for each pane (the session it
//! shows).

use std::{
    io,
    path::{Path, PathBuf},
};

use subline_terminal_proto::{self as proto, Request};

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
    fn connect(&mut self, kind: ConnKind) -> io::Result<proto::Stream>;

    /// When the daemon went for another build's: that build's client, to take the window's
    /// place, when it is not `own`.
    fn successor(&self, own: &Path) -> Option<PathBuf>;
}

/// The daemon of a window on the desktop: the window's connection starts it when none answers
/// and upgrades it when it is another build's; the panes' connect to the one it found.
pub struct Daemon;

impl Connector for Daemon {
    fn connect(&mut self, kind: ConnKind) -> io::Result<proto::Stream> {
        match kind {
            ConnKind::Window => proto::connect_or_start(),
            ConnKind::Pane => proto::connect(),
        }
    }

    fn successor(&self, own: &Path) -> Option<PathBuf> {
        proto::client_of_running_daemon(own, std::env::var_os("PATH").as_deref())
    }
}

/// The connector, and how many connections it has opened.
pub(super) struct Conns {
    connector: Box<dyn Connector>,
    made: u64,
}

impl Conns {
    pub(super) fn new(connector: Box<dyn Connector>) -> Self {
        Self { connector, made: 0 }
    }

    /// A connection of `kind`, telling the daemon `env` first when given: the window is asked to
    /// read it.
    pub(super) fn open(&mut self, kind: ConnKind, env: Option<Vec<Vec<u8>>>, out: &mut Vec<Effect>) -> io::Result<Conn> {
        let mut stream = self.connector.connect(kind)?;
        if let Some(env) = env {
            proto::write(&mut stream, &Request::Environment(env))?;
        }
        let reader = stream.try_clone()?;
        self.made += 1;
        let id = ConnId(self.made);
        out.push(Effect::Listen(id, reader));
        Ok(Conn { id, stream: Some(stream) })
    }

    /// The window's connection and `panes` more, each telling the daemon `env` first when
    /// given: all of them, or none (and nothing for the window to read) when one could not be
    /// opened.
    pub(super) fn open_all(&mut self, panes: usize, env: Option<&Vec<Vec<u8>>>, out: &mut Vec<Effect>) -> io::Result<(Conn, Vec<Conn>)> {
        let before = out.len();
        let mut all = || -> io::Result<(Conn, Vec<Conn>)> {
            let window = self.open(ConnKind::Window, None, out)?;
            let panes = (0..panes).map(|_| self.open(ConnKind::Pane, env.cloned(), out)).collect::<io::Result<_>>()?;
            Ok((window, panes))
        };
        let opened = all();
        if opened.is_err() {
            out.truncate(before);
        }
        opened
    }

    pub(super) fn successor(&self, own: &Path) -> Option<PathBuf> {
        self.connector.successor(own)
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

    #[cfg(test)]
    pub(super) fn id(&self) -> ConnId {
        self.id
    }

    pub(super) fn send(&mut self, request: &Request) {
        // A daemon gone (an upgrade) is the reader's to tell: `View::conn_ended` connects again.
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
