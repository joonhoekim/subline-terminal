//! Fingers: taps, holds, throws, pinches and the magnifier, and the zoomed page.

use super::*;

impl View {
    /// Keeps the zoomed page over the whole window.
    pub(super) fn clamp_pan(&mut self) {
        let (w, h) = self.buffer_size();
        let (z, w) = (self.zoom, w as f32 - self.pane_left());
        self.pan = ((self.pan.0).clamp(w * (1.0 - z), 0.0), (self.pan.1).clamp(h as f32 * (1.0 - z), 0.0));
    }

    /// How far the zoomed page can move, across and down, buffer pixels.
    pub(super) fn pan_range(&self) -> [f64; 2] {
        let (w, h) = self.buffer_size();
        let z = self.zoom as f64 - 1.0;
        [(w as f64 - self.pane_left() as f64) * z, h as f64 * z]
    }

    fn pinch_moved(&mut self) {
        let Some(p) = &self.pinch else { return };
        let (s, left) = (self.scale as f64, self.pane_left() as f64);
        let middle = ((p.at[0].0 + p.at[1].0) / 2.0 * s - left, (p.at[0].1 + p.at[1].1) / 2.0 * s);
        let distance = ((p.at[0].0 - p.at[1].0).hypot(p.at[0].1 - p.at[1].1)).max(1.0);
        let z = (p.zoom as f64 * distance / p.distance).clamp(1.0, MAX_ZOOM as f64);
        // The point of the page under the fingers' middle when they began stays under it.
        let page = ((p.middle.0 * s - left - p.pan.0 as f64) / p.zoom as f64, (p.middle.1 * s - p.pan.1 as f64) / p.zoom as f64);
        self.zoom = z as f32;
        self.pan = ((middle.0 - page.0 * z) as f32, (middle.1 - page.1 * z) as f32);
        self.clamp_pan();
        self.changed();
    }

    /// After a pinch: back to none when nearly none, else the font at the zoom for sharp glyphs.
    fn zoom_settled(&mut self) {
        if self.zoom < 1.05 {
            self.zoom = 1.0;
            self.pan = (0.0, 0.0);
        }
        self.panner.iter_mut().for_each(scroll::Scroller::reset);
        self.sharp = self.zoom != 1.0;
        self.changed();
    }

    /// A finger down at a surface point.
    pub fn touch_down(&mut self, id: i32, position: (f64, f64)) {
        let on_side = self.side_cell(position).is_some() || self.finger.as_ref().is_some_and(|f| self.side_cell(f.start).is_some());
        if let Some(f) = &mut self.finger {
            if self.pinch.is_none() && self.picker.is_none() && !on_side {
                let (a, b) = (f.last, position);
                self.sharp = false;
                self.bar_drag = None;
                self.panner.iter_mut().for_each(scroll::Scroller::reset);
                self.pinch = Some(Pinch {
                    ids: [f.id, id],
                    at: [a, b],
                    zoom: self.zoom,
                    pan: self.pan,
                    middle: ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0),
                    distance: (a.0 - b.0).hypot(a.1 - b.1).max(1.0),
                });
                self.finger = None;
                self.selecting_with_pointer = false;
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
        if self.history.is_some() {
            return self.history_press(position);
        }
        if (self.picker.is_none() && self.edge_press(position, 1)) || (!self.on_badge(position) && (self.bar_grab(position) || self.along_grab(position))) {
            self.finger = Some(Finger {
                id,
                start: position,
                last: position,
                moved: true,
                selecting: false,
                hold: None,
                into_history: false,
                sideways: None,
                into_along: false,
            });
            return;
        }
        let hold = (self.picker.is_none() && self.side_cell(position).is_none()).then(|| {
            self.holds += 1;
            self.out.push(Effect::Hold { id, hold: self.holds, after: HOLD });
            self.holds
        });
        self.finger =
            Some(Finger { id, start: position, last: position, moved: false, selecting: false, hold, into_history: false, sideways: None, into_along: false });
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
        if self.edge_drag {
            return self.edge_done();
        }
        if self.bar_drag.take().is_some() || self.along_drag.take().is_some() {
            return self.changed();
        }
        if finger.selecting {
            // Let go: the menu, with the link when it was held on one and not moved.
            let link = self.link_at(finger.start).filter(|_| !finger.moved);
            self.selected();
            self.show_menu(if finger.moved { finger.last } else { finger.start }, link);
        } else if finger.moved && (self.picker.is_some() || self.side_cell(finger.start).is_some()) {
            self.changed();
        } else if finger.moved && self.zoom != 1.0 {
            let now = std::time::Instant::now();
            self.panner.iter_mut().for_each(|p| p.release(time as f64 / 1000.0, now));
            if finger.into_history {
                // The slide goes on in the history, the page held at its edge.
                self.panner[1].reset();
                self.panner[1].px = -self.pan.1 as f64;
            }
            if finger.into_along {
                self.panner[0].reset();
                self.panner[0].px = -self.pan.0 as f64;
            }
            self.scroller.release(time as f64 / 1000.0, now);
            self.hscroll.release(time as f64 / 1000.0, now);
            self.changed();
        } else if finger.moved && finger.sideways == Some(true) {
            self.hscroll.release(time as f64 / 1000.0, std::time::Instant::now());
            self.changed();
        } else if finger.moved {
            self.scroller.release(time as f64 / 1000.0, std::time::Instant::now());
            self.changed();
        } else {
            if self.selection.take().is_some() {
                self.changed();
            }
            let now = std::time::Instant::now();
            if self.zoom != 1.0 && self.last_tap.is_some_and(|t| now.duration_since(t).as_millis() < 350) {
                self.zoom = 1.0;
                self.zoom_settled();
                self.last_tap = None;
                return;
            }
            self.last_tap = Some(now);
            if self.picker.is_none()
                && !self.on_badge(finger.start)
                && self.screen.as_ref().is_some_and(|s| s.modes.mouse)
                && self.report(mouse::Button::Left, mouse::Event::Press, finger.start)
            {
                self.report(mouse::Button::Left, mouse::Event::Release, finger.start);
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
        if self.edge_drag && self.finger.as_ref().is_some_and(|f| f.id == id) {
            return self.edge_drag_to(position);
        }
        if self.bar_drag.is_some() && self.finger.as_ref().is_some_and(|f| f.id == id) {
            return self.bar_drag_to(position.1);
        }
        if self.along_drag.is_some() && self.finger.as_ref().is_some_and(|f| f.id == id) {
            return self.along_drag_to(position.0);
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
        if self.zoom != 1.0 {
            // Zoomed in, a finger moves the page about, as it scrolls: past the sides it gives,
            // and let go it slides on. Past the top or bottom the history goes on scrolling,
            // when there is one.
            let (s, t, range) = (self.scale as f64, time as f64 / 1000.0, self.pan_range());
            let pan = [self.pan.0 as f64, self.pan.1 as f64];
            let history = self.screen.as_ref().is_some_and(|s| !s.modes.alt_screen && !s.modes.mouse);
            for (i, d) in [dx, dy].into_iter().enumerate() {
                self.panner[i].px = -pan[i];
                let mut by = -d * s;
                if i == 0 && hmax > 0.0 {
                    // Past the page's side, along the long lines.
                    let to = (-pan[0] + by).clamp(0.0, range[0]);
                    let past = -pan[0] + by - to;
                    by = to + pan[0];
                    if let Some(f) = &mut self.finger {
                        f.into_along = past != 0.0;
                    }
                    if past != 0.0 {
                        self.hscroll.drag(past, hmax, t);
                    }
                }
                if i == 1 && history {
                    let to = (-pan[1] + by).clamp(0.0, range[1]);
                    let past = -pan[1] + by - to;
                    by = to + pan[1];
                    if let Some(f) = &mut self.finger {
                        f.into_history = past != 0.0;
                    }
                    if past != 0.0 {
                        self.scroller.drag(-past, self.max_scroll(), t);
                    }
                }
                self.panner[i].drag(by, range[i], t);
            }
            self.pan = (-self.panner[0].px as f32, -self.panner[1].px as f32);
            if history {
                self.follow_scroll();
            }
            self.changed();
            return;
        }
        let sideways = *f.sideways.get_or_insert_with(|| hmax > 0.0 && (position.0 - f.start.0).abs() > (position.1 - f.start.1).abs());
        if sideways {
            // Along the long lines, as the finger first went: following it, sliding on.
            self.hscroll.drag(-dx * self.scale as f64, hmax, time as f64 / 1000.0);
            self.changed();
            return;
        }
        if self.screen.as_ref().is_some_and(|s| s.modes.alt_screen || s.modes.mouse) {
            self.scroll(-dy / (self.fonts.cell_height as f64 / self.scale as f64), position);
            return;
        }
        // Pulling the page down shows what was above, as on paper.
        self.scroller.drag(dy * self.scale as f64, self.max_scroll(), time as f64 / 1000.0);
        self.follow_scroll();
        self.changed();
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
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub fn drag_begin(&mut self, at: (f64, f64)) -> bool {
        if self.picker.is_some() || self.pinch.is_some() || self.side_cell(at).is_some() {
            return false;
        }
        self.finger =
            Some(Finger { id: DRAG, start: at, last: at, moved: true, selecting: false, hold: None, into_history: false, sideways: None, into_along: false });
        true
    }

    /// A trackpad's pinch began around a surface point: as two fingers would, either side of it.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub fn magnify_begin(&mut self, at: (f64, f64)) {
        if self.picker.is_some() || self.side_cell(at).is_some() {
            return;
        }
        self.sharp = false;
        self.bar_drag = None;
        self.finger = None;
        self.panner.iter_mut().for_each(scroll::Scroller::reset);
        let half = MAGNIFY_SPAN / 2.0;
        self.pinch =
            Some(Pinch { ids: [-1, -2], at: [(at.0 - half, at.1), (at.0 + half, at.1)], zoom: self.zoom, pan: self.pan, middle: at, distance: MAGNIFY_SPAN });
    }

    /// The pinch went on: `by` more of the size (0.1 is a tenth bigger).
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub fn magnify(&mut self, by: f64) {
        let Some(p) = &mut self.pinch else { return };
        let half = ((p.at[1].0 - p.at[0].0) * (1.0 + by)).max(1.0) / 2.0;
        p.at = [(p.middle.0 - half, p.middle.1), (p.middle.0 + half, p.middle.1)];
        self.pinch_moved();
    }

    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub fn magnify_end(&mut self) {
        if self.pinch.take().is_some() {
            self.zoom_settled();
        }
    }

    /// A trackpad's double tap with two fingers: a zoomed view back to its size.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn smart_magnify(&mut self) {
        if self.zoom != 1.0 {
            self.zoom = 1.0;
            self.zoom_settled();
        }
    }

    /// Whether something moves by itself, wanting frames (`animate`) until it stops.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub fn moving(&self) -> bool {
        self.scroller.is_moving() || self.hscroll.is_moving() || self.panner.iter().any(scroll::Scroller::is_moving)
    }
}
