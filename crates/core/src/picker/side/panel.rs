//! The sidebar outside the terminal grid. Drawing, picking and reordering use the same
//! rectangles. The layout is in logical pixels until `finish` snaps edges to buffer pixels.

use super::*;
use crate::{
    config::{Config, Style},
    palette::{Palette, Rgb},
    rect::Rect,
};

pub(crate) enum Paint {
    Fill(Rect, Rgb),
    Text { rect: Rect, text: String, fg: Rgb, size: f32, mono: bool, bold: bool, right: bool },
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
        let Some(Paint::Text { rect, text, size, right, .. }) = self.paint.get_mut(i) else {
            return;
        };
        let width = if text.is_empty() { 0.0 } else { fonts.panel_line(text, false, true, *size, rect.h).width };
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

    fn line(&mut self, rect: Rect, text: impl Into<String>, size: f32, fg: Rgb, role: Role) {
        let text = text.into();
        if !text.is_empty() && rect.w > 0.0 {
            let mono = matches!(role, Role::Detail | Role::End);
            let bold = matches!(role, Role::Title);
            let right = matches!(role, Role::End);
            let size = (size * self.scale).min(rect.h);
            self.panel.paint.push(Paint::Text { rect, text, fg, size, mono, bold, right });
        }
    }

    fn button(&mut self, rect: Rect, words: &str, hit: Hit, selected: bool) {
        self.panel.hits.push((rect, hit));
        let p = self.palette;
        let hot = self.lit.filter(|(h, _)| *h == hit);
        let inverted = selected || hot.is_some_and(|(_, down)| down);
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
        panel.paint.retain_mut(|p| match p {
            Paint::Fill(r, _) => snap(r),
            Paint::Text { rect, size, .. } => {
                *size *= scale;
                snap(rect)
            }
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
        let top = if compact {
            68.0
        } else if machine {
            88.0
        } else {
            104.0
        };
        let footer = if compact { 32.0 } else { 46.0 };
        let step = if self.simple {
            if machine { 28.0 } else { 36.0 }
        } else if machine {
            62.0 + 16.0 * self.preview as f32
        } else {
            72.0 + 17.0 * self.preview as f32
        };
        let available = (h - top - footer).max(0.0);
        let step = step.min(available.max(24.0));
        let room = (available / step).floor() as usize;
        let mut l = Layout {
            palette: p,
            machine,
            scale: config.ui_scale,
            width: w,
            height: h,
            lit: self.lit,
            panel: Panel { preview_fonts: None, paint: vec![], hits: vec![], top, step, caret: None, search: None },
        };
        l.fill(Rect::new(0.0, 0.0, w, h), p.mix(if machine { 0.045 } else { 0.017 }));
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
        if let Some(Mark::Gap { above, depth }) = landing {
            let gap = above.map_or(0, |k| k + 1);
            if (first..=first + room).contains(&gap) {
                let x = 8.0 + depth.min(MAX_INDENT) as f32 * 10.0;
                l.fill(Rect::new(x, top + (gap - first) as f32 * step - 2.0, w - x - 4.0, 2.0), p.rgb(ACCENT));
            }
        }
        if total > room {
            let unit = (h - top - footer) / total as f32;
            l.fill(Rect::new(w - 4.0, top + unit * first as f32, 3.0, unit * room as f32), p.mix(0.45));
        }
        l.fill(Rect::new(w - 1.0, 0.0, 1.0, h), p.mix(if machine { 0.48 } else { 0.24 }));
        l.finish(area, scale)
    }

    fn panel_controls(&self, l: &mut Layout, focused: bool, preedit: &str, footer: f32) {
        let (p, w, h, top) = (l.palette, l.width, l.height, l.panel.top);
        let accent = p.rgb(if l.machine { ACCENT } else { RED });
        let pad = if l.machine { 10.0 } else { 15.0 };
        let y = (top - 44.0) * 0.5;
        let title = t().tab_sessions.trim();
        let title = if l.machine { title.to_uppercase() } else { title.to_owned() };
        l.line(
            Rect::new(pad, 0.0, w - pad - 80.0, y * 2.0),
            title,
            if l.machine { 17.0 } else { 24.0 },
            if focused { accent } else { p.foreground },
            Role::Title,
        );
        l.button(Rect::new(w - 70.0, y - 11.0, 60.0, 22.0), t().side_simple, Hit::Simple, self.simple);
        let x = pad - 4.0;
        let split = (w * 0.55).round();
        let y = top - 40.0;
        let new = if self.query.trim().is_empty() { t().new_session.into() } else { (t().new_session_named)(self.query.trim()) };
        l.button(Rect::new(x, y, split - x - 3.0, 24.0), &format!("+ {new}"), Hit::New, false);
        if focused || !self.query.is_empty() {
            let input = Rect::new(split, y, w - split - x, 24.0);
            l.fill(input, p.mix(0.09));
            if focused {
                l.panel.search = Some(l.panel.paint.len());
            }
            l.panel.paint.push(Paint::Text {
                rect: input.inset(4.0),
                text: format!("{}{}", self.query, if focused { preedit } else { "" }),
                fg: p.foreground,
                size: (12.0 * l.scale).min(16.0),
                mono: true,
                bold: false,
                right: false,
            });
            l.panel.hits.push((input, Hit::Find));
        } else {
            l.button(Rect::new(split, y, w - split - x, 24.0), t().side_find, Hit::Find, false);
        }
        let rule = if l.machine { p.mix(0.35) } else { p.mix(0.7) };
        l.fill(Rect::new(pad, top - 8.0, w - pad * 2.0, 1.0), rule);
        l.fill(Rect::new(pad, h - footer, w - pad * 2.0, 1.0), rule);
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
        let here = self.bar(row.index, &hidden) == Some(ACCENT);
        let accent = p.rgb(if l.machine { ACCENT } else { RED });
        let fg = p.foreground;
        let dim = p.mix(0.67);
        let indent = (row.depth.min(MAX_INDENT) as f32 * 11.0).min((w - 168.0).max(0.0));
        let left = if l.machine { 9.0 } else { 14.0 };
        let bound = Rect::new(0.0, y, w - 3.0, step - 1.0);
        l.panel.hits.push((bound, Hit::Item(k)));
        if chosen || here || hot {
            l.fill(
                bound,
                p.mix(if chosen {
                    0.19
                } else if hot {
                    0.12
                } else {
                    0.07
                }),
            );
        }
        if self.bar(row.index, &hidden).is_some() {
            l.fill(Rect::new(0.0, y + 2.0, 3.0, step - 5.0), if here { accent } else { p.mix(0.28) });
        }
        let status = crate::activity::shown(s);
        let colour = if s.ended.is_some() {
            p.rgb(RED)
        } else if let Some(progress) = s.progress {
            p.rgb(match progress.kind {
                subline_terminal_proto::ProgressKind::Error => RED,
                subline_terminal_proto::ProgressKind::Paused => YELLOW,
                _ => ACCENT,
            })
        } else {
            status.map(|(state, _)| p.rgb(state_colour(state))).unwrap_or(dim)
        };
        let title_h = if self.simple || step < 52.0 {
            step
        } else if l.machine {
            26.0
        } else {
            34.0
        };
        let title_y = y + if self.simple || step < 52.0 { 0.0 } else { 3.0 };
        let alert = self.rang(s) || hidden.iter().any(|i| self.rang(&self.sessions[*i]));
        let unseen = self.unseen(s) || hidden.iter().any(|i| self.unseen(&self.sessions[*i]));
        let number = if marked {
            "✓".into()
        } else if alert {
            "!".into()
        } else if unseen {
            "•".into()
        } else if s.ended.is_some() {
            "×".into()
        } else {
            format!("{:02}", k + 1)
        };
        let prefix = Rect::new(left + indent, title_y, if l.machine { 16.0 } else { 22.0 }, title_h);
        if l.machine && !marked && !alert && !unseen && s.ended.is_none() {
            let mid = title_y + title_h * 0.5;
            l.fill(Rect::new(prefix.x, mid - 5.0, 10.0, 10.0), p.mix(0.38));
            l.fill(Rect::new(prefix.x + 2.0, mid - 3.0, 6.0, 6.0), colour);
        } else {
            l.line(prefix, number, 11.0, if here || alert || marked { accent } else { dim }, Role::Detail);
        }
        let x = left + indent + if l.machine { 17.0 } else { 25.0 };
        let end = w - left;
        let time = ago(s.active_ms);
        let mut right = end - 36.0;
        l.line(Rect::new(right, title_y, 36.0, title_h), time, 11.0, dim, Role::End);
        if !under.is_empty() {
            right -= 32.0;
            let r = Rect::new(right, title_y, 31.0, title_h);
            let text = format!("{}{}", if s.folded { "+" } else { "−" }, under.len());
            l.panel.hits.push((r, Hit::Fold(k)));
            l.line(r, text, 12.0, accent, Role::Detail);
        }
        let numbered = !s.title.is_empty() && s.name.chars().all(|c| c.is_ascii_digit());
        let title = if numbered { &s.title } else { &s.name };
        let heading = Rect::new(x, title_y, right - x - 4.0, title_h);
        let name = title.to_string();
        l.line(heading, name, if l.machine { 15.0 } else { 20.0 }, if here { accent } else { fg }, if chosen || here { Role::Title } else { Role::Name });
        let sep = if l.machine { 0.24 } else { 0.17 };
        l.fill(Rect::new(left, y + step - 1.0, w - left * 2.0, 1.0), p.mix(sep));
        if self.simple || step < 52.0 {
            return;
        }
        let about = s.status.as_ref().map(|said| said.note.as_str()).filter(|note| status.is_some() && !note.is_empty());
        let folder = s.dir.as_deref().or(s.cwd.as_deref()).map(tui::tilde).unwrap_or_default();
        let note = about.unwrap_or(if numbered || s.title.is_empty() { &folder } else { &s.title });
        let mut parts = Vec::new();
        for (words, _) in self.summary(&hidden) {
            parts.push(words);
        }
        if let Some((_, mark)) = status {
            parts.push(mark.to_string());
        }
        if let Some(progress) = s.progress {
            parts.push(crate::activity::progress_text(progress));
        }
        for (words, _) in self.lock_words(s) {
            parts.push(words);
        }
        parts.push(note.to_string());
        let sub = title_y + title_h;
        l.line(Rect::new(x, sub, end - x, 18.0), parts.join(" "), 12.0, if status.is_some() { colour } else { dim }, Role::Detail);
        let line = if l.machine { 16.0 } else { 17.0 };
        for (n, text) in s.tail[s.tail.len().saturating_sub(self.preview)..].iter().enumerate() {
            let from = sub + 19.0 + n as f32 * line;
            if from + line > y + step - 2.0 {
                break;
            }
            l.line(Rect::new(x, from, end - x, line), text, 11.5, if crate::activity::said_before_change(s) { p.mix(0.48) } else { dim }, Role::Detail);
        }
        if let Some(progress) = s.progress {
            let n = if l.machine { 24 } else { 1 };
            let unit = (end - x) / n as f32;
            let pct = progress.percent.min(100) as f32 / 100.0;
            for i in 0..n {
                let bar = Rect::new(x + unit * i as f32, y + step - 6.0, unit - if l.machine { 2.0 } else { 0.0 }, if l.machine { 4.0 } else { 2.0 });
                l.fill(bar, p.mix(0.18));
                let fraction = (pct * n as f32 - i as f32).clamp(0.0, 1.0);
                if fraction > 0.0 {
                    l.fill(Rect { w: bar.w * fraction, ..bar }, colour);
                }
            }
        }
    }
}
