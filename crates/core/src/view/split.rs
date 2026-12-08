//! Panes opened, closed and moved between: splitting, a session shown beside the focused one,
//! the keys between panes, the layout handed on across a hot restart, and what the window's
//! line says of it.

use std::time::Instant;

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
}

impl PaneSet {
    /// One pane, `id`, with the keys.
    pub(super) fn new(id: PaneId, pane: Pane, mode: panes::Mode) -> Self {
        Self { all: HashMap::from([(id, pane)]), tree: panes::Layout::new(mode, id), focus: id, recent: vec![id], zoomed: false, next: id.0 + 1 }
    }

    /// The pane that has the keys.
    pub(super) fn focused(&self) -> &Pane {
        &self.all[&self.focus]
    }

    pub(super) fn focused_mut(&mut self) -> &mut Pane {
        self.all.get_mut(&self.focus).expect("the focused pane is the window's")
    }
}

/// Where a new pane goes: where the layout's mode puts one, or at a side of the pane it is
/// opened from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Placement {
    Mode,
    Side(panes::Side),
}

/// What a new pane shows: a new session in a folder, or one there is.
pub(super) enum Opening {
    New(Option<PathBuf>),
    Attach(String),
}

/// What the window's line says for a while, and how.
pub(super) struct Told {
    pub(super) words: String,
    pub(super) tone: Tone,
    until: Instant,
}

/// How long the window's line says why something was not done, or what closing a pane did.
pub(super) const TOLD_FOR: Duration = Duration::from_secs(4);
/// How long the first split's hint stays.
const HINT_FOR: Duration = Duration::from_secs(10);

impl View {
    /// `words` on the window's line for `long`.
    pub(super) fn tell(&mut self, words: String, tone: Tone, long: Duration) {
        self.told = Some(Told { words, tone, until: Instant::now() + long });
        self.changed();
    }

    /// Something asked for could not be done: why is said on the window's line, and in the log.
    pub fn failed(&mut self, why: String) {
        eprintln!("subline-terminal: {why}");
        self.tell(why, Tone::Alarm, TOLD_FOR);
    }

    /// Every TICK: what the window's line said goes once its time is up.
    pub(super) fn told_lapsed(&mut self) {
        if self.told.as_ref().is_some_and(|t| t.until <= Instant::now()) {
            self.told = None;
            self.changed();
        }
    }

    /// Why the panes were left as they were, on the window's line; `small` when a pane would
    /// have been too small. The words said, if any.
    fn refuse(&mut self, refusal: panes::Refusal, small: &'static str) -> Option<&'static str> {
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

    /// Another pane than the focused one shows session `name`.
    pub(super) fn shown_beside(&self, name: &str) -> bool {
        self.pane_showing(name).is_some_and(|id| id != self.panes.focus)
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
        let (room, master) = (self.room(), self.shared.config.master);
        match placement {
            Placement::Mode => tree.add(new, from, room, master)?,
            Placement::Side(side) => tree.split(from, new, side, room)?,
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
            let _ = self.open_pane(self.panes.focus, placement, Opening::New(cwd), true);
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
                let _ = self.open_pane(id, placement, Opening::New(cwd), true);
            }
        }
    }

    /// A new pane from pane `from`, with its own connection, showing `opening`; it takes the
    /// keys when `focus`, and else a pane zoomed shows the others again. Not opened when there
    /// is no room or no connection: why, said on the window's line.
    pub(super) fn open_pane(&mut self, from: PaneId, placement: Placement, opening: Opening, focus: bool) -> Result<PaneId, String> {
        let id = PaneId(self.panes.next);
        let small = if matches!(opening, Opening::Attach(_)) { lang::t().no_room_kept } else { lang::t().no_room };
        let tree = match self.layout_with(from, id, placement) {
            Ok(tree) => tree,
            Err(refusal) => return Err(self.refuse(refusal, small).unwrap_or(lang::t().beside_gone).to_owned()),
        };
        let env = self.env_told.then(|| self.session_env());
        let conn = match self.conns.open(ConnKind::Pane, env, &mut self.shared.out) {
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
        let request = match opening {
            Opening::New(cwd) => Request::New { name: None, size, cwd },
            Opening::Attach(name) => {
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

    /// Session `name` in a new pane, or the keys to the pane that shows it.
    pub(super) fn open_beside(&mut self, name: String) {
        match self.pane_showing(&name) {
            Some(id) => self.focus_pane(id),
            None if self.refused_narrow() => {}
            None => drop(self.open_pane(self.panes.focus, Placement::Mode, Opening::Attach(name), true)),
        }
    }

    /// A program in pane `from`'s session asked for session `name` beside it: a new pane where
    /// the mode puts one from `from`, taking the keys only when `focus`; shown already, the keys
    /// go there when `focus`. Either way a pane zoomed shows the others again. Answered on
    /// `from`'s connection with `ticket`, with why not.
    pub(super) fn show_beside(&mut self, from: PaneId, name: String, focus: bool, ticket: u64) {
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
            None => self.open_pane(from, Placement::Mode, Opening::Attach(name), focus).map(drop),
        };
        if let Some(pane) = self.panes.all.get_mut(&from) {
            pane.send(Request::Shown { ticket, result });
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

    /// What is being composed typed into the focused pane, and the input method told to drop
    /// it.
    pub(super) fn commit_preedit(&mut self) {
        if !self.preedit.is_empty() {
            let text = std::mem::take(&mut self.preedit);
            self.typed(text.into_bytes());
            self.shared.out.push(Effect::DiscardComposing);
        }
    }

    /// The keys to pane `id` as `focus_pane` gives them, the pane that had them perhaps closed
    /// already; whether the panes' grids may have changed (zoom or sizing with the keys ended,
    /// or `id` shown alone in another's place), to be fitted.
    fn move_focus(&mut self, id: PaneId) -> bool {
        let refit = self.alone() || (self.resizing && self.settle.is_some());
        (self.resizing, self.settle) = (false, None);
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
        let mut pane = self.panes.all.remove(&id).expect("held above");
        pane.send(Request::Detach);
        pane.conn.close();
        self.tree_mut().close(id);
        self.panes.recent.retain(|p| *p != id);
        if id == self.panes.focus {
            let to = self.panes.recent.iter().chain(&order).copied().find(|p| self.panes.all.contains_key(p)).expect("another pane");
            self.move_focus(to);
        }
        if self.panes.all.len() == 1 {
            (self.panes.zoomed, self.resizing, self.settle) = (false, false, None);
        }
        self.pointer.pane_closed(id);
        self.touch.pane_closed(id);
        if self.paste_to.is_some_and(|(p, _)| p == id) {
            self.paste_to = None;
        }
        self.sync_list();
        self.fit();
        if let Some((words, tone)) = said {
            self.tell(words, tone, TOLD_FOR);
        }
        self.changed();
    }

    /// `close-pane`: the focused pane closed, and how to end its session said.
    pub(super) fn close_focused(&mut self) {
        self.close_said(self.panes.focus);
    }

    /// Pane `id` closed, and how to end its session said.
    pub(super) fn close_said(&mut self, id: PaneId) {
        let key = self.shared.config.keys.short_of(bindings::Action::EndSession);
        let said = (lang::t().pane_closed)(key.as_deref());
        self.close_pane(id, Some((said, Tone::Plain)));
    }

    /// The focused pane's session in a new window, and the pane closed.
    pub(super) fn pane_to_window(&mut self) {
        let name = self.pane().name.clone();
        if name.is_empty() {
            return;
        }
        let args = self.open_args(&name);
        self.shared.out.push(Effect::NewWindow { args, cwd: None });
        self.close_pane(self.panes.focus, None);
    }

    /// The layout changed by `change` (given the focused pane, the room and the master's share),
    /// every pane shown again and resized; or why not, said. Not while the window is narrow.
    pub(super) fn rearrange(&mut self, change: impl FnOnce(&mut panes::Layout<PaneId>, PaneId, panes::Room, f32) -> Result<(), panes::Refusal>) {
        if self.refused_narrow() {
            return;
        }
        let (focus, room, master) = (self.panes.focus, self.room(), self.shared.config.master);
        match change(self.tree_mut(), focus, room, master) {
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

    /// The list came anew: the panes whose sessions went from it by another's doing are as
    /// cleared away; a lone one whose session has not told it ended yet waits for it to.
    pub(super) fn sessions_went(&mut self, sessions: &[proto::SessionInfo]) {
        let gone: Vec<u64> = self.sidebar.list.sessions.iter().map(|s| s.id).filter(|id| !sessions.iter().any(|s| s.id == *id)).collect();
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
        self.window.send(&Request::Kill { name });
    }

    /// A batch of layouts taken back from the daemon (`Start::Recent`): each without the panes of
    /// sessions gone, shown in another window or in a layout before it. The first with panes
    /// left is this window's, and each after it opens a window of its own. With none left the
    /// next batch is taken, and with none kept the session used last is shown.
    pub(super) fn took(&mut self, batch: Vec<proto::Layout>) {
        if !self.taking {
            return;
        }
        if batch.is_empty() {
            self.taking = false;
            return self.go_recent(None);
        }
        let mut claimed: Vec<String> = Vec::new();
        let mut left = Vec::new();
        for mut layout in batch {
            let free = |name: &str| !claimed.iter().any(|n| n == name) && self.sidebar.list.sessions.iter().any(|s| s.name == name && s.attached == 0);
            if layout.retain(free) {
                claimed.extend(layout.names().into_iter().map(str::to_owned));
                left.push(layout);
            }
        }
        if left.is_empty() {
            self.window.send(&Request::TakeLayouts);
            return;
        }
        self.taking = false;
        let mut left = left.into_iter();
        let first = left.next().expect("one left");
        for other in left {
            self.shared.out.push(Effect::NewWindow { args: panes::write_args(&other), cwd: None });
        }
        self.restore(first);
    }

    /// The panes `saved` had, of the sessions still there: the first in the window's first
    /// pane, the others each with a connection of its own. With none left, the session to show
    /// is chosen as `pick` chooses it.
    pub(super) fn restore(&mut self, saved: proto::Layout) {
        let there: Vec<String> = self.sidebar.list.sessions.iter().map(|s| s.name.clone()).collect();
        let (first, mut next) = (self.panes.focus, self.panes.next);
        let mut kept: Vec<(PaneId, String)> = Vec::new();
        let restored = panes::Layout::from_proto(&saved, |name| {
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
        let Some(restored) = restored else { return self.go_recent(None) };
        self.panes.next = next;
        *self.tree_mut() = restored.layout;
        let env = self.env_told.then(|| self.session_env());
        for (id, _) in &kept[1..] {
            match self.conns.open(ConnKind::Pane, env.clone(), &mut self.shared.out) {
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
        let overlaid = self.page.is_some();
        for (id, name) in kept {
            if !self.panes.all.contains_key(&id) {
                continue;
            }
            let size = self.grid_of(id);
            let (window_focused, focused) = (self.focused, id == self.panes.focus);
            let pane = self.panes.all.get_mut(&id).expect("held above");
            pane.name.clone_from(&name);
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
        self.changed();
    }

    /// What `subline-terminal` is given to show session `name` in a window of its own.
    pub(super) fn open_args(&self, name: &str) -> Vec<String> {
        if name.starts_with("--") {
            let alone = proto::Layout { mode: self.shared.config.layout, root: proto::layout::Node::Pane(name.to_owned()), focus: 0, zoom: false };
            return panes::write_args(&alone);
        }
        vec!["attach".to_owned(), name.to_owned()]
    }

    /// What `subline-terminal` is given to show this window again: its panes, the session of one
    /// as `attach` does when the layout's mode is the settings' own, or the picker.
    pub fn reopen_args(&self) -> Vec<String> {
        let order = self.panes.tree.panes();
        match order.as_slice() {
            [one] if self.panes.all[one].name.is_empty() => vec!["pick".to_owned()],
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
        write_hint_seen(&self.state_file);
    }
}

/// Keys said in a short line: one with the modifiers of the key before it by its key alone,
/// arrows run together (`^⇧←→↑↓ ] [ M`).
fn said_together(keys: &[String]) -> String {
    fn split(k: &str) -> Option<(&str, char)> {
        k.char_indices().last().map(|(i, c)| (&k[..i], c))
    }
    let modifiers = |p: &str| p.chars().last().is_some_and(|c| !c.is_alphanumeric());
    let arrow = |c: char| matches!(c, '←' | '→' | '↑' | '↓');
    let mut out = String::new();
    let mut before: Option<(&str, char)> = None;
    for key in keys {
        match (split(key), before) {
            (Some((prefix, c)), Some((was, last))) if prefix == was && modifiers(prefix) => {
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

fn write_hint_seen(path: &std::path::Path) {
    let mut doc: toml_edit::DocumentMut = std::fs::read_to_string(path).unwrap_or_default().parse().unwrap_or_default();
    doc["split_hint"] = toml_edit::value(true);
    let written = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(path, doc.to_string()));
    if let Err(err) = written {
        eprintln!("subline-terminal: cannot write {}: {err}", path.display());
    }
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
    }
}
