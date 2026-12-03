//! Fingers: taps, holds, throws, pinches and the magnifier, and the zoomed page.

use super::*;

impl View {
    /// Keeps the focused pane's zoomed page over the whole pane.
    pub(super) fn clamp_pan(&mut self) {
        let place = self.place();
        self.pane_mut().clamp_pan(&place);
    }

    /// How far the focused pane's zoomed page can move, across and down, buffer pixels.
    pub(super) fn pan_range(&self) -> [f64; 2] {
        self.pane().pan_range(&self.place())
    }

    fn pinch_moved(&mut self) {
        let Some(p) = &self.pinch else { return };
        let body = self.place().body;
        let (s, left, top) = (self.shared.scale, body.x as f64, body.y as f64);
        let middle = ((p.at[0].0 + p.at[1].0) / 2.0 * s - left, (p.at[0].1 + p.at[1].1) / 2.0 * s - top);
        let distance = ((p.at[0].0 - p.at[1].0).hypot(p.at[0].1 - p.at[1].1)).max(1.0);
        let z = (p.zoom as f64 * distance / p.distance).clamp(1.0, MAX_ZOOM as f64);
        // The point of the page under the fingers' middle when they began stays under it.
        let page = ((p.middle.0 * s - left - p.pan.0 as f64) / p.zoom as f64, (p.middle.1 * s - top - p.pan.1 as f64) / p.zoom as f64);
        let pane = self.pane_mut();
        pane.zoom = z as f32;
        pane.pan = ((middle.0 - page.0 * z) as f32, (middle.1 - page.1 * z) as f32);
        self.clamp_pan();
        self.changed();
    }

    /// After a pinch: back to none when nearly none, else the font at the zoom for sharp glyphs.
    fn zoom_settled(&mut self) {
        let (pane, shared) = self.parts();
        pane.zoom_settled(shared);
    }

    /// The focused pane's zoom back to none.
    fn unzoom(&mut self) {
        self.pane_mut().zoom = 1.0;
        self.zoom_settled();
    }

    /// A finger down at a surface point.
    pub fn touch_down(&mut self, id: i32, position: (f64, f64)) {
        let on_side = self.side_cell(position).is_some() || self.finger.as_ref().is_some_and(|f| self.side_cell(f.start).is_some());
        if let Some(f) = &self.finger {
            if self.pinch.is_none() && self.picker.is_none() && !on_side {
                self.begin_pinch([f.id, id], [f.last, position]);
                if matches!(self.grab, Some(Grab::Select(_))) {
                    self.grab = None;
                }
            }
            return;
        }
        if self.pinch.is_some() {
            return;
        }
        let target = self.target_at(position);
        self.set_hover(self.hover, target);
        if self.menu.is_some() {
            self.menu_press = Some(self.menu_item_at(position));
            return;
        }
        if self.bar_press(position) {
            return;
        }
        if self.commands.is_some() {
            return self.palette_press(position);
        }
        if self.pane().history.is_some() {
            return self.history_press(position);
        }
        if (self.picker.is_none() && self.edge_press(position, 1))
            || (self.badge_at(position).is_none() && (self.bar_grab(position) || self.along_grab(position)))
        {
            self.finger = Some(Finger::new(id, position, true, None));
            return;
        }
        let hold = (self.picker.is_none() && (self.side_cell(position).is_none() || self.side_session(position))).then(|| {
            self.holds += 1;
            self.shared.out.push(Effect::Hold { id, hold: self.holds, after: HOLD });
            self.holds
        });
        self.finger = Some(Finger::new(id, position, false, hold));
    }

    /// A finger rested where it went down: it selects the word there.
    pub fn hold_elapsed(&mut self, id: i32, hold: u64) {
        if id == TIP {
            if self.tip == Some((hold, false)) {
                self.tip = Some((hold, true));
                self.changed();
            }
            return;
        }
        if let Some(at) = self.finger.as_ref().filter(|f| f.id == id && !f.moved && f.hold == Some(hold) && self.side_cell(f.start).is_some()).map(|f| f.start)
        {
            // Held on a session in the sidebar: its menu, and the finger does nothing more.
            self.finger = None;
            self.side_menu(at);
            return;
        }
        if let Some(f) = self.finger.as_mut().filter(|f| f.id == id && !f.moved && f.hold == Some(hold)) {
            f.selecting = true;
            f.hold = None;
            let at = f.start;
            self.select_from(at, selection::Unit::Word);
        }
    }

    /// A finger up, at `time` (milliseconds, the input's own clock).
    pub fn touch_up(&mut self, id: i32, time: u32) {
        self.set_hover(self.hover, None);
        if self.pinch.as_ref().is_some_and(|p| p.ids.contains(&id)) {
            self.pinch = None;
            self.zoom_settled();
            return;
        }
        if let Some(press) = self.menu_press.take() {
            return self.menu_do(press);
        }
        let Some(finger) = self.finger.take_if(|f| f.id == id) else { return };
        match self.grab {
            Some(Grab::Edge) => return self.edge_done(),
            Some(Grab::Bar(..) | Grab::Along(..)) => {
                self.grab = None;
                return self.changed();
            }
            _ => {}
        }
        let (t, zoomed) = (time as f64 / 1000.0, self.pane().zoom != 1.0);
        if finger.selecting {
            // Let go: the menu, with the link when it was held on one and not moved.
            let link = self.link_at(finger.start).filter(|_| !finger.moved);
            self.selected();
            self.show_menu(if finger.moved { finger.last } else { finger.start }, link);
        } else if finger.moved && (self.picker.is_some() || self.side_cell(finger.start).is_some()) {
            self.changed();
        } else if finger.moved && zoomed {
            let now = std::time::Instant::now();
            let pane = self.pane_mut();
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
            pane.scroller.release(t, now);
            pane.hscroll.release(t, now);
            self.changed();
        } else if finger.moved && finger.sideways == Some(true) {
            self.pane_mut().hscroll.release(t, std::time::Instant::now());
            self.changed();
        } else if finger.moved {
            self.pane_mut().scroller.release(t, std::time::Instant::now());
            self.changed();
        } else {
            if self.pane_mut().selection.take().is_some() {
                self.changed();
            }
            let now = std::time::Instant::now();
            if zoomed && self.last_tap.is_some_and(|t| now.duration_since(t).as_millis() < 350) {
                self.unzoom();
                self.last_tap = None;
                return;
            }
            self.last_tap = Some(now);
            // A tap on another pane only gives it the keys.
            if let Some(id) =
                self.pane_at(finger.start).filter(|id| *id != self.focus && self.picker.is_none() && !self.side_focus && self.side_cell(finger.start).is_none())
            {
                return self.focus_pane(id);
            }
            if self.picker.is_none()
                && self.side_cell(finger.start).is_none()
                && self.badge_at(finger.start).is_none()
                && self.pane().screen.as_ref().is_some_and(|s| s.modes.mouse)
                && self.report(self.focus, mouse::Button::Left, mouse::Event::Press, finger.start)
            {
                self.report(self.focus, mouse::Button::Left, mouse::Event::Release, finger.start);
                return;
            }
            self.tap(finger.start);
        }
    }

    /// A finger moved to a surface point, at `time` (milliseconds).
    pub fn touch_motion(&mut self, id: i32, time: u32, position: (f64, f64)) {
        if let Some(p) = &mut self.pinch {
            if let Some(i) = p.ids.iter().position(|&f| f == id) {
                p.at[i] = position;
                self.pinch_moved();
            }
            return;
        }
        if self.finger.as_ref().is_some_and(|f| f.id == id) {
            match self.grab {
                Some(Grab::Edge) => return self.edge_drag_to(position),
                Some(Grab::Bar(..)) => return self.bar_drag_to(position.1),
                Some(Grab::Along(..)) => return self.along_drag_to(position.0),
                _ => {}
            }
        }
        if self.pressed.is_some() && self.target_at(position) != self.pressed {
            self.set_hover(self.hover, None);
        }
        let Some(f) = self.finger.as_mut().filter(|f| f.id == id) else { return };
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
        let hmax = self.max_hscroll();
        if self.finger.as_ref().is_some_and(|f| self.side_cell(f.start).is_some()) {
            return;
        }
        let Some(f) = self.finger.as_mut().filter(|f| f.moved) else { return };
        let (dx, dy) = (position.0 - f.last.0, position.1 - f.last.1);
        f.last = position;
        if self.picker.is_some() {
            return;
        }
        if self.panes[&self.focus].zoom != 1.0 {
            return self.pan_drag((dx, dy), time);
        }
        let sideways = *f.sideways.get_or_insert_with(|| hmax > 0.0 && (position.0 - f.start.0).abs() > (position.1 - f.start.1).abs());
        let (s, t) = (self.shared.scale, time as f64 / 1000.0);
        if sideways {
            // Along the long lines, as the finger first went: following it, sliding on.
            self.pane_mut().hscroll.drag(-dx * s, hmax, t);
            self.changed();
            return;
        }
        if self.pane().screen.as_ref().is_some_and(|s| s.modes.alt_screen || s.modes.mouse) {
            self.scroll(-dy / (self.shared.fonts.cell_height as f64 / s), position);
            return;
        }
        // Pulling the page down shows what was above, as on paper.
        let place = self.place();
        let (pane, shared) = self.parts();
        pane.scroller.drag(dy * s, pane.max_scroll(shared), t);
        pane.follow_scroll(shared, &place);
        shared.changed();
    }

    /// Zoomed in, a finger moves the page about, as it scrolls: past the sides it gives, and
    /// let go it slides on. Past the top or bottom the history goes on scrolling, when there is
    /// one; past a side, along the long lines.
    fn pan_drag(&mut self, (dx, dy): (f64, f64), time: u32) {
        let (s, t, range, hmax, place) = (self.shared.scale, time as f64 / 1000.0, self.pan_range(), self.max_hscroll(), self.place());
        let (pane, shared) = (self.panes.get_mut(&self.focus).expect("the focused pane is the window's"), &mut self.shared);
        let pan = [pane.pan.0 as f64, pane.pan.1 as f64];
        let history = pane.screen.as_ref().is_some_and(|s| !s.modes.alt_screen && !s.modes.mouse);
        for (i, d) in [dx, dy].into_iter().enumerate() {
            pane.panner[i].px = -pan[i];
            let mut by = -d * s;
            if i == 0 && hmax > 0.0 {
                let past;
                (by, past) = past_edge(pan[0], by, range[0]);
                if let Some(f) = &mut self.finger {
                    f.into_along = past != 0.0;
                }
                if past != 0.0 {
                    pane.hscroll.drag(past, hmax, t);
                }
            }
            if i == 1 && history {
                let past;
                (by, past) = past_edge(pan[1], by, range[1]);
                if let Some(f) = &mut self.finger {
                    f.into_history = past != 0.0;
                }
                if past != 0.0 {
                    let max = pane.max_scroll(shared);
                    pane.scroller.drag(-past, max, t);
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

    /// The touches taken by the compositor.
    pub fn touch_cancel(&mut self) {
        self.finger = None;
        self.set_hover(self.hover, None);
        if self.pinch.take().is_some() {
            self.zoom_settled();
        }
    }

    /// Two fingers on a trackpad began to move the page from a surface point: as one finger on
    /// the screen would, sliding on by the terminal's own physics when let go (`touch_motion` and
    /// `touch_up` with `DRAG`). False when the picker is up: the wheel's way then.
    pub fn drag_begin(&mut self, at: (f64, f64)) -> bool {
        if self.picker.is_some() || self.pinch.is_some() || self.side_cell(at).is_some() {
            return false;
        }
        self.finger = Some(Finger::new(DRAG, at, true, None));
        true
    }

    /// A trackpad's pinch began around a surface point: as two fingers would, either side of it.
    pub fn magnify_begin(&mut self, at: (f64, f64)) {
        if self.picker.is_some() || self.side_cell(at).is_some() {
            return;
        }
        let half = MAGNIFY_SPAN / 2.0;
        self.begin_pinch([-1, -2], [(at.0 - half, at.1), (at.0 + half, at.1)]);
    }

    /// Two fingers at `at` begin to zoom: what one finger did stops.
    fn begin_pinch(&mut self, ids: [i32; 2], at: [(f64, f64); 2]) {
        let [a, b] = at;
        if matches!(self.grab, Some(Grab::Bar(..))) {
            self.grab = None;
        }
        self.finger = None;
        let pane = self.pane_mut();
        pane.sharp = false;
        pane.panner.iter_mut().for_each(scroll::Scroller::reset);
        let (zoom, pan) = (pane.zoom, pane.pan);
        let (middle, distance) = (((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0), (a.0 - b.0).hypot(a.1 - b.1).max(1.0));
        self.pinch = Some(Pinch { ids, at, zoom, pan, middle, distance });
    }

    /// The pinch went on: `by` more of the size (0.1 is a tenth bigger), about where it began.
    pub fn magnify(&mut self, by: f64) {
        let Some(p) = &mut self.pinch else { return };
        let half = ((p.at[1].0 - p.at[0].0) * (1.0 + by)).max(1.0) / 2.0;
        p.at = [(p.middle.0 - half, p.middle.1), (p.middle.0 + half, p.middle.1)];
        self.pinch_moved();
    }

    pub fn magnify_end(&mut self) {
        if self.pinch.take().is_some() {
            self.zoom_settled();
        }
    }

    /// A trackpad's double tap with two fingers: a zoomed view back to its size.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn smart_magnify(&mut self) {
        if self.pane().zoom != 1.0 {
            self.unzoom();
        }
    }

    /// Whether something moves by itself, wanting frames (`animate`) until it stops.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub fn moving(&self) -> bool {
        self.panes.values().any(Pane::moving)
    }
}

/// A drag `by` of the page panned to `pan` (0 to `range` along, negated): what the page takes,
/// and what goes past its edge.
fn past_edge(pan: f64, by: f64, range: f64) -> (f64, f64) {
    let to = (-pan + by).clamp(0.0, range);
    (to + pan, -pan + by - to)
}
