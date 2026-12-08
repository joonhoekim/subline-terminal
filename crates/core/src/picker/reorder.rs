//! A session moved among the running ones: by a key, or dragged in the sidebar.

use subline_terminal_proto::SessionId;

use super::*;

/// A session dragged in the sidebar: its name, the place among the running ones it would take,
/// and the sidebar's row it was last dragged over.
pub(super) struct Moving {
    pub(super) name: String,
    pub(super) to: usize,
    row: Option<isize>,
}

impl Picker {
    /// What moves the running session `name` to be the `to`th of them: its id and the id of the
    /// one it then comes before, none when it is the last. None when it is there already.
    fn placed(&self, name: &str, to: usize) -> Option<(SessionId, Option<SessionId>)> {
        let mut running: Vec<&SessionInfo> = self.sessions.iter().filter(|s| s.ended.is_none()).collect();
        let at = running.iter().position(|s| s.name == name)?;
        let to = to.min(running.len() - 1);
        if to == at {
            return None;
        }
        let session = running.remove(at);
        running.insert(to, session);
        Some((session.id, running.get(to + 1).map(|next| next.id)))
    }

    /// The list in the order the daemon is asked for, until it tells it; the one chosen stays
    /// chosen.
    fn place(&mut self, (id, before): (SessionId, Option<SessionId>)) {
        let chosen = self.chosen_name();
        let Some(from) = self.sessions.iter().position(|s| s.id == id) else { return };
        let session = self.sessions.remove(from);
        let to = before.and_then(|b| self.sessions.iter().position(|s| s.id == b)).unwrap_or(self.sessions.len());
        self.sessions.insert(to, session);
        if let Some(k) = chosen.and_then(|name| self.items().iter().position(|&i| self.sessions[i].name == name)) {
            self.selected = k;
        }
    }

    /// The running session `name` moved `by` places down the running ones (less than 0: up),
    /// while nothing is searched for: what to ask the daemon, the list already so. None past
    /// either end.
    pub(crate) fn move_by(&mut self, name: &str, by: isize) -> Option<(SessionId, Option<SessionId>)> {
        if !self.query.is_empty() {
            return None;
        }
        let at = self.running().iter().position(|n| n == name)?;
        let moved = self.placed(name, at.checked_add_signed(by)?)?;
        self.place(moved);
        Some(moved)
    }

    /// The running session `name` is dragged from its place; false while the list is searched
    /// or when it is not running.
    pub(crate) fn move_start(&mut self, name: &str) -> bool {
        let at = self.running().iter().position(|n| n == name).filter(|_| self.query.is_empty());
        self.moving = at.map(|to| Moving { name: name.to_owned(), to, row: None });
        self.moving.is_some()
    }

    /// The one dragged is over the sidebar's `row` (less than 0: above it): it takes the place
    /// of the item there. Past the items shown, the list turns one item that way for each row
    /// the pointer goes on.
    pub(crate) fn move_over(&mut self, row: isize) {
        let running = self.running().len() as isize;
        let (each, first, room) = (self.item_rows() as isize, self.side_first.get() as isize, self.side_room.get() as isize);
        let Some(m) = self.moving.as_mut().filter(|m| m.row != Some(row)) else { return };
        m.row = Some(row);
        let to = (first + (row - (SEARCH_ROW as isize + 2)).div_euclid(each)).clamp(0, running - 1);
        m.to = to as usize;
        if to < first {
            self.side_top = Some(to as usize);
        } else if to >= first + room {
            self.side_top = Some((to + 1 - room) as usize);
        }
    }

    /// The one dragged let go: what to ask the daemon, the list already so. None when it is
    /// where it was.
    pub(crate) fn move_done(&mut self) -> Option<(SessionId, Option<SessionId>)> {
        let m = self.moving.take()?;
        let moved = self.placed(&m.name, m.to)?;
        self.place(moved);
        Some(moved)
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
