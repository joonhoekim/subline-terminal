//! What is sent to the user with their own command, and who hears what became of it.

use std::time::Duration;

use subline_terminal_proto::{Notice, Pushed, SessionId, settings};

use super::Daemon;
use crate::{
    attention::Moment,
    ids::ClientId,
    program,
    push::{Message, Outcome},
    session::now_ms,
};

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

    /// Session `id` came to a state that lasted: sent when the settings say so.
    pub(super) fn push_state(&mut self, id: SessionId, moment: &Moment) {
        let push = &self.settings.now().push;
        let (always, workers) = (push.always, push.workers);
        if push.command.is_empty() || !push.states.tells(moment.state, moment.ran_ms, push.done_after_ms) {
            return;
        }
        let at_the_machine = self.clients.values().any(|c| c.focused);
        let Some(s) = self.session(id).filter(|s| (workers || !s.worker()) && (always || !at_the_machine)) else { return };
        let message = Message::of_state(&s.name, moment.state, &s.noted(moment.state));
        self.pushes.add(message, None);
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
