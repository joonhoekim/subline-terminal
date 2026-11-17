//! What the window tests read of a window (`$SUBLINE_TERMINAL_PROBE`), as JSON.

use serde::Serialize;

use super::View;

/// Left, top, width and height.
pub type Rect = (f32, f32, f32, f32);

#[derive(Serialize)]
pub struct State {
    pub name: String,
    pub title: String,
    /// The settings' page's rows while it is up.
    pub picker: Option<Vec<String>>,
    /// The list's rows while it is shown, beside the session or over it; whether it has the
    /// keys; the session looked at from it; the session shown ended, with its code.
    pub sidebar: Option<Vec<String>>,
    pub side_focus: bool,
    pub browse: Option<String>,
    pub ended: Option<Option<i32>>,
    /// The list's first cell, logical pixels.
    pub side_origin: (f32, f32),
    /// The rows drawn, trailing blanks cut.
    pub lines: Vec<String>,
    pub cols: u16,
    pub rows: u16,
    pub offset: usize,
    /// The offset of the screen the daemon last sent.
    pub shown_offset: usize,
    pub history: usize,
    pub scroll_px: f64,
    /// Long lines shown whole, how far along the view is (buffer pixels), and the screen's width
    /// in cells.
    pub unwrap: bool,
    pub along_px: f64,
    pub screen_cols: u16,
    pub scrolling: bool,
    pub alt_screen: bool,
    pub bracketed_paste: bool,
    pub zoom: f32,
    pub pan: (f32, f32),
    pub sharp: bool,
    /// "New output" shown, x, y, width, height in logical pixels.
    pub badge: Option<Rect>,
    /// The title bar's close button, when the window draws a bar.
    pub close: Option<Rect>,
    /// The topbar's words, and its buttons and where each is, logical pixels.
    pub topbar: Option<(String, Vec<(String, Rect)>)>,
    pub selection: Option<String>,
    /// The menu's items and where each is, logical pixels.
    pub menu: Option<Vec<(String, Rect)>>,
    /// The scrollbar while it shows: the thumb's top and height, logical pixels, and its ticks.
    pub scrollbar: Option<(f32, f32, usize)>,
    /// The bar along the bottom while it shows: the thumb's left and width, and the track's top,
    /// logical pixels.
    pub along_bar: Option<(f32, f32, f32)>,
    /// The find bar: what is looked for, how many were found, which is shown.
    pub find: Option<(String, usize, usize)>,
    /// The command palette: what is typed, the words of the rows shown (the chosen one's place in
    /// what is found) and where the first is, logical pixels.
    pub palette: Option<(String, Vec<String>, usize, Rect)>,
    /// The command history shown: each row's words (the newest last), the chosen one's place
    /// in the history (0 the newest), and where each row is, logical pixels.
    pub commands: Option<(Vec<String>, usize, Vec<Rect>)>,
    /// The line along the pane's bottom: its words, and where it is in logical pixels.
    pub context: Option<(String, Rect)>,
    pub copied: Option<String>,
    /// What this window made the primary selection.
    pub primary: Option<String>,
    pub font_size: f32,
    /// The family the text is in.
    pub font: String,
    pub background: String,
    /// A cell, the padding round the grid and where the first cell is, logical pixels.
    pub cell: (f32, f32),
    pub pad: f32,
    pub origin: (f32, f32),
    pub frames: u64,
    /// The program asked for a blinking cursor, and whether it shows now.
    pub blinking: bool,
    pub cursor_on: bool,
    /// Where the pointer was last seen on the window, logical pixels.
    pub pointer: (f64, f64),
    pub focused: bool,
    /// Logical size and output scale.
    pub size: (u32, u32),
    pub scale: f64,
    /// The buffer drawn, pixels.
    pub buffer: (i32, i32),
    /// Cells of the screen that are parts of pictures, and of those the ones whose picture is
    /// here to draw.
    pub picture_cells: usize,
    pub pictured_cells: usize,
    /// The pictures held: id, version, width and height in pixels.
    pub pictures: Vec<(u32, u32, u32, u32)>,
    /// The pictures the window has as textures, id and version (where it draws them).
    pub textures: Vec<(u32, u32)>,
}

impl View {
    /// The view's state for the window tests; the window fills in what it put on the
    /// clipboard and the primary selection.
    pub fn probe_state(&self) -> State {
        let grid = self.grid();
        let screen = self.screen.as_ref();
        let places = screen.map(crate::picture::places).unwrap_or_default();
        State {
            name: self.name.clone(),
            title: self.window_title.clone(),
            picker: self.picker.as_ref().map(|p| p.screen(self.full_grid().cols, grid.rows).text()),
            sidebar: (self.side_shown() > 0 && self.picker.is_none())
                .then(|| self.list.side_screen(self.side_shown() as u16, grid.rows, self.side_focus).text()),
            side_focus: self.side_focus,
            browse: self.browse.as_ref().map(|(n, _)| n.clone()),
            ended: self.ended,
            side_origin: (self.side_origin().0 / self.scale as f32, self.side_origin().1 / self.scale as f32),
            lines: screen.map(|s| s.text()).unwrap_or_default(),
            cols: grid.cols,
            rows: grid.rows,
            offset: self.offset,
            shown_offset: screen.map_or(0, |s| s.offset),
            history: screen.map_or(0, |s| s.history),
            scroll_px: self.scroller.px,
            unwrap: self.unwrap,
            along_px: self.hscroll.px,
            screen_cols: screen.map_or(0, |s| s.cols),
            scrolling: self.scroller.is_moving()
                || self.hscroll.is_moving()
                || self.panner.iter().any(crate::scroll::Scroller::is_moving)
                || self.finger.is_some(),
            alt_screen: screen.is_some_and(|s| s.modes.alt_screen),
            bracketed_paste: screen.is_some_and(|s| s.modes.bracketed_paste),
            zoom: self.zoom,
            pan: self.pan,
            sharp: self.sharp,
            badge: self.badge().map(|b| logical(b.rect, self.scale)),
            close: self.topbar().and_then(|t| t.buttons.into_iter().find(|(b, _)| *b == super::TopButton::Close)).map(|(_, l)| logical(l.rect, self.scale)),
            topbar: self.topbar().map(|t| {
                let words = t.words.iter().skip(1).map(|l| l.text.as_str()).collect::<Vec<_>>().join("");
                (words, t.buttons.iter().map(|(b, l)| (b.name().to_owned(), logical(l.rect, self.scale))).collect())
            }),
            scrollbar: self.scrollbar().map(|bar| {
                let (top, height) = bar.thumb(self.lines_up());
                let s = self.scale as f32;
                (top / s, height / s, self.prompt_lines.len() + self.find.as_ref().map_or(0, |f| f.matches.len()))
            }),
            along_bar: self.along_bar().map(|bar| {
                let (left, width) = bar.thumb(self.hscroll.px);
                let s = self.scale as f32;
                (left / s, width / s, bar.track.1 / s)
            }),
            find: self.find.as_ref().map(|f| (f.query.clone(), f.matches.len(), f.current)),
            palette: self.commands.as_ref().map(|c| {
                let rows = self.palette_rows().unwrap_or_default();
                let at = rows.first().map_or((0.0, 0.0, 0.0, 0.0), |(_, l)| logical(l[0].rect, self.scale));
                (c.query.clone(), rows.iter().map(|(_, l)| l[1].text.clone()).collect(), c.selected, at)
            }),
            commands: self.history.as_ref().map(|h| {
                let rows = self.history_rows().unwrap_or_default();
                let mut rows: Vec<_> = rows
                    .iter()
                    .map(|r| (format!("{} {} {}", r.labels[0].text, r.labels[1].text.trim_end(), r.labels[2].text), logical(r.labels[0].rect, self.scale)))
                    .collect();
                rows.reverse();
                (rows.iter().map(|r| r.0.clone()).collect(), h.selected, rows.iter().map(|r| r.1).collect())
            }),
            context: self.context_line().map(|l| (l[1].text.clone(), logical(l[0].rect, self.scale))),
            menu: self.menu.as_ref().map(|m| m.items.iter().map(|(item, rect)| (item.words().to_owned(), logical(*rect, self.scale))).collect()),
            selection: self.selection.zip(screen).map(|(sel, s)| sel.text(s)),
            copied: None,
            primary: None,
            font_size: self.font_size,
            font: self.fonts.family.clone(),
            background: self.palette.background.iter().map(|v| format!("{:02x}", (v * 255.0).round() as u8)).collect(),
            cell: (self.fonts.cell_width / self.scale as f32, self.fonts.cell_height / self.scale as f32),
            pad: self.config.padding,
            origin: {
                let l = self.layout();
                (l.origin.0 / self.scale as f32, l.origin.1 / self.scale as f32)
            },
            frames: self.frames,
            blinking: screen.is_some_and(|s| s.cursor.blinking),
            cursor_on: self.blink_on,
            pointer: self.pointer_at,
            focused: self.focused,
            size: self.size,
            scale: self.scale,
            buffer: self.buffer_size(),
            picture_cells: places.len(),
            pictured_cells: places.iter().filter(|(_, p)| self.pictures.get(p.id).is_some_and(|(_, cols, rows)| p.col < cols && p.row < rows)).count(),
            pictures: self.pictures.held().into_iter().map(|(id, p)| (id, p.version, p.width, p.height)).collect(),
            textures: Vec::new(),
        }
    }
}

fn logical((x, y, w, h): Rect, scale: f64) -> Rect {
    let s = scale as f32;
    (x / s, y / s, w / s, h / s)
}
