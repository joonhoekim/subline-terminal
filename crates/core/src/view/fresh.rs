//! Where the output that came while the user was away begins: a line above its first row, and
//! the way there. The daemon tells the place (`Notice::New`), since it alone knows when the
//! user left the session on every window.

use super::*;

impl View {
    /// The line above the first row that is new on pane `id`'s screen, while it is in sight.
    pub(super) fn fresh_line(&self, a: &Arrangement, id: PaneId) -> Option<Label> {
        let pane = &self.panes.all[&id];
        let covered = self.page.is_some() || (id == self.panes.focus && self.sidebar.browse.is_some()) || pane.command_history.is_some();
        let up = pane.fresh.filter(|_| self.shared.config.mark_new && !covered)?;
        let screen = pane.screen.as_ref().filter(|s| !s.modes.alt_screen)?;
        let row = (screen.offset + screen.rows as usize).checked_sub(up + 1).filter(|row| *row < screen.rows as usize)?;
        let row = self.active_gap().filter(|_| id == self.panes.focus).map_or(row, |gap| gap.displayed(row, 0));
        let (grid, body) = (self.pane_cell_grid_in(a, id), a.tile(id).body);
        let (z, ch) = (pane.magnified, grid.cell.1);
        let page = body.y * (1.0 - z) + pane.pan.1;
        let y = (grid.origin.1 + grid.shift + (row as f32 - screen.above as f32) * ch) * z + page;
        let h = self.shared.scale.round().max(1.0) as f32;
        // Above a row at the very top it goes into the margin, or onto the row where there is none.
        let y = if y >= body.y { (y - h).round().max(body.y) } else { y };
        (y >= body.y && y + h <= body.bottom()).then(|| Label::patch(Rect { y, h, ..body }, self.shared.palette.cursor, 0.8))
    }

    /// `new-output`: the first row that is new at the pane's top, or why there is none to go to.
    pub(super) fn go_to_new_output(&mut self) {
        let place = self.place();
        match self.pane().fresh {
            Some(up) => {
                let (pane, shared) = self.parts();
                pane.show_line(shared, &place, up, true);
            }
            None => self.tell(lang::t().no_new_output.into(), Tone::Look, TOLD_FOR),
        }
    }
}
