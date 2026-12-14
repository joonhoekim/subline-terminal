//! Locks clients take by name: asked for, listed, and let go when the connection that asked
//! closes or the session it asked from ends.

use std::time::Duration;

use subline_terminal_proto::{Locker, Notice};

use super::Daemon;
use crate::{
    ids::{ClientId, SessionId},
    locks::Entry,
    session::now_ms,
};

impl Daemon {
    /// `client` asks for the lock `name`, from session `session` when that runs.
    pub(super) fn lock(&mut self, client: ClientId, name: String, token: u64, session: Option<SessionId>, pid: u32, command: String) {
        let session = session.filter(|id| self.session(*id).is_some_and(|s| s.program.running()));
        let entry = Entry { client: Some(client), token, who: Locker { session, pid, command, since_ms: 0 }, claim_by: None };
        let asked = self.locks.ask(&name, entry, now_ms());
        self.reply(client, Notice::Lock { name, held: asked.held, holder: asked.holder });
        self.list_changed();
    }

    pub(super) fn list_locks(&self, client: ClientId) {
        self.reply(client, Notice::Locks(self.locks.infos()));
    }

    /// What `client` held or waited for is let go.
    pub(super) fn locks_of_client_gone(&mut self, client: ClientId) {
        let taken = self.locks.client_gone(client, now_ms());
        self.tell_taken(taken);
    }

    /// What the programs of session `id` held or waited for is let go: it ended, or another
    /// program took its place. The connections that asked are told.
    pub(super) fn locks_of_session_gone(&mut self, id: SessionId) {
        let asked = self.locks.clients_of(id);
        if asked.is_empty() {
            return;
        }
        for client in asked {
            self.reply(client, Notice::Error(format!("session {id} ended: its locks are let go")));
        }
        let taken = self.locks.session_gone(id, now_ms());
        self.tell_taken(taken);
        self.list_changed();
    }

    /// The locks handed over in a hot restart that nobody asked for again in time are let go:
    /// how long until the next is, when one is waited for.
    pub(crate) fn locks_due(&mut self) -> Option<Duration> {
        let now = now_ms();
        if self.locks.claim_due().is_some_and(|by| by <= now) {
            let taken = self.locks.unclaimed_gone(now);
            self.tell_taken(taken);
            self.list_changed();
        }
        self.locks.claim_due().map(|by| Duration::from_millis(by.saturating_sub(now)))
    }

    /// Each client that took a lock is told so.
    fn tell_taken(&self, taken: Vec<(ClientId, String)>) {
        for (client, name) in taken {
            let holder = self.locks.infos().into_iter().find(|l| l.name == name).map(|l| l.holder);
            if let Some(holder) = holder {
                self.reply(client, Notice::Lock { name, held: true, holder });
            }
        }
    }
}
