//! An embedded view attaches only to the daemon already running on this machine.

use std::{
    io::{self, Read},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use subline_terminal_core::view::{ConnKind, Connector};
use subline_terminal_proto::{self as proto, Notice, Request, SessionId, Stream, env::SessionEnv, remote::ask::Talk};

const WAIT: Duration = Duration::from_secs(2);

/// The deadline covers partial frames as well as the wait for the first byte.
struct Exchange {
    stream: Stream,
    by: Instant,
}

impl Read for Exchange {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.stream.set_read_timeout(Some(self.remaining()?))?;
        self.stream.read(buf)
    }
}

impl Exchange {
    fn remaining(&self) -> io::Result<Duration> {
        let left = self.by.saturating_duration_since(Instant::now());
        if left.is_zero() { Err(io::Error::new(io::ErrorKind::TimedOut, "the local daemon did not answer in time")) } else { Ok(left) }
    }

    fn ask(&mut self, request: Request) -> io::Result<Notice> {
        self.stream.set_write_timeout(Some(self.remaining()?))?;
        proto::write(&mut self.stream, &request)?;
        match proto::read(self)? {
            Some(Notice::Error(why)) => Err(io::Error::other(why)),
            Some(notice) => Ok(notice),
            None => Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the local daemon closed the connection")),
        }
    }

    fn hello(stream: Stream) -> io::Result<Self> {
        let mut exchange = Self { stream, by: Instant::now() + WAIT };
        match exchange.ask(Request::Hello { version: proto::VERSION })? {
            Notice::Hello { version, .. } if version == proto::VERSION => Ok(exchange),
            Notice::Hello { version, .. } => {
                Err(io::Error::new(io::ErrorKind::InvalidData, format!("the local daemon speaks protocol {version}, expected {}", proto::VERSION)))
            }
            _ => Err(io::Error::new(io::ErrorKind::InvalidData, "expected hello from the local daemon")),
        }
    }

    fn into_client(self) -> io::Result<Stream> {
        self.stream.set_read_timeout(None)?;
        self.stream.set_write_timeout(None)?;
        Ok(self.stream)
    }

    fn name(mut self, id: SessionId) -> io::Result<String> {
        let Notice::Sessions(list) = self.ask(Request::List)? else {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "expected the local daemon's session list"));
        };
        list.into_iter()
            .find(|s| s.id == id && s.ended.is_none())
            .map(|s| s.name)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("no running local session with id {id}")))
    }
}

fn open() -> io::Result<Exchange> {
    Exchange::hello(Stream::connect(proto::paths::local_socket_path())?)
}

/// The current name of a running session. The lookup neither subscribes nor attaches.
pub(super) fn resolve(id: SessionId) -> io::Result<String> {
    open()?.name(id)
}

/// New sessions use the daemon's environment, not the embedding process's.
pub(super) struct Local;

impl Connector for Local {
    fn connect(&mut self, _: ConnKind, _: &SessionEnv) -> io::Result<Stream> {
        open()?.into_client()
    }

    fn client_of_running_daemon(&self, _: &Path) -> Option<PathBuf> {
        None
    }

    fn machine(&self) -> Option<String> {
        None
    }

    fn machines(&self) -> Vec<String> {
        Vec::new()
    }

    fn reacher(&self, _: &str, _: Talk) -> Box<dyn FnOnce() -> Result<(), String> + Send> {
        Box::new(|| Err("embedded views use only the local daemon".into()))
    }

    fn let_go(&self, _: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(version: u32) -> (Stream, Stream) {
        let (client, mut daemon) = Stream::pair().unwrap();
        daemon.set_read_timeout(Some(WAIT)).unwrap();
        daemon.set_write_timeout(Some(WAIT)).unwrap();
        proto::write(&mut daemon, &Notice::Hello { version, build: String::new() }).unwrap();
        (client, daemon)
    }

    fn requests(mut daemon: Stream, expected: &[Request]) {
        for request in expected {
            assert_eq!(proto::read::<Request>(&mut daemon).unwrap().as_ref(), Some(request));
        }
        assert_eq!(proto::read::<Request>(&mut daemon).unwrap(), None);
    }

    #[test]
    fn a_version_mismatch_ends_the_exchange_after_hello() {
        let (client, daemon) = pair(proto::VERSION + 1);
        assert!(matches!(Exchange::hello(client), Err(e) if e.kind() == io::ErrorKind::InvalidData));
        requests(daemon, &[Request::Hello { version: proto::VERSION }]);
    }

    #[test]
    fn the_interactive_connection_has_no_handshake_timeout_or_environment_request() {
        let (client, daemon) = pair(proto::VERSION);
        let client = Exchange::hello(client).unwrap().into_client().unwrap();
        assert_eq!(client.read_timeout().unwrap(), None);
        assert_eq!(client.write_timeout().unwrap(), None);
        drop(client);
        requests(daemon, &[Request::Hello { version: proto::VERSION }]);
    }

    fn lookup(id: u64) -> io::Result<String> {
        let live = proto::SessionInfo {
            id: SessionId(7),
            name: "work".into(),
            title: String::new(),
            attached: 0,
            ended: None,
            active_ms: 0,
            used_ms: 0,
            unseen: false,
            bell: false,
            cwd: None,
            program: None,
            status: None,
            notified_ms: 0,
            progress: None,
            parent: None,
            tail: Vec::new(),
            folded: false,
            pid: None,
            dir: None,
            said_ms: None,
            told: None,
            hook_ms: None,
            agents: Vec::new(),
            locks: Vec::new(),
            permissions: Vec::new(),
            taken_ms: None,
            muted: false,
            out_of_memory: false,
            background: None,
        };
        let ended = proto::SessionInfo { id: SessionId(3), name: "old".into(), ended: Some(proto::Exit { code: Some(0) }), ..live.clone() };
        let (client, mut daemon) = pair(proto::VERSION);
        proto::write(&mut daemon, &Notice::Sessions(vec![ended, live])).unwrap();
        let name = Exchange::hello(client)?.name(SessionId(id));
        requests(daemon, &[Request::Hello { version: proto::VERSION }, Request::List]);
        name
    }

    #[test]
    fn lookup_returns_the_live_ids_current_name() {
        assert_eq!(lookup(7).unwrap(), "work");
    }

    #[test]
    fn ended_and_missing_ids_do_not_resolve() {
        for id in [3, 9] {
            assert_eq!(lookup(id).unwrap_err().kind(), io::ErrorKind::NotFound);
        }
    }
}
