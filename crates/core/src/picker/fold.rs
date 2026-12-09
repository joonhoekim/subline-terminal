//! A group folded to its parent's row and unfolded again: by ← and →, a press on its count of
//! descendants, or the session's menu.

use super::*;
use crate::tree;

impl Picker {
    fn index_of(&self, name: &str) -> Option<usize> {
        self.sessions.iter().position(|s| s.name == name)
    }

    /// Whether session `i` has children: a group to fold.
    fn has_children(&self, i: usize) -> bool {
        (0..self.sessions.len()).any(|j| tree::parent_of(&self.sessions, j) == Some(i))
    }

    /// Whether session `name` has children, and whether they are folded.
    pub(crate) fn group(&self, name: &str) -> Option<bool> {
        let i = self.index_of(name)?;
        self.has_children(i).then(|| self.sessions[i].folded)
    }

    /// Session `name`'s group folded to its row, or unfolded: what to ask the daemon, the list
    /// already so. One chosen in the group folded leaves its parent chosen.
    pub(crate) fn fold(&mut self, name: &str, folded: bool) -> Option<Choice> {
        let i = self.index_of(name).filter(|&i| self.has_children(i) && self.sessions[i].folded != folded)?;
        let chosen = self.chosen_name();
        self.sessions[i].folded = folded;
        let items = self.items();
        let at = |name: &str| items.iter().position(|&k| self.sessions[k].name == name);
        self.selected = chosen.and_then(|c| at(&c)).or_else(|| at(name)).unwrap_or(0);
        Some(Choice::Fold(name.to_owned(), folded))
    }

    /// ←: the chosen session's group folded, else its parent chosen.
    pub(super) fn fold_or_up(&mut self) -> Option<Choice> {
        let i = self.index_of(&self.chosen_name()?)?;
        if self.has_children(i) && !self.sessions[i].folded {
            return self.fold(&self.sessions[i].name.clone(), true);
        }
        let parent = tree::parent_of(&self.sessions, i)?;
        self.selected = self.items().iter().position(|&k| k == parent)?;
        None
    }

    /// →: the chosen session's group unfolded, else its first child chosen.
    pub(super) fn unfold_or_down(&mut self) -> Option<Choice> {
        let i = self.index_of(&self.chosen_name()?)?;
        if !self.has_children(i) {
            return None;
        }
        if self.sessions[i].folded {
            return self.fold(&self.sessions[i].name.clone(), false);
        }
        self.selected = (self.selected + 1).min(self.items().len().saturating_sub(1));
        None
    }
}
