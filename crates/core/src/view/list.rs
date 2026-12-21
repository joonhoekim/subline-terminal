//! The list of sessions as the panes see it: what the panes show marked in it, notifications
//! from the panes, the list coming anew with sessions renamed or gone, and a session ended from
//! this window.

use super::*;

/// What changed from one list of the sessions to the next, by `SessionId`.
pub(super) struct ListChange {
    /// The sessions renamed: the name each had, and its new one.
    pub(super) renamed: Vec<(String, String)>,
    /// The sessions gone from the list.
    pub(super) gone: Vec<SessionId>,
    /// The names the sessions gone had.
    pub(super) gone_names: Vec<String>,
}

impl ListChange {
    /// What changed from list `old` to list `new`.
    fn of(old: &[proto::SessionInfo], new: &[proto::SessionInfo]) -> Self {
        let mut change = Self { renamed: Vec::new(), gone: Vec::new(), gone_names: Vec::new() };
        for was in old {
            match new.iter().find(|s| s.id == was.id) {
                Some(now) if now.name != was.name => change.renamed.push((was.name.clone(), now.name.clone())),
                Some(_) => {}
                None => {
                    change.gone.push(was.id);
                    change.gone_names.push(was.name.clone());
                }
            }
        }
        change
    }
}

impl View {
    /// The list marks the sessions the panes show, the focused pane's strongest, and those that
    /// want looking at.
    pub(super) fn sync_list(&mut self) {
        let in_slc = self.showing_slc();
        if self.sidebar.in_slc != in_slc && !self.pane().name.is_empty() {
            self.sidebar.in_slc = in_slc;
            std::mem::swap(&mut self.sidebar.expanded, &mut self.sidebar.slc_expanded);
            self.side_unfocus();
            self.fit();
        }
        let others: Vec<&Pane> = self.panes.tree.panes().iter().filter(|p| **p != self.panes.focus).filter_map(|p| self.panes.all.get(p)).collect();
        self.sidebar.list.shown = others.iter().map(|p| p.name.clone()).filter(|n| !n.is_empty()).collect();
        self.sidebar.list.alerted = others.iter().filter(|p| p.alerted).map(|p| p.name.clone()).collect();
        let name = self.pane().name.clone();
        if !name.is_empty() && name != self.seen.0 && self.pane().ended.is_none() {
            let was = std::mem::replace(&mut self.seen.0, name.clone());
            if !was.is_empty() {
                self.seen.1 = Some(was);
            }
        }
        if !name.is_empty() {
            self.sidebar.list.current = Some(name);
        }
        if !self.sidebar.focused {
            self.sidebar.list.choose_current();
        }
    }

    /// A notification or the bell from pane `id`'s session: a banner while the window is not
    /// looked at, else a badge on the pane when another has the keys.
    pub(super) fn notify(&mut self, id: PaneId, title: String, body: String) {
        if self.focused {
            if id != self.panes.focus
                && let Some(pane) = self.panes.all.get_mut(&id)
            {
                pane.alerted = true;
                self.sync_list();
                self.changed();
            }
            return;
        }
        let title = if title.is_empty() { self.panes.all.get(&id).map(|p| p.name.clone()).unwrap_or_default() } else { title };
        self.shared.out.push(Effect::Notify { title, body });
    }

    /// Pane `id`'s session cleared away: with others, the pane closes; alone, it shows the
    /// session used last, or the window closes when it follows the tree the session was of.
    pub(super) fn cleared(&mut self, id: PaneId) {
        if self.panes.all.len() > 1 {
            return self.close_pane(id, None);
        }
        let name = self.pane().name.clone();
        if self.follows(&name) {
            return self.close();
        }
        // It may come while the list or settings are over the window: they stay up.
        let over = self.page.take();
        self.go_recent(Some(&name));
        if self.page.is_none() {
            self.page = over;
        }
    }

    /// The list came anew, `sessions`: the views left and the panes follow what changed in it,
    /// and the list is set. The panes whose sessions went from it are as cleared away, once
    /// the last pane has its exit notice.
    pub(super) fn list_came(&mut self, sessions: &[proto::SessionInfo]) {
        let change = ListChange::of(&self.sidebar.list.sessions, sessions);
        let was_slc = self.showing_slc();
        self.slc.listed(sessions);
        self.views_follow(&change);
        let mut away = self.sessions_went(&change.gone, sessions);
        let moved = self.parts_listed();
        let last = if away.len() == self.panes.all.len() { away.pop() } else { None };
        if !away.is_empty() {
            self.close_panes(&away, None);
        } else if moved {
            self.arrange_itself();
            self.resized();
        }
        if let Some(id) = last {
            if was_slc {
                return self.back_from_slc(false);
            }
            match self.panes.all.get_mut(&id) {
                Some(pane) if pane.ended.is_none() => pane.gone = true,
                _ => self.cleared(id),
            }
        }
        self.follow_tree();
    }

    /// The list set to `sessions`, without those `gone`: the panes whose sessions went from it.
    fn sessions_went(&mut self, gone: &[SessionId], sessions: &[proto::SessionInfo]) -> Vec<PaneId> {
        let away: Vec<PaneId> = self
            .panes
            .tree
            .panes()
            .into_iter()
            .filter(|p| {
                let pane = &self.panes.all[p];
                match self.info_of(*p) {
                    Some(s) => gone.contains(&s.id),
                    None => pane.ended.is_some() && pane.awaited == 0 && !sessions.iter().any(|s| s.name == pane.name),
                }
            })
            .collect();
        // Its place in the list as it comes: after those before it that stay.
        let was = |name: &str| {
            let at = self.sidebar.list.sessions.iter().position(|s| s.name == name)?;
            let stay = self.sidebar.list.sessions[..at].iter().filter(|s| !gone.contains(&s.id)).count();
            Some((name.to_owned(), stay))
        };
        let went: Vec<(String, usize)> = away.iter().filter_map(|p| was(&self.panes.all.get(p)?.name)).collect();
        let mut kept = std::mem::take(&mut self.went);
        kept.retain(|(name, _)| self.shows(name) && !went.iter().any(|(again, _)| again == name));
        kept.extend(went);
        self.went = kept;
        self.sidebar.list.set_sessions(sessions.to_vec());
        away
    }

    /// Ends session `name`, or removes it when it has ended. A pane that shows it goes on once
    /// the list has come without it ([`View::list_came`]).
    pub(super) fn kill(&mut self, name: String) {
        self.conns.window.send(&Request::named(name, Act::Kill));
    }
}
