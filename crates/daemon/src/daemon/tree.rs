//! The sessions as a tree: each session's parent, set and cleared, and its group folded.

use super::Daemon;
use crate::ids::SessionId;

impl Daemon {
    /// Whether session `id` is `of` or one of its descendants.
    fn under(&self, mut id: SessionId, of: SessionId) -> bool {
        for _ in 0..=self.sessions.len() {
            if id == of {
                return true;
            }
            match self.session(id).and_then(|s| s.parent) {
                Some(parent) => id = parent,
                None => return false,
            }
        }
        false
    }

    /// Why session `id` cannot be listed under `parent`, if it cannot.
    fn refused_parent(&self, id: SessionId, parent: SessionId) -> Option<String> {
        match self.session(parent) {
            None => Some(format!("no session {parent} to list it under")),
            Some(p) if !p.program.running() => Some(format!("session {} has ended", p.name)),
            Some(p) if self.under(parent, id) => Some(format!("session {} is under it", p.name)),
            Some(_) => None,
        }
    }

    /// Session `id` listed under `parent`, or at the top: whether it changed, or why it is
    /// refused.
    pub(super) fn set_parent(&mut self, id: SessionId, parent: Option<SessionId>) -> Result<bool, String> {
        if let Some(why) = parent.and_then(|p| self.refused_parent(id, p)) {
            return Err(why);
        }
        let Some(s) = self.session_mut(id).filter(|s| s.parent != parent) else { return Ok(false) };
        s.parent = parent;
        self.tidy_tree();
        Ok(true)
    }

    /// Session `id` listed under `parent` when it can be, quietly left as it is when not: what
    /// showing it beside `parent` does.
    pub(super) fn parent_if_it_can(&mut self, id: SessionId, parent: SessionId) -> bool {
        id != parent && self.refused_parent(id, parent).is_none() && self.set_parent(id, Some(parent)).unwrap_or(false)
    }

    /// Session `id`'s descendants hidden in the lists, or drawn again. A session with no
    /// children is not folded.
    pub(super) fn fold(&mut self, id: SessionId, folded: bool) -> bool {
        let Some(s) = self.session_mut(id).filter(|s| s.folded != folded) else { return false };
        s.folded = folded;
        self.tidy_tree();
        true
    }

    /// The tree kept whole after sessions ended, went or moved: a parent that is gone or ended
    /// keeps no children, no session is under itself, and one with no children is not folded.
    pub(super) fn tidy_tree(&mut self) {
        let lost: Vec<SessionId> = (self.sessions.iter())
            .filter(|s| s.parent.is_some_and(|p| p == s.id || !self.session(p).is_some_and(|p| p.program.running())))
            .map(|s| s.id)
            .collect();
        for id in lost {
            if let Some(s) = self.session_mut(id) {
                s.parent = None;
            }
        }
        // A cycle, which nothing here makes, broken where it is found.
        let ids: Vec<SessionId> = self.sessions.iter().map(|s| s.id).collect();
        for id in ids {
            if let Some(parent) = self.session(id).and_then(|s| s.parent)
                && self.under(parent, id)
                && let Some(s) = self.session_mut(id)
            {
                s.parent = None;
            }
        }
        let parents: Vec<SessionId> = self.sessions.iter().filter_map(|s| s.parent).collect();
        for s in self.sessions.iter_mut().filter(|s| s.folded && !parents.contains(&s.id)) {
            s.folded = false;
        }
    }
}
