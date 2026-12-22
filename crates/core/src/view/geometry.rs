//! Where things are in the window: the buffer, the terminal area the panes share, each pane's
//! place and cells, the sidebar's cells, and the cell under a point.

use super::*;

/// Where each pane is and the context lines over them, worked out once for what needs them
/// together.
pub(super) struct Arrangement {
    pub(super) tiles: panes::Arranged<PaneId>,
    pub(super) lines: Lines,
}

impl Arrangement {
    pub(super) fn tile(&self, id: PaneId) -> &panes::Tile {
        self.tiles.tile(id).expect("every pane is in the layout")
    }
}

impl View {
    pub(super) fn ui(&self) -> Ui<'_> {
        Ui::new(&self.shared.config, &self.shared.palette, self.shared.scale as f32)
    }

    fn header_height(&self) -> f32 {
        match self.shared.config.style {
            config::Style::Classic => self.shared.fonts.cell_height,
            config::Style::Editorial => self.ui().px(32.0),
            config::Style::Workstation => self.ui().px(26.0),
            config::Style::Silence => self.ui().px(24.0),
            config::Style::Garden => self.ui().px(36.0),
            config::Style::Gameboy => self.ui().px(28.0),
            config::Style::Instrument => self.ui().px(28.0),
        }
    }

    /// The window's buffer, pixels at the scale.
    pub fn buffer_size(&self) -> (i32, i32) {
        self.buffer_size_at(self.size)
    }

    /// The buffer for a window of `size` logical pixels, at the scale.
    pub fn buffer_size_at(&self, size: (u32, u32)) -> (i32, i32) {
        let scale = self.shared.scale;
        ((size.0 as f64 * scale).round() as i32, (size.1 as f64 * scale).round() as i32)
    }

    pub fn logical_size(&self) -> (u32, u32) {
        self.size
    }

    /// A line's height, logical pixels: what a wheel that turns finer than its notches is
    /// counted in.
    pub fn line_height(&self) -> f64 {
        self.shared.fonts.cell_height as f64 / self.shared.scale
    }

    /// Where the focused pane is, and what lies over it.
    pub(super) fn place(&self) -> Place {
        self.place_of(self.panes.focus)
    }

    /// Where pane `id` is, and what lies over it.
    pub(super) fn place_of(&self, id: PaneId) -> Place {
        self.place_in(&self.arrangement(), id)
    }

    pub(super) fn place_in(&self, a: &Arrangement, id: PaneId) -> Place {
        let tile = a.tile(id);
        let covered = a.lines.over(id, tile).map_or(0, |(_, r)| (r.h / self.shared.fonts.cell_height).ceil() as usize);
        Place {
            body: tile.body,
            text: tile.text,
            covered,
            overlaid: self.page.is_some(),
            bar_held: matches!(self.pointer.grab, Some(Grab::Bar(held, _)) if held == id),
            along_held: matches!(self.pointer.grab, Some(Grab::Along(held, _)) if held == id),
        }
    }

    /// The room beside the sidebar and below the title bar, in buffer pixels.
    fn workspace(&self) -> Rect {
        let (w, h) = self.buffer_size();
        let top = self.bar_height();
        let left = self.docked_width();
        Rect { x: left, y: top, w: (w as f32 - left).max(0.0), h: (h as f32 - top).max(0.0) }
    }

    /// The meter stays under a covering page so opening Settings never resizes the PTY.
    pub(super) fn meter(&self) -> Option<Rect> {
        if !matches!(self.shared.config.style, config::Style::Workstation | config::Style::Instrument) {
            return None;
        }
        self.meter_in(self.workspace())
    }

    pub(super) fn meter_at(&self, at: (f64, f64)) -> Option<Rect> {
        let (x, y) = ((at.0 * self.shared.scale) as f32, (at.1 * self.shared.scale) as f32);
        self.meter().filter(|r| x >= r.x && x < r.right() && y >= r.y && y < r.bottom())
    }

    fn meter_in(&self, room: Rect) -> Option<Rect> {
        if self.embedded || self.slc_mode() || !self.shared.config.topbar {
            return None;
        }
        let ui = self.ui();
        match ui.style {
            config::Style::Workstation if room.w >= ui.px(400.0) && room.h >= ui.px(320.0) => {
                let h = ui.px(26.0);
                Some(Rect::new(room.x, room.bottom() - h, room.w, h))
            }
            config::Style::Instrument if room.w >= ui.px(380.0) && room.h >= ui.px(360.0) => Some(Rect { h: ui.px(60.0), ..room }),
            _ => None,
        }
    }

    /// The rectangle shared by the panes, excluding persistent window controls.
    pub(super) fn area(&self) -> Rect {
        let mut room = self.workspace();
        if let Some(meter) = self.meter_in(room) {
            if meter.y == room.y {
                room.y = meter.bottom();
            }
            room.h -= meter.h;
        }
        room
    }

    /// The sidebar rule sits in the pane's left padding. Reserve any part that does not
    /// fit so the rule never covers the first column of text.
    pub(super) fn side_end(&self, cols: usize) -> f32 {
        if cols == 0 {
            return 0.0;
        }
        let fonts = &self.shared.fonts;
        let cell = (self.pad() + (cols - 1) as f32 * fonts.cell_width, 0.0, fonts.cell_width, fonts.cell_height);
        let line = crate::boxes::shapes('│', cell).into_iter().flatten().find_map(|s| match s {
            crate::boxes::Shape::Rect(x, _, width, ..) => Some(x + (width - self.pad()).max(0.0)),
            crate::boxes::Shape::Tri(_) => None,
        });
        line.unwrap_or(cell.0 + cell.2)
    }

    /// What the panes share.
    pub(super) fn room(&self) -> panes::Room {
        let cell = (self.shared.fonts.cell_width, self.shared.fonts.cell_height);
        panes::Room { area: self.area(), cell, pad: self.pad(), header: self.header_height() }
    }

    /// Where each pane shown is, and the borders between them: the focused one alone while it
    /// is zoomed or the window too narrow for every pane, then with the others' headers.
    pub(super) fn arranged(&self) -> panes::Arranged<PaneId> {
        let room = self.room();
        if let Some(titled) = self.titled() {
            return titled;
        }
        if self.alone() { self.panes.tree.arrange_alone(self.panes.focus, room) } else { self.panes.tree.arrange(room) }
    }

    /// Where each pane is and the context lines over them.
    pub(super) fn arrangement(&self) -> Arrangement {
        let tiles = self.arranged();
        let lines = self.lines_in(&tiles);
        Arrangement { tiles, lines }
    }

    /// The grid that fits pane `id`, as its session is told it: of a folded one, the grid it has
    /// with the focus.
    pub(super) fn grid_of(&self, id: PaneId) -> Size {
        let a = self.arranged();
        let tile = a.tile(id).expect("every pane is in the layout");
        let shown = (tile.folded || self.panes.tree.is_shut(id)).then(|| self.panes.tree.tile_awake(id, self.panes.tree.least_room(self.room()))).flatten();
        self.grid_in(&shown.unwrap_or(*tile))
    }

    pub(super) fn grid_in(&self, tile: &panes::Tile) -> Size {
        let fonts = &self.shared.fonts;
        Size { cols: tile.cols, rows: tile.rows, cell_width: fonts.cell_width as u16, cell_height: fonts.cell_height as u16 }
    }

    /// The margin round the text, physical pixels.
    pub(super) fn pad(&self) -> f32 {
        self.shared.pad()
    }

    /// Where the screen drawn goes: the settings' over the whole window, else the focused
    /// pane's.
    pub(super) fn cell_grid(&self) -> CellGrid {
        self.cell_grid_in(&self.arrangement())
    }

    pub(super) fn cell_grid_in(&self, a: &Arrangement) -> CellGrid {
        if self.page.is_some() { self.window_cell_grid() } else { self.pane_cell_grid_in(a, self.panes.focus) }
    }

    /// Cells from the window's top left, inside the margin and below the topbar.
    pub(super) fn window_cell_grid(&self) -> CellGrid {
        let cell = (self.shared.fonts.cell_width, self.shared.fonts.cell_height);
        let (pad, top) = (self.pad(), self.bar_height());
        CellGrid { origin: (pad, pad + top), pad, top, cell, scale: self.shared.scale as f32, shift: 0.0 }
    }

    /// Where pane `id`'s screen goes: its cells, scrolled and moved along.
    pub(super) fn pane_cell_grid_in(&self, a: &Arrangement, id: PaneId) -> CellGrid {
        let pane = &self.panes.all[&id];
        let place = self.place_in(a, id);
        let window = self.window_cell_grid();
        let browsed = id == self.panes.focus && self.sidebar.browse.is_some();
        let shift = match (&pane.screen, &self.page) {
            (Some(screen), None) if !browsed => pane.history.shift(screen.offset, window.cell.1 as f64) as f32,
            _ => 0.0,
        };
        let along = pane.hscroll.px.clamp(0.0, pane.max_hscroll(&self.shared, &place)) as f32;
        CellGrid { origin: (place.text.x - along, place.text.y), shift, ..window }
    }

    /// A styled list occupies logical pixels, not a number of columns in the PTY.
    pub(super) fn styled(&self) -> bool {
        self.shared.config.style != config::Style::Classic
    }

    pub(super) fn docked_width(&self) -> f32 {
        if !self.styled() {
            return self.side_end(self.side_cols());
        }
        let w = (self.shared.config.ui_sidebar_width * self.shared.scale as f32).round();
        if self.sidebar.expanded && !self.slc_mode() && w <= self.side_space() { w } else { 0.0 }
    }

    pub(super) fn panel_area(&self) -> Option<Rect> {
        if !self.styled() || self.page.is_some() {
            return None;
        }
        let (w, h) = self.buffer_size();
        let width =
            if self.sidebar.drawer { (self.shared.config.ui_sidebar_width * self.shared.scale as f32).round().min(w as f32) } else { self.docked_width() };
        let y = self.bar_height();
        (width > 0.0).then(|| Rect::new(0.0, y, width, (h as f32 - y).max(0.0)))
    }

    pub(super) fn side_space(&self) -> f32 {
        let (cell, pad) = ((self.shared.fonts.cell_width, self.shared.fonts.cell_height), self.pad());
        let least = if self.panes.all.len() > 1 { self.panes.tree.least(cell, pad, self.header_height()).0 } else { 40.0 * cell.0 + 2.0 * pad };
        self.buffer_size().0 as f32 - least
    }

    pub(super) fn panel(&self) -> Option<picker::panel::Panel> {
        let area = self.panel_area()?;
        Some(self.sidebar.list.panel(area, self.shared.scale as f32, &self.shared.config, &self.shared.palette, self.sidebar.focused, &self.ime.preedit))
    }

    /// Cells the sidebar takes at the left: none when it is collapsed, or the window has no
    /// room for it and the least the terminal takes beside it.
    pub(super) fn side_cols(&self) -> usize {
        if self.styled() {
            return 0;
        }
        let w = self.shared.config.sidebar_width as usize;
        if self.sidebar.expanded && !self.slc_mode() && w <= self.side_room() { w } else { 0 }
    }

    /// The most cells the sidebar can take and leave the terminal the least it takes: 40 cells
    /// for one pane, the panes' least for more.
    pub(super) fn side_room(&self) -> usize {
        let room = self.side_space();
        let cell = self.window_cell_grid().cell;
        let mut cols = ((room / cell.0 + 1e-3).floor().max(0.0)) as usize;
        while cols > 0 && self.side_end(cols) > room + 1e-3 {
            cols -= 1;
        }
        cols
    }

    /// Cells the list is drawn in at the left: beside the session, or over it as a drawer.
    pub(super) fn side_shown(&self) -> usize {
        if self.styled() {
            return 0;
        }
        match self.side_cols() {
            0 if self.sidebar.drawer => (self.shared.config.sidebar_width as usize).min(self.full_grid().cols as usize),
            cols => cols,
        }
    }

    /// The list's column across from a surface point, a fraction of one too.
    pub(super) fn side_col(&self, x: f64) -> f64 {
        (x * self.shared.scale - self.pad() as f64) / self.shared.fonts.cell_width as f64
    }

    /// The last sidebar cell can extend past its rule into the first terminal cell.
    pub(super) fn before_terminal_text(&self, x: f64, cols: usize) -> bool {
        x * self.shared.scale < f64::from(self.side_end(cols) + self.pad())
    }

    /// The sidebar's place: where its first cell is, buffer pixels.
    pub(super) fn side_origin(&self) -> (f32, f32) {
        if self.styled() { (0.0, self.bar_height()) } else { self.window_cell_grid().origin }
    }

    /// The location inside a sidebar, in the coordinates used to draw it.
    pub(super) fn side_point(&self, at: (f64, f64)) -> Option<SidePoint> {
        if let Some(area) = self.panel_area() {
            let (x, y) = ((at.0 * self.shared.scale) as f32, (at.1 * self.shared.scale) as f32);
            return (x >= 0.0 && x < area.right() && y >= area.y && y < area.bottom()).then_some(SidePoint::Pixel(x, y));
        }
        self.side_cell(at).map(|(r, c)| SidePoint::Cell(r, c))
    }

    /// The sidebar's cell at a surface point, when it is shown there and the list is not over it.
    fn side_cell(&self, (x, y): (f64, f64)) -> Option<(usize, usize)> {
        let cols = self.side_shown();
        if cols == 0 || self.page.is_some() {
            return None;
        }
        let (ox, oy) = self.side_origin();
        let l = self.window_cell_grid();
        let col = (x * self.shared.scale - ox as f64) / l.cell.0 as f64;
        let row = (y * self.shared.scale - oy as f64) / l.cell.1 as f64;
        (col >= 0.0 && row >= 0.0 && (col as usize) < cols && (self.sidebar.drawer || self.before_terminal_text(x, cols)))
            .then_some((row as usize, col as usize))
    }

    /// Reserve space only on the settings page. Its preview is not an input target and
    /// never changes the room reported to a session.
    pub(super) fn settings_preview(&self) -> Option<Rect> {
        if self.page.as_ref()?.tab != picker::Tab::Settings {
            return None;
        }
        let (w, h) = self.buffer_size();
        let top = self.bar_height() + self.ui().px(26.0);
        let cw = self.shared.fonts.cell_width;
        let editions = self.page.as_ref()?.edition_preview().is_some();
        let min_cols = if editions { crate::settings::EDITION_COLS } else { crate::settings::PANE_COLS };
        let width = if editions {
            self.ui().px(256.0)
        } else if self.styled() {
            self.ui().px(self.shared.config.ui_sidebar_width)
        } else {
            self.pad() + cw * self.shared.config.sidebar_width.floor()
        };
        let left = w as f32 - width;
        (left >= 2.0 * self.pad() + min_cols as f32 * cw && h as f32 - top >= (9.0 * self.shared.fonts.cell_height + 2.0 * self.pad()).max(self.ui().px(220.0)))
            .then(|| Rect::new(left, top, width, h as f32 - top))
    }

    /// The grid that fits the page, shared by drawing, the probe and input.
    pub(super) fn page_grid(&self) -> Size {
        let mut grid = self.full_grid();
        if let Some(area) = self.settings_preview() {
            grid.cols = ((area.x - 2.0 * self.pad()) / self.shared.fonts.cell_width).floor() as u16;
        }
        grid
    }

    /// The grid that fits the window.
    pub(super) fn full_grid(&self) -> Size {
        let (w, h) = self.buffer_size();
        let (pad, top, cell) = (self.pad(), self.bar_height(), (self.shared.fonts.cell_width, self.shared.fonts.cell_height));
        let cols = ((w as f32 - 2.0 * pad) / cell.0).floor().max(2.0) as u16;
        let rows = ((h as f32 - 2.0 * pad - top) / cell.1).floor().max(1.0) as u16;
        Size { cols, rows, cell_width: cell.0 as u16, cell_height: cell.1 as u16 }
    }

    /// The terminal topbar takes no room in an embedded view or the workbench,
    /// even when the window normally draws its own controls.
    pub(super) fn bar_height(&self) -> f32 {
        if self.embedded || self.slc_mode() { 0.0 } else { self.shared.bar_height() }
    }

    /// Whether a surface point falls in a rectangle of buffer pixels.
    pub(super) fn inside(&self, (x, y): (f64, f64), r: Rect) -> bool {
        let s = self.shared.scale;
        let (x, y) = ((x * s) as f32, (y * s) as f32);
        x >= r.x && x <= r.right() && y >= r.y && y <= r.bottom()
    }

    /// How far the focused pane can be moved along.
    #[cfg(test)]
    pub(super) fn max_hscroll(&self) -> f64 {
        self.max_hscroll_of(self.panes.focus)
    }

    /// How far pane `id` can be moved along.
    pub(super) fn max_hscroll_of(&self, id: PaneId) -> f64 {
        self.panes.all[&id].max_hscroll(&self.shared, &self.place_of(id))
    }

    /// The row and column of pane `id` under a surface point, with how far into the cell it is,
    /// kept on its screen.
    fn grid_at(&self, id: PaneId, (x, y): (f64, f64)) -> Option<(f64, f64)> {
        let pane = &self.panes.all[&id];
        let screen = pane.screen.as_ref()?;
        let a = self.arrangement();
        let (l, body) = (self.pane_cell_grid_in(&a, id), a.tile(id).body);
        let s = self.shared.scale;
        let (x, y) = (
            (x * s - body.x as f64 - pane.pan.0 as f64) / pane.magnified as f64 + body.x as f64,
            (y * s - body.y as f64 - pane.pan.1 as f64) / pane.magnified as f64 + body.y as f64,
        );
        let col = ((x - l.origin.0 as f64) / l.cell.0 as f64).clamp(0.0, screen.cols as f64 - 0.001);
        let row = (y - l.origin.1 as f64 - l.shift as f64) / l.cell.1 as f64 + screen.above as f64;
        let row = if id == self.panes.focus && self.page.is_none() { self.active_gap().map_or(row, |g| g.source(row, col as usize)) } else { row };
        Some((row.clamp(screen.above as f64, screen.rows as f64 - 0.001), col))
    }

    pub(super) fn cell_at(&self, id: PaneId, at: (f64, f64)) -> Option<selection::Point> {
        self.grid_at(id, at).map(|(row, col)| (row as usize, col as usize))
    }

    /// The cell of pane `id` under a surface point as a program counts it: on the screen shown,
    /// from 0.
    fn screen_cell(&self, id: PaneId, at: (f64, f64)) -> Option<(usize, usize)> {
        let above = self.panes.all[&id].screen.as_ref()?.above as usize;
        self.cell_at(id, at).map(|(row, col)| (col, row - above))
    }

    /// Where the mouse is as the program in pane `id` hears it: the cell, or the pixel of the
    /// cells as their size was told when it asked for pixels (1016).
    pub(super) fn mouse_at(&self, id: PaneId, at: (f64, f64)) -> Option<(usize, usize)> {
        let screen = self.panes.all[&id].screen.as_ref()?;
        if !screen.modes.sgr_pixels {
            return self.screen_cell(id, at);
        }
        let (row, col) = self.grid_at(id, at)?;
        let cell = self.grid_of(id);
        Some(((col * cell.cell_width as f64) as usize, ((row - screen.above as f64) * cell.cell_height as f64) as usize))
    }
}
