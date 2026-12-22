//! What is sent to the user with their own command, and who hears what became of it.

use std::time::Duration;

use subline_terminal_proto::{Notice, Presence, Pushed, SessionId, settings};

use super::Daemon;
use crate::{
    attention::Moment,
    ids::ClientId,
    program,
    push::{Message, Outcome},
    session::now_ms,
};

/// How long nobody is at a window before states are sent.
const GONE_MS: u64 = 3000;

impl Daemon {
    /// A program asks for `text` to be sent.
    pub(super) fn push(&mut self, client: ClientId, title: &str, text: &str, from: Option<SessionId>) {
        if self.settings.anew().push.command.is_empty() {
            let why = format!("no push.command is set in {} on the machine the daemon runs on", settings::path().display());
            return self.reply(client, Notice::Pushed(Pushed::Failed(why)));
        }
        let session = from.and_then(|id| self.session(id)).map(|s| s.name.clone()).unwrap_or_default();
        let title = [title, &session, "subline-terminal"].into_iter().find(|t| !t.trim().is_empty()).unwrap_or_default();
        self.pushes.add(Message::new(title, text, &session), Some(client));
        self.push_due();
        self.wake();
    }

    /// Session `id` came to a state that lasted: sent when the settings say so, or kept for
    /// when nobody is there any more.
    pub(super) fn push_state(&mut self, id: SessionId, moment: &Moment) {
        let push = &self.settings.now().push;
        let (always, workers) = (push.always, push.workers);
        if push.command.is_empty() || !push.states.tells(moment.state, moment.ran_ms, push.done_after_ms) {
            return;
        }
        let away = always || self.away();
        let Some(s) = self.session_mut(id).filter(|s| workers || !s.worker()) else { return };
        if !away {
            return s.attention.hold(*moment);
        }
        let message = Message::of_state(&s.name, moment.state, &s.noted(moment.state));
        self.pushes.add(message, None);
    }

    /// The states kept while somebody was there, sent when nobody is: how long until that may
    /// be, when it is known. One that did not last was let go of.
    pub(crate) fn away_due(&mut self) -> Option<Duration> {
        if !self.sessions.iter().any(|s| s.attention.holds()) {
            return None;
        }
        let now = now_ms();
        if !self.settings.now().push.always && !self.away() {
            // A window that has somebody at it tells when it has not.
            let until = match self.here_until(now) {
                Some(None) => return None,
                Some(Some(until)) => until,
                None => self.here_ms.saturating_add(GONE_MS),
            };
            return Some(Duration::from_millis(until.saturating_sub(now)));
        }
        let held: Vec<_> = self.sessions.iter_mut().filter_map(|s| s.attention.let_go().map(|moment| (s.id, moment))).collect();
        for (id, moment) in held {
            if self.muted(id) {
                continue;
            }
            self.push_state(id, &moment);
        }
        None
    }

    /// Whether nobody is at a window, and was for a moment: between two windows, and while they
    /// connect again, neither has the user.
    pub(super) fn away(&mut self) -> bool {
        let now = now_ms();
        if self.here_until(now).is_some() {
            self.here_ms = now;
        }
        now >= self.here_ms.saturating_add(GONE_MS)
    }

    /// Whether somebody is at a window at `now`, and until when at most where that is known: a
    /// terminal the session's bytes are drawn in tells its focus and what is typed alone.
    fn here_until(&mut self, now: u64) -> Option<Option<u64>> {
        if self.clients.values().any(|c| c.present == Presence::Here) {
            return Some(None);
        }
        let away_after = self.settings.now().push.away_after_ms;
        let terminals = self.clients.values().filter(|c| c.focused && c.draws_bytes());
        terminals.map(|c| c.used_ms.saturating_add(away_after)).filter(|until| now < *until).max().map(Some)
    }

    /// Whether the user went away from a window that kept the focus, and is at no other. With the
    /// focus elsewhere it is not known, and they are taken to be there.
    pub(super) fn left_alone(&mut self) -> bool {
        self.clients.values().any(|c| c.present == Presence::Unused) && self.here_until(now_ms()).is_none()
    }

    /// Somebody may have left with what changed: what was kept for that is seen to.
    pub(super) fn may_be_away(&self) {
        if self.sessions.iter().any(|s| s.attention.holds()) {
            self.wake();
        }
    }

    /// A window tells whether somebody is at it.
    pub(super) fn present(&mut self, client: ClientId, presence: Presence) {
        self.away();
        if let Some(c) = self.clients.get_mut(&client) {
            c.present = presence;
        }
        self.watch_all();
        self.may_be_away();
    }

    /// What may be sent by now is: how long until more may be.
    pub(crate) fn push_due(&mut self) -> Option<Duration> {
        if self.pushes.is_empty() {
            return None;
        }
        let command = self.settings.now().push.command.clone();
        if command.is_empty() {
            self.pushes.forget();
            return None;
        }
        let (now, events) = (now_ms(), self.events.clone());
        for client in self.pushes.send(&command, now, move |push| drop(events.send(program::Message::PushEnded(push)))) {
            self.reply(client, Notice::Pushed(Pushed::Later));
        }
        self.pushes.wait(now)
    }

    /// The command of `push` ended: who asked for it hears how, else a window when it failed.
    pub(crate) fn push_ended(&mut self, push: u64) {
        let Some((how, asker)) = self.pushes.ended(push) else { return };
        match (how, asker.filter(|c| self.clients.contains_key(c))) {
            (Outcome::Failed(why), None) => self.trouble(format!("push.command: a message was not sent: {why}")),
            (Outcome::Failed(why), Some(client)) => self.reply(client, Notice::Pushed(Pushed::Failed(why))),
            (_, Some(client)) => self.reply(client, Notice::Pushed(Pushed::Sent)),
            (_, None) => {}
        }
    }
}
