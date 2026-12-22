//! The sidebar outside the terminal grid. Drawing, picking and reordering use the same
//! rectangles. The layout is in logical pixels until `finish` snaps edges to buffer pixels.

use super::*;
use crate::{
    config::{Config, Style},
    palette::{Palette, Rgb},
    rect::Rect,
    style::Shape,
};

pub(crate) enum Paint {
    Fill(Rect, Rgb),
    Shape(Rect, Rgb, Shape),
    Text { rect: Rect, text: String, fg: Rgb, size: f32, mono: bool, bold: bool, right: bool, effect: Option<(Motion, State)> },
}

pub(crate) struct Panel {
    /// Only a read-only edition preview differs from the window's title and body families.
    pub(crate) preview_fonts: Option<[Option<String>; 2]>,
    pub(crate) paint: Vec<Paint>,
    hits: Vec<(Rect, Hit)>,
    top: f32,
    pub(crate) step: f32,
    pub(crate) caret: Option<Rect>,
    search: Option<usize>,
}

impl Panel {
    pub(crate) fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, _)| x >= r.x && x < r.right() && y >= r.y && y < r.bottom()).map(|(_, h)| *h)
    }

    pub(crate) fn drag_row(&self, y: f32, rows: usize) -> f64 {
        (SEARCH_ROW + 2) as f64 + ((y - self.top) / self.step) as f64 * rows as f64
    }

    /// Keep the end of the query in sight. The IME anchor follows the measured advances,
    /// including those of the glyphs that fill in for a missing script.
    pub(crate) fn place_query(&mut self, fonts: &mut crate::font::Fonts, accent: Rgb, scale: f32) {
        let Some(i) = self.search else {
            return;
        };
        let Some(Paint::Text { rect, text, size, mono, right, .. }) = self.paint.get_mut(i) else {
            return;
        };
        let width = if text.is_empty() { 0.0 } else { fonts.panel_line(text, false, *mono, *size, rect.h).width };
        *right = width > rect.w;
        let caret = Rect::new((rect.x + width.min(rect.w)).round(), rect.y, scale.round().max(1.0), rect.h);
        self.paint.push(Paint::Fill(caret, accent));
        self.caret = Some(caret);
    }

    pub(crate) fn text(&self) -> Vec<String> {
        self.paint
            .iter()
            .filter_map(|p| match p {
                Paint::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }
}

struct Layout<'a> {
    palette: &'a Palette,
    machine: bool,
    style: Style,
    scale: f32,
    width: f32,
    height: f32,
    lit: Option<(Hit, bool)>,
    panel: Panel,
}

impl Layout<'_> {
    fn fill(&mut self, rect: Rect, fg: Rgb) {
        self.panel.paint.push(Paint::Fill(rect, fg));
    }

    fn shape(&mut self, rect: Rect, fg: Rgb, shape: Shape) {
        self.panel.paint.push(Paint::Shape(rect, fg, shape));
    }

    fn accent(&self) -> Rgb {
        self.palette.rgb(match self.style {
            Style::Garden => GREEN,
            Style::Editorial | Style::Classic => RED,
            _ => ACCENT,
        })
    }

    fn text_size(&self, size: f32, height: f32) -> f32 {
        let size = if self.style == Style::Gameboy { 16.0 } else { size };
        (size * self.scale).min(height)
    }

    fn line(&mut self, rect: Rect, text: impl Into<String>, size: f32, fg: Rgb, role: Role) {
        self.label(rect, text, size, fg, role, None);
    }

    fn label(&mut self, rect: Rect, text: impl Into<String>, size: f32, fg: Rgb, role: Role, effect: Option<(Motion, State)>) {
        let text = text.into();
        if !text.is_empty() && rect.w > 0.0 {
            let mono = matches!(role, Role::Detail | Role::End) && !matches!(self.style, Style::Silence | Style::Gameboy);
            let bold = matches!(role, Role::Title) && self.style != Style::Gameboy;
            let right = matches!(role, Role::End);
            let size = self.text_size(size, rect.h);
            self.panel.paint.push(Paint::Text { rect, text, fg, size, mono, bold, right, effect });
        }
    }

    fn pixel_tile(&mut self, r: Rect, rim: Rgb, face: Rgb) {
        self.fill(Rect::new(r.x + 2.0, r.y, r.w - 4.0, r.h), rim);
        self.fill(Rect::new(r.x, r.y + 2.0, r.w, r.h - 4.0), rim);
        self.fill(r.inset(2.0), face);
    }

    fn battery(&mut self, x: f32, mid: f32, percent: u8) {
        let p = self.palette;
        let body = Rect::new(x, mid - 5.0, 19.0, 10.0);
        self.fill(body, p.mix(0.70));
        self.fill(Rect::new(body.right(), mid - 2.0, 2.0, 4.0), p.mix(0.70));
        self.fill(body.inset(1.0), p.background);
        for i in 0..4u8 {
            let segment = Rect::new(x + 2.0 + f32::from(i) * 4.0, mid - 3.0, 3.0, 6.0);
            self.fill(segment, if percent >= (i + 1) * 25 { p.foreground } else { p.mix(0.17) });
        }
    }

    fn button(&mut self, rect: Rect, words: &str, hit: Hit, selected: bool) {
        self.panel.hits.push((rect, hit));
        let p = self.palette;
        let hot = self.lit.filter(|(h, _)| *h == hit);
        let inverted = selected || hot.is_some_and(|(_, down)| down);
        let accent = self.accent();
        match self.style {
            Style::Gameboy => {
                let rim = if inverted || hot.is_some() { accent } else { p.mix(0.56) };
                self.pixel_tile(rect, rim, if inverted { p.foreground } else { p.mix(if hot.is_some() { 0.18 } else { 0.06 }) });
                self.line(Rect::new(rect.x + 5.0, rect.y, rect.w - 9.0, rect.h), words, 16.0, if inverted { p.background } else { p.foreground }, Role::Name);
                return;
            }
            Style::Silence => {
                if selected || hot.is_some() {
                    self.shape(rect.inset(1.0), p.mix(if inverted { 0.11 } else { 0.06 }), Shape::Capsule);
                }
                self.line(Rect::new(rect.x + 5.0, rect.y, rect.w - 8.0, rect.h), words, 12.0, if inverted { accent } else { p.mix(0.76) }, Role::Name);
                return;
            }
            Style::Garden => {
                let bg = if inverted { accent } else { p.mix(if hot.is_some() { 0.16 } else { 0.074 }) };
                self.shape(rect, bg, Shape::Capsule);
                self.line(Rect::new(rect.x + 9.0, rect.y, rect.w - 14.0, rect.h), words, 13.0, p.over(p.foreground, bg), Role::Name);
                return;
            }
            Style::Instrument => {
                let bg = if inverted { p.foreground } else { p.mix(if hot.is_some() { 0.21 } else { 0.11 }) };
                self.fill(rect, bg);
                self.fill(Rect::new(rect.x, rect.y + 4.0, 2.0, rect.h - 8.0), if inverted { accent } else { p.mix(0.43) });
                self.line(Rect::new(rect.x + 6.0, rect.y, rect.w - 8.0, rect.h), words, 11.0, p.over(p.foreground, bg), Role::Detail);
                return;
            }
            _ => {}
        }
        let fg = if inverted { p.background } else { p.foreground };
        if self.machine || inverted || hot.is_some() {
            self.fill(
                rect,
                if inverted {
                    p.foreground
                } else if hot.is_some() {
                    p.mix(0.18)
                } else {
                    p.mix(0.085)
                },
            );
            if self.machine {
                self.fill(Rect::new(rect.x, rect.bottom() - 1.0, rect.w, 1.0), p.mix(0.38));
            }
        }
        self.line(Rect::new(rect.x + 5.0, rect.y, rect.w - 8.0, rect.h), words, 12.0, fg, Role::Detail);
    }

    fn indent(&self, depth: usize) -> f32 {
        (depth.min(MAX_INDENT) as f32 * 11.0).min((self.width - 168.0).max(0.0))
    }

    /// Read upwards so each stem ends at its last visible branch, including when its parent
    /// is above the viewport. Leave the leaf at the junction clear of the stem.
    fn garden_stems(&mut self, rows: &[Row], first: usize, room: usize, simple: bool) {
        let step = self.panel.step;
        let ink = self.palette.mix(0.30);
        let mut below = 0usize;
        for (k, row) in rows.iter().enumerate().skip(first).rev() {
            let d = row.depth.min(MAX_INDENT);
            let branch = 1usize << d;
            let parent = branch >> 1;
            let above = (below & (branch - 1)) | parent;
            if k < first + room {
                let y = self.panel.top + (k - first) as f32 * step;
                let mid = y + if simple || step < 52.0 { step * 0.5 } else { 20.0 };
                for level in 0..MAX_INDENT {
                    let x = 19.0 + self.indent(level);
                    if above & (1 << level) != 0 {
                        self.fill(Rect::new(x, y, 1.0, mid - y), ink);
                    }
                    if below & (1 << level) != 0 {
                        let start = mid + if level == d { 5.0 } else { 0.0 };
                        self.fill(Rect::new(x, start, 1.0, y + step - start), ink);
                    }
                }
                if d > 0 {
                    let x = 19.0 + self.indent(d - 1);
                    self.fill(Rect::new(x, mid, self.indent(d) - self.indent(d - 1) - 3.0, 1.0), ink);
                }
            }
            below = above;
        }
    }

    fn item_surface(&mut self, r: Rect, chosen: bool, hot: bool, shown: Option<Color>) {
        let p = self.palette;
        let here = shown == Some(ACCENT);
        if chosen || here || hot {
            let tint = if chosen {
                0.19
            } else if hot {
                0.12
            } else {
                0.07
            };
            match self.style {
                Style::Silence => self.shape(Rect::new(7.0, r.y + 3.0, r.w - 12.0, r.h - 6.0), p.mix(tint * 0.42), Shape::Capsule),
                Style::Garden => {
                    let r = r.inset(3.0);
                    let accent = self.accent();
                    let colour = std::array::from_fn(|i| p.background[i] + (accent[i] - p.background[i]) * (tint + 0.04));
                    let rim = 12.0_f32.min(r.h);
                    self.shape(Rect::new(r.x, r.y, r.w, rim), colour, Shape::Capsule);
                    self.fill(Rect::new(r.x, r.y + rim * 0.5, r.w, r.h - rim), colour);
                    self.shape(Rect::new(r.x, r.bottom() - rim, r.w, rim), colour, Shape::Capsule);
                }
                _ => self.fill(r, p.mix(tint)),
            }
        }
        if let Some(mark) = shown {
            let colour = if here { self.accent() } else { p.mix(0.37) };
            if matches!(self.style, Style::Garden | Style::Silence) {
                if mark != ACCENT || self.style == Style::Garden {
                    self.shape(Rect::new(5.0, r.y + r.h * 0.5 - 1.5, 3.0, 3.0), colour, Shape::Disc);
                }
            } else {
                self.fill(Rect::new(0.0, r.y + 2.0, 3.0, r.h - 4.0), if here { colour } else { p.mix(0.28) });
            }
        }
    }

    fn finish(mut self, area: Rect, scale: f32) -> Panel {
        let snap = |r: &mut Rect| {
            let right = area.x + (r.right() * scale).round().min(area.w);
            let bottom = (area.y + (r.bottom() * scale).round()).min(area.bottom());
            let x = area.x + (r.x * scale).round().max(0.0);
            let y = area.y + (r.y * scale).round().max(0.0);
            *r = Rect::new(x, y, right - x, bottom - y);
            r.w > 0.0 && r.h > 0.0
        };
        let panel = &mut self.panel;
        let search = panel.search.take();
        let (mut source, mut kept) = (0, 0);
        panel.paint.retain_mut(|p| {
            let visible = match p {
                Paint::Fill(r, _) | Paint::Shape(r, _, _) => snap(r),
                Paint::Text { rect, size, .. } => {
                    *size *= scale;
                    snap(rect)
                }
            };
            if visible {
                if search == Some(source) {
                    panel.search = Some(kept);
                }
                kept += 1;
            }
            source += 1;
            visible
        });
        panel.hits.retain_mut(|(r, _)| snap(r));
        panel.top = area.y + panel.top * scale;
        panel.step *= scale;

        self.panel
    }
}

#[derive(Clone, Copy)]
enum Role {
    Title,
    Name,
    Detail,
    End,
}

impl Picker {
    pub(crate) fn panel(&self, area: Rect, scale: f32, config: &Config, p: &Palette, focused: bool, preedit: &str) -> Panel {
        let (w, h) = (area.w / scale, area.h / scale);
        let machine = config.style == Style::Workstation;
        let compact = h < 360.0;
        let style = config.style;
        let top = if compact {
            68.0
        } else {
            match style {
                Style::Gameboy => 84.0,
                Style::Silence => 94.0,
                Style::Garden => 108.0,
                Style::Instrument => 76.0,
                Style::Workstation => 88.0,
                _ => 104.0,
            }
        };
        let footer = if compact {
            32.0
        } else if style == Style::Instrument {
            36.0
        } else {
            46.0
        };
        let (simple, base, line) = match style {
            Style::Gameboy => (30.0, 56.0, 18.0),
            Style::Silence => (38.0, 66.0, 17.0),
            Style::Garden => (38.0, 74.0, 17.0),
            Style::Instrument => (27.0, 55.0, 15.0),
            Style::Workstation => (28.0, 62.0, 16.0),
            _ => (36.0, 72.0, 17.0),
        };
        let step = if self.simple { simple } else { base + line * self.preview as f32 };
        let available = (h - top - footer).max(0.0);
        let step = step.min(available.max(24.0));
        let room = (available / step).floor() as usize;
        let mut l = Layout {
            palette: p,
            machine,
            style,
            scale: config.ui_scale,
            width: w,
            height: h,
            lit: self.lit,
            panel: Panel { preview_fonts: None, paint: vec![], hits: vec![], top, step, caret: None, search: None },
        };
        l.fill(
            Rect::new(0.0, 0.0, w, h),
            p.mix(match style {
                Style::Gameboy | Style::Silence => 0.0,
                Style::Instrument => 0.064,
                Style::Workstation => 0.045,
                _ => 0.017,
            }),
        );
        self.panel_controls(&mut l, focused, preedit, footer);
        if room == 0 {
            return l.finish(area, scale);
        }
        let rows = self.rows();
        let total = rows.len();
        let selected = self.selected.min(total.saturating_sub(1));
        let first = self.visible_start(total, selected, room);
        let tree = if self.query.is_empty() { crate::tree::rows(&self.sessions, false) } else { Vec::new() };
        if total == 0 {
            l.line(Rect::new(16.0, top, w - 30.0, 24.0), t().find_none.trim(), 13.0, p.mix(0.68), Role::Detail);
        }
        let landing = self.moving.as_ref().and_then(|m| m.landing).map(|v| v.mark);
        for (k, row) in rows.iter().enumerate().skip(first).take(room) {
            let y = top + (k - first) as f32 * step;
            let under = tree.iter().position(|r| r.index == row.index).map(|at| crate::tree::under(&tree, at)).unwrap_or_default();
            let active = landing == Some(Mark::Onto(k)) || (focused && selected == k);
            self.panel_item(&mut l, k, row, under, y, active);
        }
        if style == Style::Garden {
            l.garden_stems(&rows, first, room, self.simple);
        }
        if let Some(Mark::Gap { above, depth }) = landing {
            let gap = above.map_or(0, |k| k + 1);
            if (first..=first + room).contains(&gap) {
                let x = 8.0 + depth.min(MAX_INDENT) as f32 * 10.0;
                l.fill(Rect::new(x, top + (gap - first) as f32 * step - 2.0, w - x - 4.0, 2.0), p.rgb(if style == Style::Garden { GREEN } else { ACCENT }));
            }
        }
        if total > room {
            let unit = (h - top - footer) / total as f32;
            l.fill(Rect::new(w - 4.0, top + unit * first as f32, 3.0, unit * room as f32), p.mix(0.45));
        }
        if !matches!(style, Style::Silence | Style::Garden) {
            l.fill(Rect::new(w - 1.0, 0.0, 1.0, h), p.mix(if machine { 0.48 } else { 0.24 }));
        }
        l.finish(area, scale)
    }

    fn panel_controls(&self, l: &mut Layout, focused: bool, preedit: &str, footer: f32) {
        let (p, w, h, top) = (l.palette, l.width, l.height, l.panel.top);
        let accent = l.accent();
        let pad = match l.style {
            Style::Gameboy | Style::Instrument => 8.0,
            Style::Workstation => 10.0,
            Style::Silence => 18.0,
            _ => 15.0,
        };
        let y = (top - 44.0) * 0.5;
        let title = t().tab_sessions.trim();
        let title = if matches!(l.style, Style::Instrument | Style::Workstation) { title.to_uppercase() } else { title.to_owned() };
        let mut x = pad;
        if l.style == Style::Gameboy {
            l.pixel_tile(Rect::new(x, y - 11.0, w - x - 74.0, 22.0), if focused { accent } else { p.mix(0.68) }, p.foreground);
            for row in 0..3 {
                for col in 0..3 {
                    let dot = Rect::new(x + 5.0 + col as f32 * 4.0, y - 5.0 + row as f32 * 4.0, 2.0, 2.0);
                    l.fill(dot, if row == col || row + col == 2 { p.background } else { p.mix(0.62) });
                }
            }
            x += 20.0;
        }
        if l.style == Style::Garden {
            l.shape(Rect::new(x, y - 7.0, 13.0, 15.0), accent, Shape::Leaf);
            x += 20.0;
        }
        if l.style == Style::Instrument {
            let r = Rect::new(x, y - 10.0, 26.0, 20.0);
            l.fill(r, p.foreground);
            l.line(r.inset(2.0), format!("{:02}", self.sessions.len()), 13.0, p.background, Role::Detail);
            x += 32.0;
        }
        let title_h = if l.style == Style::Gameboy { 18.0 } else { y * 2.0 };
        l.line(
            Rect::new(x, y - title_h * 0.5, w - x - 80.0, title_h),
            title,
            match l.style {
                Style::Silence => 16.0,
                Style::Instrument => 14.0,
                Style::Garden => 26.0,
                Style::Workstation => 17.0,
                _ => 24.0,
            },
            if l.style == Style::Gameboy {
                p.background
            } else if focused {
                accent
            } else {
                p.foreground
            },
            if l.style == Style::Silence {
                Role::Name
            } else if l.style == Style::Instrument {
                Role::Detail
            } else {
                Role::Title
            },
        );
        l.button(Rect::new(w - 70.0, y - 11.0, 60.0, 22.0), t().side_simple, Hit::Simple, self.simple);
        let x = pad - 4.0;
        let split = (w * 0.55).round();
        let y = top - 40.0;
        let new = if self.query.trim().is_empty() { t().new_session.into() } else { (t().new_session_named)(self.query.trim()) };
        l.button(Rect::new(x, y, split - x - 3.0, 24.0), &format!("+ {new}"), Hit::New, false);
        if focused || !self.query.is_empty() {
            let input = Rect::new(split, y, w - split - x, 24.0);
            if l.style == Style::Gameboy {
                l.pixel_tile(input, if focused { accent } else { p.mix(0.56) }, p.background);
            } else if matches!(l.style, Style::Silence | Style::Garden) {
                l.shape(input, p.mix(0.07), Shape::Capsule);
            } else {
                l.fill(input, p.mix(0.09));
            }
            if focused {
                l.panel.search = Some(l.panel.paint.len());
            }
            l.panel.paint.push(Paint::Text {
                rect: input.inset(4.0),
                text: format!("{}{}", self.query, if focused { preedit } else { "" }),
                fg: p.foreground,
                size: l.text_size(12.0, 16.0),
                mono: !matches!(l.style, Style::Silence | Style::Garden | Style::Gameboy),
                bold: false,
                right: false,
                effect: None,
            });
            l.panel.hits.push((input, Hit::Find));
        } else {
            l.button(Rect::new(split, y, w - split - x, 24.0), t().side_find, Hit::Find, false);
        }
        if !matches!(l.style, Style::Silence | Style::Garden) {
            let rule = if l.machine || l.style == Style::Instrument { p.mix(0.35) } else { p.mix(0.7) };
            for y in [top - 8.0, h - footer] {
                l.fill(Rect::new(pad, y, w - pad * 2.0, 1.0), rule);
                if l.style == Style::Gameboy {
                    l.fill(Rect::new(pad + 2.0, y + 3.0, w - pad * 2.0 - 4.0, 1.0), p.mix(0.36));
                }
            }
        }
        let y = h - footer * 0.5 - 11.0;
        let mut at = x;
        for (label, hit, share) in [
            (t().tab_help.trim(), Hit::Tab(Tab::Help), 0.25),
            (self.machine.as_deref().unwrap_or(t().side_remote), Hit::Remote, 0.34),
            (t().tab_settings.trim(), Hit::Tab(Tab::Settings), 0.41),
        ] {
            let width = (w - 2.0 * x) * share;
            l.button(Rect::new(at, y, width - 2.0, 22.0), label, hit, false);
            at += width;
        }
    }

    fn panel_item(&self, l: &mut Layout, k: usize, row: &Row, under: &[Row], y: f32, active: bool) {
        let (p, w, step) = (l.palette, l.width, l.panel.step);
        let s = &self.sessions[row.index];
        let hot = self.lit.is_some_and(|(hit, _)| hit == Hit::Item(k));
        let marked = self.marked.contains(&s.name);
        let chosen = active || marked || self.moving.as_ref().is_some_and(|m| m.name == s.name);
        let hidden = if s.folded { under.iter().map(|r| r.index).collect() } else { Vec::new() };
        let shown = self.bar(row.index, &hidden);
        let here = shown == Some(ACCENT);
        let accent = l.accent();
        let fg = p.foreground;
        let dim = p.mix(if l.style == Style::Gameboy { 0.80 } else { 0.67 });
        let indent = l.indent(row.depth);
        let left = match l.style {
            Style::Gameboy | Style::Instrument => 7.0,
            Style::Workstation => 9.0,
            _ => 14.0,
        };
        let bound = Rect::new(0.0, y, w - 3.0, step - 1.0);
        l.panel.hits.push((bound, Hit::Item(k)));
        l.item_surface(bound, chosen, hot, shown);
        let status = self.indicator(s);
        let colour = if status.is_some_and(|i| i.state == State::Waiting) {
            p.rgb(YELLOW)
        } else if l.style == Style::Gameboy {
            fg
        } else if s.ended.is_some() {
            p.rgb(RED)
        } else if let Some(status) = status.filter(|i| i.source.is_some()) {
            p.rgb(status.colour)
        } else if let Some(progress) = s.progress {
            p.rgb(match progress.kind {
                subline_terminal_proto::ProgressKind::Error => RED,
                subline_terminal_proto::ProgressKind::Paused => YELLOW,
                _ if l.style == Style::Garden => GREEN,
                _ => ACCENT,
            })
        } else {
            status.map_or(dim, |i| p.rgb(i.colour))
        };
        let title_h = if self.simple || step < 52.0 {
            step
        } else if matches!(l.style, Style::Gameboy | Style::Instrument) {
            22.0
        } else if l.style == Style::Silence {
            28.0
        } else if l.machine {
            26.0
        } else {
            34.0
        };
        let title_y = y + if self.simple || step < 52.0 { 0.0 } else { 3.0 };
        let alert = self.rang(s) || hidden.iter().any(|i| self.rang(&self.sessions[*i]));
        let unseen = self.unseen(s) || hidden.iter().any(|i| self.unseen(&self.sessions[*i]));
        let flag = if marked {
            Some("✓")
        } else if alert {
            Some("!")
        } else if s.muted && s.ended.is_none() {
            Some(super::MUTED)
        } else if unseen {
            Some("•")
        } else if s.ended.is_some() {
            Some("×")
        } else if l.style == Style::Gameboy && (self.simple || step < 52.0) {
            match s.progress.map(|p| p.kind) {
                Some(subline_terminal_proto::ProgressKind::Error) => Some("✕"),
                Some(subline_terminal_proto::ProgressKind::Paused) => Some("‖"),
                _ => None,
            }
        } else {
            None
        };
        let mid = title_y + title_h * 0.5;
        let at = left + indent;
        let x = match l.style {
            Style::Gameboy => {
                if let Some(progress) = s.progress {
                    if progress.kind == subline_terminal_proto::ProgressKind::Indeterminate {
                        for i in 0..3 {
                            l.fill(Rect::new(at + 2.0 + i as f32 * 5.0, mid - 1.0, 3.0, 3.0), fg);
                        }
                    } else {
                        l.battery(at, mid, progress.percent);
                    }
                } else if chosen || here {
                    for i in 0..3 {
                        let half = (3 - i) as f32 * 2.0 - 1.0;
                        l.fill(Rect::new(at + 4.0 + i as f32 * 2.0, mid - half, 2.0, half * 2.0), accent);
                    }
                } else {
                    l.fill(Rect::new(at + 5.0, mid - 2.0, 4.0, 4.0), if status.is_some() { accent } else { p.mix(0.38) });
                }
                at + 25.0
            }
            Style::Silence => {
                if let Some(flag) = flag {
                    l.line(Rect::new(at, title_y, 12.0, title_h), flag, 11.0, accent, Role::Name);
                } else if here || chosen || status.is_some() || s.progress.is_some() {
                    l.shape(Rect::new(at + 2.0, mid - 2.0, 4.0, 4.0), if here || chosen { accent } else { colour }, Shape::Disc);
                }
                at + 14.0
            }
            Style::Garden => {
                l.shape(
                    Rect::new(at, mid - 5.0, 11.0, 10.0),
                    if status.is_some() || s.progress.is_some() || s.ended.is_some() { colour } else { accent },
                    Shape::Leaf,
                );
                at + 18.0
            }
            Style::Instrument => {
                let well = Rect::new(left, y + 2.0, 31.0, step - 4.0);
                l.fill(well, if here || chosen { fg } else { p.mix(0.15) });
                let ink = if here || chosen { p.background } else { fg };
                l.line(Rect::new(left + 4.0, title_y, 24.0, title_h), format!("{:02}", k + 1), 15.0, ink, Role::Detail);
                if let Some(progress) = s.progress.filter(|p| (self.simple || step < 52.0) && p.kind != subline_terminal_proto::ProgressKind::Indeterminate) {
                    let dial = Rect::new(at + 33.0, mid - 5.5, 11.0, 11.0);
                    l.shape(dial, p.mix(0.25), Shape::Dial(1.0));
                    l.shape(dial, colour, Shape::Dial(f32::from(progress.percent.min(100)) / 100.0));
                } else {
                    l.shape(Rect::new(at + 36.0, mid - 3.0, 6.0, 6.0), colour, Shape::Disc);
                }
                at + 47.0
            }
            _ => {
                let prefix = Rect::new(at, title_y, if l.machine { 16.0 } else { 22.0 }, title_h);
                if l.machine && flag.is_none() {
                    l.fill(Rect::new(prefix.x, mid - 5.0, 10.0, 10.0), p.mix(0.38));
                    l.fill(Rect::new(prefix.x + 2.0, mid - 3.0, 6.0, 6.0), colour);
                } else {
                    let number = flag.map(str::to_owned).unwrap_or_else(|| format!("{:02}", k + 1));
                    l.line(prefix, number, 11.0, if here || alert || marked { accent } else { dim }, Role::Detail);
                }
                at + if l.machine { 17.0 } else { 25.0 }
            }
        };
        let end = w - left;
        let time_width = if l.style == Style::Gameboy { 48.0 } else { 36.0 };
        let mut right = end - time_width;
        l.line(Rect::new(right, title_y, time_width, title_h), ago(s.active_ms), 11.0, dim, Role::End);
        if matches!(l.style, Style::Gameboy | Style::Garden | Style::Instrument)
            && let Some(flag) = flag
        {
            let width = if l.style == Style::Gameboy { 16.0 } else { 12.0 };
            right -= width + 1.0;
            l.line(Rect::new(right, title_y, width, title_h), flag, 12.0, if l.style == Style::Gameboy { fg } else { accent }, Role::Detail);
        }
        if !under.is_empty() {
            right -= 32.0;
            let r = Rect::new(right, title_y, 31.0, title_h);
            let text = format!("{}{}", if s.folded { "+" } else { "−" }, under.len());
            l.panel.hits.push((r, Hit::Fold(k)));
            l.line(r, text, 12.0, if l.style == Style::Gameboy { fg } else { accent }, Role::Detail);
        }
        let compact = self.simple || step < 52.0;
        if compact && let Some(status) = status {
            right -= 17.0;
            l.line(Rect::new(right, title_y, 16.0, title_h), self.mark(status), 12.0, colour, Role::Detail);
        }
        let numbered = !s.title.is_empty() && s.name.chars().all(|c| c.is_ascii_digit());
        let title = if numbered { &s.title } else { &s.name };
        let heading = Rect::new(x, title_y, right - x - 4.0, title_h);
        let size = match l.style {
            Style::Silence | Style::Instrument => 14.0,
            Style::Workstation => 15.0,
            _ => 20.0,
        };
        let role = match l.style {
            Style::Instrument => Role::Detail,
            Style::Silence => Role::Name,
            _ if chosen || here => Role::Title,
            _ => Role::Name,
        };
        let effect = |area: Rect| status.filter(|_| area.w > 0.0 && area.right() > 0.0).and_then(|i| self.text_motion(i.state));
        l.label(
            heading,
            title,
            size,
            if compact && status.is_some_and(|i| i.state == State::Waiting) {
                colour
            } else if here && l.style != Style::Gameboy {
                accent
            } else if l.style == Style::Silence {
                p.mix(0.84)
            } else {
                fg
            },
            role,
            if compact && !title.is_empty() { effect(heading) } else { None },
        );
        if !matches!(l.style, Style::Silence | Style::Garden) {
            let sep = if l.machine || l.style == Style::Instrument { 0.24 } else { 0.17 };
            l.fill(Rect::new(left, y + step - 1.0, w - left * 2.0, 1.0), p.mix(sep));
        }
        if compact {
            return;
        }
        let about = status.and_then(|i| i.note(s));
        let folder = s.dir.as_deref().or(s.cwd.as_deref()).map(tui::tilde).unwrap_or_default();
        let note = about.unwrap_or(if numbered || s.title.is_empty() { &folder } else { &s.title });
        let mut parts = Vec::new();
        for (words, _) in self.summary(&hidden) {
            parts.push(words);
        }
        if let Some(status) = status {
            parts.push(self.mark(status).to_string());
        }
        if l.style != Style::Instrument
            && let Some(progress) = s.progress
        {
            parts.push(crate::activity::progress_text(progress));
        }
        for (words, _) in self.lock_words(s) {
            parts.push(words);
        }
        parts.push(note.to_string());
        let sub = title_y + title_h;
        let mut detail_end = end;
        if l.style == Style::Instrument
            && let Some(progress) = s.progress
        {
            detail_end -= 42.0;
            l.line(Rect::new(detail_end, sub - 2.0, 42.0, 20.0), crate::activity::progress_text(progress), 15.0, colour, Role::End);
        }
        let detail = Rect::new(x, sub, detail_end - x, 18.0);
        l.label(detail, parts.join(" "), 12.0, if status.is_some() { colour } else { dim }, Role::Detail, effect(detail));
        let line = match l.style {
            Style::Gameboy => 18.0,
            Style::Workstation => 16.0,
            Style::Instrument => 15.0,
            _ => 17.0,
        };
        for (n, text) in s.tail[s.tail.len().saturating_sub(self.preview)..].iter().enumerate() {
            let from = sub + 19.0 + n as f32 * line;
            if from + line > y + step - 2.0 {
                break;
            }
            l.line(Rect::new(x, from, end - x, line), text, 11.5, if crate::activity::said_before_change(s) { p.mix(0.48) } else { dim }, Role::Detail);
        }
        if !matches!(l.style, Style::Gameboy | Style::Garden | Style::Silence)
            && let Some(progress) = s.progress.filter(|p| p.kind != subline_terminal_proto::ProgressKind::Indeterminate)
        {
            let n = match l.style {
                Style::Instrument => 12,
                Style::Workstation => 24,
                _ => 1,
            };
            let unit = (end - x) / n as f32;
            let pct = progress.percent.min(100) as f32 / 100.0;
            for i in 0..n {
                let bar = Rect::new(x + unit * i as f32, y + step - 6.0, unit - if n > 1 { 2.0 } else { 0.0 }, if n > 1 { 4.0 } else { 2.0 });
                l.fill(bar, p.mix(0.18));
                let fraction = (pct * n as f32 - i as f32).clamp(0.0, 1.0);
                if fraction > 0.0 {
                    l.fill(Rect { w: bar.w * fraction, ..bar }, colour);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::tests::listed;
    use subline_terminal_proto::{Progress, ProgressKind};

    fn panel(picker: &Picker, style: Style) -> Panel {
        let config = Config { style, ..Config::default() };
        picker.panel(Rect::new(8.0, 7.0, 400.0, 660.0), 1.25, &config, &config.palette, true, "")
    }

    fn text_hit(panel: &Panel, word: &str) -> Option<Hit> {
        panel.paint.iter().find_map(|p| match p {
            Paint::Text { text, rect, .. } if text == word => panel.hit(rect.x + rect.w * 0.5, rect.y + rect.h * 0.5),
            _ => None,
        })
    }

    #[test]
    fn the_activity_frame_keeps_the_same_panel_targets() {
        use subline_terminal_proto::{Activity, Status};

        let mut picker = Picker::default();
        let mut list = listed(&["lead", "job<lead"]);
        list[1].status = Some(Status { state: Activity::Busy, note: "building".into(), since_ms: 0 });
        picker.set_sessions(list);
        for style in [Style::Workstation, Style::Garden, Style::Instrument, Style::Silence, Style::Gameboy, Style::Editorial] {
            for motion in [Motion::default(), Motion::at(crate::view::TICK)] {
                picker.begin_frame(Some(motion));
                picker.simple = false;
                let full = panel(&picker, style);
                let glyph = motion.glyph();
                assert_eq!(text_hit(&full, &format!("{glyph} ← job")), Some(Hit::Item(0)));
                assert_eq!(text_hit(&full, &format!("{glyph} building")), Some(Hit::Item(1)));
                picker.simple = true;
                assert_eq!(text_hit(&panel(&picker, style), glyph), Some(Hit::Item(0)));
            }
        }
    }

    #[test]
    fn only_the_visible_waiting_line_is_tinted_and_its_mark_stays_still() {
        use subline_terminal_proto::{Activity, Status};

        let mut picker = Picker::default();
        let mut list = listed(&["review", "saved"]);
        list[0].status = Some(Status { state: Activity::Waiting, note: "승인 요청".into(), since_ms: 0 });
        list[1].status = Some(Status { state: Activity::Done, note: "ready".into(), since_ms: 0 });
        picker.set_sessions(list);
        for simple in [false, true] {
            picker.simple = simple;
            picker.begin_frame(None);
            let still = panel(&picker, Style::Editorial);
            assert!(!picker.work_visible());
            let frame = Motion::default();
            picker.begin_frame(Some(frame));
            let active = panel(&picker, Style::Editorial);
            assert!(picker.work_visible());
            assert_eq!(active.hits, still.hits);
            assert_eq!(active.text(), still.text());
            let moving: Vec<_> = active
                .paint
                .iter()
                .filter_map(|part| match part {
                    Paint::Text { text, effect: Some(effect), .. } => Some((text.as_str(), *effect)),
                    _ => None,
                })
                .collect();
            assert_eq!(moving, [(if simple { "review" } else { "? 승인 요청" }, (frame, State::Waiting))]);
            picker.begin_frame(Some(frame.with_text(TextEffect::Highlight, TextEffect::Off)));
            let disabled = panel(&picker, Style::Editorial);
            assert_eq!(disabled.text(), still.text());
            assert!(!picker.work_visible());
        }
    }

    #[test]
    fn a_childs_error_replaces_the_leads_done_mark_until_the_child_ends() {
        use subline_terminal_proto::{Activity, Exit, Status};

        let mut picker = Picker::default();
        let mut list = listed(&["lead", "job<lead"]);
        list[0].status = Some(Status { state: Activity::Done, note: "finished".into(), since_ms: 0 });
        list[1].status = Some(Status { state: Activity::Error, note: "failed".into(), since_ms: 0 });
        picker.set_sessions(list.clone());
        for style in [Style::Workstation, Style::Garden, Style::Instrument, Style::Silence, Style::Gameboy] {
            picker.simple = false;
            let full = panel(&picker, style);
            assert_eq!(text_hit(&full, "✕ ← job"), Some(Hit::Item(0)));
            assert_eq!(text_hit(&full, "✕ failed"), Some(Hit::Item(1)));
            picker.simple = true;
            assert_eq!(text_hit(&panel(&picker, style), "✕"), Some(Hit::Item(0)));
        }
        list[1].ended = Some(Exit { code: Some(1) });
        picker.set_sessions(list);
        picker.simple = false;
        assert_eq!(text_hit(&panel(&picker, Style::Workstation), "✓ finished"), Some(Hit::Item(0)));
    }

    #[test]
    fn styled_row_names_and_fold_counts_pick_the_drawn_sessions() {
        let picker = Picker { sessions: listed(&["root", "child<root"]), ..Picker::default() };
        for style in [Style::Gameboy, Style::Silence, Style::Garden, Style::Instrument] {
            let panel = panel(&picker, style);
            assert_eq!(text_hit(&panel, "root"), Some(Hit::Item(0)));
            assert_eq!(text_hit(&panel, "child"), Some(Hit::Item(1)));
            assert_eq!(text_hit(&panel, "−1"), Some(Hit::Fold(0)));
        }
    }

    #[test]
    fn compact_gameboy_controls_keep_their_labels_and_search_target() {
        let config = Config { style: Style::Gameboy, ..Config::default() };
        let picker = Picker { query: "abc".into(), ..Picker::default() };
        let panel = picker.panel(Rect::new(0.0, 0.0, 184.0, 300.0), 1.0, &config, &config.palette, true, "");
        assert_eq!(text_hit(&panel, t().side_simple), Some(Hit::Simple));
        assert_eq!(text_hit(&panel, "abc"), Some(Hit::Find));
        assert_eq!(text_hit(&panel, t().tab_settings.trim()), Some(Hit::Tab(Tab::Settings)));
        assert!(panel.paint.iter().all(|p| !matches!(p, Paint::Text { size, bold, .. } if *size != 16.0 || *bold)));
    }

    #[test]
    fn a_gameboy_battery_lights_one_segment_per_quarter_in_either_row_size() {
        let config = Config { style: Style::Gameboy, ..Config::default() };
        let mut picker = Picker { sessions: listed(&["sample"]), ..Picker::default() };
        for simple in [true, false] {
            picker.simple = simple;
            for (percent, expected) in [(0, 0), (25, 1), (74, 2), (100, 4)] {
                picker.sessions[0].progress = Some(Progress { kind: ProgressKind::Normal, percent });
                let panel = picker.panel(Rect::new(0.0, 0.0, 256.0, 320.0), 1.0, &config, &config.palette, false, "");
                let segments: Vec<_> = panel
                    .paint
                    .iter()
                    .filter_map(|p| match p {
                        Paint::Fill(r, colour) if r.w == 3.0 && r.h == 6.0 && panel.hit(r.x, r.y) == Some(Hit::Item(0)) => Some(*colour),
                        _ => None,
                    })
                    .collect();
                assert_eq!(segments.len(), 4);
                assert_eq!(segments.iter().filter(|&&c| c == config.palette.foreground).count(), expected);
            }
        }
    }

    #[test]
    fn silence_marks_the_current_row_with_a_dot_instead_of_a_number() {
        let picker = Picker { sessions: listed(&["home"]), ..Picker::over("home") };
        let panel = panel(&picker, Style::Silence);
        assert!(!panel.text().contains(&String::from("01")));
        assert!(panel.paint.iter().any(|p| matches!(p, Paint::Shape(r, _, Shape::Disc) if panel.hit(r.x, r.y) == Some(Hit::Item(0)))));
    }

    #[test]
    fn a_folded_garden_tree_has_only_its_parent_leaf() {
        let mut picker = Picker { sessions: listed(&["root", "child<root"]), ..Picker::default() };
        let leaves = |panel: &Panel| panel.paint.iter().filter(|p| matches!(p, Paint::Shape(r, _, Shape::Leaf) if r.y >= panel.top)).count();
        assert_eq!(leaves(&panel(&picker, Style::Garden)), 2);
        picker.sessions[0].folded = true;
        assert_eq!(leaves(&panel(&picker, Style::Garden)), 1);
    }

    #[test]
    fn a_compact_instrument_channel_shows_progress_on_its_dial() {
        let mut picker = Picker { sessions: listed(&["sample"]), simple: true, ..Picker::default() };
        picker.sessions[0].progress = Some(Progress { kind: ProgressKind::Normal, percent: 25 });
        let panel = panel(&picker, Style::Instrument);
        assert!(panel.paint.iter().any(|p| matches!(p, Paint::Shape(_, _, Shape::Dial(f)) if *f == 0.25)));
    }
}
