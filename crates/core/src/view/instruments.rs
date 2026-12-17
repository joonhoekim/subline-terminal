//! The Workstation meter counts the same marks as the sessions list, not guesses from the clock.

use super::*;

impl View {
    pub(super) fn instruments(&self, a: &Arrangement) -> Vec<Label> {
        let Some(r) = self.meter().filter(|_| self.page.is_none()) else { return Vec::new() };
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
            let Some((activity, _)) = crate::activity::shown(session) else { continue };
            counts[match activity {
                proto::Activity::Busy => 0,
                proto::Activity::Waiting => 1,
                proto::Activity::Done => 2,
                proto::Activity::Error => 3,
                proto::Activity::Idle => continue,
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
            labels.push(Label::patch(Rect::new(x + gap, y, side, side), colour, 1.0));
            x += gap * 2.0 + side;
            labels.push(text(tag, x, w, if counts[i] == 0 { ui.muted } else { p.foreground }));
            x += w + gap;
            labels.push(Label::patch(Rect { x, w: unit, ..r }, ui.rule, 1.0));
        }
        labels
    }
}
