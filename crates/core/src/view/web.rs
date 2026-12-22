//! Inline HTML takes one line in the program's screen. The viewer makes
//! room in the displayed cells only, so folding never writes to the PTY.
use super::*;

#[derive(Default)]
pub(super) struct Inline {
    pub(super) updated: bool,
    seen: Vec<String>,
    link: Option<String>,
    height: Option<f64>,
    scroll: Option<f64>,
}

/// Rows above the anchor move up, those below move down. In a nested
/// terminal only the columns belonging to the document move.
#[derive(Clone, Copy)]
pub(super) struct Gap {
    pub(super) row: usize,
    pub(super) left: usize,
    pub(super) right: usize,
    pub(super) up: usize,
    pub(super) down: usize,
    overflow: usize,
}

impl Gap {
    pub(super) fn rows(self) -> usize {
        self.up + 1 + self.down
    }

    pub(super) fn source(self, row: f64, col: usize) -> f64 {
        if !(self.left..self.right).contains(&col) {
            row
        } else if row < self.row as f64 - self.up as f64 {
            row + self.up as f64
        } else if row >= (self.row + self.down + 1) as f64 {
            row - self.down as f64
        } else {
            self.row as f64
        }
    }

    pub(super) fn displayed(self, row: usize, col: usize) -> usize {
        if !(self.left..self.right).contains(&col) {
            row
        } else if row < self.row {
            row.saturating_sub(self.up)
        } else {
            row + self.down
        }
    }

    pub(super) fn apply(self, screen: &mut Screen) {
        let cols = usize::from(screen.cols);
        let cells = &mut screen.cells;
        if self.up > 0 {
            for to in 0..self.row.saturating_sub(self.up) {
                let (dst, src) = cells.split_at_mut((to + self.up) * cols);
                dst[to * cols + self.left..to * cols + self.right].clone_from_slice(&src[self.left..self.right]);
            }
        }
        if self.down > 0 {
            for to in (self.row + self.down + 1..usize::from(screen.rows)).rev() {
                let (src, dst) = cells.split_at_mut(to * cols);
                let start = (to - self.down) * cols;
                dst[self.left..self.right].clone_from_slice(&src[start + self.left..start + self.right]);
            }
        }
        for row in self.row.saturating_sub(self.up)..=(self.row + self.down).min(usize::from(screen.rows) - 1) {
            for cell in &mut cells[row * cols + self.left..row * cols + self.right] {
                cell.c = ' ';
                cell.flags = 0;
                cell.extra = None;
                cell.link = None;
                cell.bg = proto::Color::Background;
            }
        }
        let cursor = &mut screen.cursor;
        let row = self.displayed(cursor.row as usize, cursor.col as usize);
        cursor.visible &= row < screen.rows as usize && !(usize::from(cursor.row) < self.up && (self.left..self.right).contains(&usize::from(cursor.col)));
        cursor.row = row.min(screen.rows.saturating_sub(1) as usize) as u16;
    }
}

impl View {
    /// Candidates need a separate short-lived grant in the local cache.
    pub fn take_inline_offer(&mut self) -> Option<String> {
        if !std::mem::take(&mut self.inline.updated) || self.machine.is_some() {
            return None;
        }
        let screen = self.pane().screen.as_ref()?;
        if screen.links.is_empty() {
            self.inline.seen.clear();
            return None;
        }
        let mut seen = Vec::new();
        let mut offer = None;
        for link in &screen.links {
            if !link.starts_with("slt-web:") || !link.contains("#inline") || proto::web_key(link).is_none() {
                continue;
            }
            if !self.inline.seen.contains(link)
                && self.shared.config.web_auto_open
                && screen.offset == 0
                && self.web_area(link).is_some_and(|a| a[2] >= 175. && a[5] - a[4] >= 65.)
            {
                offer = Some(link.clone());
            }
            seen.push(link.clone());
        }
        self.inline.seen = seen;
        offer
    }

    /// Match the gap in the grid to the browser actually shown by the window.
    pub fn set_inline_web(&mut self, link: Option<&str>) {
        let link = link.filter(|s| s.contains("#inline"));
        if self.inline.link.as_deref() != link {
            self.inline.link = link.map(str::to_owned);
            self.inline.height = None;
            self.inline.scroll = None;
            self.changed();
        }
    }

    /// User height in logical pixels, rounded to rows at the current zoom.
    pub fn resize_inline_web(&mut self, height: f64) {
        if self.inline.link.is_some() && height.is_finite() {
            self.inline.height = Some(height.max(0.));
            self.inline.scroll = None;
            self.changed();
        }
    }

    /// Consume the rows inserted by the window before moving into PTY history.
    pub(super) fn scroll_inline(&mut self, id: PaneId, lines: f64) -> f64 {
        if id != self.panes.focus || self.pane().history.offset() > 0 {
            return lines;
        }
        let Some(gap) = self.active_gap() else {
            return lines;
        };
        let max = gap.overflow as f64;
        let was = self.inline.scroll.unwrap_or(gap.up as f64).min(max);
        let now = (was + lines).clamp(0., max);
        if was != now {
            self.inline.scroll = Some(now);
            self.changed();
        }
        lines - (now - was)
    }

    pub(super) fn active_gap(&self) -> Option<Gap> {
        let link = self.inline.link.as_deref()?;
        let a = self.arrangement();
        let place = self.place_in(&a, self.panes.focus);
        let ch = self.shared.fonts.cell_height * self.pane().magnified;
        self.web_gap(link, ch, place.text.h)
    }

    pub(super) fn web_gap(&self, link: &str, ch: f32, space: f32) -> Option<Gap> {
        let initial = proto::inline_height(link.split_once('#')?.1)?;
        let screen = self.pane().screen.as_ref()?;
        let cols = screen.cols as usize;
        let index = screen.links.iter().position(|s| s == link)?;
        let at = screen.cells.iter().position(|c| c.link.map(usize::from) == Some(index))?;
        let (row, left) = (at.checked_div(cols)?, at % cols);
        let first = usize::from(screen.above);
        let total = ((space / ch).round() as usize).min(usize::from(screen.rows).saturating_sub(first));
        if total < 5 || !(first..first + total).contains(&row) {
            return None;
        }
        let occupied = |c: &proto::Cell| !matches!(c.c, ' ' | '\0');
        let right = (left + 1..cols)
            .find(|&col| {
                let c = &screen.cells[row * cols + col];
                c.link.map(usize::from) != Some(index) && occupied(c)
            })
            .unwrap_or(cols);
        let active = self.inline.link.as_deref() == Some(link);
        let requested = self.inline.height.filter(|_| active).map(|h| (h * self.shared.scale / ch as f64).round() as usize).unwrap_or(if initial == 0 {
            total / 2
        } else {
            initial
        });
        let rows = requested.clamp(4, total.saturating_sub(2).max(4));
        let bottom = first + total;
        let free = (row + 1..bottom)
            .rev()
            .take_while(|&r| {
                !(screen.cursor.visible && screen.cursor.row as usize == r) && !screen.cells[r * cols + left..r * cols + right].iter().any(occupied)
            })
            .count();
        let overflow = (rows - 1).saturating_sub(free);
        let above = overflow.min(row - first);
        let default_up = above.max((row + rows).saturating_sub(bottom));
        let up = self.inline.scroll.filter(|_| active).map_or(default_up, |up| (up.round() as usize).min(overflow));
        Some(Gap { row, left, right, up, down: rows - 1 - up, overflow })
    }
}
