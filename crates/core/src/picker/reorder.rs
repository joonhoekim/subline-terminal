//! A session moved in the list: a place up or down among its siblings by a key, or dragged in
//! the sidebar to before or after another session, or under it as its last child.

use subline_terminal_proto::SessionId;

use super::*;
use crate::tree::{self, Row};

/// A session dragged in the sidebar: its name, where it would go, and the sidebar's row the
/// pointer was last over.
pub(super) struct Moving {
    pub(super) name: String,
    pub(super) landing: Option<Landing>,
    row: Option<isize>,
}

/// Where a session dragged would go, and how the sidebar marks it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Landing {
    /// Its parent there, and the session it would come just before in the daemon's list (none:
    /// the end), as indices into the sessions.
    parent: Option<usize>,
    before: Option<usize>,
    pub(super) mark: Mark,
}

/// How the sidebar marks where a session dragged would go.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Mark {
    /// A line under item `above` (none: over the first item), as deep as `depth`.
    Gap { above: Option<usize>, depth: usize },
    /// Item `k` lit, the session's parent to be.
    Onto(usize),
}

/// A session moved: what to ask the daemon. The list is already so.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Moved {
    pub(crate) id: SessionId,
    /// Its parent before and after, when that changed.
    pub(crate) parent: Option<(Option<SessionId>, Option<SessionId>)>,
    /// The session it now comes before in the daemon's list (none: its end), when its place
    /// among its siblings changed.
    pub(crate) before: Option<Option<SessionId>>,
}

impl Picker {
    /// The sessions with session `i` under `parent` and, when `to` is given, taken to just
    /// before session `to` in the daemon's list (none: its end).
    fn with(&self, i: usize, parent: Option<usize>, to: Option<Option<usize>>) -> Vec<SessionInfo> {
        let mut sessions = self.sessions.clone();
        sessions[i].parent = parent.map(|p| self.sessions[p].id);
        if let Some(before) = to {
            let moved = sessions.remove(i);
            let at = before.map(|b| self.sessions[b].id).and_then(|b| sessions.iter().position(|s| s.id == b)).unwrap_or(sessions.len());
            sessions.insert(at, moved);
        }
        sessions
    }

    /// What moving session `i` under `parent`, just before `before`, asks of the daemon; none
    /// when the tree stays as it is. The list is made so, the one chosen staying chosen.
    fn land(&mut self, i: usize, parent: Option<usize>, before: Option<usize>) -> Option<Moved> {
        let drawn = |sessions: &[SessionInfo]| tree::rows(sessions, false).iter().map(|r| (sessions[r.index].id, r.depth)).collect::<Vec<_>>();
        let was = tree::parent_of(&self.sessions, i);
        let (now, reparented) = (drawn(&self.sessions), drawn(&self.with(i, parent, None)));
        let after = self.with(i, parent, Some(before));
        let then = drawn(&after);
        if then == now {
            return None;
        }
        let id = |k: usize| self.sessions[k].id;
        let moved = Moved { id: id(i), parent: (was != parent).then(|| (was.map(id), parent.map(id))), before: (then != reparented).then(|| before.map(id)) };
        let chosen = self.chosen_name();
        // Left where it is in the daemon's list when its place among its siblings is so already.
        self.sessions = if moved.before.is_some() { after } else { self.with(i, parent, None) };
        self.update_indicators();
        if let Some(k) = chosen.and_then(|name| self.items().iter().position(|&i| self.sessions[i].name == name)) {
            self.selected = k;
        }
        Some(moved)
    }

    /// The running session `name` moved `by` places down among its running siblings (less than
    /// 0: up), while nothing is searched for: what to ask the daemon, the list already so.
    /// None past either end of its group.
    pub(crate) fn move_by(&mut self, name: &str, by: isize) -> Option<Moved> {
        if !self.query.is_empty() {
            return None;
        }
        let i = self.sessions.iter().position(|s| s.name == name && s.ended.is_none())?;
        let parent = tree::parent_of(&self.sessions, i);
        let siblings: Vec<usize> = (tree::rows(&self.sessions, false).iter())
            .map(|r| r.index)
            .filter(|&j| self.sessions[j].ended.is_none() && tree::parent_of(&self.sessions, j) == parent)
            .collect();
        let at = siblings.iter().position(|&j| j == i)?;
        let to = at.checked_add_signed(by).filter(|&to| to < siblings.len() && to != at)?;
        let before = if by < 0 { Some(siblings[to]) } else { siblings.get(to + 1).copied() };
        self.land(i, parent, before)
    }

    /// The running session `name` is dragged from its place; false while the list is searched
    /// or when it is not running.
    pub(crate) fn move_start(&mut self, name: &str) -> bool {
        let running = self.sessions.iter().any(|s| s.name == name && s.ended.is_none());
        self.moving = (running && self.query.is_empty()).then(|| Moving { name: name.to_owned(), landing: None, row: None });
        self.moving.is_some()
    }

    /// The one dragged is over the sidebar's `row`, a fraction of a row in (less than 0: above
    /// it): before, after or under the item there, as the quarter of it the row is in says.
    /// Past the items shown, the list turns one item that way for each row the pointer goes on.
    pub(crate) fn move_over(&mut self, row: f64) {
        let rows = self.rows();
        let (each, first, room) = (self.item_rows() as f64, self.side_first.get() as isize, self.side_room.get() as isize);
        let at = first as f64 + (row - (SEARCH_ROW + 2) as f64) / each;
        let k = at.floor() as isize;
        let Some(m) = self.moving.as_ref() else { return };
        let whole = row.floor() as isize;
        if m.row != Some(whole) {
            let last = rows.len() as isize - 1;
            if k < first && first > 0 {
                self.side_first.set(k.max(0) as usize);
            } else if k >= first + room && k <= last {
                self.side_first.set((k + 1 - room).max(0) as usize);
            }
        }
        let place = match k {
            k if k < 0 => Place::Before(0),
            k if k as usize >= rows.len() => Place::End,
            k => match at - k as f64 {
                f if f < 0.25 => Place::Before(k as usize),
                f if f >= 0.75 => Place::After(k as usize),
                _ => Place::Onto(k as usize),
            },
        };
        let landing = self.landing(&rows, &m.name, place);
        let m = self.moving.as_mut().expect("looked at above");
        (m.row, m.landing) = (Some(whole), landing);
    }

    /// Where session `name` would go at `place` among `rows`: none where it cannot (under
    /// itself or one of its own, or under one ended).
    fn landing(&self, rows: &[Row], name: &str, place: Place) -> Option<Landing> {
        let i = self.sessions.iter().position(|s| s.name == name)?;
        let session = |k: usize| rows[k].index;
        let (parent, before, mark) = match place {
            Place::End | Place::Before(_) if rows.is_empty() => (None, None, Mark::Gap { above: None, depth: 0 }),
            Place::Before(k) => (tree::parent_of(&self.sessions, session(k)), Some(session(k)), Mark::Gap { above: k.checked_sub(1), depth: rows[k].depth }),
            Place::After(k) => {
                let next = rows.get(k + 1).filter(|r| r.depth > rows[k].depth);
                match next {
                    Some(child) => (Some(session(k)), Some(child.index), Mark::Gap { above: Some(k), depth: child.depth }),
                    None => {
                        let sibling = rows[k + 1..].iter().find(|r| r.depth <= rows[k].depth).filter(|r| r.depth == rows[k].depth);
                        (tree::parent_of(&self.sessions, session(k)), sibling.map(|r| r.index), Mark::Gap { above: Some(k), depth: rows[k].depth })
                    }
                }
            }
            Place::Onto(k) => (Some(session(k)), None, Mark::Onto(k)),
            Place::End => (None, None, Mark::Gap { above: Some(rows.len() - 1), depth: 0 }),
        };
        if parent.is_some_and(|p| !self.may_be_under(i, p)) {
            return None;
        }
        // The ended come after the running whatever their place: before one, at the end.
        let before = before.filter(|&b| self.sessions[b].ended.is_none());
        Some(Landing { parent, before, mark })
    }

    /// The one dragged let go: what to ask the daemon, the list already so. None when it is
    /// where it was, or where it cannot go.
    pub(crate) fn move_done(&mut self) -> Option<Moved> {
        let m = self.moving.take()?;
        let landing = m.landing?;
        let i = self.sessions.iter().position(|s| s.name == m.name)?;
        self.land(i, landing.parent, landing.before)
    }

    /// The name of session `name`'s parent.
    pub(crate) fn parent_name(&self, name: &str) -> Option<String> {
        let i = self.sessions.iter().position(|s| s.name == name)?;
        tree::parent_of(&self.sessions, i).map(|p| self.sessions[p].name.clone())
    }

    /// Session `name` listed under `parent` (none: at the top), as the window asks without a
    /// drag: what to ask the daemon with, the list already so. None when it is so already, or
    /// cannot be (under one ended, under itself or one of its own).
    pub(crate) fn reparent(&mut self, name: &str, parent: Option<&str>) -> Option<(SessionId, Option<SessionId>)> {
        let i = self.sessions.iter().position(|s| s.name == name)?;
        let p = match parent {
            Some(parent) => Some(self.sessions.iter().position(|s| s.name == parent)?),
            None => None,
        };
        if tree::parent_of(&self.sessions, i) == p || p.is_some_and(|p| !self.may_be_under(i, p)) {
            return None;
        }
        let parent = p.map(|p| self.sessions[p].id);
        let chosen = self.chosen_name();
        self.sessions[i].parent = parent;
        self.update_indicators();
        if let Some(k) = chosen.and_then(|name| self.items().iter().position(|&i| self.sessions[i].name == name)) {
            self.selected = k;
        }
        Some((self.sessions[i].id, parent))
    }

    /// Whether session `i` may be listed under session `p`: one running, not `i` nor under it.
    fn may_be_under(&self, i: usize, p: usize) -> bool {
        let mut up = Some(p);
        for _ in 0..=self.sessions.len() {
            match up {
                Some(at) if at == i => return false,
                Some(at) => up = tree::parent_of(&self.sessions, at),
                None => break,
            }
        }
        self.sessions[p].ended.is_none()
    }

    /// The one dragged is off the sidebar: it would go nowhere in the list.
    pub(crate) fn move_away(&mut self) {
        if let Some(m) = &mut self.moving {
            (m.row, m.landing) = (None, None);
        }
    }

    /// The one dragged goes back where it was.
    pub(crate) fn move_cancel(&mut self) {
        self.moving = None;
    }

    #[cfg(test)]
    pub(crate) fn moving(&self) -> bool {
        self.moving.is_some()
    }
}

/// Where the pointer is over the items: in the top quarter of item `k`, its bottom quarter, the
/// middle, or under them all.
#[derive(Debug, Clone, Copy)]
enum Place {
    Before(usize),
    After(usize),
    Onto(usize),
    End,
}
