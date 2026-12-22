//! Telling the user what the sessions came to: which client puts it up, and when none does.

use std::time::Duration;

use subline_terminal_proto::{Notice, activity::RANG_MS};

use super::{Daemon, clients::Client};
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

    /// The sessions' states looked at: the thread that sees to them hears of one that moved.
    pub(super) fn states_moved(&mut self) {
        let now = now_ms();
        let mut news = false;
        for s in &mut self.sessions {
            let state = s.state();
            news |= s.attention.moved(state, now);
        }
        if news {
            self.wake();
        }
    }

    /// The thread that does what falls due looks again at when that is.
    pub(super) fn wake(&self) {
        let _ = self.events.send(Message::Due);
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
            if self.muted(id) {
                continue;
            }
            self.push_state(id, &moment);
            self.tell_state(id, moment);
        }
        self.sessions.iter().filter_map(|s| s.attention.wait(now)).min()
    }

    /// Whether nothing of session `id` is told to the user: it is muted, or one it is listed
    /// under is.
    pub(super) fn muted(&self, id: SessionId) -> bool {
        let up = |s: &&Session| s.parent.and_then(|parent| self.session(parent));
        std::iter::successors(self.session(id), up).take(self.sessions.len()).any(|s| s.muted)
    }

    /// Session `id` told of no more, or again: what it came to meanwhile is not told later.
    pub(super) fn mute(&mut self, id: SessionId, muted: bool) {
        if let Some(s) = self.session_mut(id) {
            s.muted = muted;
            s.attention.let_go();
        }
        self.list_changed();
    }

    fn tell_state(&self, id: SessionId, moment: Moment) {
        let Some(s) = self.session(id) else { return };
        // The program put up its own for this moment.
        if self.looked_at(s) || (s.told_itself_ms > 0 && s.told_itself_ms.saturating_add(RANG_MS) >= moment.since_ms) {
            return;
        }
        let Some(client) = self.pane_of(id).or_else(|| self.window()) else { return };
        let Moment { state, ran_ms, .. } = moment;
        self.reply(client, Notice::State { id, name: s.name.clone(), state, note: s.noted(state), ran_ms, worker: s.worker() });
    }

    /// Session `id` brought before the user: in the pane that shows it, or that of the workbench
    /// that does; with none, `client` is told so.
    pub(super) fn raise(&self, client: ClientId, id: SessionId, token: Option<String>) {
        let Some(s) = self.session(id) else {
            return self.reply(client, Notice::Error("the session is gone".into()));
        };
        let in_workbench = || {
            self.viewers(id).any(|(_, c)| in_workbench(c)).then(|| {
                let workbenches = self.sessions.iter().filter(|w| workbench(w));
                workbenches.filter_map(|w| self.pane_of(w.id).map(|pane| (w.used_ms, pane))).max().map(|(_, pane)| pane)
            })?
        };
        match self.pane_of(id).or_else(in_workbench) {
            Some(pane) => self.reply(pane, Notice::Raise { token }),
            None => self.reply(client, Notice::Unshown { name: s.name.clone(), token }),
        }
    }

    /// The window's pane that shows session `id`: its owner, else the one used last.
    fn pane_of(&self, id: SessionId) -> Option<ClientId> {
        let owner = self.owner_client(id).filter(|(_, c)| c.notifies).map(|(k, _)| k);
        let panes = self.viewers(id).filter(|(_, c)| c.notifies);
        owner.or_else(|| panes.max_by_key(|(k, c)| (c.used_ms, *k)).map(|(k, _)| k))
    }

    /// Whether the user has session `s` before them: a client that shows it has the keys, or a
    /// workbench that shows it does. A workbench does not tell which of its sessions has them.
    fn looked_at(&self, s: &Session) -> bool {
        let in_workbench = || self.viewers(s.id).any(|(_, c)| in_workbench(c)) && self.sessions.iter().any(|w| w.focused && workbench(w));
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

/// `client` shows its session as a workbench does: whole screens, in no window's pane.
fn in_workbench(client: &Client) -> bool {
    !client.notifies && !client.draws_bytes()
}

/// Session `s` runs slc, which attaches to the sessions it shows as a client of its own.
fn workbench(s: &Session) -> bool {
    let program = s.program.front.name.as_deref();
    s.name.starts_with("slc-view-") || matches!(program, Some("slc" | "subline-code" | "slc.exe" | "subline-code.exe"))
}
