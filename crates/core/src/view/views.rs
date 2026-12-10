//! The views a window keeps, one for each tree of the list: going to a session by the tree it
//! is in, the views left kept as layouts, and those layouts following the list as it changes.

use super::*;

impl View {
    /// The top of the tree session `name` is in, as the list has it.
    fn root_of(&self, name: &str) -> String {
        let mut at = name.to_owned();
        for _ in 0..self.sidebar.list.sessions.len() {
            match self.sidebar.list.parent_name(&at) {
                Some(parent) => at = parent,
                None => break,
            }
        }
        at
    }

    /// Whether a pane of the view shown shows a session of the tree topped by `root`.
    fn shows_tree(&self, root: &str) -> bool {
        self.panes.all.values().any(|p| !p.name.is_empty() && self.root_of(&p.name) == root)
    }

    /// Goes to session `name`: to its pane in the view shown; in the same tree, to a new pane
    /// there (or to the window that shows it); in another, to that tree's view left, else to a
    /// view of it alone.
    pub(super) fn go_to(&mut self, name: String) {
        self.page = None;
        if let Some(id) = self.pane_showing(&name) {
            return self.focus_pane(id);
        }
        let root = self.root_of(&name);
        if self.shows_tree(&root) {
            return self.open_in_view(name);
        }
        let left = self.views.iter().position(|v| v.names().iter().any(|n| self.root_of(n) == root));
        let saved = left.map(|i| self.views.remove(i));
        self.leave_view();
        if let Some(saved) = saved
            && self.restore(saved, false)
        {
            return match self.pane_showing(&name) {
                Some(id) => self.focus_pane(id),
                None => self.open_in_view(name),
            };
        }
        self.show_here(name);
    }

    /// Session `name`, of a tree the view shown has, in a new pane of it where the mode puts
    /// one; shown in another window, that window is brought to the front instead, or this one
    /// says so.
    fn open_in_view(&mut self, name: String) {
        if self.sidebar.list.sessions.iter().any(|s| s.name == name && s.attached > 0) {
            return self.shared.out.push(Effect::Raise(name));
        }
        if !self.refused_narrow() {
            let _ = self.open_pane(self.panes.focus, Placement::Mode, split::Shows::Attach(name), true);
        }
    }

    /// The session to go to is shown in another window, which was not brought to the front:
    /// the window's line says so.
    pub fn shown_elsewhere(&mut self) {
        self.tell(lang::t().shown_elsewhere.to_owned(), Tone::Look, TOLD_FOR);
    }

    /// Session `name`'s pane, when this window shows it, takes the keys: true then.
    pub fn reveal(&mut self, name: &str) -> bool {
        let Some(id) = self.pane_showing(name) else { return false };
        self.page = None;
        self.focus_pane(id);
        self.changed();
        true
    }

    /// A new view of a new session alone, named `name` when given, the view shown left.
    pub(super) fn new_view(&mut self, name: Option<String>) {
        self.page = None;
        self.leave_view();
        let (size, cwd) = (self.grid_of(self.panes.focus), self.cwd());
        self.show_session(Request::New { name, size, cwd, command: Vec::new() });
    }

    /// The view shown left: kept as its layout, the latest first, and every pane but the
    /// focused one closed, which stays alone in a tree of the settings' mode to show what comes
    /// next.
    fn leave_view(&mut self) {
        self.commit_preedit();
        let mut saved = self.handed_on();
        if saved.retain(|n| !n.is_empty()) {
            self.views.insert(0, saved);
        }
        self.drop_layout_grab();
        self.resize.off();
        let focus = self.panes.focus;
        let others: Vec<PaneId> = self.panes.all.keys().copied().filter(|id| *id != focus).collect();
        for id in others {
            let mut pane = self.panes.all.remove(&id).expect("listed above");
            pane.send(Request::Detach);
            pane.conn.close();
            self.pointer.pane_closed(id);
            self.touch.pane_closed(id);
            if self.paste_to.is_some_and(|(p, _)| p == id) {
                self.paste_to = None;
            }
        }
        self.panes.tree = panes::Layout::new(self.shared.config.layout, focus);
        (self.panes.recent, self.panes.zoomed) = (vec![focus], false);
        self.sync_list();
        self.fit();
        self.changed();
    }

    /// The views a window was handed in its hot restart, without the panes of sessions gone.
    pub(super) fn keep_views(&mut self, left: Vec<proto::SavedLayout>) {
        self.views = left;
        let there: Vec<String> = self.sidebar.list.sessions.iter().map(|s| s.name.clone()).collect();
        self.views.retain_mut(|v| v.retain(|n| there.iter().any(|t| t == n)));
    }

    /// The list came anew: in the views left a session renamed takes its new name, and one taken
    /// off the list its pane out, a view with none left going.
    pub(super) fn views_follow(&mut self, sessions: &[proto::SessionInfo]) {
        for old in &self.sidebar.list.sessions {
            match sessions.iter().find(|s| s.id == old.id) {
                Some(new) if new.name != old.name => self.views.iter_mut().for_each(|v| v.rename(&old.name, &new.name)),
                Some(_) => {}
                None => self.views.retain_mut(|v| v.retain(|n| n != old.name)),
            }
        }
    }

    /// What `subline-terminal` is given to show this window again with the views it left.
    pub(super) fn views_args(&self) -> Option<Vec<String>> {
        (!self.views.is_empty() && !self.pane().name.is_empty()).then(|| panes::write_views(&self.handed_on(), &self.views))
    }
}
