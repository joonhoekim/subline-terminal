//! Panes opened, closed and moved between: splitting, a session shown beside the focused one,
//! the keys between panes, the panes told to a client that asks for them, and what the
//! window's line says of a pane closed.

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
    /// A new pane is folded too, as `view-panes` folded the others.
    pub(super) fold_new: bool,
    /// The number the next pane takes.
    pub(super) next: u32,
    /// The terminal area's size, buffer pixels, when even's line last followed it (`follow_area`):
    /// none for a tree not yet looked at.
    pub(super) seen: Option<(f32, f32)>,
}

impl PaneSet {
    /// One pane, `id`, with the keys.
    pub(super) fn new(id: PaneId, pane: Pane, mode: panes::Mode) -> Self {
        let mut tree = panes::Layout::new(mode, id);
        tree.wake(id);
        Self { all: HashMap::from([(id, pane)]), tree, focus: id, recent: vec![id], zoomed: false, fold_new: false, next: id.0 + 1, seen: None }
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
    /// As `Mode`, though there is no room: the window is then too narrow for its panes.
    Cramped,
    Side(panes::Side),
    /// Where a program asked for a session shown beside its own.
    Beside(proto::layout::Place),
    Edge(panes::Side),
}

impl Placement {
    /// Whether the pane goes where the mode puts it.
    fn is_modes(self) -> bool {
        matches!(self, Self::Mode | Self::Cramped)
    }
}

/// What a new pane shows: a new session in a folder, or one there is.
pub(super) enum Shows {
    New(Option<PathBuf>),
    Attach(String),
}

impl View {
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

    /// Whether a surface point is where no pane is, as panes folded leave some of the room empty.
    pub(super) fn off_panes(&self, at: (f64, f64)) -> bool {
        self.meter_at(at).is_some() || (self.pane_at(at).is_none() && self.panes.all.keys().any(|id| self.panes.tree.is_shut(*id)))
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

    /// The tree with pane `new`, an agent's or not, opened from `from` as `placement` says, or
    /// why it cannot be. Where the mode puts it, the panes are arranged with it when they
    /// arrange themselves and fit so.
    fn layout_with(&self, from: PaneId, new: PaneId, placement: Placement, agent: bool) -> Result<panes::Layout<PaneId>, panes::Refusal> {
        let mut tree = self.panes.tree.clone();
        let (room, tiling) = (self.room(), self.shared.config.tiling);
        let enough = panes::Room { area: Rect { w: room.area.w * 100.0, h: room.area.h * 100.0, ..room.area }, ..room };
        if self.arranges_itself() && placement.is_modes() {
            let mut arranged = tree.clone();
            arranged.add(new, from, enough, tiling)?;
            if self.panes.fold_new {
                arranged.fold(&[new]);
            }
            if let Ok(arranged) = self.by_parts(arranged, self.main_kept(), Some((new, agent))) {
                return Ok(arranged);
            }
        }
        match placement {
            Placement::Mode => tree.add(new, from, room, tiling)?,
            Placement::Cramped => tree.add(new, from, enough, tiling)?,
            Placement::Side(side) => tree.split(from, new, side, room)?,
            Placement::Beside(place) => tree.split_by(from, new, place.side.into(), place.size, room)?,
            Placement::Edge(side) => tree.edge(new, side, room)?,
        }
        if self.panes.fold_new {
            tree.fold(&[new]);
        }
        Ok(tree)
    }

    /// A new pane on a new session in the focused pane's session's folder, once the daemon
    /// tells it.
    pub(super) fn split(&mut self, placement: Placement) {
        if self.refused_narrow() {
            return;
        }
        if let Err(refusal) = self.layout_with(self.panes.focus, PaneId(self.panes.next), placement, false) {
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
        // Another machine's folders are not on this one: its daemon finds them, and a window
        // here starts in a folder of this machine.
        let remote = proto::remote::host().is_some();
        let cwd = cwd.filter(|d| remote || d.is_dir());
        match self.panes.all.get_mut(&id).and_then(|p| p.cwd_for.pop_front()).unwrap_or(CwdFor::NewWindow) {
            CwdFor::NewWindow => self.shared.out.push(Effect::NewWindow { args: vec!["new".into()], cwd: cwd.filter(|_| !remote), token: None }),
            CwdFor::Split(placement) => {
                let cwd = cwd.or_else(|| self.cwd());
                let parent = self.group_of(id).and_then(|g| self.sidebar.list.by_name(&g).map(|s| s.id));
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
        if self.slc_mode() {
            return Err(lang::t().slc_panes.to_owned());
        }
        let id = PaneId(self.panes.next);
        let small = if matches!(shows, Shows::Attach(_)) { lang::t().no_room_kept } else { lang::t().no_room };
        let part = match &shows {
            Shows::New(_) => Part::Other,
            Shows::Attach(name) => self.part_of(name).unwrap_or(if placement.is_modes() { Part::Awaited } else { Part::Unlisted }),
        };
        let tree = match self.layout_with(from, id, placement, part.is_agent()) {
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
        pane.part = part;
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
        let layout = self.window_layout();
        if let Some(pane) = self.panes.all.get_mut(&from) {
            pane.send(Request::Layout { ticket, result: Ok(layout) });
        }
    }

    /// The window's panes as a client that asks is told them.
    pub(super) fn window_layout(&self) -> proto::layout::WindowLayout {
        self.panes.tree.to_window(|p| {
            let size = self.grid_of(p);
            let session = self.panes.all.get(&p).map(|pane| pane.name.clone()).unwrap_or_default();
            proto::layout::PaneNode::Pane { session, cols: size.cols, rows: size.rows, focused: p == self.panes.focus }
        })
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
    /// a folded pane shown or put away, or `id` shown alone in another's place), to be fitted.
    fn move_focus(&mut self, id: PaneId) -> bool {
        let folds = self.panes.tree.is_folded(id) || self.panes.tree.is_folded(self.panes.focus);
        let refit = folds || self.alone() || (self.resize.on && self.resize.settle.is_some());
        self.resize.off();
        let focused = self.focused;
        if let Some(left) = self.panes.all.get_mut(&self.panes.focus) {
            (left.pending_paste, left.hints, left.select) = (None, None, None);
            if focused {
                left.tell_focus(false);
            }
        }
        self.panes.focus = id;
        let moves = match self.shared.config.style {
            config::Style::Garden => self.panes.all.len() > 1,
            config::Style::Instrument => self.meter().is_some(),
            _ => false,
        };
        self.focus_transition = (self.shared.config.ui_motion && moves && self.page.is_none()).then(FocusTransition::default);
        self.panes.tree.wake(id);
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
            None if matches!(side, panes::Side::Left) && self.docked_width() > 0.0 => self.side_focus(),
            None => {}
        }
    }

    /// Pane `id` closed, as `close_panes`.
    pub(super) fn close_pane(&mut self, id: PaneId, said: Option<(String, Tone)>) {
        self.close_panes(&[id], said);
    }

    /// Panes `ids` closed, their sessions going on: the window leaves them (`Detach`) and closes
    /// their connections, the others share their room, and the one that had the keys last takes
    /// them; a pane shown alone shows the others again. Only the panes left are resized, once.
    /// `said` goes on the window's line. The last pane closes the window.
    pub(super) fn close_panes(&mut self, ids: &[PaneId], said: Option<(String, Tone)>) {
        let held = self.panes.all.len();
        for id in ids {
            if !self.panes.all.contains_key(id) {
                continue;
            }
            if self.panes.all.len() == 1 {
                return self.close();
            }
            if *id == self.panes.focus {
                self.commit_preedit();
            }
            let order = self.panes.tree.panes();
            self.drop_pane(*id);
            self.tree_mut().close(*id);
            self.panes.recent.retain(|p| p != id);
            self.keep_one_open();
            if *id == self.panes.focus {
                let mut left = self.panes.recent.iter().chain(&order).copied().filter(|p| self.panes.all.contains_key(p));
                let to = left.clone().find(|p| !ids.contains(p)).or_else(|| left.next()).expect("another pane");
                self.move_focus(to);
            }
        }
        if self.panes.all.len() == held {
            return;
        }
        if self.panes.all.len() == 1 {
            (self.panes.zoomed, self.panes.fold_new) = (false, false);
            self.resize.off();
        }
        self.arrange_itself();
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
}
