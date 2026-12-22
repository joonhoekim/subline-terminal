//! The requests agents' hooks hold for an answer: taken, listed, answered, and over when the
//! agent went on, its session ended or nobody answered in time.

use std::time::Duration;

use subline_terminal_proto::{Decision, Notice, Over, PERMISSION_MS, Pending, Permission};

use super::Daemon;
use crate::{
    ids::{ClientId, SessionId},
    permissions::{Held, fits},
    program::Message,
    session::now_ms,
};

impl Daemon {
    /// `client`, an agent's hook, holds `asked` until it is answered or over.
    pub(super) fn permission(&mut self, client: ClientId, asked: Permission, for_ms: u64, again: Option<u64>) {
        let Some(s) = self.session_mut(asked.session).filter(|s| s.program.running()) else {
            return self.no_session(client, asked.session);
        };
        s.program.look_in_front();
        let (reported, group) = (s.program.reports_waiting, s.program.front.group);
        // A daemon that never gave that number is another one, whose sessions are others.
        if let Some(id) = again.filter(|id| *id >= self.next) {
            return self.reply(client, Notice::Error(format!("no request {id}")));
        }
        if let Err(why) = self.permissions.room(client, &asked) {
            return self.reply(client, Notice::Error(why));
        }
        let id = again.filter(|id| self.permissions.get(*id).is_none()).unwrap_or_else(|| {
            self.next += 1;
            self.next - 1
        });
        let now = now_ms();
        let until_ms = now + for_ms.min(PERMISSION_MS);
        // Held on after a hot restart, it was asked when all of its time was left, and what the
        // agent reported by then is not known here: it waits, or the hook would have ended.
        let (since_ms, reported) = if again.is_some() { (until_ms.saturating_sub(PERMISSION_MS), true) } else { (now, reported) };
        let held = Held { id, client, asked, since_ms, until_ms, group, reported };
        self.reply(client, Notice::AskHeld { id });
        self.tell_permissions(&Notice::Asked(self.pending(&held)));
        self.permissions.hold(held);
        let _ = self.events.send(Message::Due);
        self.list_changed();
    }

    fn pending(&self, held: &Held) -> Pending {
        let name = self.session(held.asked.session).map(|s| s.name.clone()).unwrap_or_default();
        Pending { id: held.id, asked: held.asked.clone(), name, since_ms: held.since_ms, until_ms: held.until_ms }
    }

    pub(super) fn list_permissions(&mut self, client: ClientId, watch: bool) {
        self.reply(client, Notice::Permissions(self.permissions.iter().map(|h| self.pending(h)).collect()));
        if let Some(c) = self.clients.get_mut(&client).filter(|_| watch) {
            c.take_permissions();
        }
    }

    /// Request `id` answered with `decision` by `client`, a program of session `from`.
    pub(super) fn answer_permission(&mut self, client: ClientId, id: u64, decision: Decision, from: Option<SessionId>) {
        let refused = match self.permissions.get(id) {
            None => Err(format!("no request {id}: it was answered, or is over")),
            Some(h) if from == Some(h.asked.session) => Err(format!("request {id} is of the session that answers it: another has to")),
            Some(h) => fits(&h.asked, &decision).map_err(|why| format!("request {id}: {why}")),
        };
        if let Err(why) = refused {
            return self.reply(client, Notice::Error(why));
        }
        let how = match &decision {
            Decision::Allow => Over::Allowed,
            Decision::Always(_) => Over::Always,
            Decision::Deny(_) => Over::Denied,
            Decision::Choose(_) => Over::Chosen,
        };
        self.end_permissions(how, Some(&decision), |h| h.id == id);
    }

    /// The agent of `session` went on without an answer from here.
    pub(super) fn agent_went_on(&mut self, session: SessionId, only: Option<(String, String)>) {
        let is = |h: &Held| only.as_ref().is_none_or(|(tool, input)| (&h.asked.tool, &h.asked.input) == (tool, input));
        self.permissions_over(Over::Elsewhere, |h| h.asked.session == session && is(h));
    }

    /// The agent of session `id` reported its state: that it waits, or that it no longer does,
    /// by which a request it waited for has its answer.
    pub(super) fn permissions_reported(&mut self, id: SessionId, waits: bool) {
        if waits {
            self.permissions.waits(id);
        } else {
            self.permissions_over(Over::Elsewhere, |h| h.asked.session == id && h.reported);
        }
    }

    /// Those `which` says are over with no decision from here, for the reason `how`.
    pub(super) fn permissions_over(&mut self, how: Over, which: impl Fn(&Held) -> bool) {
        self.end_permissions(how, None, which);
    }

    fn end_permissions(&mut self, how: Over, decision: Option<&Decision>, which: impl Fn(&Held) -> bool) {
        let over = self.permissions.take(which);
        for held in &over {
            self.reply(held.client, Notice::Decided(decision.cloned()));
            self.tell_permissions(&Notice::AskOver { id: held.id, how });
        }
        if !over.is_empty() {
            self.list_changed();
        }
    }

    /// The requests nobody answered in time are let go, and those whose agent is no longer in
    /// front: how long until the next is, while any is held.
    pub(crate) fn permissions_due(&mut self) -> Option<Duration> {
        let now = now_ms();
        self.permissions_over(Over::Expired, |h| h.until_ms <= now);
        let left = |h: &&Held| self.session(h.asked.session).is_none_or(|s| s.program.front.group != h.group);
        let gone: Vec<u64> = self.permissions.iter().filter(left).map(|h| h.id).collect();
        if !gone.is_empty() {
            self.permissions_over(Over::Ended, |h| gone.contains(&h.id));
        }
        self.permissions.iter().map(|h| h.until_ms).min().map(|by| Duration::from_millis(by.saturating_sub(now)))
    }

    /// To the clients that watch the requests.
    fn tell_permissions(&self, notice: &Notice) {
        for c in self.clients.values().filter(|c| c.permissions) {
            let _ = c.out.send(notice.clone());
        }
    }
}
