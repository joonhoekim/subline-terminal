//! The panes sized and placed with the keys (`resize-panes`), swapped with a neighbour, and the
//! focused one shown alone: asked for (`zoom-pane`), or while the window is too narrow for them
//! all.

use super::*;

/// Cells across and rows down an arrow of `resize-panes` moves a border; with Shift, `SHIFTED`
/// times as far.
const STEP: (f32, f32) = (4.0, 2.0);
const SHIFTED: f32 = 4.0;
/// How long after the last key of `resize-panes` the panes' sessions are told their sizes.
const SETTLE_AFTER: Duration = Duration::from_millis(100);

/// The keys sizing and placing the panes (`resize-panes`).
#[derive(Default)]
pub(super) struct Resizing {
    /// The keys size and place the panes, on the focused pane's line.
    pub(super) on: bool,
    /// The hold after which the panes' sessions are told the sizes the keys gave them.
    pub(super) settle: Option<u64>,
    /// The key that ended it: the program, which did not hear it pressed, does not hear it let
    /// go.
    pub(super) ended_by: Option<Keysym>,
}

impl Resizing {
    /// Over, with no sizes left to tell: what ends it fits the panes itself.
    pub(super) fn off(&mut self) {
        (self.on, self.settle) = (false, None);
    }
}

impl View {
    /// Whether the terminal area is narrower or shorter than the least the panes take: only the
    /// focused one shows.
    pub(super) fn narrow(&self) -> bool {
        self.panes.all.len() > 1 && !self.panes.tree.fits(self.room())
    }

    /// Whether the focused pane shows alone over the terminal area: zoomed, or the window too
    /// narrow for the others.
    pub(super) fn alone(&self) -> bool {
        self.panes.all.len() > 1 && (self.panes.zoomed || self.narrow())
    }

    /// The panes of a window too narrow for them, the focused one under the headers of them all,
    /// as the settings have it.
    pub(super) fn titled(&self) -> Option<panes::Arranged<PaneId>> {
        let titles = self.shared.config.small == panes::Small::Titles && !self.panes.zoomed && self.narrow();
        titles.then(|| self.panes.tree.arrange_titled(self.panes.focus, self.room())).flatten()
    }

    /// The panes as the tree has them, in room enough for each: where they lie to one another,
    /// also while one shows alone.
    pub(super) fn tree_arranged(&self) -> panes::Arranged<PaneId> {
        self.panes.tree.arrange(self.panes.tree.least_room(self.room()))
    }

    /// The panes whose screens show, in front order.
    pub(super) fn shown(&self) -> Vec<PaneId> {
        if self.alone() { vec![self.panes.focus] } else { self.panes.tree.panes().into_iter().filter(|p| !self.panes.tree.is_shut(*p)).collect() }
    }

    /// Whether the window is too narrow to change the panes: then the window's line says so.
    pub(super) fn refused_narrow(&mut self) -> bool {
        let narrow = self.narrow();
        if narrow {
            self.tell(lang::t().narrow.to_owned(), Tone::Alarm, TOLD_FOR);
        }
        narrow
    }

    /// `zoom-pane`: the focused pane alone, or every pane again; not alone while the window is
    /// narrow.
    pub(super) fn toggle_zoom(&mut self) {
        if self.panes.zoomed || !self.refused_narrow() {
            self.set_zoom(!self.panes.zoomed);
        }
    }

    /// The focused pane alone or not: only the panes whose grids change are resized, so those
    /// hidden keep theirs.
    pub(super) fn set_zoom(&mut self, on: bool) {
        if self.panes.zoomed == on {
            return;
        }
        self.panes.zoomed = on;
        self.drop_layout_grab();
        if on {
            // The fit below tells the sizes the keys gave, with the zoom's.
            self.resize.off();
        }
        self.fit();
        self.changed();
    }

    /// `resize-panes`: the keys size and place the panes until Esc, Enter or another key.
    pub(super) fn start_resizing(&mut self) {
        if self.refused_narrow() {
            return;
        }
        self.commit_preedit();
        self.set_zoom(false);
        self.resize.on = true;
        self.changed();
    }

    /// The keys went elsewhere (another window, the list, an overlay, a drag among the panes):
    /// sizing the panes with them ends, as Esc ends it.
    pub(super) fn keys_away(&mut self) {
        if self.resize.on {
            self.stop_resizing();
        }
    }

    /// The keys back to the program, and the panes' sessions told the sizes they were given.
    pub(super) fn stop_resizing(&mut self) {
        self.resize.on = false;
        if self.resize.settle.take().is_some() {
            self.fit();
        }
        self.changed();
    }

    /// A key while the keys size and place the panes, one of `[keys]`' `resize-…`: a border
    /// moved, the focused pane swapped with the pane there or the master, the panes made even.
    /// Pressed with Shift and not bound with it, a key does what it does without, a border four
    /// times as far. Any other key ends it, and the program does not hear it.
    pub(super) fn resize_key(&mut self, event: &Key) {
        use bindings::{Local, Place};
        use panes::Side;
        if event.keysym.is_modifier_key() {
            return;
        }
        if self.panes.all.len() < 2 || self.refused_narrow() {
            return self.stop_resizing();
        }
        let m = self.modifiers;
        let keys = &self.shared.config.keys;
        let bound = keys.local(Place::Resize, event.keysym, &m).map(|l| (l, 1.0));
        let unshifted = || keys.local(Place::Resize, event.keysym, &Modifiers { shift: false, ..m }).map(|l| (l, SHIFTED));
        match bound.or_else(|| m.shift.then(unshifted).flatten()) {
            Some((Local::ResizeLeft, times)) => self.resize_toward(Side::Left, times),
            Some((Local::ResizeRight, times)) => self.resize_toward(Side::Right, times),
            Some((Local::ResizeUp, times)) => self.resize_toward(Side::Top, times),
            Some((Local::ResizeDown, times)) => self.resize_toward(Side::Bottom, times),
            Some((Local::ResizeMoveLeft, _)) => self.move_pane(Side::Left),
            Some((Local::ResizeMoveRight, _)) => self.move_pane(Side::Right),
            Some((Local::ResizeMoveUp, _)) => self.move_pane(Side::Top),
            Some((Local::ResizeMoveDown, _)) => self.move_pane(Side::Bottom),
            Some((Local::ResizePromote, _)) => self.rearrange(|tree, focus, _, _| tree.promote(focus)),
            Some((Local::ResizeEqualize, _)) => self.rearrange(|tree, _, room, master| tree.equalize(room, master)),
            _ => {
                self.stop_resizing();
                self.resize.ended_by = Some(event.keysym);
            }
        }
    }

    /// The focused pane's border toward `side` moved that way: its right (else left) for the
    /// arrows across, its bottom (else top) for those down, `times` a step.
    fn resize_toward(&mut self, side: panes::Side, times: f32) {
        use panes::Side;
        let room = self.room();
        let (far, near, unit, step) = match side {
            Side::Left | Side::Right => (Side::Right, Side::Left, room.cell.0, STEP.0),
            Side::Top | Side::Bottom => (Side::Bottom, Side::Top, room.cell.1, STEP.1),
        };
        let border = self.panes.tree.border_beside(self.panes.focus, far, room).or_else(|| self.panes.tree.border_beside(self.panes.focus, near, room));
        let Some((node, after, at)) = border else { return };
        let toward = if matches!(side, Side::Left | Side::Top) { -1.0 } else { 1.0 };
        // Beside a folded pane, as many steps as open it: a step alone would open it never.
        let steps = if self.panes.all.keys().any(|id| self.panes.tree.is_shut(*id)) { 4 } else { 1 };
        let tree = self.tree_mut();
        if (1..=steps).any(|n| tree.move_border(&node, after, at + toward * n as f32 * times * step * unit, room)) {
            if !self.focus_open() {
                self.resized();
            }
            self.changed();
        }
    }

    /// `move-pane-*`: the focused pane and the one toward `side` (as the keys to focus choose
    /// it) swap places; nothing when there is none.
    pub(super) fn move_pane(&mut self, side: panes::Side) {
        if self.refused_narrow() {
            return;
        }
        if let Some(other) = self.tree_arranged().neighbour(self.panes.focus, side, &self.panes.recent) {
            self.rearrange(|tree, focus, _, _| tree.swap(focus, other));
        }
    }

    /// The panes' sizes changed: their sessions told at once, or a moment after the last key
    /// while the keys size them.
    pub(super) fn resized(&mut self) {
        if !self.resize.on {
            return self.fit();
        }
        self.holds += 1;
        self.resize.settle = Some(self.holds);
        self.shared.out.push(Effect::Hold { id: SETTLE, hold: self.holds, after: SETTLE_AFTER });
    }

    /// The hold after the last key of `resize-panes` came: the panes' sessions are told.
    pub(super) fn settled(&mut self, hold: u64) {
        if self.resize.settle == Some(hold) {
            self.resize.settle = None;
            self.fit();
        }
    }
}
