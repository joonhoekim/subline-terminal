//! Moving the view: scrolling, the scrollbars, finding, and long lines shown whole.

use super::*;

impl View {
    /// The scrollbar, while scrolling, looking back or a little after.
    pub(super) fn scrollbar(&self) -> Option<scrollbar::Bar> {
        let screen = self.screen.as_ref().filter(|s| self.picker.is_none() && s.history > 0 && !s.modes.alt_screen)?;
        let shown = self.offset > 0 || self.scroller.is_moving() || self.bar_drag.is_some() || self.bar_until.is_some_and(|t| t > std::time::Instant::now());
        if !shown {
            return None;
        }
        let s = self.scale as f32;
        let (bw, bh) = self.buffer_size();
        let (w, margin) = ((6.0 * s).round(), (3.0 * s).round());
        let top = self.bar_height() + margin;
        Some(scrollbar::Bar {
            track: (bw as f32 - w - margin, top, w, bh as f32 - top - margin),
            history: screen.history,
            rows: (screen.rows - screen.above) as usize,
            min_thumb: 24.0 * s,
        })
    }

    /// The lines up the view is, part of one too.
    pub(super) fn lines_up(&self) -> f64 {
        self.scroller.px.clamp(0.0, self.max_scroll()) / self.fonts.cell_height as f64
    }

    /// The bar along the bottom while long lines shown whole are moved along, or a little after.
    pub(super) fn along_bar(&self) -> Option<scrollbar::Along> {
        let max = self.max_hscroll();
        let shown =
            self.hscroll.px > 0.0 || self.hscroll.is_moving() || self.along_drag.is_some() || self.along_until.is_some_and(|t| t > std::time::Instant::now());
        if max <= 0.0 || !shown {
            return None;
        }
        let s = self.scale as f32;
        let (bw, bh) = self.buffer_size();
        let (h, margin) = ((6.0 * s).round(), (3.0 * s).round());
        let pad = self.config.padding * s;
        let left = self.pane_left().max(pad);
        let view = self.pane_width();
        Some(scrollbar::Along {
            track: (left, bh as f32 - h - margin, bw as f32 - left - 2.0 * margin - 6.0 * s, h),
            total: view + max,
            view,
            min_thumb: 24.0 * s,
        })
    }

    pub(super) fn along_grab(&mut self, (x, y): (f64, f64)) -> bool {
        let Some(bar) = self.along_bar() else { return false };
        let s = self.scale;
        let (bx, by) = ((x * s) as f32, (y * s) as f32);
        let (tx, ty, tw, th) = bar.track;
        if by < ty - 18.0 * s as f32 || by > ty + th || bx < tx || bx > tx + tw {
            return false;
        }
        let (left, width) = bar.thumb(self.hscroll.px);
        self.along_drag = Some(if bx >= left && bx <= left + width { bx - left } else { width / 2.0 });
        self.along_drag_to(x);
        true
    }

    pub(super) fn along_drag_to(&mut self, x: f64) {
        let (Some(bar), Some(grab)) = (self.along_bar(), self.along_drag) else { return };
        let to = bar.at((x * self.scale) as f32 - grab);
        self.hscroll.jump(to - self.hscroll.px, self.max_hscroll());
        self.changed();
    }

    pub(super) fn scrollbar_labels(&self) -> Vec<Label> {
        let along = self.along_bar().map(|bar| {
            let (left, width) = bar.thumb(self.hscroll.px);
            let (_, y, _, h) = bar.track;
            let p = &self.palette;
            Label {
                text: String::new(),
                rect: (left, y, width, h),
                bg: p.foreground,
                fg: p.foreground,
                bold: false,
                alpha: if self.along_drag.is_some() { 0.8 } else { 0.45 },
            }
        });
        let mut out = self.scrollbar_labels_up();
        out.extend(along);
        out
    }

    fn scrollbar_labels_up(&self) -> Vec<Label> {
        let Some(bar) = self.scrollbar() else { return Vec::new() };
        let p = &self.palette;
        let (x, _, w, _) = bar.track;
        let s = self.scale as f32;
        let patch = |rect, bg, alpha| Label { text: String::new(), rect, bg, fg: bg, bold: false, alpha };
        let mut out = Vec::new();
        let tick = |y: f32| (x - 3.0 * s, (y - s).round(), w + 3.0 * s, (2.0 * s).max(1.0));
        out.extend(self.prompt_lines.iter().map(|&l| patch(tick(bar.tick(l)), p.foreground, 0.5)));
        if let Some(find) = &self.find {
            for (i, m) in find.matches.iter().enumerate() {
                let current = i == find.current;
                out.push(patch(tick(bar.tick(m.line)), if current { p.cursor } else { p.rgb(subline_terminal_proto::Color::Indexed(3)) }, 1.0));
            }
        }
        let (top, height) = bar.thumb(self.lines_up());
        out.push(patch((x, top, w, height), p.foreground, if self.bar_drag.is_some() { 0.8 } else { 0.45 }));
        out
    }

    /// A press at a surface point on the scrollbar takes the thumb (at once to there, off it);
    /// false when it is not on it.
    pub(super) fn bar_grab(&mut self, (x, y): (f64, f64)) -> bool {
        let Some(bar) = self.scrollbar() else { return false };
        let s = self.scale;
        let (bx, by) = ((x * s) as f32, (y * s) as f32);
        let (tx, ty, _, th) = bar.track;
        if bx < tx - 18.0 * s as f32 || by < ty || by > ty + th {
            return false;
        }
        let (top, height) = bar.thumb(self.lines_up());
        let grab = if by >= top && by <= top + height { by - top } else { height / 2.0 };
        self.bar_drag = Some(grab);
        self.bar_drag_to(y);
        true
    }

    pub(super) fn bar_drag_to(&mut self, y: f64) {
        let (Some(bar), Some(grab)) = (self.scrollbar(), self.bar_drag) else { return };
        let up = bar.up_at((y * self.scale) as f32 - grab);
        self.scroller.jump(up * self.fonts.cell_height as f64 - self.scroller.px, self.max_scroll());
        self.follow_scroll();
        self.changed();
    }

    /// Keys while the find bar is up.
    pub(super) fn find_key(&mut self, event: &Key) {
        use bindings::{Local, Place};
        let local = self.config.keys.local(Place::Find, event.keysym, &self.modifiers);
        let Some(find) = &mut self.find else { return };
        let mut search = None;
        match event.keysym {
            _ if matches!(local, Some(Local::FindOlder | Local::FindNewer)) => {
                let n = find.matches.len();
                if n > 0 {
                    find.current = if local == Some(Local::FindNewer) { (find.current + n - 1) % n } else { (find.current + 1) % n };
                }
                self.show_found();
            }
            Keysym::Escape => self.find = None,
            Keysym::BackSpace => {
                find.query.pop();
                search = Some(find.query.clone());
            }
            _ => {
                if let Some(t) = event.utf8.as_deref().filter(|t| !t.is_empty() && !t.chars().any(char::is_control)) {
                    find.query.push_str(t);
                    search = Some(find.query.clone());
                }
            }
        }
        if let Some(query) = search {
            self.send(Request::Find { query });
        }
        self.changed();
    }

    /// Scrolls to the match shown when it is out of sight.
    pub(super) fn show_found(&mut self) {
        let Some(m) = self.find.as_ref().and_then(find::Find::shown) else { return };
        self.show_line(m.line, false);
        if self.unwrap {
            self.show_col(m.col as usize + m.len as usize);
            self.show_col(m.col as usize);
        }
    }

    /// Scrolls so that line `up` (up from the bottom) is in sight, not under the context line:
    /// at the top when asked, else in the middle unless it is already shown.
    pub(super) fn show_line(&mut self, up: usize, at_top: bool) {
        let covered = self.covered_rows();
        let Some(screen) = &self.screen else { return };
        let rows = (screen.rows - screen.above) as usize;
        let offset = if at_top {
            up.saturating_sub(rows - 1)
        } else if up >= self.offset + covered && up < self.offset + rows {
            return;
        } else {
            up.saturating_sub((rows + covered) / 2)
        };
        let offset = offset.min(screen.history);
        self.scroller.jump(offset as f64 * self.fonts.cell_height as f64 - self.scroller.px, self.max_scroll());
        self.follow_scroll();
        self.changed();
    }

    /// The prompts came: to the one above the view's top, or below it.
    pub(super) fn jump_to_prompt(&mut self, prompts: Vec<usize>) {
        let (Some(up), Some(screen)) = (self.pending_jump.take(), &self.screen) else { return };
        let top = self.offset + (screen.rows - screen.above) as usize - 1;
        let target = if up { prompts.iter().copied().filter(|&l| l > top).min() } else { prompts.iter().copied().filter(|&l| l < top).max() };
        match target {
            Some(line) => self.show_line(line, true),
            None if !up => self.go_to_bottom(),
            None => {}
        }
    }

    pub(super) fn on_badge(&self, at: (f64, f64)) -> bool {
        self.badge().is_some_and(|b| self.inside(at, b.rect))
    }

    /// A press on the title bar: closing, or moving the window. False when it is not on it.
    pub(super) fn bar_press(&mut self, at: (f64, f64)) -> bool {
        let Some(bar) = self.topbar() else { return false };
        if !self.inside(at, bar.words[0].rect) {
            return false;
        }
        match bar.buttons.iter().find(|(_, l)| self.inside(at, l.rect)).map(|(b, _)| *b) {
            Some(TopButton::Sidebar) => self.toggle_expanded(),
            Some(TopButton::Find) => {
                self.perform(bindings::Action::Find);
            }
            Some(TopButton::More) => self.open_palette(),
            Some(TopButton::History) => {
                if self.history.take().is_none() {
                    self.open_history();
                }
                self.changed();
            }
            Some(TopButton::Close) => self.close(),
            None if self.config.decorations == config::Decorations::Client => self.out.push(Effect::MoveWindow),
            None => {}
        }
        true
    }

    /// Back to the live screen.
    pub(super) fn go_to_bottom(&mut self) {
        self.scroller.reset();
        self.follow_scroll();
        self.changed();
    }

    /// Long lines whole or wrapped: the view goes back to the bottom and the left.
    pub(super) fn set_unwrap(&mut self, on: bool) {
        self.unwrap = on;
        self.hscroll.reset();
        self.scroller.reset();
        self.offset = 0;
        self.unseen = false;
        self.send(Request::Unwrap(on));
        self.changed();
    }

    /// Moves along to show `col`, when it is out of sight.
    pub(super) fn show_col(&mut self, col: usize) {
        let (cw, view) = (self.fonts.cell_width as f64, self.pane_width());
        let (x, now) = (col as f64 * cw, self.hscroll.px);
        let to = if x < now {
            (x - 4.0 * cw).max(0.0)
        } else if x + cw > now + view {
            x + 4.0 * cw - view
        } else {
            return;
        };
        self.hscroll.jump(to - now, self.max_hscroll());
        self.changed();
    }

    /// Asks the daemon for the lines the scroller has come to.
    pub(super) fn follow_scroll(&mut self) {
        if self.scrollbar().is_none() {
            // The bar comes up: with the prompts' ticks.
            self.send(Request::Prompts);
        }
        self.bar_until = Some(std::time::Instant::now() + BAR_LINGER);
        let lines = (self.scroller.px.clamp(0.0, self.max_scroll()) / self.fonts.cell_height as f64).floor() as usize;
        if lines == 0 {
            self.unseen = false;
        }
        if lines != self.offset || !self.asked_above {
            self.offset = lines;
            self.asked_above = true;
            self.send(Request::Scroll { offset: lines, above: 1 });
        }
    }

    /// Lines of wheel or finger: through the history, or as arrow keys to a full-screen program.
    pub(super) fn scroll(&mut self, lines: f64, at: (f64, f64)) {
        let Some(screen) = &self.screen else { return };
        if screen.modes.mouse && !self.modifiers.shift {
            self.wheel += lines;
            let whole = self.wheel.trunc();
            self.wheel -= whole;
            let b = if whole < 0.0 { mouse::Button::WheelUp } else { mouse::Button::WheelDown };
            for _ in 0..whole.abs() as usize {
                self.report(b, mouse::Event::Press, at);
            }
            return;
        }
        if screen.modes.alt_screen {
            self.wheel += lines;
            let whole = self.wheel.trunc();
            self.wheel -= whole;
            let key = if whole < 0.0 { Keysym::Up } else { Keysym::Down };
            let bytes = keys::encode(key, None, &Modifiers::default(), &screen.modes).unwrap_or_default();
            for _ in 0..whole.abs() as usize {
                self.send(Request::Input(bytes.clone()));
            }
            return;
        }
        self.scroller.jump(-lines * self.fonts.cell_height as f64, self.max_scroll());
        self.follow_scroll();
        self.changed();
    }
}
