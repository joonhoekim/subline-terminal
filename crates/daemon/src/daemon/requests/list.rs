//! Requests about the daemon and all its sessions: the list, the client's environment, the
//! prompts drawn again, the layouts kept, and a hot restart.

use std::path::PathBuf;

use subline_terminal_proto::{self as proto, Notice, SavedLayout};

use super::super::Daemon;
use crate::{ids::ClientId, program::Redraw, pty, text};

impl Daemon {
    pub(super) fn hello(&self, client: ClientId) {
        self.reply(client, Notice::Hello { version: proto::VERSION, build: self.build.clone() });
    }

    /// The client is sent the sessions now and whenever they change.
    pub(super) fn subscribe(&mut self, client: ClientId) {
        if let Some(c) = self.clients.get_mut(&client) {
            c.subscribed = true;
        }
        self.reply(client, Notice::Sessions(self.list()));
        self.trouble_told();
    }

    /// The client is sent the sessions as a subscriber is, and what passes between them.
    pub(super) fn take_events(&mut self, client: ClientId) {
        if let Some(c) = self.clients.get_mut(&client) {
            c.take_events();
        }
        self.reply(client, Notice::Sessions(self.list()));
    }

    /// The client is a window's.
    pub(super) fn notifies(&mut self, client: ClientId) {
        if let Some(c) = self.clients.get_mut(&client) {
            c.notifies = true;
        }
    }

    /// The environment the sessions the client starts are given.
    pub(super) fn environment(&mut self, client: ClientId, vars: &[Vec<u8>]) {
        if let Some(c) = self.clients.get_mut(&client) {
            c.env = Some(proto::env::parse_environment(vars));
        }
    }

    /// Every shell at its prompt is told to draw it again; the client hears which were, which
    /// will with their next prompt, and which mark no prompt.
    pub(super) fn redraw_prompts(&mut self, client: ClientId) {
        let mut done = proto::Redrawn::default();
        for s in &mut self.sessions {
            let Some((pid, fd)) = s.program.process() else { continue };
            let front = pty::in_front(fd, pid);
            let drawing = s.program.redraw != Redraw::No;
            let newest = text::newest_prompt(&s.program.term.lock());
            match newest {
                // One being drawn again may have no mark until it is drawn.
                _ if front && (drawing || newest == Some(true)) => {
                    s.program.redraw_prompt();
                    done.now.push(s.name.clone());
                }
                Some(_) => done.next.push(s.name.clone()),
                None => done.without.push(s.name.clone()),
            }
        }
        self.reply(client, Notice::Redrawn(done));
    }

    pub(super) fn keep_layouts(&mut self, batch: Vec<SavedLayout>) {
        let there: Vec<&str> = self.sessions.iter().map(|s| s.name.as_str()).collect();
        self.layouts.keep(batch, |name| there.contains(&name));
    }

    pub(super) fn take_layouts(&mut self, client: ClientId) {
        let batch = self.layouts.take();
        self.reply(client, Notice::Layouts(batch));
    }

    /// The daemon is to become `program`: done where the events are read
    /// ([`Daemon::hot_restart_asked`]), which this wakes.
    #[cfg(unix)]
    pub(super) fn hot_restart_into(&mut self, client: ClientId, program: PathBuf) {
        // An old window asks for the program this daemon already is: nothing to become.
        if proto::program::stamp(&program) == self.build {
            self.reply(client, Notice::Error(format!("already running {}", program.display())));
        } else if self.hot_restart_into.is_some() {
            self.reply(client, Notice::Error("a hot restart is under way".into()));
        } else if self.events.send(crate::program::Message::HotRestart).is_ok() {
            self.hot_restart_into = Some((program, client));
        } else {
            self.reply(client, Notice::Error("the daemon cannot hot restart: its events are not read".into()));
        }
    }

    /// Nothing hands a ConPTY over: with no session running this daemon ends for the new one,
    /// which the client starts once the connection closes.
    #[cfg(windows)]
    pub(super) fn hot_restart_into(&mut self, client: ClientId, program: PathBuf) {
        if proto::program::stamp(&program) == self.build {
            return self.reply(client, Notice::Error(format!("already running {}", program.display())));
        }
        let running: Vec<&str> = self.sessions.iter().filter(|s| s.program.running()).map(|s| s.name.as_str()).collect();
        if running.is_empty() {
            let _ = std::fs::remove_file(proto::paths::local_socket_path());
            std::process::exit(0);
        }
        self.reply(client, Notice::Error(format!("sessions run on the older subline-terminald ({}): end them for the new one", running.join(", "))));
    }
}
