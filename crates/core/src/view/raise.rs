//! A session brought before the user from outside the window: a click on its notification.

use super::*;

impl View {
    /// A notification of session `session` was clicked, or one of no session: the window that
    /// shows the session comes to the front with its pane focused, and with none a new one opens
    /// on it. `token` is the desktop's leave to come to the front.
    pub fn notification_clicked(&mut self, session: Option<(proto::SessionId, String)>, token: Option<String>) {
        // By its name as well: a daemon started anew gives the numbers of the one before again.
        let known = session.and_then(|(_, name)| self.told_of(&name));
        // Of no session, or of one gone since: the window it came from.
        let Some((id, name)) = known else {
            return self.shared.out.push(Effect::Activate(token));
        };
        if self.reveal(&name) {
            return self.shared.out.push(Effect::Activate(token));
        }
        // In a layout this window left: that is shown again.
        if self.views.iter().any(|v| v.layout.names().contains(&name.as_str())) {
            self.go_to(name);
            self.changed();
            return self.shared.out.push(Effect::Activate(token));
        }
        self.conns.window.send(&Request::Raise { id, token });
    }

    /// Pane `id` is what the user is to see.
    pub(super) fn raised(&mut self, id: PaneId, token: Option<String>) {
        self.page = None;
        self.focus_pane(id);
        self.changed();
        self.shared.out.push(Effect::Activate(token));
    }

    /// The session's id and name as a notification keeps them.
    pub(super) fn told_of(&self, name: &str) -> Option<(proto::SessionId, String)> {
        self.sidebar.list.by_name(name).map(|s| (s.id, s.name.clone()))
    }
}
