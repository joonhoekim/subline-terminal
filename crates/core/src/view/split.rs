//! Panes opened, closed and moved between: splitting, a session shown beside the focused one,
//! the keys between panes, the layout handed on across a hot restart, and what the window's
//! line says of it.

use super::*;

/// The sessions shown, how they share the terminal area, and the one that has the keys.
pub(super) struct PaneSet {
    pub(super) all: HashMap<PaneId, Pane>,
    pub(super) tree: panes::Layout<PaneId>,
    pub(super) focus: PaneId,
    /// The panes by when they last had the keys, the latest first.
    pub(super) recent: Vec<PaneId>,
    /// The focused pane alone over the terminal area (`zoom-pane`): kept from a layout restored,
    /// and handed on with it.
    pub(super) zoomed: bool,
    /// The number the next pane takes.
    pub(super) next: u32,
    /// The terminal area's size, buffer pixels, when even's line last followed it (`follow_area`):
    /// none for a tree not yet looked at.
    pub(super) seen: Option<(f32, f32)>,
}

impl PaneSet {
    /// One pane, `id`, with the keys.
    pub(super) fn new(id: PaneId, pane: Pane, mode: panes::Mode) -> Self {
        Self { all: HashMap::from([(id, pane)]), tree: panes::Layout::new(mode, id), focus: id, recent: vec![id], zoomed: false, next: id.0 + 1, seen: None }
    }

    /// The pane that has the keys.
    pub(super) fn focused(&self) -> &Pane {
        &self.all[&self.focus]
    }

    pub(super) fn focused_mut(&mut self) -> &mut Pane {
        self.all.get_mut(&self.focus).expect("the focused pane is the window's")
    }
}

/// Where a new pane goes: where the layout's mode puts one, at a side of the pane it is opened
/// from, or along a whole side of the terminal area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Placement {
    Mode,
    Side(panes::Side),
    /// Where a program asked for a session shown beside its own.
    Beside(proto::layout::Place),
    Edge(panes::Side),
}

/// What a new pane shows: a new session in a folder, or one there is.
pub(super) enum Shows {
    New(Option<PathBuf>),
    Attach(String),
}

/// How long the first split's hint stays.
const HINT_FOR: Duration = Duration::from_secs(10);

/// What changed from one list of the sessions to the next, by `SessionId`.
pub(super) struct ListChange {
    /// In the old list's order, each session renamed, with its new name, or gone, with none.
    pub(super) names: Vec<(String, Option<String>)>,
    /// The sessions gone from the list.
    pub(super) gone: Vec<SessionId>,
}

impl ListChange {
    /// What changed from list `old` to list `new`.
    fn of(old: &[proto::SessionInfo], new: &[proto::SessionInfo]) -> Self {
        let mut change = Self { names: Vec::new(), gone: Vec::new() };
        for was in old {
            match new.iter().find(|s| s.id == was.id) {
                Some(now) if now.name != was.name => change.names.push((was.name.clone(), Some(now.name.clone()))),
                Some(_) => {}
                None => {
                    change.names.push((was.name.clone(), None));
                    change.gone.push(was.id);
                }
            }
        }
        change
    }
}

impl View {
    /// Why the panes were left as they were, on the window's line; `small` when a pane would
    /// have been too small. The words said, if any.
    pub(super) fn refuse(&mut self, refusal: panes::Refusal, small: &'static str) -> Option<&'static str> {
        let words = match refusal {
            panes::Refusal::TooSmall => small,
            panes::Refusal::NotMasterStack => lang::t().not_master_stack,
            panes::Refusal::NoPane => return None,
        };
        self.tell(words.to_owned(), Tone::Alarm, TOLD_FOR);
        Some(words)
    }

    /// The pane showing session `name`.
    pub(super) fn pane_showing(&self, name: &str) -> Option<PaneId> {
        self.panes.all.iter().find(|(_, p)| p.name == name).map(|(id, _)| *id)
    }

    /// The pane under a surface point.
    pub(super) fn pane_at(&self, (x, y): (f64, f64)) -> Option<PaneId> {
        let s = self.shared.scale;
        let (x, y) = ((x * s) as f32, (y * s) as f32);
        let a = self.arranged();
        a.tiles.iter().find(|(_, t)| x >= t.rect.x && x < t.rect.right() && y >= t.rect.y && y < t.rect.bottom()).map(|(id, _)| *id)
    }

    /// The tree, to change its shape: what is held by its place in it is let go, as that place
    /// may be another's after.
    pub(super) fn tree_mut(&mut self) -> &mut panes::Layout<PaneId> {
        self.drop_layout_grab();
        &mut self.panes.tree
    }

    /// What is held by its place among the panes (a border, a header, a pane dragged) let go as
    /// it is.
    pub(super) fn drop_layout_grab(&mut self) {
        if matches!(self.pointer.grab, Some(Grab::Border { .. } | Grab::Header(..) | Grab::Dock { .. })) {
            self.pointer.grab = None;
            self.changed();
        }
    }

    /// The tree with pane `new` opened from `from` as `placement` says, or why it cannot be.
    fn layout_with(&self, from: PaneId, new: PaneId, placement: Placement) -> Result<panes::Layout<PaneId>, panes::Refusal> {
        let mut tree = self.panes.tree.clone();
        let (room, tiling) = (self.room(), self.shared.config.tiling);
        match placement {
            Placement::Mode => tree.add(new, from, room, tiling)?,
            Placement::Side(side) => tree.split(from, new, side, room)?,
            Placement::Beside(place) => tree.split_by(from, new, place.side.into(), place.size, room)?,
            Placement::Edge(side) => tree.edge(new, side, room)?,
        }
        Ok(tree)
    }

    /// A new pane on a new session in the focused pane's session's folder, once the daemon
    /// tells it.
    pub(super) fn split(&mut self, placement: Placement) {
        if self.refused_narrow() {
            return;
        }
        if let Err(refusal) = self.layout_with(self.panes.focus, PaneId(self.panes.next), placement) {
            self.refuse(refusal, lang::t().no_room);
            return;
        }
        if self.pane().name.is_empty() {
            let cwd = self.cwd();
            let _ = self.open_pane(self.panes.focus, placement, Shows::New(cwd), true);
            return;
        }
        self.pane_mut().ask_cwd(CwdFor::Split(placement));
    }

    /// The folder pane `id` asked for came: for a new window there, or a new pane.
    pub(super) fn cwd_came(&mut self, id: PaneId, cwd: Option<PathBuf>) {
        let cwd = cwd.filter(|d| d.is_dir());
        match self.panes.all.get_mut(&id).and_then(|p| p.cwd_for.pop_front()).unwrap_or(CwdFor::NewWindow) {
            CwdFor::NewWindow => self.shared.out.push(Effect::NewWindow { args: vec!["new".into()], cwd }),
            CwdFor::Split(placement) => {
                let cwd = cwd.or_else(|| self.cwd());
                let parent = self.group_of(id).and_then(|g| self.sidebar.list.sessions.iter().find(|s| s.name == g).map(|s| s.id));
                if let Ok(new) = self.open_pane(id, placement, Shows::New(cwd), true)
                    && let Some(pane) = self.panes.all.get_mut(&new)
                {
                    pane.parent_to = parent;
                }
            }
        }
    }

    /// A new pane from pane `from`, with its own connection, showing `opening`; it takes the
    /// keys when `focus`, and else a pane zoomed shows the others again. Not opened when there
    /// is no room or no connection: why, said on the window's line.
    pub(super) fn open_pane(&mut self, from: PaneId, placement: Placement, shows: Shows, focus: bool) -> Result<PaneId, String> {
        let id = PaneId(self.panes.next);
        let small = if matches!(shows, Shows::Attach(_)) { lang::t().no_room_kept } else { lang::t().no_room };
        let tree = match self.layout_with(from, id, placement) {
            Ok(tree) => tree,
            Err(refusal) => return Err(self.refuse(refusal, small).unwrap_or(lang::t().beside_gone).to_owned()),
        };
        let env = self.session_env();
        let conn = match self.conns.open_pane(&env, &mut self.shared.out) {
            Ok(conn) => conn,
            Err(err) => {
                let words = (lang::t().pane_failed)(&err.to_string());
                self.tell(words.clone(), Tone::Alarm, TOLD_FOR);
                return Err(words);
            }
        };
        self.panes.next += 1;
        *self.tree_mut() = tree;
        self.panes.all.insert(id, Pane::new(conn, !self.shared.config.wrap));
        let size = self.grid_of(id);
        let overlaid = self.page.is_some();
        let pane = self.panes.all.get_mut(&id).expect("inserted above");
        let request = match shows {
            Shows::New(cwd) => Request::New { name: None, size, cwd, command: Vec::new() },
            Shows::Attach(name) => {
                pane.name.clone_from(&name);
                Request::Attach { name, size }
            }
        };
        pane.send(request);
        pane.attached_prefs(&self.shared, overlaid);
        pane.sent = Some(size);
        if focus {
            self.focus_pane(id);
        } else {
            self.panes.zoomed = false;
            self.sync_list();
        }
        self.fit();
        self.first_split_hint();
        self.changed();
        Ok(id)
    }

    /// Session `name` in a new pane, listed under the focused pane's session's group
    /// ([`View::group_here`]); or the keys to the pane that shows it.
    pub(super) fn open_beside(&mut self, name: String) {
        match self.pane_showing(&name) {
            Some(id) => self.focus_pane(id),
            None if self.refused_narrow() => {}
            None => {
                let group = self.group_here();
                if self.open_pane(self.panes.focus, Placement::Mode, Shows::Attach(name.clone()), true).is_ok()
                    && let Some((id, parent)) = group.and_then(|g| self.sidebar.list.reparent(&name, Some(&g)))
                {
                    self.conns.window.send(&Request::numbered(id, Act::SetParent(parent)));
                }
            }
        }
    }

    /// A program in pane `from`'s session asked for session `name` beside it: a new pane at
    /// `place` of `from` when given, else where the mode puts one from `from`, taking the keys
    /// only when `focus`; shown already, the keys go there when `focus`. Either way a pane
    /// zoomed shows the others again. Answered on `from`'s connection with `ticket`, with why
    /// not.
    pub(super) fn show_beside(&mut self, from: PaneId, name: String, focus: bool, ticket: Ticket, place: Option<proto::layout::Place>) {
        let result = match self.pane_showing(&name) {
            Some(id) => {
                if focus {
                    self.focus_pane(id);
                }
                if self.panes.zoomed {
                    self.panes.zoomed = false;
                    self.sync_list();
                    self.fit();
                    self.changed();
                }
                Ok(())
            }
            None if self.refused_narrow() => Err(lang::t().narrow.to_owned()),
            None => self.open_pane(from, place.map_or(Placement::Mode, Placement::Beside), Shows::Attach(name), focus).map(drop),
        };
        if let Some(pane) = self.panes.all.get_mut(&from) {
            pane.send(Request::Shown { ticket, result });
        }
    }

    /// A client asked, through pane `from`'s connection, for this window's panes: answered there
    /// with `ticket`.
    pub(super) fn tell_layout(&mut self, from: PaneId, ticket: Ticket) {
        let layout = self.panes.tree.to_window(|p| {
            let size = self.grid_of(p);
            let session = self.panes.all.get(&p).map(|pane| pane.name.clone()).unwrap_or_default();
            proto::layout::PaneNode::Pane { session, cols: size.cols, rows: size.rows, focused: p == self.panes.focus }
        });
        if let Some(pane) = self.panes.all.get_mut(&from) {
            pane.send(Request::Layout { ticket, result: Ok(layout) });
        }
    }

    /// The keys to pane `id`: what was being composed goes to the pane it was typed in, and what
    /// held the other's keys for a moment (a paste asked about, labels, selecting with the keys,
    /// sizing the panes) is called off. A pane zoomed shows the others again; while the window
    /// is narrow, `id` shows in its place. The daemon hears which pane has them.
    pub(super) fn focus_pane(&mut self, id: PaneId) {
        if id == self.panes.focus || !self.panes.all.contains_key(&id) {
            return;
        }
        self.commit_preedit();
        if self.move_focus(id) {
            self.fit();
        }
    }

    /// The keys to pane `id` as `focus_pane` gives them, the pane that had them perhaps closed
    /// already; whether the panes' grids may have changed (zoom or sizing with the keys ended,
    /// or `id` shown alone in another's place), to be fitted.
    fn move_focus(&mut self, id: PaneId) -> bool {
        let refit = self.alone() || (self.resize.on && self.resize.settle.is_some());
        self.resize.off();
        let focused = self.focused;
        if let Some(left) = self.panes.all.get_mut(&self.panes.focus) {
            (left.pending_paste, left.hints, left.select) = (None, None, None);
            if focused {
                left.tell_focus(false);
            }
        }
        self.panes.focus = id;
        self.panes.zoomed = false;
        self.panes.recent.retain(|p| *p != id);
        self.panes.recent.insert(0, id);
        let pane = self.pane_mut();
        pane.alerted = false;
        if focused {
            pane.tell_focus(true);
        }
        self.blink_on = true;
        self.sync_list();
        self.set_title();
        self.changed();
        refit
    }

    /// The keys to the pane toward `side`, of those there the one that had them last.
    pub(super) fn focus_toward(&mut self, side: panes::Side) {
        match self.tree_arranged().neighbour(self.panes.focus, side, &self.panes.recent) {
            Some(to) => self.focus_pane(to),
            // Left of the leftmost pane are the sessions, when they are shown.
            None if matches!(side, panes::Side::Left) && self.side_cols() > 0 => self.side_focus(),
            None => {}
        }
    }

    /// Pane `id` closed, its session going on: the window leaves it (`Detach`) and closes its
    /// connection, the others share its room, and the one that had the keys last takes them; a
    /// pane shown alone shows the others again. Only the panes left are resized, once.
    /// `said` goes on the window's line. The last pane closes the window.
    pub(super) fn close_pane(&mut self, id: PaneId, said: Option<(String, Tone)>) {
        if !self.panes.all.contains_key(&id) {
            return;
        }
        if self.panes.all.len() == 1 {
            return self.close();
        }
        if id == self.panes.focus {
            self.commit_preedit();
        }
        let order = self.panes.tree.panes();
        self.drop_pane(id);
        self.tree_mut().close(id);
        self.panes.recent.retain(|p| *p != id);
        if id == self.panes.focus {
            let to = self.panes.recent.iter().chain(&order).copied().find(|p| self.panes.all.contains_key(p)).expect("another pane");
            self.move_focus(to);
        }
        if self.panes.all.len() == 1 {
            self.panes.zoomed = false;
            self.resize.off();
        }
        self.sync_list();
        self.fit();
        if let Some((words, tone)) = said {
            self.tell(words, tone, TOLD_FOR);
        }
        self.changed();
    }

    /// Pane `id` let go of, as its pane closes: taken from the window's panes, the window leaving
    /// its session (`Detach`) and closing its connection, and no grab, finger or paste left
    /// aimed at it. The tree, the focus and `recent` are left to the caller.
    pub(super) fn drop_pane(&mut self, id: PaneId) {
        let Some(mut pane) = self.panes.all.remove(&id) else { return };
        pane.send(Request::Detach);
        pane.conn.close();
        self.pointer.pane_closed(id);
        self.touch.pane_closed(id);
        if self.paste_to.is_some_and(|(p, _)| p == id) {
            self.paste_to = None;
        }
    }

    /// `close-pane`: the focused pane closed, and how to end its session said.
    pub(super) fn close_focused(&mut self) {
        self.close_said(self.panes.focus);
    }

    /// Pane `id` closed by the user, its session leaving its group when this window shows its
    /// parent, and how to end its session said.
    pub(super) fn close_said(&mut self, id: PaneId) {
        self.leave_group(id);
        let key = self.shared.config.keys.short_of(bindings::Action::EndSession);
        let said = (lang::t().pane_closed)(key.as_deref());
        self.close_pane(id, Some((said, Tone::Plain)));
    }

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
                let mut args = panes::write_args(&panes::even_of(names, dir));
                args.push(panes::RETILE.to_owned());
                args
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

    /// Even's `auto` line turned to follow the terminal area, when the area's size changed since
    /// it was last looked at (`panes::Layout::follow`).
    pub(super) fn follow_area(&mut self) {
        let room = self.room();
        let size = Some((room.area.w, room.area.h));
        if self.panes.seen == size {
            return;
        }
        self.panes.seen = size;
        let mut tree = self.panes.tree.clone();
        if tree.follow(room, self.shared.config.tiling) {
            *self.tree_mut() = tree;
            self.changed();
        }
    }

    /// `retile-panes`: the panes in their mode's shape. In even also while the window is narrow,
    /// when the line laid out along the terminal area now fits it.
    pub(super) fn retile(&mut self) {
        let (room, tiling) = (self.room(), self.shared.config.tiling);
        if self.panes.tree.mode() == panes::Mode::Even && self.narrow() {
            let mut lined = self.panes.tree.clone();
            if lined.retile(room, tiling).is_ok() && lined.fits(room) {
                *self.tree_mut() = lined;
                self.panes.zoomed = false;
                self.resized();
                return self.changed();
            }
        }
        self.rearrange(|tree, _, room, tiling| tree.retile(room, tiling));
    }

    /// The layout changed by `change` (given the focused pane, the room and the tiling as the
    /// settings have it), every pane shown again and resized; or why not, said. Not while the
    /// window is narrow.
    pub(super) fn rearrange(&mut self, change: impl FnOnce(&mut panes::Layout<PaneId>, PaneId, panes::Room, panes::Tiling) -> Result<(), panes::Refusal>) {
        if self.refused_narrow() {
            return;
        }
        let (focus, room, tiling) = (self.panes.focus, self.room(), self.shared.config.tiling);
        match change(self.tree_mut(), focus, room, tiling) {
            Ok(()) => {
                self.panes.zoomed = false;
                self.resized();
                self.changed();
            }
            Err(refusal) => {
                self.refuse(refusal, lang::t().too_small);
            }
        }
    }

    /// The list marks the sessions the panes show, the focused pane's strongest, and those that
    /// want looking at.
    pub(super) fn sync_list(&mut self) {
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
    /// session used last.
    pub(super) fn cleared(&mut self, id: PaneId) {
        if self.panes.all.len() > 1 {
            return self.close_pane(id, None);
        }
        let name = self.pane().name.clone();
        // Another's doing: the list or settings over the window stay up.
        let over = self.page.take();
        self.go_recent(Some(&name));
        if self.page.is_none() {
            self.page = over;
        }
    }

    /// The list came anew, `sessions`: the views left and the panes follow what changed in it,
    /// and the list is set.
    pub(super) fn list_came(&mut self, sessions: &[proto::SessionInfo]) {
        let change = ListChange::of(&self.sidebar.list.sessions, sessions);
        self.views_follow(&change);
        self.sessions_went(&change.gone, sessions);
    }

    /// The list came anew, `sessions`, without those `gone`: the panes whose sessions went from
    /// it by another's doing are as cleared away; a lone one whose session has not told it ended
    /// yet waits for it to.
    fn sessions_went(&mut self, gone: &[SessionId], sessions: &[proto::SessionInfo]) {
        let away: Vec<PaneId> =
            self.panes.tree.panes().into_iter().filter(|p| self.info_of(*p).is_some_and(|s| gone.contains(&s.id) && !self.ending.contains(&s.id))).collect();
        self.ending.retain(|id| !gone.contains(id));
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
        for id in away {
            let alone = self.panes.all.len() == 1;
            let Some(pane) = self.panes.all.get_mut(&id) else { continue };
            if alone && pane.ended.is_none() {
                pane.gone = true;
            } else {
                self.cleared(id);
            }
        }
    }

    /// Ends session `name`, as this window's own doing.
    pub(super) fn kill(&mut self, name: String) {
        if let Some(s) = self.sidebar.list.sessions.iter().find(|s| s.name == name) {
            self.ending.push(s.id);
        }
        self.conns.window.send(&Request::named(name, Act::Kill));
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
        if let Some(args) = self.views_args() {
            return args;
        }
        let order = self.panes.tree.panes();
        match order.as_slice() {
            [one] if self.panes.all[one].name.is_empty() => vec!["last".to_owned()],
            [one] if self.panes.tree.mode() == self.shared.config.layout => self.open_args(&self.panes.all[one].name),
            _ => panes::write_args(&self.handed_on()),
        }
    }

    /// The first time a window is split: which keys are the panes' now, once.
    fn first_split_hint(&mut self) {
        if self.panes.all.len() != 2 || hint_seen(&self.state_file) {
            return;
        }
        use bindings::Action;
        let keys = &self.shared.config.keys;
        let taken = [
            Action::FocusLeft,
            Action::FocusRight,
            Action::FocusUp,
            Action::FocusDown,
            Action::NextPane,
            Action::PreviousPane,
            Action::PromotePane,
            Action::ResizePanes,
            Action::ZoomPane,
        ];
        let said: Vec<String> = taken.iter().filter_map(|a| keys.short_of(*a)).collect();
        if said.is_empty() {
            return;
        }
        self.tell((lang::t().split_hint)(&said_together(&said)), Tone::Look, HINT_FOR);
        if let Err(err) = write_hint_seen(&self.state_file) {
            self.failed(format!("cannot write {}: {err}", self.state_file.display()));
        }
    }
}

/// Keys said in a short line: one with the modifiers of the key before it by its key alone,
/// arrows run together (`^⇧←→↑↓ ] [ M`, `←→↑↓`).
pub(super) fn said_together(keys: &[String]) -> String {
    fn split(k: &str) -> Option<(&str, char)> {
        k.char_indices().last().map(|(i, c)| (&k[..i], c))
    }
    let modifiers = |p: &str| p.chars().last().is_some_and(|c| !c.is_alphanumeric());
    let arrow = |c: char| matches!(c, '←' | '→' | '↑' | '↓');
    let mut out = String::new();
    let mut before: Option<(&str, char)> = None;
    for key in keys {
        match (split(key), before) {
            (Some((prefix, c)), Some((was, last))) if prefix == was && (modifiers(prefix) || (prefix.is_empty() && arrow(c) && arrow(last))) => {
                if !(arrow(c) && arrow(last)) {
                    out.push(' ');
                }
                out.push(c);
            }
            _ => {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(key);
            }
        }
        before = split(key);
    }
    out
}

/// Whether the state file says the first split's hint was shown.
fn hint_seen(path: &std::path::Path) -> bool {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.parse::<toml::Table>().ok().and_then(|t| t.get("split_hint").and_then(toml::Value::as_bool)).unwrap_or(false)
}

fn write_hint_seen(path: &std::path::Path) -> std::io::Result<()> {
    let mut doc: toml_edit::DocumentMut = std::fs::read_to_string(path).unwrap_or_default().parse().unwrap_or_default();
    doc["split_hint"] = toml_edit::value(true);
    path.parent().map_or(Ok(()), std::fs::create_dir_all)?;
    std::fs::write(path, doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::said_together;

    #[test]
    fn keys_of_the_same_modifiers_are_said_by_their_key_and_arrows_run_together() {
        let keys = |k: &[&str]| k.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(said_together(&keys(&["^⇧←", "^⇧→", "^⇧↑", "^⇧↓", "^⇧]", "^⇧[", "^⇧M", "^⇧S", "^⇧⏎"])), "^⇧←→↑↓ ] [ M S ⏎");
        assert_eq!(said_together(&keys(&["^⇧←", "⌘→", "⌘M"])), "^⇧← ⌘→ M", "rebound apart");
        assert_eq!(said_together(&keys(&["F5", "F6"])), "F5 F6", "no modifiers to share");
        assert_eq!(said_together(&keys(&["←", "→", "↑", "↓", "M"])), "←→↑↓ M", "arrows alone run together too");
    }
}
