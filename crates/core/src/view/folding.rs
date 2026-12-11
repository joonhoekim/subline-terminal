//! Panes folded to their headers, and the sessions of a window's panes seen in another: a
//! folded pane shows while it has the keys, and a window opened by `view-panes` follows the
//! tree of sessions the first one shows.

use super::*;

/// The tree a window follows.
pub(super) struct Following {
    /// The session whose tree it is, which is not shown for it.
    of: SessionId,
    /// The sessions of the tree that were shown: one whose pane was closed here is not opened
    /// again.
    known: Vec<SessionId>,
    /// Those there was no room for, and the window has said so: they open once there is.
    waiting: Vec<SessionId>,
}

impl View {
    /// The pane left open when the others fold: the master, else the focused one.
    fn main_pane(&self) -> PaneId {
        self.panes.tree.master().unwrap_or(self.panes.focus)
    }

    /// Every pane but the main one.
    fn other_panes(&self) -> Vec<PaneId> {
        let main = self.main_pane();
        self.panes.tree.panes().into_iter().filter(|p| *p != main).collect()
    }

    /// `fold-pane`: the focused pane to be folded, the keys going to another; or not any more.
    pub(super) fn toggle_fold(&mut self) {
        let focus = self.panes.focus;
        if self.panes.tree.is_folded(focus) {
            self.tree_mut().unfold(&[focus]);
            self.changed();
        } else {
            self.fold_panes(&[focus]);
        }
    }

    /// `fold-panes`: every pane but the main one folded, or, when they are, none.
    pub(super) fn toggle_folds(&mut self) {
        let others = self.other_panes();
        if others.iter().all(|p| self.panes.tree.is_folded(*p)) {
            self.unfold_all();
        } else {
            self.fold_panes(&others);
        }
    }

    /// `view-panes`: every pane but the main one folded, those opened from now on too, and their
    /// sessions in a new window that follows the main one's tree; or, when they are so, every
    /// pane open.
    pub(super) fn view_panes(&mut self) {
        if self.panes.fold_new {
            return self.unfold_all();
        }
        let (others, main) = (self.other_panes(), self.main_pane());
        let seen = |p: &PaneId| self.panes.all.get(p).filter(|pane| pane.ended.is_none() && !pane.name.is_empty()).map(|pane| pane.name.clone());
        let names: Vec<String> = others.iter().filter_map(seen).collect();
        let Some(follow) = seen(&main).filter(|_| !names.is_empty()) else { return };
        let dir = self.shared.config.tiling.line.dir(self.room().area);
        let restore = panes::Restore { shown: panes::even_of(&names, dir).into(), left: Vec::new(), retile: names.len() > 1, follow: Some(follow) };
        self.shared.out.push(Effect::NewWindow { args: restore.words(), cwd: None });
        self.panes.fold_new = true;
        self.fold_panes(&others);
    }

    /// Sessions `names` were opened in a new window: their panes here fold, unless the settings
    /// say not to.
    pub(super) fn fold_viewed(&mut self, names: &[String]) {
        let panes: Vec<PaneId> = names.iter().filter_map(|n| self.pane_showing(n)).collect();
        if self.shared.config.fold_viewed && self.panes.all.len() > 1 && !panes.is_empty() {
            self.fold_panes(&panes);
        }
    }

    /// `panes` folded, but for the main one when none else is open; the keys go to an open one.
    fn fold_panes(&mut self, panes: &[PaneId]) {
        let main = self.main_pane();
        let tree = self.tree_mut();
        tree.fold(panes);
        if tree.folded().len() == tree.panes().len() {
            tree.unfold(&[main]);
        }
        if self.panes.tree.is_folded(self.panes.focus) {
            self.focus_unfolded();
        }
        self.refolded();
    }

    fn unfold_all(&mut self) {
        self.panes.fold_new = false;
        let all = self.panes.tree.panes();
        self.tree_mut().unfold(&all);
        self.refolded();
    }

    /// The panes folded changed: a pane zoomed shows the others again, and those open are
    /// resized.
    fn refolded(&mut self) {
        self.panes.zoomed = false;
        self.fit();
        self.changed();
    }

    /// The keys to the pane not folded that had them last.
    fn focus_unfolded(&mut self) {
        let order = self.panes.tree.panes();
        let to = self.panes.recent.iter().chain(&order).copied().find(|p| !self.panes.tree.is_folded(*p));
        if let Some(to) = to {
            self.focus_pane(to);
        }
    }

    /// The focused pane was folded by its border: the keys go to an open one. True then.
    pub(super) fn focus_open(&mut self) -> bool {
        let shut = self.panes.tree.is_shut(self.panes.focus);
        if shut {
            self.focus_unfolded();
        }
        shut
    }

    /// The window shows the sessions of session `name`'s tree but itself from now on, as they
    /// are opened in other windows and leave the tree; those there now are as they are.
    pub(super) fn follow_tree_of(&mut self, name: &str) {
        let Some(of) = self.sidebar.list.by_name(name).map(|s| s.id) else { return };
        self.following = Some(Following { of, known: Vec::new(), waiting: Vec::new() });
        let known = self.followed_tree().unwrap_or_default().into_iter().filter(|(_, name, shown)| *shown || self.shows(name)).map(|(id, ..)| id).collect();
        self.following = Some(Following { of, known, waiting: Vec::new() });
    }

    /// The session the window follows the tree of.
    pub(super) fn followed(&self) -> Option<String> {
        let of = self.following.as_ref()?.of;
        self.sidebar.list.sessions.iter().find(|s| s.id == of).map(|s| s.name.clone())
    }

    /// The sessions of the tree followed, and whether a window shows each.
    fn followed_tree(&self) -> Option<Vec<(SessionId, String, bool)>> {
        let name = self.followed()?;
        let root = self.root_of(&name);
        let sessions = self.sidebar.list.sessions.iter().filter(|s| s.name != name && self.root_of(&s.name) == root);
        Some(sessions.map(|s| (s.id, s.name.clone(), s.ended.is_none() && s.attached > 0)).collect())
    }

    /// The list came anew: a session of the tree followed that another window has come to show
    /// opens in a new pane, and the pane of one that left the tree closes; while the view shown
    /// is of that tree.
    pub(super) fn follow_tree(&mut self) {
        if self.following.is_none() {
            return;
        }
        let Some(tree) = self.followed_tree() else {
            // The session is gone from the list, and its tree with it.
            self.following = None;
            return;
        };
        let Some(following) = &mut self.following else { return };
        let left: Vec<SessionId> = following.known.iter().copied().filter(|id| !tree.iter().any(|(k, ..)| k == id)).collect();
        following.known.retain(|id| !left.contains(id));
        following.waiting.retain(|id| tree.iter().any(|(k, _, shown)| k == id && *shown));
        let came: Vec<(SessionId, String)> =
            tree.iter().filter(|(id, _, shown)| *shown && !following.known.contains(id)).map(|(id, name, _)| (*id, name.clone())).collect();
        let here = tree.iter().any(|(_, name, _)| self.shows(name)) || left.iter().any(|id| self.listed_pane(*id).is_some());
        for pane in left.into_iter().filter_map(|id| self.listed_pane(id)).collect::<Vec<_>>() {
            self.close_pane(pane, None);
        }
        for (id, name) in came.into_iter().filter(|_| here) {
            let waited = self.following.as_ref().is_some_and(|f| f.waiting.contains(&id));
            if waited && (self.narrow() || self.layout_with(self.panes.focus, PaneId(self.panes.next), Placement::Mode).is_err()) {
                continue;
            }
            let opened = self.pane_showing(&name).is_some()
                || (!self.refused_narrow() && self.open_pane(self.panes.focus, Placement::Mode, split::Shows::Attach(name), false).is_ok());
            let Some(following) = &mut self.following else { return };
            following.waiting.retain(|w| *w != id);
            let to = if opened { &mut following.known } else { &mut following.waiting };
            to.push(id);
        }
    }

    /// The pane of the session numbered `id`, while it is in the list.
    fn listed_pane(&self, id: SessionId) -> Option<PaneId> {
        let name = &self.sidebar.list.sessions.iter().find(|s| s.id == id)?.name;
        self.pane_showing(name)
    }
}
