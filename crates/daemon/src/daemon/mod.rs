//! The sessions and the clients, and what a client's requests and a session's events do to them.

mod attention;
mod awake;
mod beside;
mod clients;
mod events;
#[cfg(unix)]
mod hot_restart;
mod locks;
mod permissions;
mod push;
mod requests;
mod sessions;
mod tree;
mod windows;

#[cfg(unix)]
use std::os::fd::RawFd;
use std::{
    collections::{HashMap, HashSet},
    thread::JoinHandle,
};

use subline_terminal_proto::{self as proto, Notice, SessionInfo};

use self::clients::{Client, Feed};
use crate::{awake::Awake, push::Pushes, settings::SettingsFile};
use crate::{
    ids::{ClientId, SessionId},
    layouts::KeptLayouts,
    program::Events,
    session::{Session, now_ms},
};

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
    hot_restart_into: Option<(std::path::PathBuf, ClientId)>,
    /// The programs of sessions ended, being waited out.
    ending: Vec<JoinHandle<()>>,
    /// The layouts of windows that closed.
    layouts: KeptLayouts,
    /// The sessions asked to be shown beside another, until the window told answers.
    waiting: beside::Waiting,
    locks: crate::locks::Locks,
    permissions: crate::permissions::Permissions,
    /// Until when the windows that showed a session before a hot restart are waited for
    /// (`Session::awaited`), milliseconds since the Unix epoch.
    awaited_until: Option<u64>,
    settings: SettingsFile,
    awake: Awake,
    memory: crate::memory::Watch,
    windows: windows::Numbers,
    pushes: Pushes,
    /// When somebody was last known to be at a window, milliseconds since the Unix epoch.
    here_ms: u64,
    /// What went wrong with nobody to tell: for the next window.
    trouble: Option<String>,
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
            hot_restart_into: None,
            ending: Vec::new(),
            layouts: KeptLayouts::default(),
            waiting: beside::Waiting::default(),
            locks: crate::locks::Locks::default(),
            permissions: crate::permissions::Permissions::default(),
            awaited_until: None,
            settings: SettingsFile::default(),
            awake: Awake::default(),
            memory: crate::memory::Watch::start(),
            windows: windows::Numbers::default(),
            pushes: Pushes::default(),
            here_ms: 0,
            trouble: None,
        }
    }

    /// The clients showing the sessions in `changed` are sent their screens.
    pub(crate) fn show_changed(&mut self, changed: &HashSet<SessionId>) {
        let shown = self.clients.iter().filter(|(_, c)| c.session.is_some_and(|s| changed.contains(&s))).map(|(k, _)| *k).collect();
        self.show_each(shown);
        let history = self.settings.now().history;
        for s in self.sessions.iter_mut().filter(|s| changed.contains(&s.id)) {
            s.program.keep_history(history);
            self.stale |= s.look_at_tail() && s.program.said.is_none();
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

    /// The windows that have not attached again in time after a hot restart are no longer
    /// counted: how long until then, while any is waited for.
    pub(crate) fn windows_due(&mut self) -> Option<std::time::Duration> {
        let (until, now) = (self.awaited_until?, now_ms());
        let waiting = self.sessions.iter().any(|s| s.awaited > 0);
        if waiting && now < until {
            return Some(std::time::Duration::from_millis(until - now));
        }
        self.awaited_until = None;
        if waiting {
            self.sessions.iter_mut().for_each(|s| s.awaited = 0);
            self.list_changed();
        }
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
        self.viewers(id).count() as u32
    }

    /// The clients showing session `id`.
    fn viewers(&self, id: SessionId) -> impl Iterator<Item = (ClientId, &Client)> {
        self.clients.iter().filter(move |(_, c)| c.shows(id)).map(|(k, c)| (*k, c))
    }

    /// The client that owns session `id`, while it still shows it.
    fn owner_client(&self, id: SessionId) -> Option<(ClientId, &Client)> {
        let owner = self.session(id)?.owner?;
        self.clients.get(&owner).filter(|c| c.shows(id)).map(|c| (owner, c))
    }

    /// Each of `clients` is sent its screen.
    fn show_each(&mut self, clients: Vec<ClientId>) {
        for client in clients {
            self.show(client);
        }
    }

    /// What an agent that ended told of itself goes. One that was not in front writes nothing
    /// as it ends, and nothing else has its session looked at.
    fn look_at_agents(&mut self) {
        let ended = self.sessions.iter_mut().filter_map(|s| s.program.agent_ended().then_some(())).count();
        if ended > 0 {
            self.list_changed();
        }
    }

    fn list(&self) -> Vec<SessionInfo> {
        let info =
            |s: &Session| SessionInfo { locks: self.locks.of_session(s.id), permissions: self.permissions.of_session(s.id), ..s.info(self.attached(s.id)) };
        self.sessions.iter().map(info).collect()
    }

    /// A free name from `names` for an unnamed shell, with numbers as a fallback.
    fn free_name(&self, wanted: Option<&str>) -> String {
        if let Some(name) = wanted.map(str::trim).filter(|n| !n.is_empty())
            && self.by_name(name).is_none()
        {
            return name.to_owned();
        }
        let base = wanted.map(str::trim).filter(|n| !n.is_empty());
        if base.is_none()
            && let Ok(names) = proto::names::free(1, |n| self.by_name(n).is_some())
        {
            return names[0].to_owned();
        }
        (1..)
            .map(|n| match base {
                Some(b) => format!("{b}-{n}"),
                None => n.to_string(),
            })
            .find(|n| self.by_name(n).is_none())
            .expect("a free name")
    }

    /// To the clients showing session `id`; of those drawing it as bytes, only what the bytes
    /// do not tell.
    fn tell_attached(&self, id: SessionId, notice: Notice) {
        let told = !matches!(notice, Notice::Attached { .. } | Notice::Exited(_));
        for (_, c) in self.viewers(id).filter(|(_, c)| !(c.draws_bytes() && told)) {
            let _ = c.out.send(notice.clone());
        }
    }

    /// To the window that owns the session, else to every window showing it; nowhere when a
    /// client drawing it as bytes owns it (its terminal had the bytes).
    fn tell_owner(&self, id: SessionId, notice: Notice) {
        match self.owner_client(id) {
            Some((_, c)) if c.draws_bytes() => {}
            Some((_, c)) => drop(c.out.send(notice)),
            None => self.tell_attached(id, notice),
        }
    }

    /// Whether this daemon answers the program's questions for session `id`: not while a
    /// client drawing it as bytes owns it, whose terminal answers them itself.
    fn answers(&self, id: SessionId) -> bool {
        !self.owner_client(id).is_some_and(|(_, c)| c.draws_bytes())
    }
    /// The sessions to the clients that subscribed.
    fn list_changed(&mut self) {
        self.pushed_ms = now_ms();
        self.stale = false;
        self.states_moved();
        let list = self.list();
        for c in self.clients.values().filter(|c| c.subscribed) {
            let _ = c.out.send(Notice::Sessions(list.clone()));
        }
    }
}
