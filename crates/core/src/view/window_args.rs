//! Another window opened from this one: the command lines that show a session, a group or
//! this window itself in a window of its own, and a pane moved to one.

use super::*;

impl View {
    /// The focused pane's session in a new window, and the pane closed: its parent stays, as the
    /// group is only seen elsewhere.
    pub(super) fn pane_to_window(&mut self) {
        let name = self.pane().name.clone();
        if name.is_empty() {
            return;
        }
        let args = self.open_args(&name);
        self.shared.out.push(Effect::NewWindow { args, cwd: None });
        self.close_pane(self.panes.focus, None);
    }

    /// Sessions `names` in one new window: in even in that order, laid out again at the new
    /// window's size, or one as its menu opens it.
    pub(super) fn open_window_of(&mut self, names: &[String]) {
        let args = match names {
            [] => return,
            [one] => self.open_args(one),
            _ => {
                let dir = self.shared.config.tiling.line.dir(self.room().area);
                panes::Restore { shown: panes::even_of(names, dir).into(), left: Vec::new(), retile: true, follow: None }.words()
            }
        };
        self.shared.out.push(Effect::NewWindow { args, cwd: None });
    }

    /// Sessions `names` in one new window, and their panes in the view shown closed with their
    /// parents kept; when they were all its panes the window goes, as with its last pane closed.
    pub(super) fn move_to_window(&mut self, names: &[String]) {
        if names.is_empty() {
            return;
        }
        self.open_window_of(names);
        let moved: Vec<PaneId> = names.iter().filter_map(|n| self.pane_showing(n)).collect();
        if moved.len() == self.panes.all.len() {
            return self.leave();
        }
        for id in moved {
            self.close_pane(id, None);
        }
    }

    /// What `subline-terminal` is given to show session `name` in a window of its own.
    pub(super) fn open_args(&self, name: &str) -> Vec<String> {
        if name.starts_with("--") {
            let alone = proto::SavedLayout { mode: self.shared.config.layout, root: proto::layout::SavedNode::Pane(name.to_owned()), focus: 0, zoom: false };
            return panes::write_args(&alone);
        }
        vec!["attach".to_owned(), name.to_owned()]
    }

    /// What `subline-terminal` is given to show this window again: its panes and the views it
    /// left, the session of one as `attach` does when the layout's mode is the settings' own and
    /// it left none, or `last` when it shows none.
    pub fn reopen_args(&self) -> Vec<String> {
        let order = self.panes.tree.panes();
        let follow = self.follow_handed_on();
        let alone = self.views.is_empty() && follow.is_none();
        match order.as_slice() {
            [one] if self.panes.all[one].name.is_empty() => vec!["last".to_owned()],
            [one] if alone && self.panes.tree.mode() == self.shared.config.layout => self.open_args(&self.panes.all[one].name),
            _ => panes::Restore { shown: self.kept(), left: self.views.clone(), retile: false, follow }.words(),
        }
    }
}
