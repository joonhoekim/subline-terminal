//! The Workstation totals and the Instrument pane selector read the same status as the sessions list.

use super::*;
use proto::activity::State;

impl View {
    pub(super) fn instruments(&self, a: &Arrangement) -> Vec<Label> {
        let Some(r) = self.meter().filter(|_| self.page.is_none()) else { return Vec::new() };
        if self.shared.config.style == config::Style::Instrument {
            return self.channels(r).flat_map(|channel| self.channel_labels(channel, a)).collect();
        }
        let ui = self.ui();
        let p = &self.shared.palette;
        let unit = ui.px(1.0);
        let gap = ui.px(10.0);
        let side = ui.px(7.0);
        let cw = (ui.px(7.0) * self.shared.config.ui_scale).min(ui.px(10.0));
        let mut labels = vec![Label::patch(r, ui.surface, 1.0), Label::patch(Rect { h: unit, ..r }, ui.rule, 1.0)];
        let text =
            |text: String, x, w, fg| Label { text, rect: Rect { x, w, ..r }, lettering: ui.text(13.0, true), fg, bg: ui.surface, bold: false, alpha: 0.0 };
        let pane = a.tile(self.panes.focus);
        let grid = format!("{} × {}", pane.cols, pane.rows);
        let right = r.right() - (tui::width(&grid) + 2) as f32 * cw;
        labels.push(Label::patch(Rect { x: right, w: unit, ..r }, ui.rule, 1.0));
        labels.push(text(grid, right, r.right() - right, p.foreground));
        let mut counts = [0usize; 4];
        for session in &self.sidebar.list.sessions {
            let Some(activity) = self.sidebar.list.own_activity(session) else { continue };
            counts[match activity {
                State::Working => 0,
                State::Waiting => 1,
                State::Done => 2,
                State::Error => 3,
                State::Idle | State::Monitoring => continue,
            }] += 1;
        }
        let colours = [ui.accent, p.rgb(tui::YELLOW), p.rgb(tui::GREEN), p.rgb(tui::RED)];
        let names = lang::t().meter_labels;
        let parts = counts.map(|n| format!("{n:02}"));
        let total = |compact: bool| {
            (0..4)
                .map(|i| {
                    let cells = parts[i].len() + if compact { 1 } else { tui::width(names[i]) } + 1;
                    gap * 3.0 + side + cells as f32 * cw
                })
                .sum::<f32>()
        };
        let compact = total(false) > right - r.x;
        let marks = ["▸", "?", "✓", "×"];
        let mut x = r.x;
        for i in 0..4 {
            let word = if compact { marks[i] } else { names[i] };
            let tag = format!("{} {}", word, parts[i]);
            let w = tui::width(&tag) as f32 * cw;
            if x + gap * 3.0 + side + w > right {
                break;
            }
            let colour = if counts[i] == 0 { ui.rule } else { colours[i] };
            let y = r.y + ((r.h - side) / 2.0).round();
            let alpha = if i == 0 && counts[i] > 0 { self.sidebar.list.lamp(State::Working) } else { 1.0 };
            labels.push(Label::patch(Rect::new(x + gap, y, side, side), colour, alpha));
            x += gap * 2.0 + side;
            labels.push(text(tag, x, w, if counts[i] == 0 { ui.muted } else { p.foreground }));
            x += w + gap;
            labels.push(Label::patch(Rect { x, w: unit, ..r }, ui.rule, 1.0));
        }
        labels
    }
}

struct Channel {
    index: usize,
    id: PaneId,
    rect: Rect,
}

impl View {
    /// The pane order is stable across focus changes. Keep the bank containing the focus
    /// in sight without making the selector taller or moving the other panes.
    fn channels(&self, r: Rect) -> impl Iterator<Item = Channel> {
        let ids = self.panes.tree.panes();
        let per_bank = ((r.w / self.ui().px(182.0)).floor() as usize).clamp(1, ids.len());
        let focus = ids.iter().position(|&id| id == self.panes.focus).unwrap_or_default();
        let start = focus / per_bank * per_bank;
        let count = per_bank.min(ids.len() - start);
        let edge = move |i: usize| r.x + (r.w * i as f32 / count as f32).round();
        ids.into_iter().enumerate().skip(start).take(count).map(move |(index, id)| {
            let x = edge(index - start);
            Channel { index, id, rect: Rect { x, w: edge(index - start + 1) - x, ..r } }
        })
    }

    pub(super) fn channel_at(&self, at: (f64, f64)) -> Option<PaneId> {
        if self.shared.config.style != config::Style::Instrument || self.page.is_some() {
            return None;
        }
        let r = self.meter_at(at)?;
        let x = (at.0 * self.shared.scale) as f32;
        self.channels(r).find(|c| x < c.rect.right()).map(|c| c.id)
    }

    fn channel_labels(&self, Channel { index, id, rect: r }: Channel, a: &Arrangement) -> Vec<Label> {
        use crate::style::Shape;
        let ui = self.ui();
        let p = &self.shared.palette;
        let active = id == self.panes.focus;
        let hover = self.pointer.hover == Some(Target::Channel(id));
        let (bg, ink, dim) =
            if active { (p.foreground, p.background, p.mix(0.24)) } else { (if hover { p.mix(0.17) } else { ui.surface }, p.foreground, ui.muted) };
        let unit = ui.px(1.0);
        let mut out = vec![Label::patch(r, bg, 1.0), Label::patch(Rect { w: unit, ..r }, ui.rule, 1.0)];
        let pane = &self.panes.all[&id];
        let info = self.info_of(id);
        let progress = info.and_then(|i| i.progress);
        let status = info.and_then(|i| self.sidebar.list.indicator(i));
        let lamp = if active { ink } else { status.map_or(ui.muted, |i| p.rgb(i.colour)) };
        let tag = |rect, text, fg, size, mono| Label { rect, text, fg, bg, lettering: ui.text(size, mono), alpha: 0.0, bold: true };
        let dial = Rect::new(r.x + ui.px(10.0), r.y + ui.px(10.0), ui.px(40.0), ui.px(40.0));
        if let Some(progress) = progress.filter(|p| p.kind != proto::ProgressKind::Indeterminate) {
            out.push(Label::shape(dial, if active { p.mix(0.70) } else { p.mix(0.22) }, Shape::Dial(1.0)));
            out.push(Label::shape(dial, lamp, Shape::Dial(progress.percent as f32 / 100.0)));
        } else {
            out.push(Label::shape(dial, if active { p.mix(0.82) } else { p.mix(0.14) }, Shape::Disc));
        }
        out.push(tag(dial.inset(ui.px(4.0)), format!("{:02}", index + 1), ink, 15.0, true));
        let x = dial.right() + ui.px(10.0);
        let w = r.right() - x - ui.px(9.0);
        let title = Rect::new(x, r.y + ui.px(5.0), w, ui.px(24.0));
        out.push(Label { text: pane.name.clone(), rect: title, lettering: ui.inline(16.0, false, 0.0, false), bg, fg: ink, bold: true, alpha: 0.0 });
        let tile = a.tile(id);
        let mut value = status.map_or_else(String::new, |i| {
            if let Some(source) = &i.source {
                return format!("{} {source}", self.sidebar.list.mark(i));
            }
            let labels = lang::t().meter_labels;
            match i.state {
                State::Working => labels[0],
                State::Waiting => labels[1],
                State::Done => labels[2],
                State::Error => labels[3],
                State::Monitoring | State::Idle => i.mark,
            }
            .to_owned()
        });
        if let Some(progress) = progress {
            if !value.is_empty() {
                value.push_str("  ");
            }
            value.push_str(&crate::activity::progress_text(progress));
        }
        if value.is_empty() {
            let size = pane.sent.unwrap_or_else(|| self.grid_in(tile));
            value = format!("{} × {}", size.cols, size.rows);
        }
        let y = r.y + ui.px(30.0);
        let intensity = status.map_or(1.0, |i| self.sidebar.list.lamp(i.state));
        let light = std::array::from_fn(|i| lamp[i] * intensity + bg[i] * (1.0 - intensity));
        out.push(Label::shape(Rect::new(x, y + ui.px(6.0), ui.px(7.0), ui.px(7.0)), light, Shape::Disc));
        let offset = ui.px(13.0);
        out.push(Label {
            text: value,
            rect: Rect::new(x + offset, y, w - offset, ui.px(19.0)),
            lettering: ui.inline(12.0, true, 0.0, false),
            bg,
            fg: dim,
            bold: false,
            alpha: 0.0,
        });
        let height = ui.px(3.0);
        let strip = Rect { y: r.bottom() - height, h: height, ..r };
        out.push(Label::patch(strip, ui.rule, 1.0));
        if active {
            let w = (r.w * self.focus_transition.as_ref().map_or(1.0, |t| 0.12 + 0.88 * t.fraction)).round();
            out.push(Label::patch(Rect { x: r.x + ((r.w - w) * 0.5).round(), w, ..strip }, ui.accent, 1.0));
        }
        out
    }
}
