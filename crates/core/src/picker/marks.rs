//! The sessions marked in the sidebar, to be ended together or opened in a new window.

use super::*;

/// How a session in the sidebar is pressed: alone, to be shown; with Shift, marking all from
/// the one pressed or shown before to it; with Ctrl or Cmd, marking it beside those marked,
/// or taking its mark off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Press {
    Plain,
    Range,
    Toggle,
}

impl Picker {
    /// The sessions marked in the sidebar.
    pub(crate) fn marked(&self) -> &[String] {
        &self.marked
    }

    /// The sessions marked that still run, in the list's order: the tree's, or what the search
    /// found while there is one.
    pub(crate) fn marked_running(&self) -> Vec<String> {
        let order: Vec<usize> =
            if self.query.is_empty() { crate::tree::rows(&self.sessions, false).into_iter().map(|r| r.index).collect() } else { self.found() };
        let sessions = order.into_iter().map(|i| &self.sessions[i]);
        sessions.filter(|s| s.ended.is_none() && self.marked.contains(&s.name)).map(|s| s.name.clone()).collect()
    }

    pub(crate) fn unmark(&mut self) {
        self.marked.clear();
        self.confirm_marked = false;
    }

    /// Where marking starts from, when it is still on the list.
    fn anchor(&self) -> Option<String> {
        self.anchor.clone().or_else(|| self.current.clone()).filter(|name| self.taken(name))
    }

    /// Every item from where marking starts to item `to` marked, and no other.
    pub(super) fn mark_to(&mut self, to: usize) {
        let items = self.items();
        let name = |k: usize| self.sessions[items[k]].name.clone();
        let from = self.anchor().and_then(|a| items.iter().position(|&i| self.sessions[i].name == a)).unwrap_or(to);
        self.anchor = Some(name(from));
        self.marked = (from.min(to)..=from.max(to)).map(name).collect();
        self.confirm_marked = false;
    }

    /// The item's mark put on or taken off; the first marked so takes with it the one marking
    /// starts from, the session shown.
    pub(super) fn mark_one(&mut self, name: String) {
        if self.marked.is_empty()
            && let Some(first) = self.anchor().filter(|first| *first != name)
        {
            self.marked.push(first);
        }
        match self.marked.iter().position(|n| *n == name) {
            Some(at) => drop(self.marked.remove(at)),
            None => self.marked.push(name.clone()),
        }
        self.anchor = Some(name);
        self.confirm_marked = false;
    }
}
