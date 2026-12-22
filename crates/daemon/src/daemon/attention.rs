//! Telling the user what the sessions came to: which client puts it up, and when none does.

use std::time::Duration;

use subline_terminal_proto::{Activity, Notice, activity::RANG_MS};

use super::Daemon;
use crate::{
    attention::Moment,
    ids::{ClientId, SessionId},
    program::Message,
    session::{Session, now_ms},
};

impl Daemon {
    /// Session `id`'s state looked at as it is now, before something changes what it is
    /// guessed from.
    pub(super) fn state_moved(&mut self, id: SessionId) {
        if let Some(s) = self.session_mut(id) {
            let state = s.state();
            s.attention.moved(state, now_ms());
        }
    }

    /// The sessions' states looked at: the thread that tells them hears of one to tell.
    pub(super) fn states_moved(&mut self) {
        let now = now_ms();
        let mut news = false;
        for s in &mut self.sessions {
            let state = s.state();
            news |= s.attention.moved(state, now);
        }
        if news {
            let _ = self.events.send(Message::Wake);
        }
    }

    /// The states that lasted are told: how long until the next, when one is still to settle.
    pub(crate) fn states_due(&mut self) -> Option<Duration> {
        let now = now_ms();
        let mut told = Vec::new();
        for s in &mut self.sessions {
            let state = s.state();
            s.attention.moved(state, now);
            told.extend(s.attention.due(now).map(|moment| (s.id, moment)));
        }
        for (id, moment) in told {
            self.tell_state(id, moment);
        }
        self.sessions.iter().filter_map(|s| s.attention.wait(now)).min()
    }

    fn tell_state(&self, id: SessionId, moment: Moment) {
        let Some(s) = self.session(id) else { return };
        // The program put up its own for this moment.
        if self.looked_at(s) || (s.told_itself_ms > 0 && s.told_itself_ms.saturating_add(RANG_MS) >= moment.since_ms) {
            return;
        }
        let shows = self.viewers(id).filter(|(_, c)| c.notifies);
        let pane = self.owner_client(id).filter(|(_, c)| c.notifies).map(|(k, _)| k).or_else(|| shows.max_by_key(|(k, c)| (c.used_ms, *k)).map(|(k, _)| k));
        let Some(client) = pane.or_else(|| self.window()) else { return };
        let Moment { state, ran_ms, .. } = moment;
        self.reply(client, Notice::State { id, name: s.name.clone(), state, note: noted(s, state), ran_ms, worker: s.worker() });
    }

    /// Whether the user has session `s` before them: a client that shows it has the keys, or a
    /// workbench that shows it does. A workbench does not tell which of its sessions has them.
    fn looked_at(&self, s: &Session) -> bool {
        let in_workbench = || self.viewers(s.id).any(|(_, c)| !c.notifies && !c.draws_bytes()) && self.sessions.iter().any(|w| w.focused && workbench(w));
        s.focused || in_workbench()
    }

    /// Whether a client that shows session `id` puts up what its program asks to.
    pub(super) fn heard(&self, id: SessionId) -> bool {
        self.viewers(id).any(|(_, c)| c.notifies || c.draws_bytes())
    }

    /// The one window told what no pane is: the last opened.
    pub(super) fn window(&self) -> Option<ClientId> {
        self.clients.iter().filter(|(_, c)| c.notifies && c.subscribed).map(|(k, _)| *k).max()
    }
}

/// The note session `s` came to `state` with.
fn noted(s: &Session, state: Activity) -> String {
    s.program.status.as_ref().filter(|(status, _)| status.state == state).map(|(status, _)| status.note.clone()).unwrap_or_default()
}

/// Session `s` runs slc, which attaches to the sessions it shows as a client of its own.
fn workbench(s: &Session) -> bool {
    let program = s.program.front.name.as_deref();
    s.name.starts_with("slc-view-") || matches!(program, Some("slc" | "subline-code" | "slc.exe" | "subline-code.exe"))
}
