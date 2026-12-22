//! How a window opens on what it was started with: what it asks of the daemon at its first size,
//! and what it waits for before its panes show their sessions.

use super::*;
use crate::start::StartOn;

/// How far a window is in opening on what it was started with.
pub(super) enum Opening {
    /// No size yet: nothing has been asked of the daemon.
    Unsent(Start),
    /// The sessions are awaited, which the list tells as the window subscribes.
    AwaitingSessions(Then),
    /// The layouts kept are awaited (`Start::Recent`), answered after the sessions; a daemon
    /// that went before answering is asked again.
    AwaitingLayouts,
    /// The first pane was told what to show.
    Open,
}

/// What a window does once the sessions are known.
pub(super) enum Then {
    /// Shows the session used last that no window shows, else a new one.
    Last,
    /// Shows the panes of a layout whose sessions are still there, and keeps the views it had
    /// left (`Start::Restore`).
    Restore(panes::Restore),
}

impl Opening {
    /// What the window was started with, when nothing has been asked yet; it is asked now.
    fn unsent(&mut self) -> Option<Start> {
        match std::mem::replace(self, Self::Open) {
            Self::Unsent(start) => Some(start),
            other => {
                *self = other;
                None
            }
        }
    }
}

impl View {
    /// At the first size, the window opens on what it was started with: it subscribes to the
    /// list, and its first pane is asked for the session named, or waits for the sessions or
    /// the layouts kept. True when this was the first size.
    pub(super) fn begin(&mut self) -> bool {
        let Some(start) = self.opening.unsent() else { return false };
        let size = self.grid_of(self.panes.focus);
        self.subscribe();
        let cwd = self.cwd();
        let (request, next) = match (start, self.shared.config.start) {
            (Start::Last, _) => (None, Opening::AwaitingSessions(Then::Last)),
            (Start::Recent, _) | (Start::Chosen, StartOn::Recent) => {
                self.conns.window.send(&Request::TakeLayouts);
                (None, Opening::AwaitingLayouts)
            }
            (Start::New(name), _) => (Some(Request::New { name, size, cwd, command: Vec::new() }), Opening::Open),
            (Start::Chosen, StartOn::New) => (Some(Request::New { name: None, size, cwd, command: Vec::new() }), Opening::Open),
            (Start::Attach(name), _) => (Some(Request::Attach { name, size }), Opening::Open),
            (Start::Run { name, command }, _) => (Some(Request::New { name, size, cwd, command }), Opening::Open),
            (Start::Restore(restore), _) => (None, Opening::AwaitingSessions(Then::Restore(restore))),
        };
        self.opening = next;
        let overlaid = self.page.is_some();
        let (pane, shared) = self.parts();
        if let Some(request) = request {
            pane.send(request);
        }
        pane.attached_prefs(shared, overlaid);
        pane.sent = Some(size);
        true
    }

    /// The sessions are known: a window that waited for them picks one or shows its panes
    /// again.
    pub(super) fn sessions_known(&mut self) {
        match std::mem::replace(&mut self.opening, Opening::Open) {
            Opening::AwaitingSessions(Then::Last) => self.go_recent(None),
            Opening::AwaitingSessions(Then::Restore(restore)) => {
                if !self.restore(restore.shown, restore.retile) {
                    self.go_recent(None);
                }
                self.keep_views(restore.left);
                if let Some(follow) = restore.follow {
                    self.follow_tree_of(&follow);
                }
            }
            other => self.opening = other,
        }
    }

    /// The window's own connection is sent the list, and what the user is to be told of sessions
    /// no pane shows.
    fn subscribe(&mut self) {
        if self.shared.notifies {
            self.conns.window.send(&Request::Notifies);
            self.conns.window.send(&Request::Window(self.shared.window));
        }
        self.conns.window.send(&Request::Subscribe);
        self.presence_again();
    }

    /// The window's connection opened again after the daemon went: what the daemon that went
    /// had not answered is asked of this one.
    pub(super) fn ask_again(&mut self) {
        self.subscribe();
        if matches!(self.opening, Opening::AwaitingLayouts) {
            self.conns.window.send(&Request::TakeLayouts);
        }
    }

    /// A batch of layouts taken back from the daemon (`Start::Recent`): each without the panes of
    /// sessions gone, shown in another window or in a layout before it. The first with panes
    /// left is this window's, and each after it opens a window of its own. With none left the
    /// next batch is taken, and with none kept the session used last is shown.
    pub(super) fn took(&mut self, batch: Vec<proto::SavedLayout>) {
        if !matches!(self.opening, Opening::AwaitingLayouts) {
            return;
        }
        if batch.is_empty() {
            self.opening = Opening::Open;
            return self.go_recent(None);
        }
        let mut claimed: Vec<String> = Vec::new();
        let mut left = Vec::new();
        for mut layout in batch {
            let free = |name: &str| !claimed.iter().any(|n| n == name) && self.sidebar.list.by_name(name).is_some_and(|s| s.attached == 0);
            if layout.retain(free) {
                claimed.extend(layout.names().into_iter().map(str::to_owned));
                left.push(layout);
            }
        }
        if left.is_empty() {
            self.conns.window.send(&Request::TakeLayouts);
            return;
        }
        self.opening = Opening::Open;
        let mut left = left.into_iter();
        let first = left.next().expect("one left");
        for other in left {
            self.shared.out.push(Effect::NewWindow { args: panes::write_args(&other), cwd: None, token: None });
        }
        if !self.restore(first.into(), false) {
            self.go_recent(None);
        }
    }

    /// The panes `saved` had, of the sessions still there: the first in the window's focused
    /// pane, alone in the tree, the others each with a connection of its own; laid out again in
    /// their mode's shape at the window's size when `retile`, unless there is no room for it,
    /// and even's `auto` line turned to follow the window's size. False, and nothing done, when none is left.
    pub(super) fn restore(&mut self, saved: panes::Kept, retile: bool) -> bool {
        let there: Vec<String> = self.sidebar.list.sessions.iter().map(|s| s.name.clone()).collect();
        let (first, mut next) = (self.panes.focus, self.panes.next);
        let mut kept: Vec<(PaneId, String)> = Vec::new();
        let restored = panes::Layout::from_saved(&saved.layout, |name| {
            there.iter().any(|n| n == name).then(|| {
                let id = if kept.is_empty() {
                    first
                } else {
                    next += 1;
                    PaneId(next - 1)
                };
                kept.push((id, name.to_owned()));
                id
            })
        });
        let Some(restored) = restored else { return false };
        self.panes.next = next;
        *self.tree_mut() = restored.layout;
        let folded: Vec<PaneId> = kept.iter().filter(|(_, name)| saved.folded.contains(name)).map(|(id, _)| *id).collect();
        self.panes.tree.fold(&folded);
        self.panes.fold_new = saved.fold_new && kept.len() > 1;
        let env = self.session_env();
        for (id, _) in &kept[1..] {
            match self.conns.open_pane(&env, &mut self.shared.out) {
                Ok(conn) => drop(self.panes.all.insert(*id, Pane::new(conn, !self.shared.config.wrap))),
                Err(err) => {
                    self.failed(err.to_string());
                    self.tree_mut().close(*id);
                }
            }
        }
        self.panes.focus = if self.panes.all.contains_key(&restored.focus) { restored.focus } else { first };
        self.panes.zoomed = restored.zoom && self.panes.focus == restored.focus;
        self.panes.recent = vec![self.panes.focus];
        self.panes.tree.wake(self.panes.focus);
        kept.retain(|(id, _)| self.panes.all.contains_key(id));
        for (id, name) in &kept {
            let part = if saved.agents.contains(name) { Part::Agent } else { self.part_of(name).unwrap_or_default() };
            let pane = self.panes.all.get_mut(id).expect("held above");
            if pane.name != *name {
                pane.switched();
            }
            pane.name.clone_from(name);
            pane.part = part;
        }
        if retile {
            let mut tree = self.panes.tree.clone();
            let (room, tiling) = (self.room(), self.shared.config.tiling);
            let laid = match tree.mode() {
                panes::Mode::Auto => self.by_parts(tree, self.main_by_tree(), None),
                _ => tree.retile(room, tiling).map(|()| tree),
            };
            if let Ok(tree) = laid {
                *self.tree_mut() = tree;
            }
        }
        self.panes.seen = None;
        self.follow_area();
        let overlaid = self.page.is_some();
        for (id, name) in kept {
            let size = self.grid_of(id);
            let (window_focused, focused) = (self.focused, id == self.panes.focus);
            let pane = self.panes.all.get_mut(&id).expect("held above");
            pane.send(Request::Attach { name, size });
            pane.attached_prefs(&self.shared, overlaid);
            pane.sent = Some(size);
            // The first pane may have told the keys before the sessions were known.
            if window_focused {
                pane.tell_focus(focused);
            }
        }
        self.sync_list();
        self.set_title();
        self.fit();
        self.changed();
        true
    }
}
