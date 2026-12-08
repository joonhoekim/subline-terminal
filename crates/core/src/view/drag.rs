//! The panes' borders dragged, their headers pressed, and a pane dragged by its header to dock
//! elsewhere.

use std::time::Instant;

use super::*;

/// Logical pixels either side of a border's line that take it: the pointer's, and a finger's.
const BORDER_REACH: f64 = 4.0;
const BORDER_REACH_FINGER: f64 = 12.0;
/// Logical pixels the pointer moves a header before it drags the pane.
const DOCK_AFTER: f64 = 4.0;
/// Logical pixels in from the terminal area's side that dock a pane along all of it: the
/// pointer's, and a finger's.
const EDGE_BAND: f64 = 12.0;
const EDGE_BAND_FINGER: f64 = 24.0;
/// Two presses on a border this close together make it even; on a header, show its pane alone.
const DOUBLE_PRESS: Duration = Duration::from_millis(400);

/// A pane's header at a point: the pane, and whether the point is on its close button.
pub(super) struct Header {
    pub(super) pane: PaneId,
    pub(super) close: bool,
}

/// The close button at the right end of a header.
pub(super) fn close_button(header: Rect) -> Rect {
    Rect { x: header.right() - header.h, w: header.h, ..header }
}

impl View {
    /// Whether the panes are there to be pressed on: more than one, nothing over them.
    fn panes_pressable(&self) -> bool {
        self.panes.all.len() > 1 && self.page.is_none()
    }

    /// The point in buffer pixels.
    fn buffer_point(&self, (x, y): (f64, f64)) -> (f32, f32) {
        let s = self.shared.scale;
        ((x * s) as f32, (y * s) as f32)
    }

    /// The border a press at a surface point takes, a finger's from further.
    pub(super) fn border_at(&self, at: (f64, f64), by: By) -> Option<panes::Border> {
        // A header is pressed as one, though a border's reach lies over its end.
        if !self.panes_pressable() || self.side_cell(at).is_some() || self.header_at(at).is_some() {
            return None;
        }
        let reach = by.of(BORDER_REACH, BORDER_REACH_FINGER) * self.shared.scale;
        self.arranged().border_at(self.buffer_point(at), reach as f32).cloned()
    }

    /// A press on a border: it is held to drag, or, pressed twice, its split's children made
    /// even. False when there is none there.
    pub(super) fn border_press(&mut self, at: (f64, f64), by: By) -> bool {
        let Some(border) = self.border_at(at, by) else { return false };
        self.keys_away();
        let now = Instant::now();
        let twice = self
            .pointer
            .border_pressed
            .take()
            .is_some_and(|(then, node, after)| now.duration_since(then) < DOUBLE_PRESS && node == border.node && after == border.after);
        if twice {
            let node = border.node;
            self.rearrange(|tree, _, room, master| tree.equalize_node(&node, room, master));
            return true;
        }
        let (x, y) = self.buffer_point(at);
        let line = border.line;
        let offset = if line.h > line.w { x - line.x } else { y - line.y };
        self.pointer.border_pressed = Some((now, border.node.clone(), border.after));
        self.pointer.grab = Some(Grab::Border { node: border.node, after: border.after, offset });
        true
    }

    /// The border held follows the point; the panes are drawn at their new sizes, and their
    /// sessions told them when it is let go. A border moved was not pressed for a double press.
    pub(super) fn border_drag_to(&mut self, at: (f64, f64)) {
        let Some(Grab::Border { node, after, offset }) = &self.pointer.grab else { return };
        let Some(panes::Node::Split { dir, .. }) = self.panes.tree.root().at(node) else { return };
        let (x, y) = self.buffer_point(at);
        let to = if *dir == panes::Dir::Row { x } else { y } - offset;
        let (node, after, room) = (node.clone(), *after, self.room());
        if self.panes.tree.move_border(&node, after, to, room) {
            self.pointer.border_pressed = None;
            self.changed();
        }
    }

    /// The border let go: the panes whose grids changed are resized.
    pub(super) fn border_done(&mut self) {
        self.pointer.grab = None;
        self.fit();
        self.changed();
    }

    /// The header at a surface point, and whether it is on its close button.
    pub(super) fn header_at(&self, at: (f64, f64)) -> Option<Header> {
        if !self.panes_pressable() || self.side_cell(at).is_some() {
            return None;
        }
        let (x, y) = self.buffer_point(at);
        let inside = |r: Rect| x >= r.x && x < r.right() && y >= r.y && y < r.bottom();
        self.arranged().tiles.into_iter().find_map(|(pane, tile)| {
            let header = tile.header.filter(|h| inside(*h))?;
            Some(Header { pane, close: inside(close_button(header)) })
        })
    }

    /// A press on a header: its button closes the pane; elsewhere the pane takes the keys, and
    /// the left button holds the pane, to be dragged, or pressed twice shows it alone. Its
    /// program hears nothing of it. False when there is no header there.
    pub(super) fn header_press(&mut self, at: (f64, f64), left: bool) -> bool {
        let Some(Header { pane, close }) = self.header_at(at) else { return false };
        if close {
            if left {
                self.close_said(pane);
            }
            return true;
        }
        self.focus_pane(pane);
        if left && !self.header_twice(pane) {
            self.pointer.grab = Some(Grab::Header(pane, at));
        }
        true
    }

    /// A finger let go on a header without moving: its button closes the pane, elsewhere the
    /// pane takes the keys, and tapped twice shows alone. False when it is not on one.
    pub(super) fn header_tap(&mut self, at: (f64, f64)) -> bool {
        let Some(Header { pane, close }) = self.header_at(at) else { return false };
        if close {
            self.close_said(pane);
        } else {
            self.focus_pane(pane);
            self.header_twice(pane);
        }
        true
    }

    /// Pane `pane`'s header pressed: the second press soon after shows the pane alone, and is
    /// true.
    fn header_twice(&mut self, pane: PaneId) -> bool {
        let now = Instant::now();
        let twice = self.pointer.header_pressed.take().is_some_and(|(then, p)| p == pane && now.duration_since(then) < DOUBLE_PRESS);
        if twice {
            self.toggle_zoom();
        } else {
            self.pointer.header_pressed = Some((now, pane));
        }
        twice
    }

    /// A finger held on a header: the pane is dragged from there. False when it is not on one.
    pub(super) fn header_held(&mut self, at: (f64, f64)) -> bool {
        match self.header_at(at) {
            Some(Header { pane, close: false }) => {
                self.focus_pane(pane);
                self.keys_away();
                self.pointer.grab = Some(Grab::Dock { pane, at, by: By::Finger });
                self.changed();
                true
            }
            Some(Header { close: true, .. }) => true,
            None => false,
        }
    }

    /// The header held or the pane dragged follows the point: once it has moved far enough, the
    /// pane is dragged and where it would dock shown.
    pub(super) fn dock_drag_to(&mut self, at: (f64, f64)) {
        match self.pointer.grab {
            Some(Grab::Header(pane, from)) if (at.0 - from.0).hypot(at.1 - from.1) >= DOCK_AFTER => {
                self.keys_away();
                self.pointer.grab = Some(Grab::Dock { pane, at, by: By::Pointer });
                self.changed();
            }
            Some(Grab::Dock { pane, by, .. }) => {
                self.pointer.grab = Some(Grab::Dock { pane, at, by });
                self.changed();
            }
            _ => {}
        }
    }

    /// Where the pane dragged would dock if it were let go now.
    pub(super) fn dock_zone(&self) -> Option<panes::Zone<PaneId>> {
        let Some(Grab::Dock { pane, at, by }) = self.pointer.grab else { return None };
        if self.side_cell(at).is_some() {
            return None;
        }
        let band = by.of(EDGE_BAND, EDGE_BAND_FINGER) * self.shared.scale;
        self.panes.tree.drop_zone(pane, self.buffer_point(at), band as f32, self.room())
    }

    /// The pane dragged let go: docked where it is over, its session, connection and the keys
    /// as they were, the panes whose grids changed resized. Where it cannot keep every pane big
    /// enough, the window's line says so; elsewhere nothing changes.
    pub(super) fn dock_done(&mut self) {
        let zone = self.dock_zone();
        let held = self.pointer.grab.take();
        self.changed();
        let (Some(Grab::Dock { pane, .. }), Some(zone)) = (held, zone) else { return };
        self.rearrange(|tree, _, room, _| tree.dock(pane, zone.dock, room));
    }

    /// What is held by its place among the panes or the sessions let go, as a new press or the
    /// window losing the pointer ends it: a border stays where it was dragged, a pane or a
    /// session dragged goes back.
    pub(super) fn end_layout_grab(&mut self) {
        match self.pointer.grab {
            Some(Grab::Border { .. }) => self.border_done(),
            Some(Grab::Header(..) | Grab::Dock { .. }) => self.dock_cancel(),
            Some(Grab::Session { .. } | Grab::Reorder) => self.reorder_cancel(),
            _ => {}
        }
    }

    /// The pane dragged put back where it was.
    pub(super) fn dock_cancel(&mut self) {
        self.pointer.grab = None;
        self.changed();
    }

    /// Where the pane dragged would dock, over the panes.
    pub(super) fn dock_label(&self) -> Option<Label> {
        let rect = self.dock_zone()?.place.ok()?;
        let p = &self.shared.palette;
        Some(Label { text: String::new(), rect, bg: p.cursor, fg: p.cursor, bold: false, alpha: 0.3 })
    }
}
