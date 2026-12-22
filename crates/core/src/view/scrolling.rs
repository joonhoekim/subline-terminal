//! Moving the view: scrolling, the scrollbars, finding, and long lines shown whole.

use super::*;

impl Pane {
    /// The scrollbar, while scrolling, looking back or a little after.
    pub(super) fn scrollbar(&self, shared: &Shared, place: &Place) -> Option<scrollbar::Bar> {
        let screen = self.screen.as_ref().filter(|s| !place.overlaid && s.history > 0 && !s.modes.alt_screen)?;
        let shown = self.history.shows_bar(place.bar_held, std::time::Instant::now());
        if !shown {
            return None;
        }
        let s = shared.scale as f32;
        let body = place.body;
        let (w, margin) = ((6.0 * s).round(), (3.0 * s).round());
        let top = body.y + margin;
        Some(scrollbar::Bar {
            track: Rect::new(body.right() - w - margin, top, w, body.bottom() - top - margin),
            history: screen.history,
            rows: (screen.rows - screen.above) as usize,
            min_thumb: 24.0 * s,
        })
    }

    /// The lines up the view is, part of one too.
    pub(super) fn lines_up(&self, shared: &Shared) -> f64 {
        self.history.lines_up(self.max_scroll(shared), shared.fonts.cell_height as f64)
    }

    /// The bar along the bottom while long lines shown whole are moved along, or a little after.
    pub(super) fn along_bar(&self, shared: &Shared, place: &Place) -> Option<scrollbar::Along> {
        let max = self.max_hscroll(shared, place);
        let shown = self.hscroll.px > 0.0 || self.hscroll.is_moving() || place.along_held || self.along_until.is_some_and(|t| t > std::time::Instant::now());
        if max <= 0.0 || !shown {
            return None;
        }
        let s = shared.scale as f32;
        let (body, left) = (place.body, place.text.x);
        let (h, margin) = ((6.0 * s).round(), (3.0 * s).round());
        let view = place.text.w as f64;
        Some(scrollbar::Along {
            track: Rect::new(left, body.bottom() - h - margin, body.right() - left - 2.0 * margin - 6.0 * s, h),
            total: view + max,
            view,
            min_thumb: 24.0 * s,
        })
    }

    /// Keys while the find bar is up; `local` is what the settings make of the key there.
    pub(super) fn find_key(&mut self, shared: &mut Shared, place: &Place, event: &Key, local: Option<bindings::Local>) {
        use bindings::Local;
        let Some(find) = &mut self.find else { return };
        let mut search = false;
        match event.keysym {
            _ if matches!(local, Some(Local::FindRegex | Local::FindCase)) => {
                let by = &mut find.by;
                let option = if local == Some(Local::FindRegex) { &mut by.regex } else { &mut by.case };
                *option = !*option;
                shared.find_by = *by;
                search = true;
            }
            _ if matches!(local, Some(Local::FindOlder | Local::FindNewer)) => {
                let n = find.matches.len();
                if n > 0 {
                    find.current = if local == Some(Local::FindNewer) { (find.current + n - 1) % n } else { (find.current + 1) % n };
                }
                self.show_found(shared, place);
            }
            Keysym::Escape => self.find = None,
            Keysym::BackSpace => {
                find.query.pop();
                search = true;
            }
            _ => {
                if let Some(t) = event.utf8.as_deref().filter(|t| !t.is_empty() && !t.chars().any(char::is_control)) {
                    find.query.push_str(t);
                    search = true;
                }
            }
        }
        if search && let Some(find) = &self.find {
            let ask = find.ask();
            self.send(ask);
        }
        shared.changed();
    }

    /// Scrolls to the match shown when it is out of sight.
    pub(super) fn show_found(&mut self, shared: &mut Shared, place: &Place) {
        let Some(m) = self.find.as_ref().and_then(find::Find::shown) else { return };
        self.show_line(shared, place, m.line, false);
        if self.unwrap {
            self.follow_cursor = Follow::No;
            self.show_col(shared, place, m.col as usize + m.len as usize);
            self.show_col(shared, place, m.col as usize);
        }
    }

    /// Scrolls so that line `up` (up from the bottom) is in sight, not under the context line:
    /// at the top when asked, else in the middle unless it is already shown.
    pub(super) fn show_line(&mut self, shared: &mut Shared, place: &Place, up: usize, at_top: bool) {
        let covered = place.covered;
        let Some(screen) = &self.screen else { return };
        let rows = (screen.rows - screen.above) as usize;
        let offset = if at_top {
            up.saturating_sub(rows - 1)
        } else if up >= self.history.offset() + covered && up < self.history.offset() + rows {
            return;
        } else {
            up.saturating_sub((rows + covered) / 2)
        };
        let offset = offset.min(screen.history);
        self.history.motion.jump(offset as f64 * shared.fonts.cell_height as f64 - self.history.motion.px, self.max_scroll(shared));
        self.follow_scroll(shared, place);
        shared.changed();
    }

    /// The prompts came: to the one above the view's top, or below it, once for each press
    /// made while they were asked for.
    pub(super) fn jump_to_prompt(&mut self, shared: &mut Shared, place: &Place, prompts: Vec<usize>) {
        let steps = std::mem::take(&mut self.pending_jump);
        for _ in 0..steps.unsigned_abs() {
            let Some(screen) = &self.screen else { return };
            let top = self.history.offset() + (screen.rows - screen.above) as usize - 1;
            let up = steps < 0;
            let target = if up { prompts.iter().copied().filter(|&l| l > top).min() } else { prompts.iter().copied().filter(|&l| l < top).max() };
            match target {
                Some(line) => self.show_line(shared, place, line, true),
                None if !up => return self.go_to_bottom(shared, place),
                None => return,
            }
        }
    }

    /// Back to the live screen.
    pub(super) fn go_to_bottom(&mut self, shared: &mut Shared, place: &Place) {
        self.history.motion.reset();
        self.follow_scroll(shared, place);
        shared.changed();
    }

    /// Long lines whole or wrapped: the view goes back to the bottom and the left.
    pub(super) fn set_unwrap(&mut self, shared: &mut Shared, on: bool) {
        self.unwrap = on;
        self.hscroll.reset();
        self.history = Default::default();
        self.unseen = false;
        self.send(Request::Unwrap(on));
        shared.changed();
    }

    /// Moves along to show `col`, when it is out of sight.
    pub(super) fn show_col(&mut self, shared: &mut Shared, place: &Place, col: usize) {
        let (cw, view) = (shared.fonts.cell_width as f64, place.text.w as f64);
        let (x, now) = (col as f64 * cw, self.hscroll.px);
        let to = if x < now {
            (x - 4.0 * cw).max(0.0)
        } else if x + cw > now + view {
            x + 4.0 * cw - view
        } else {
            return;
        };
        self.hscroll.jump(to - now, self.max_hscroll(shared, place));
        shared.changed();
    }

    /// Asks the daemon for the lines the scroller has come to. With no daemon to ask, the view
    /// stays on the lines there are.
    pub(super) fn follow_scroll(&mut self, shared: &Shared, place: &Place) {
        if !self.conn.is_open() {
            let shown = self.screen.as_ref().map_or(0, |s| s.offset);
            self.history.motion.reset();
            self.history.motion.px = shown as f64 * shared.fonts.cell_height as f64;
            self.history.follow(self.max_scroll(shared), shared.fonts.cell_height as f64, std::time::Instant::now());
            return;
        }
        if self.scrollbar(shared, place).is_none() {
            // The bar comes up: with the prompts' ticks.
            self.send(Request::Prompts);
        }
        let moved = self.history.follow(self.max_scroll(shared), shared.fonts.cell_height as f64, std::time::Instant::now());
        let lines = self.history.offset();
        if lines == 0 {
            self.unseen = false;
        }
        if moved || !self.asked_above {
            self.asked_above = true;
            self.send(Request::Scroll { offset: lines, above: 1 });
        }
    }

    /// The live screen again, if the pane looked back: what was typed shows.
    pub(super) fn back_to_live(&mut self, shared: &Shared, place: &Place) {
        if self.history.offset() != 0 || self.history.motion.px != 0.0 {
            self.history.motion.reset();
            self.follow_scroll(shared, place);
        }
    }
}

impl View {
    /// The thumb a press at a surface point on a pane's bar along its bottom takes, held where
    /// it is pressed on it, else by its middle.
    fn along_at(&self, (x, y): (f64, f64)) -> Option<Grab> {
        let s = self.shared.scale;
        let (bx, by) = ((x * s) as f32, (y * s) as f32);
        let on = |bar: &scrollbar::Along| {
            let (tx, ty, tw, th) = bar.track.tuple();
            by >= ty - 18.0 * s as f32 && by <= ty + th && bx >= tx && bx <= tx + tw
        };
        let a = self.arrangement();
        let (id, (left, width)) = self.shown().into_iter().find_map(|id| {
            let pane = &self.panes.all[&id];
            pane.along_bar(&self.shared, &self.place_in(&a, id)).filter(on).map(|bar| (id, bar.thumb(pane.hscroll.px)))
        })?;
        Some(Grab::Along(id, if bx >= left && bx <= left + width { bx - left } else { width / 2.0 }))
    }

    pub(super) fn along_drag_to(&mut self, x: f64) {
        let Some(Grab::Along(id, grab)) = self.pointer.grab else { return };
        let place = self.place_of(id);
        let Some(pane) = self.panes.all.get_mut(&id) else { return };
        let Some(bar) = pane.along_bar(&self.shared, &place) else { return };
        let to = bar.at((x * self.shared.scale) as f32 - grab);
        pane.follow_cursor = Follow::No;
        pane.hscroll.jump(to - pane.hscroll.px, pane.max_hscroll(&self.shared, &place));
        self.changed();
    }

    /// Pane `id`'s scrollbar and its bar along the bottom, while they show.
    pub(super) fn scrollbar_labels(&self, a: &Arrangement, id: PaneId) -> Vec<Label> {
        let place = self.place_in(a, id);
        let pane = &self.panes.all[&id];
        let along = pane.along_bar(&self.shared, &place).map(|bar| {
            let (left, width) = bar.thumb(pane.hscroll.px);
            let (y, h) = (bar.track.y, bar.track.h);
            let p = &self.shared.palette;
            Label::patch(Rect::new(left, y, width, h), p.foreground, if place.along_held { 0.8 } else { 0.45 })
        });
        let mut out = self.scrollbar_labels_up(pane, &place);
        out.extend(along);
        out
    }

    fn scrollbar_labels_up(&self, pane: &Pane, place: &Place) -> Vec<Label> {
        let Some(bar) = pane.scrollbar(&self.shared, place) else { return Vec::new() };
        let p = &self.shared.palette;
        let (x, w) = (bar.track.x, bar.track.w);
        let s = self.shared.scale as f32;
        let patch = Label::patch;
        let mut out = Vec::new();
        let tick = |y: f32| Rect::new(x - 3.0 * s, (y - s).round(), w + 3.0 * s, (2.0 * s).max(1.0));
        out.extend(pane.prompt_lines.iter().map(|&l| patch(tick(bar.tick(l)), p.foreground, 0.5)));
        if let Some(up) = pane.fresh.filter(|_| self.shared.config.mark_new) {
            out.push(patch(tick(bar.tick(up)), p.cursor, 0.8));
        }
        if let Some(find) = &pane.find {
            for (i, m) in find.matches.iter().enumerate() {
                let current = i == find.current;
                out.push(patch(tick(bar.tick(m.line)), if current { p.cursor } else { p.rgb(subline_terminal_proto::Color::Indexed(3)) }, 1.0));
            }
        }
        let (top, height) = bar.thumb(pane.lines_up(&self.shared));
        out.push(patch(Rect::new(x, top, w, height), p.foreground, if place.bar_held { 0.8 } else { 0.45 }));
        out
    }

    /// The thumb a press at a surface point on a pane's scrollbar takes, held where it is
    /// pressed on it, else by its middle.
    fn bar_at(&self, (x, y): (f64, f64)) -> Option<Grab> {
        let s = self.shared.scale;
        let (bx, by) = ((x * s) as f32, (y * s) as f32);
        let a = self.arrangement();
        self.shown().into_iter().find_map(|id| {
            let (pane, place) = (&self.panes.all[&id], self.place_in(&a, id));
            let bar = pane.scrollbar(&self.shared, &place)?;
            let (tx, ty, th) = (bar.track.x, bar.track.y, bar.track.h);
            let on = bx >= tx - 18.0 * s as f32 && bx <= place.body.right() && by >= ty && by <= ty + th;
            on.then(|| Grab::Bar(id, bar.vertical().grab(pane.lines_up(&self.shared), by)))
        })
    }

    /// The thumb of a scrollbar, or of a bar along a pane's bottom, at a surface point.
    pub(super) fn thumb_at(&self, at: (f64, f64)) -> Option<Grab> {
        self.bar_at(at).or_else(|| self.along_at(at))
    }

    /// A press on a thumb's bar takes the thumb, and it goes at once to the point when the press
    /// is off it.
    pub(super) fn thumb_take(&mut self, at: (f64, f64)) {
        self.pointer.grab = self.thumb_at(at);
        match self.pointer.grab {
            Some(Grab::Bar(..)) => self.bar_drag_to(at.1),
            Some(Grab::Along(..)) => self.along_drag_to(at.0),
            _ => {}
        }
    }

    pub(super) fn bar_drag_to(&mut self, y: f64) {
        let Some(Grab::Bar(id, grab)) = self.pointer.grab else { return };
        let place = self.place_of(id);
        let Some(pane) = self.panes.all.get_mut(&id) else { return };
        let Some(bar) = pane.scrollbar(&self.shared, &place) else { return };
        let up = bar.up_at((y * self.shared.scale) as f32 - grab);
        pane.history.motion.jump(up * self.shared.fonts.cell_height as f64 - pane.history.motion.px, pane.max_scroll(&self.shared));
        pane.follow_scroll(&self.shared, &place);
        self.changed();
    }

    /// Keys while the find bar is up.
    pub(super) fn find_key(&mut self, event: &Key) {
        let local = self.shared.config.keys.local(bindings::Place::Find, event.keysym, &self.modifiers);
        let place = self.place();
        let (pane, shared) = self.parts();
        pane.find_key(shared, &place, event, local);
    }

    /// Whether a surface point is on the title bar.
    pub(super) fn on_topbar(&self, at: (f64, f64)) -> bool {
        self.topbar().is_some_and(|bar| self.inside(at, bar.words[0].rect))
    }

    /// A press on the title bar: a button, or moving the window.
    pub(super) fn bar_press(&mut self, at: (f64, f64)) {
        let Some(bar) = self.topbar() else { return };
        match bar.buttons.iter().find(|(_, l)| self.inside(at, l.rect)).map(|(b, _)| *b) {
            Some(TopButton::Sidebar) => self.toggle_expanded(),
            Some(TopButton::Slc) => self.open_slc(),
            Some(TopButton::Reply) => {
                if let Some(link) = self.response_link().map(str::to_owned) {
                    self.shared.open(&link);
                }
            }
            Some(TopButton::Split) => {
                self.perform(bindings::Action::Split);
            }
            Some(TopButton::Fold) => {
                self.perform(bindings::Action::FoldPanes);
            }
            Some(TopButton::Resize) => {
                self.perform(bindings::Action::ResizePanes);
            }
            Some(TopButton::Find) => {
                self.perform(bindings::Action::Find);
            }
            Some(TopButton::More) => self.open_palette(),
            Some(TopButton::Remote) => {
                if self.palette.take().is_none() {
                    self.open_remote();
                }
            }
            Some(TopButton::History) => {
                if self.pane_mut().command_history.take().is_none() {
                    self.open_history();
                }
                self.changed();
            }
            Some(TopButton::Close) => self.close(),
            None if self.title_lead.is_some() || self.shared.config.decorations == config::Decorations::Client => self.shared.out.push(Effect::MoveWindow),
            None => {}
        }
    }

    /// Pane `id` back to its live screen.
    pub(super) fn go_to_bottom(&mut self, id: PaneId) {
        let place = self.place_of(id);
        let Some(pane) = self.panes.all.get_mut(&id) else { return };
        pane.go_to_bottom(&mut self.shared, &place);
    }

    pub(super) fn set_unwrap(&mut self, on: bool) {
        let (pane, shared) = self.parts();
        pane.set_unwrap(shared, on);
    }

    /// Lines of wheel or finger in pane `id`: through the history, or as arrow keys to a
    /// full-screen program.
    pub(super) fn scroll(&mut self, id: PaneId, lines: f64, at: (f64, f64)) {
        let Some(modes) = self.panes.all.get(&id).and_then(|p| p.screen.as_ref()).map(|s| s.modes) else { return };
        let shift = self.modifiers.shift;
        let lines = self.scroll_inline(id, lines);
        if lines.abs() < f64::EPSILON {
            return;
        }
        let place = self.place_of(id);
        let Some(pane) = self.panes.all.get_mut(&id) else { return };
        match mouse::wheel(&modes, shift, &mut pane.wheel, lines) {
            mouse::Wheel::Report(button, count) => {
                for _ in 0..count {
                    self.report(id, button, mouse::Event::Press, at);
                }
                return;
            }
            mouse::Wheel::Arrows(bytes, count) => {
                for _ in 0..count {
                    pane.send(Request::Input(bytes.clone()));
                }
                return;
            }
            mouse::Wheel::History => {}
        }
        let shared = &mut self.shared;
        pane.history.motion.jump(-lines * shared.fonts.cell_height as f64, pane.max_scroll(shared));
        pane.follow_scroll(shared, &place);
        shared.changed();
    }
}
