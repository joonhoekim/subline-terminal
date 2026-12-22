//! Fingers: taps, holds, throws, pinches and the magnifier, and the magnified page. A finger and a
//! pinch keep to the pane they began on.

use super::*;

/// A finger on the window: the pane it went down on, where it went down and is, whether it moved
/// past a tap, whether it has held long enough to select, and the hold it waits for.
pub(super) struct Finger {
    pub(super) id: i32,
    pub(super) pane: Option<PaneId>,
    /// A selector tap can focus a pane but must never scroll the program underneath.
    channel: Option<PaneId>,
    pub(super) start: (f64, f64),
    pub(super) last: (f64, f64),
    pub(super) moved: bool,
    pub(super) selecting: bool,
    pub(super) hold: Option<u64>,
    /// Magnified, the finger last went past the page's top or bottom into the history.
    pub(super) into_history: bool,
    /// Moving along sideways (long lines shown whole) rather than up and down, as it first
    /// went.
    pub(super) sideways: Option<bool>,
    /// Magnified, the finger last went past the page's side along the long lines.
    pub(super) into_along: bool,
}

impl Finger {
    pub(super) fn new(id: i32, pane: Option<PaneId>, at: (f64, f64), moved: bool, hold: Option<u64>) -> Self {
        Self { id, pane, channel: None, start: at, last: at, moved, selecting: false, hold, into_history: false, sideways: None, into_along: false }
    }
}

/// Two fingers magnifying a pane's view: the pane, where they are, and how far it was magnified,
/// its pan, and their middle and distance when they began.
pub(super) struct Pinch {
    pub(super) pane: PaneId,
    pub(super) ids: [i32; 2],
    pub(super) at: [(f64, f64); 2],
    pub(super) magnified: f32,
    pub(super) pan: (f32, f32),
    pub(super) middle: (f64, f64),
    pub(super) distance: f64,
}

/// The fingers on the window: one that taps, holds, scrolls or drags, or two that pinch, and when
/// the last tap was (a second soon after undoes the magnifying).
#[derive(Default)]
pub(super) struct Touch {
    pub(super) finger: Option<Finger>,
    pub(super) pinch: Option<Pinch>,
    pub(super) last_tap: Option<std::time::Instant>,
}

impl Touch {
    /// Pane `id` closed: the finger and the pinch that began on it are no more.
    pub(super) fn pane_closed(&mut self, id: PaneId) {
        self.pinch.take_if(|p| p.pane == id);
        self.finger.take_if(|f| f.pane == Some(id));
    }
}

impl View {
    /// Keeps the focused pane's magnified page over the whole pane.
    #[cfg(test)]
    pub(super) fn clamp_pan(&mut self) {
        let place = self.place();
        self.pane_mut().clamp_pan(&place);
    }

    /// How far the focused pane's magnified page can move, across and down, buffer pixels.
    #[cfg(test)]
    pub(super) fn pan_range(&self) -> [f64; 2] {
        self.pane().pan_range(&self.place())
    }

    /// The pane a finger keeps to: the one it went down on, else the focused one.
    fn finger_pane(&self, finger: &Finger) -> PaneId {
        finger.pane.filter(|p| self.panes.all.contains_key(p)).unwrap_or(self.panes.focus)
    }

    fn pinch_moved(&mut self) {
        let Some(p) = &self.touch.pinch else { return };
        let place = self.place_of(p.pane);
        let body = place.body;
        let (s, left, top) = (self.shared.scale, body.x as f64, body.y as f64);
        let middle = ((p.at[0].0 + p.at[1].0) / 2.0 * s - left, (p.at[0].1 + p.at[1].1) / 2.0 * s - top);
        let distance = ((p.at[0].0 - p.at[1].0).hypot(p.at[0].1 - p.at[1].1)).max(1.0);
        let z = (p.magnified as f64 * distance / p.distance).clamp(1.0, MAX_MAGNIFIED as f64);
        // The point of the page under the fingers' middle when they began stays under it.
        let page = ((p.middle.0 * s - left - p.pan.0 as f64) / p.magnified as f64, (p.middle.1 * s - top - p.pan.1 as f64) / p.magnified as f64);
        let Some(pane) = self.panes.all.get_mut(&p.pane) else { return };
        pane.magnified = z as f32;
        pane.pan = ((middle.0 - page.0 * z) as f32, (middle.1 - page.1 * z) as f32);
        pane.clamp_pan(&place);
        self.changed();
    }

    /// After a pinch of pane `id`: back to not magnified when nearly so, else the font at the magnified size for
    /// sharp glyphs.
    fn magnify_settled(&mut self, id: PaneId) {
        if let Some(pane) = self.panes.all.get_mut(&id) {
            pane.magnify_settled(&mut self.shared);
        }
    }

    /// Pane `id`'s view back to not magnified.
    pub(super) fn unmagnify(&mut self, id: PaneId) {
        if let Some(pane) = self.panes.all.get_mut(&id) {
            pane.magnified = 1.0;
        }
        self.magnify_settled(id);
    }

    /// A finger down at a surface point.
    pub fn touch_down(&mut self, id: i32, position: (f64, f64)) {
        self.used();
        if let Some(v) = &mut self.viewer {
            if v.finger.is_none() {
                v.finger = Some(id);
                self.viewer_pointer(position, Pointer::Press(Some(mouse::Button::Left)));
            }
            return;
        }
        let on_side = self.side_point(position).is_some() || self.touch.finger.as_ref().is_some_and(|f| self.side_point(f.start).is_some());
        if let Some(f) = &self.touch.finger {
            if self.touch.pinch.is_none() && self.page.is_none() && !on_side && f.channel.is_none() && self.meter_at(position).is_none() {
                let middle = ((f.last.0 + position.0) / 2.0, (f.last.1 + position.1) / 2.0);
                let pane = f.pane.or_else(|| self.pane_under(middle)).unwrap_or(self.panes.focus);
                self.begin_pinch(pane, [f.id, id], [f.last, position]);
                if matches!(self.pointer.grab, Some(Grab::Select(_))) {
                    self.pointer.grab = None;
                }
            }
            return;
        }
        if self.touch.pinch.is_some() {
            return;
        }
        let target = self.target_at(position);
        self.set_hover(self.pointer.hover, target);
        if self.finger_press(id, position) {
            return;
        }
        if let Some(Target::Channel(channel)) = target {
            let mut finger = Finger::new(id, None, position, false, None);
            finger.channel = Some(channel);
            self.touch.finger = Some(finger);
            return;
        }
        let pane = self.pane_under(position);
        let hold = (self.page.is_none() && (self.side_point(position).is_none() || self.side_session(position))).then(|| {
            self.holds += 1;
            self.shared.out.push(Effect::Hold { id, hold: self.holds, after: HOLD });
            self.holds
        });
        self.touch.finger = Some(Finger::new(id, pane, position, false, hold));
    }

    /// A finger rested where it went down: on a header it drags the pane, elsewhere it selects
    /// the word there, in the pane it is on.
    pub fn hold_elapsed(&mut self, id: i32, hold: u64) {
        if id == ACTIVITY {
            return self.refresh_activity(hold, self.activity_frame());
        }
        if id == SETTLE {
            return self.settled(hold);
        }
        if id == TIP {
            if self.pointer.tip == Some((hold, false)) {
                self.pointer.tip = Some((hold, true));
                self.changed();
            }
            return;
        }
        let Some(f) = self.touch.finger.as_ref().filter(|f| f.id == id && !f.moved && f.hold == Some(hold)) else { return };
        let (at, pane) = (f.start, f.pane);
        if self.side_point(at).is_some() {
            // Held on a session in the sidebar: its menu, and a running one is held to be
            // dragged among the others; else the finger does nothing more.
            let name = self.side_running_at(at);
            self.side_menu(at);
            match (name, &mut self.touch.finger) {
                (Some(name), Some(f)) => {
                    f.hold = None;
                    self.pointer.grab = Some(Grab::Session { name, from: at, by: By::Finger });
                }
                _ => self.touch.finger = None,
            }
            return;
        }
        if let Some(f) = &mut self.touch.finger {
            f.hold = None;
        }
        if self.header_held(at) || self.off_panes(at) {
            return;
        }
        if let Some(pane) = pane {
            self.focus_pane(pane);
        }
        if let Some(f) = &mut self.touch.finger {
            f.selecting = true;
        }
        self.select_from(at, selection::Unit::Word);
    }

    /// A finger up, at `time` (milliseconds, the input's own clock).
    pub fn touch_up(&mut self, id: i32, time: u32) {
        if let Some(v) = &mut self.viewer {
            if v.finger == Some(id) {
                v.finger = None;
                self.viewer_pointer((0., 0.), Pointer::Release(None));
            }
            return;
        }
        self.set_hover(self.pointer.hover, None);
        if let Some(pinch) = self.touch.pinch.take_if(|p| p.ids.contains(&id)) {
            return self.magnify_settled(pinch.pane);
        }
        if let Some(press) = self.pointer.menu_press.take() {
            return self.menu_do(press);
        }
        let Some(finger) = self.touch.finger.take_if(|f| f.id == id) else { return };
        if self.let_go() {
            return;
        }
        if let Some(channel) = finger.channel {
            if !finger.moved && self.target_at(finger.start) == Some(Target::Channel(channel)) {
                self.finger_tap(finger.start, channel);
            }
            return;
        }
        // A header is held to drag its pane, not to scroll.
        if finger.moved && finger.id != DRAG && self.header_at(finger.start).is_some() {
            return;
        }
        let on = self.finger_pane(&finger);
        let (t, magnified) = (time as f64 / 1000.0, self.panes.all[&on].magnified != 1.0);
        if finger.selecting {
            // Let go: the menu, with the link when it was held on one and not moved.
            let link = self.link_at(self.panes.focus, finger.start).filter(|_| !finger.moved);
            self.selected();
            self.show_menu(if finger.moved { finger.last } else { finger.start }, link);
        } else if finger.moved && (self.page.is_some() || self.side_point(finger.start).is_some()) {
            self.changed();
        } else if finger.moved && magnified {
            let now = std::time::Instant::now();
            let pane = self.panes.all.get_mut(&on).expect("held above");
            pane.panner.iter_mut().for_each(|p| p.release(t, now));
            if finger.into_history {
                // The slide goes on in the history, the page held at its edge.
                pane.panner[1].reset();
                pane.panner[1].px = -pane.pan.1 as f64;
            }
            if finger.into_along {
                pane.panner[0].reset();
                pane.panner[0].px = -pane.pan.0 as f64;
            }
            pane.history.motion.release(t, now);
            pane.hscroll.release(t, now);
            self.changed();
        } else if finger.moved && finger.sideways == Some(true) {
            self.panes.all.get_mut(&on).expect("held above").hscroll.release(t, std::time::Instant::now());
            self.changed();
        } else if finger.moved {
            self.panes.all.get_mut(&on).expect("held above").history.motion.release(t, std::time::Instant::now());
            self.changed();
        } else {
            self.finger_tap(finger.start, on);
        }
    }

    /// A finger moved to a surface point, at `time` (milliseconds).
    pub fn touch_motion(&mut self, id: i32, time: u32, position: (f64, f64)) {
        self.used();
        if let Some(v) = &self.viewer {
            if v.finger == Some(id) {
                self.viewer_pointer(position, Pointer::Motion);
            }
            return;
        }
        if let Some(p) = &mut self.touch.pinch {
            if let Some(i) = p.ids.iter().position(|&f| f == id) {
                p.at[i] = position;
                self.pinch_moved();
            }
            return;
        }
        if self.touch.finger.as_ref().is_some_and(|f| f.id == id) {
            match self.pointer.grab {
                Some(Grab::Edge) => return self.edge_drag_to(position),
                Some(Grab::Bar(..)) => return self.bar_drag_to(position.1),
                Some(Grab::Along(..)) => return self.along_drag_to(position.0),
                Some(Grab::Border { .. }) => return self.border_drag_to(position),
                Some(Grab::Dock { .. }) => return self.dock_drag_to(position),
                Some(Grab::Session { .. } | Grab::Reorder { .. }) => return self.reorder_drag_to(position),
                Some(Grab::ColorBar(bar)) => return self.color_bar_drag_to(bar, position.0),
                _ => {}
            }
        }
        if self.pointer.pressed.is_some() && self.target_at(position) != self.pointer.pressed {
            self.set_hover(self.pointer.hover, None);
        }
        let Some(f) = self.touch.finger.as_mut().filter(|f| f.id == id) else { return };
        if f.selecting {
            if (position.0 - f.start.0).hypot(position.1 - f.start.1) > TAP_SLOP {
                f.moved = true;
            }
            f.last = position;
            self.select_to(position);
            return;
        }
        if !f.moved && ((position.0 - f.start.0).powi(2) + (position.1 - f.start.1).powi(2)).sqrt() > TAP_SLOP {
            f.moved = true;
            f.hold = None;
        }
        let Some(f) = self.touch.finger.as_ref() else { return };
        if f.channel.is_some() {
            return;
        }
        // The sessions and a page over the window turn with the finger, a row for a row.
        if self.page.is_some() || self.side_point(f.start).is_some() {
            let row = self.shared.fonts.cell_height as f64 / self.shared.scale;
            let Some(f) = self.touch.finger.as_mut().filter(|f| f.moved) else { return };
            let pixels = f.last.1 - position.1;
            f.last = position;
            match &mut self.page {
                Some(page) => page.scroll(pixels / row),
                None => self.scroll_sidebar(pixels, 0),
            }
            return self.changed();
        }
        // A header is held to drag its pane, not to scroll, but a trackpad's two fingers scroll
        // as the wheel does.
        if f.id != DRAG && self.header_at(f.start).is_some() {
            return;
        }
        let on = self.finger_pane(f);
        let hmax = self.max_hscroll_of(on);
        let workbench = self.slc_pane(on) && self.panes.all[&on].screen.as_ref().is_some_and(|s| s.modes.mouse);
        let Some(f) = self.touch.finger.as_mut().filter(|f| f.moved) else { return };
        let (dx, dy) = (position.0 - f.last.0, position.1 - f.last.1);
        f.last = position;
        if self.panes.all[&on].magnified != 1.0 {
            return self.pan_drag(on, (dx, dy), time);
        }
        let sideways = *f.sideways.get_or_insert_with(|| (hmax > 0.0 || workbench) && (position.0 - f.start.0).abs() > (position.1 - f.start.1).abs());
        if workbench && (sideways || self.modifiers.shift) {
            // The trackpad sends deltas, so target the pane under the pointer at the start.
            let start = f.start;
            let lines = self.wheel_lines(if sideways { -dx } else { -dy }, 0);
            self.slc_horizontal_wheel(on, start, lines);
            return;
        }
        let (s, t) = (self.shared.scale, time as f64 / 1000.0);
        if sideways {
            // Along the long lines, as the finger first went: following it, sliding on.
            let pane = self.panes.all.get_mut(&on).expect("held above");
            pane.follow_cursor = Follow::No;
            pane.hscroll.drag(-dx * s, hmax, t);
            self.changed();
            return;
        }
        if self.panes.all[&on].screen.as_ref().is_some_and(|s| s.modes.alt_screen || s.modes.mouse) {
            self.scroll(on, -dy / (self.shared.fonts.cell_height as f64 / s), position);
            return;
        }
        let line = self.shared.fonts.cell_height as f64 / s;
        let dy = -self.scroll_inline(on, -dy / line) * line;
        if dy.abs() < f64::EPSILON {
            return;
        }
        let place = self.place_of(on);
        let (pane, shared) = (self.panes.all.get_mut(&on).expect("held above"), &mut self.shared);
        pane.history.motion.drag(dy * s, pane.max_scroll(shared), t);
        pane.follow_scroll(shared, &place);
        shared.changed();
    }

    /// Magnified, a finger moves pane `id`'s page about, as it scrolls: past the sides it gives,
    /// and let go it slides on. Past the top or bottom the history goes on scrolling, when there
    /// is one; past a side, along the long lines.
    fn pan_drag(&mut self, id: PaneId, (dx, dy): (f64, f64), time: u32) {
        let place = self.place_of(id);
        let (s, t, hmax) = (self.shared.scale, time as f64 / 1000.0, self.max_hscroll_of(id));
        let Some(pane) = self.panes.all.get_mut(&id) else { return };
        let (range, shared) = (pane.pan_range(&place), &mut self.shared);
        let pan = [pane.pan.0 as f64, pane.pan.1 as f64];
        let history = pane.screen.as_ref().is_some_and(|s| !s.modes.alt_screen && !s.modes.mouse);
        for (i, d) in [dx, dy].into_iter().enumerate() {
            pane.panner[i].px = -pan[i];
            let mut by = -d * s;
            if i == 0 && hmax > 0.0 {
                let past;
                (by, past) = past_edge(pan[0], by, range[0]);
                if let Some(f) = &mut self.touch.finger {
                    f.into_along = past != 0.0;
                }
                if past != 0.0 {
                    pane.follow_cursor = Follow::No;
                    pane.hscroll.drag(past, hmax, t);
                }
            }
            if i == 1 && history {
                let past;
                (by, past) = past_edge(pan[1], by, range[1]);
                if let Some(f) = &mut self.touch.finger {
                    f.into_history = past != 0.0;
                }
                if past != 0.0 {
                    let max = pane.max_scroll(shared);
                    pane.history.motion.drag(-past, max, t);
                }
            }
            pane.panner[i].drag(by, range[i], t);
        }
        pane.pan = (-pane.panner[0].px as f32, -pane.panner[1].px as f32);
        if history {
            pane.follow_scroll(shared, &place);
        }
        shared.changed();
    }

    /// The touches taken by the compositor: what a finger held is let go, a pane dragged put
    /// back.
    pub fn touch_cancel(&mut self) {
        if let Some(v) = &mut self.viewer {
            v.finger = None;
            v.pinch = None;
            self.viewer_pointer((0., 0.), Pointer::Release(None));
        }
        if self.touch.finger.take().is_some() {
            match self.pointer.grab {
                Some(Grab::Border { .. }) => self.border_done(),
                Some(Grab::ColorBar(_)) => self.pointer.grab = None,
                Some(Grab::Dock { .. }) => self.dock_cancel(),
                Some(Grab::Session { .. } | Grab::Reorder { .. }) => self.reorder_cancel(),
                _ => {}
            }
        }
        self.set_hover(self.pointer.hover, None);
        if let Some(pinch) = self.touch.pinch.take() {
            self.magnify_settled(pinch.pane);
        }
    }

    /// Two fingers on a trackpad began to move the page from a surface point: as one finger on
    /// the screen would, sliding on by the terminal's own physics when they lift; over the
    /// sessions or a page they turn them. While two fingers magnify they move nothing, now and
    /// until they begin again: a gesture does one thing.
    pub fn pan_begin(&mut self, at: (f64, f64)) {
        if self.viewer.is_some() {
            return;
        }
        if self.page.is_none() && self.side_point(at).is_none() && self.meter_at(at).is_some() {
            return;
        }
        if self.touch.pinch.is_none() {
            self.touch.finger = Some(Finger::new(DRAG, self.pane_under(at), at, true, None));
        }
    }

    /// The fingers went `by` logical pixels, right and down, at `time` (milliseconds): the page
    /// goes with them.
    pub fn pan_by(&mut self, by: (f64, f64), time: u32) {
        self.used();
        if self.viewer.is_some() {
            return self.viewer_pan(((by.0 * self.shared.scale) as f32, (by.1 * self.shared.scale) as f32));
        }
        let Some(from) = self.touch.finger.as_ref().filter(|f| f.id == DRAG).map(|f| f.last) else { return };
        if by == (0.0, 0.0) {
            return;
        }
        let to = (from.0 + by.0, from.1 + by.1);
        self.touch_motion(DRAG, time, to);
        if let Some(f) = self.touch.finger.as_mut().filter(|f| f.id == DRAG) {
            f.last = to;
        }
    }

    /// The fingers lifted, at `time` (milliseconds): the page slides on.
    pub fn pan_end(&mut self, time: u32) {
        if self.touch.finger.as_ref().is_some_and(|f| f.id == DRAG) {
            self.touch_up(DRAG, time);
        }
    }

    /// A trackpad's pinch began around a surface point: as two fingers would, either side of it,
    /// on the pane under it.
    pub fn magnify_begin(&mut self, at: (f64, f64)) {
        if let Some(v) = &mut self.viewer {
            v.pinch = Some(at);
            return;
        }
        if self.page.is_some() || self.side_point(at).is_some() || self.meter_at(at).is_some() {
            return;
        }
        let half = MAGNIFY_SPAN / 2.0;
        let pane = self.pane_under(at).unwrap_or(self.panes.focus);
        self.begin_pinch(pane, [-1, -2], [(at.0 - half, at.1), (at.0 + half, at.1)]);
    }

    /// Two fingers at `at` begin to magnify pane `id`: what one finger did stops, a border it held
    /// staying where it was dragged and a pane it dragged put back.
    fn begin_pinch(&mut self, id: PaneId, ids: [i32; 2], at: [(f64, f64); 2]) {
        let [a, b] = at;
        match self.pointer.grab {
            Some(Grab::Bar(..)) => self.pointer.grab = None,
            Some(Grab::Border { .. }) => self.border_done(),
            Some(Grab::Dock { .. }) => self.dock_cancel(),
            Some(Grab::Session { .. } | Grab::Reorder { .. }) => self.reorder_cancel(),
            _ => {}
        }
        self.touch.finger = None;
        let Some(pane) = self.panes.all.get_mut(&id) else { return };
        pane.sharp = false;
        pane.panner.iter_mut().for_each(scroll::Scroller::reset);
        let (magnified, pan) = (pane.magnified, pane.pan);
        let (middle, distance) = (((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0), (a.0 - b.0).hypot(a.1 - b.1).max(1.0));
        self.touch.pinch = Some(Pinch { pane: id, ids, at, magnified, pan, middle, distance });
    }

    /// The pinch went on: `by` more of the size (0.1 is a tenth bigger), about where it began.
    pub fn magnify(&mut self, by: f64) {
        self.used();
        if let Some(v) = &self.viewer {
            return self.viewer_zoom((1. + by) as f32, v.pinch);
        }
        let Some(p) = &mut self.touch.pinch else { return };
        let half = ((p.at[1].0 - p.at[0].0) * (1.0 + by)).max(1.0) / 2.0;
        p.at = [(p.middle.0 - half, p.middle.1), (p.middle.0 + half, p.middle.1)];
        self.pinch_moved();
    }

    pub fn magnify_end(&mut self) {
        if let Some(v) = &mut self.viewer {
            v.pinch = None;
            return;
        }
        if let Some(pinch) = self.touch.pinch.take() {
            self.magnify_settled(pinch.pane);
        }
    }

    /// A trackpad's double tap with two fingers: the magnified view under the pointer back to its
    /// size.
    pub fn smart_magnify(&mut self) {
        if self.viewer.is_some() {
            return self.viewer_key(Keysym::_0);
        }
        let id = self.pane_under(self.pointer.at).unwrap_or(self.panes.focus);
        if self.panes.all[&id].magnified != 1.0 {
            self.unmagnify(id);
        }
    }

    /// Whether something moves by itself, wanting frames (`animate`) until it stops.
    pub fn moving(&self) -> bool {
        self.focus_transition.is_some() || self.panes.all.values().any(Pane::moving) || self.flows.moving()
    }
}

/// A drag `by` of the page panned to `pan` (0 to `range` along, negated): what the page takes,
/// and what goes past its edge.
fn past_edge(pan: f64, by: f64, range: f64) -> (f64, f64) {
    let to = (-pan + by).clamp(0.0, range);
    (to + pan, -pan + by - to)
}
