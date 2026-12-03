//! What the window tests read of a window (`$SUBLINE_TERMINAL_PROBE`), as JSON.

use serde::Serialize;

use super::View;
use crate::panes;

/// Left, top, width and height.
pub type Rect = (f32, f32, f32, f32);

/// A pane: its session, where it is in logical pixels, its grid, and how far it looks back.
#[derive(Serialize)]
pub struct Pane {
    pub name: String,
    pub rect: Rect,
    pub cols: u16,
    pub rows: u16,
    pub offset: usize,
    pub scroll_px: f64,
}

/// How the panes share the terminal area: the layout mode, the tree (a pane is its place in
/// `panes`), and the borders (the split's children's places from the root, the child before the
/// border, and its line in logical pixels).
#[derive(Serialize)]
pub struct Layout {
    pub mode: &'static str,
    pub tree: Tree,
    pub borders: Vec<(Vec<usize>, usize, Rect)>,
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum Tree {
    Pane(usize),
    Split { dir: &'static str, children: Vec<(f32, Tree)> },
}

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
    /// The panes in front order, which of them has the keys, and how they are laid out; the
    /// fields about a session are the focused pane's. While the focused pane shows alone
    /// (`alone`), the others have the places they have in the tree.
    pub panes: Vec<Pane>,
    pub focus: usize,
    pub alone: bool,
    pub layout: Layout,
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
        let grid = self.grid_of(self.focus);
        let full = self.full_grid();
        let pane = self.pane();
        let a = self.arrangement();
        let place = self.place_in(&a, self.focus);
        let scale = self.shared.scale;
        let arranged = &a.tiles;
        let order = self.tree.panes();
        let screen = pane.screen.as_ref();
        let places = screen.map(crate::picture::places).unwrap_or_default();
        State {
            name: pane.name.clone(),
            title: self.window_title.clone(),
            picker: self.picker.as_ref().map(|p| p.screen(full.cols, full.rows).text()),
            sidebar: (self.side_shown() > 0 && self.picker.is_none())
                .then(|| self.list.side_screen(self.side_shown() as u16, full.rows, self.side_focus).text()),
            side_focus: self.side_focus,
            browse: self.browse.as_ref().map(|(n, _)| n.clone()),
            ended: pane.ended,
            panes: order
                .iter()
                .filter_map(|id| arranged.tile(*id).map(|tile| (id, tile)))
                .map(|(id, tile)| {
                    let pane = &self.panes[id];
                    let (name, rect) = (pane.name.clone(), logical(tile.rect.tuple(), scale));
                    Pane { name, rect, cols: tile.cols, rows: tile.rows, offset: pane.offset, scroll_px: pane.scroller.px }
                })
                .collect(),
            focus: order.iter().position(|id| *id == self.focus).unwrap_or_default(),
            alone: self.alone(),
            layout: Layout {
                mode: self.tree.mode().name(),
                tree: tree(self.tree.root(), &order),
                borders: arranged.borders.iter().map(|b| (b.node.clone(), b.after, logical(b.line.tuple(), scale))).collect(),
            },
            side_origin: (self.side_origin().0 / scale as f32, self.side_origin().1 / scale as f32),
            lines: screen.map(|s| s.text()).unwrap_or_default(),
            cols: grid.cols,
            rows: grid.rows,
            offset: pane.offset,
            shown_offset: screen.map_or(0, |s| s.offset),
            history: screen.map_or(0, |s| s.history),
            scroll_px: pane.scroller.px,
            unwrap: pane.unwrap,
            along_px: pane.hscroll.px,
            screen_cols: screen.map_or(0, |s| s.cols),
            scrolling: pane.moving() || self.finger.is_some(),
            alt_screen: screen.is_some_and(|s| s.modes.alt_screen),
            bracketed_paste: screen.is_some_and(|s| s.modes.bracketed_paste),
            zoom: pane.zoom,
            pan: pane.pan,
            sharp: pane.sharp,
            badge: self.badge(&a, self.focus).map(|b| logical(b.rect, scale)),
            close: self.topbar().and_then(|t| t.buttons.into_iter().find(|(b, _)| *b == super::TopButton::Close)).map(|(_, l)| logical(l.rect, scale)),
            topbar: self.topbar().map(|t| {
                let words = t.words.iter().skip(1).map(|l| l.text.as_str()).collect::<Vec<_>>().join("");
                (words, t.buttons.iter().map(|(b, l)| (b.name().to_owned(), logical(l.rect, scale))).collect())
            }),
            scrollbar: pane.scrollbar(&self.shared, &place).map(|bar| {
                let (top, height) = bar.thumb(pane.lines_up(&self.shared));
                let s = scale as f32;
                (top / s, height / s, pane.prompt_lines.len() + pane.find.as_ref().map_or(0, |f| f.matches.len()))
            }),
            along_bar: pane.along_bar(&self.shared, &place).map(|bar| {
                let (left, width) = bar.thumb(pane.hscroll.px);
                let s = scale as f32;
                (left / s, width / s, bar.track.1 / s)
            }),
            find: pane.find.as_ref().map(|f| (f.query.clone(), f.matches.len(), f.current)),
            palette: self.commands.as_ref().map(|c| {
                let rows = self.palette_rows().unwrap_or_default();
                let at = rows.first().map_or((0.0, 0.0, 0.0, 0.0), |(_, l)| logical(l[0].rect, scale));
                (c.query.clone(), rows.iter().map(|(_, l)| l[1].text.clone()).collect(), c.selected, at)
            }),
            commands: pane.history.as_ref().map(|h| {
                let rows = self.history_rows(&a, self.focus).unwrap_or_default();
                let mut rows: Vec<_> = rows
                    .iter()
                    .map(|r| (format!("{} {} {}", r.labels[0].text, r.labels[1].text.trim_end(), r.labels[2].text), logical(r.labels[0].rect, scale)))
                    .collect();
                rows.reverse();
                (rows.iter().map(|r| r.0.clone()).collect(), h.selected, rows.iter().map(|r| r.1).collect())
            }),
            context: self.context_line().map(|l| (l[1].text.clone(), logical(l[0].rect, scale))),
            menu: self.menu.as_ref().map(|m| m.items.iter().map(|(item, rect)| (item.words().to_owned(), logical(*rect, scale))).collect()),
            selection: pane.selection.zip(screen).map(|(sel, s)| sel.text(s)),
            copied: None,
            primary: None,
            font_size: self.font_size,
            font: self.shared.fonts.family.clone(),
            background: self.shared.palette.background.iter().map(|v| format!("{:02x}", (v * 255.0).round() as u8)).collect(),
            cell: (self.shared.fonts.cell_width / scale as f32, self.shared.fonts.cell_height / scale as f32),
            pad: self.shared.config.padding,
            origin: {
                let l = self.layout_in(&a);
                (l.origin.0 / scale as f32, l.origin.1 / scale as f32)
            },
            frames: self.frames,
            blinking: screen.is_some_and(|s| s.cursor.blinking),
            cursor_on: self.blink_on,
            pointer: self.pointer_at,
            focused: self.focused,
            size: self.size,
            scale,
            buffer: self.buffer_size(),
            picture_cells: places.len(),
            pictured_cells: places.iter().filter(|(_, p)| pane.pictures.get(p.id).is_some_and(|(_, cols, rows)| p.col < cols && p.row < rows)).count(),
            pictures: pane.pictures.held().into_iter().map(|(id, p)| (id, p.version, p.width, p.height)).collect(),
            textures: Vec::new(),
        }
    }
}

fn tree<T: PartialEq>(node: &panes::Node<T>, order: &[T]) -> Tree {
    match node {
        panes::Node::Pane(pane) => Tree::Pane(order.iter().position(|p| p == pane).unwrap_or_default()),
        panes::Node::Split { dir, children } => Tree::Split { dir: dir.name(), children: children.iter().map(|(share, c)| (*share, tree(c, order))).collect() },
    }
}

fn logical((x, y, w, h): Rect, scale: f64) -> Rect {
    let s = scale as f32;
    (x / s, y / s, w / s, h / s)
}
