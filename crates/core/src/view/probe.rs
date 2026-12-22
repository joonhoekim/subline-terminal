//! What the window tests read of a window (`$SUBLINE_TERMINAL_PROBE`), as JSON.

use serde::Serialize;
use subline_terminal_proto::Exit;

use super::View;
use crate::{panes, rect::Rect};

/// A rectangle as the JSON has it: left, top, width and height.
pub(crate) type Xywh = (f32, f32, f32, f32);

/// A pane: its session, where it is in logical pixels, its grid, and how far it looks back.
#[derive(Serialize)]
pub(crate) struct Pane {
    pub(crate) name: String,
    pub(crate) rect: Xywh,
    pub(crate) cols: u16,
    pub(crate) rows: u16,
    pub(crate) offset: usize,
    pub(crate) scroll_px: f64,
    /// It shows its header alone.
    pub(crate) folded: bool,
}

/// How the panes share the terminal area: the layout mode, the tree (a pane is its place in
/// `panes`), and the borders (the split's children's places from the root, the child before the
/// border, and its line in logical pixels).
#[derive(Serialize)]
pub(crate) struct Layout {
    pub(crate) mode: &'static str,
    pub(crate) tree: Tree,
    pub(crate) borders: Vec<(Vec<usize>, usize, Xywh)>,
}

#[derive(Serialize)]
#[serde(untagged)]
pub(crate) enum Tree {
    Pane(usize),
    Split { dir: &'static str, children: Vec<(f32, Tree)> },
}

/// A mark of something passing between two panes' sessions: the sessions it goes from and to,
/// its kind (`typed`, `read`), how far along it is (0 to 1), and its way in logical pixels.
#[derive(Serialize)]
pub(crate) struct Flow {
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) kind: &'static str,
    pub(crate) far: f32,
    pub(crate) way: Vec<(f32, f32)>,
}

#[derive(Serialize)]
pub(crate) struct State {
    pub(crate) name: String,
    pub(crate) title: String,
    /// The settings' page's rows while it is up.
    pub(crate) picker: Option<Vec<String>>,
    /// The list's rows while it is shown, beside the session or over it; whether it has the
    /// keys; the session looked at from it; how the session shown ended, once it has.
    pub(crate) sidebar: Option<Vec<String>>,
    pub(crate) side_focus: bool,
    pub(crate) browse: Option<String>,
    pub(crate) ended: Option<Exit>,
    /// The panes in front order, which of them has the keys, and how they are laid out; the
    /// fields about a session are the focused pane's. While the focused pane shows alone
    /// (`alone`), the others have the places they have in the tree.
    pub(crate) panes: Vec<Pane>,
    pub(crate) focus: usize,
    pub(crate) alone: bool,
    pub(crate) layout: Layout,
    /// The marks on their way between panes.
    pub(crate) flows: Vec<Flow>,
    /// The list's first cell, logical pixels.
    pub(crate) side_origin: (f32, f32),
    /// The rows drawn, trailing blanks cut.
    pub(crate) lines: Vec<String>,
    pub(crate) cols: u16,
    pub(crate) rows: u16,
    pub(crate) offset: usize,
    /// The offset of the screen the daemon last sent.
    pub(crate) shown_offset: usize,
    pub(crate) history: usize,
    pub(crate) scroll_px: f64,
    /// Long lines shown whole, how far along the view is (buffer pixels), and the screen's width
    /// in cells.
    pub(crate) unwrap: bool,
    pub(crate) along_px: f64,
    pub(crate) screen_cols: u16,
    pub(crate) scrolling: bool,
    pub(crate) alt_screen: bool,
    pub(crate) bracketed_paste: bool,
    pub(crate) zoom: f32,
    pub(crate) pan: (f32, f32),
    pub(crate) sharp: bool,
    /// "New output" shown, x, y, width, height in logical pixels.
    pub(crate) badge: Option<Xywh>,
    /// The title bar's close button, when the window draws a bar.
    pub(crate) close: Option<Xywh>,
    /// The topbar's words, and its buttons and where each is, logical pixels.
    pub(crate) topbar: Option<(String, Vec<(String, Xywh)>)>,
    pub(crate) selection: Option<String>,
    /// The menu's items and where each is, logical pixels.
    pub(crate) menu: Option<Vec<(String, Xywh)>>,
    /// The scrollbar while it shows: the thumb's top and height, logical pixels, and its ticks.
    pub(crate) scrollbar: Option<(f32, f32, usize)>,
    /// The bar along the bottom while it shows: the thumb's left and width, and the track's top,
    /// logical pixels.
    pub(crate) along_bar: Option<(f32, f32, f32)>,
    /// The find bar: what is looked for, how many were found, which is shown.
    pub(crate) find: Option<(String, usize, usize)>,
    /// The command palette: what is typed, the words of the rows shown (the chosen one's place in
    /// what is found) and where the first is, logical pixels.
    pub(crate) palette: Option<(String, Vec<String>, usize, Xywh)>,
    /// The command history shown: each row's words (the newest last), the chosen one's place
    /// in the history (0 the newest), and where each row is, logical pixels.
    pub(crate) commands: Option<(Vec<String>, usize, Vec<Xywh>)>,
    /// The line along the pane's bottom: its words, and where it is in logical pixels.
    pub(crate) context: Option<(String, Xywh)>,
    pub(crate) copied: Option<String>,
    /// What the web viewer says over a page that has loaded, empty for nothing (where the viewer
    /// is drawn by the window).
    pub(crate) page: Option<String>,
    /// What this window made the primary selection.
    pub(crate) primary: Option<String>,
    pub(crate) font_size: f32,
    /// The family the text is in.
    pub(crate) font: String,
    pub(crate) background: String,
    /// A cell, the padding round the grid and where the first cell is, logical pixels.
    pub(crate) cell: (f32, f32),
    pub(crate) pad: f32,
    pub(crate) origin: (f32, f32),
    pub(crate) frames: u64,
    /// The cursor blinks, and whether it shows now.
    pub(crate) blinking: bool,
    pub(crate) cursor_on: bool,
    /// Where the pointer was last seen on the window, logical pixels.
    pub(crate) pointer: (f64, f64),
    pub(crate) focused: bool,
    /// Logical size and output scale.
    pub(crate) size: (u32, u32),
    pub(crate) scale: f64,
    /// The buffer drawn, pixels.
    pub(crate) buffer: (i32, i32),
    /// Cells of the screen that are parts of pictures, and of those the ones whose picture is
    /// here to draw.
    pub(crate) picture_cells: usize,
    pub(crate) pictured_cells: usize,
    /// The pictures held: id, version, width and height in pixels.
    pub(crate) pictures: Vec<(u32, u32, u32, u32)>,
    /// The pictures the window has as textures, id and version (where it draws them).
    pub(crate) textures: Vec<(u32, u32)>,
}

impl View {
    /// The view's state for the window tests; the window fills in the textures it holds.
    pub(crate) fn probe_state(&self) -> State {
        let grid = self.grid_of(self.panes.focus);
        let full = self.page_grid();
        let pane = self.pane();
        let a = self.arrangement();
        let place = self.place_in(&a, self.panes.focus);
        let scale = self.shared.scale;
        let arranged = &a.tiles;
        let order = self.panes.tree.panes();
        let screen = pane.screen.as_ref();
        let places = screen.map(crate::picture::places).unwrap_or_default();
        State {
            name: pane.name.clone(),
            title: self.window_title.clone(),
            picker: self.page.as_ref().map(|p| p.screen(full.cols, full.rows).text()),
            sidebar: self.panel().map(|p| p.text()).or_else(|| {
                (self.side_shown() > 0 && self.page.is_none())
                    .then(|| self.sidebar.list.side_screen(self.side_shown() as u16, full.rows, self.sidebar.focused).text())
            }),
            side_focus: self.sidebar.focused,
            browse: self.sidebar.browse.as_ref().map(|(n, _)| n.clone()),
            ended: pane.ended,
            panes: order
                .iter()
                .filter_map(|id| arranged.tile(*id).map(|tile| (id, tile)))
                .map(|(id, tile)| {
                    let pane = &self.panes.all[id];
                    let (name, rect) = (pane.name.clone(), logical(tile.rect, scale));
                    Pane { name, rect, cols: tile.cols, rows: tile.rows, offset: pane.history.offset(), scroll_px: pane.history.motion.px, folded: tile.folded }
                })
                .collect(),
            focus: order.iter().position(|id| *id == self.panes.focus).unwrap_or_default(),
            alone: self.alone(),
            layout: Layout {
                mode: self.panes.tree.mode().name(),
                tree: tree(self.panes.tree.root(), &order),
                borders: arranged.borders.iter().map(|b| (b.node.clone(), b.after, logical(b.line, scale))).collect(),
            },
            flows: self
                .flows_shown(&a)
                .into_iter()
                .map(|m| Flow {
                    from: self.panes.all[&m.from].name.clone(),
                    to: self.panes.all[&m.to].name.clone(),
                    kind: match m.kind {
                        subline_terminal_proto::MessageKind::Typed => "typed",
                        subline_terminal_proto::MessageKind::Read => "read",
                    },
                    far: m.far,
                    way: m.way.into_iter().map(|(x, y)| (x / scale as f32, y / scale as f32)).collect(),
                })
                .collect(),
            side_origin: (self.side_origin().0 / scale as f32, self.side_origin().1 / scale as f32),
            lines: screen.map(|s| s.text()).unwrap_or_default(),
            cols: grid.cols,
            rows: grid.rows,
            offset: pane.history.offset(),
            shown_offset: screen.map_or(0, |s| s.offset),
            history: screen.map_or(0, |s| s.history),
            scroll_px: pane.history.motion.px,
            unwrap: pane.unwrap,
            along_px: pane.hscroll.px,
            screen_cols: screen.map_or(0, |s| s.cols),
            scrolling: pane.moving() || self.touch.finger.is_some(),
            alt_screen: screen.is_some_and(|s| s.modes.alt_screen),
            bracketed_paste: screen.is_some_and(|s| s.modes.bracketed_paste),
            zoom: pane.magnified,
            pan: pane.pan,
            sharp: pane.sharp,
            badge: self.badge(&a, self.panes.focus).map(|b| logical(b.rect, scale)),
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
                (left / s, width / s, bar.track.y / s)
            }),
            find: pane.find.as_ref().map(|f| (f.query.clone(), f.matches.len(), f.current)),
            palette: self.palette.as_ref().map(|c| {
                let rows = self.palette_rows().unwrap_or_default();
                let at = rows.first().map_or((0.0, 0.0, 0.0, 0.0), |(_, l)| logical(l[0].rect, scale));
                (c.query.clone(), rows.iter().map(|(_, l)| l[1].text.clone()).collect(), c.selected, at)
            }),
            commands: pane.command_history.as_ref().map(|h| {
                let rows = self.history_rows(&a, self.panes.focus).unwrap_or_default();
                let mut rows: Vec<_> = rows
                    .iter()
                    .map(|r| (format!("{} {} {}", r.labels[0].text, r.labels[1].text.trim_end(), r.labels[2].text), logical(r.labels[0].rect, scale)))
                    .collect();
                rows.reverse();
                (rows.iter().map(|r| r.0.clone()).collect(), h.selected, rows.iter().map(|r| r.1).collect())
            }),
            context: self.context().zip(self.context_line()).map(|(c, l)| (c.words, logical(l[0].rect, scale))),
            menu: self.pointer.menu.as_ref().map(|m| m.items.iter().map(|(item, rect)| (item.words().to_owned(), logical(*rect, scale))).collect()),
            selection: pane.selection.zip(screen).map(|(sel, s)| sel.text(s)),
            copied: self.shared.copied.clone(),
            page: self.page_says.clone(),
            primary: self.shared.selected.clone(),
            font_size: self.font_size,
            font: self.shared.fonts.family.clone(),
            background: self.shared.palette.background.iter().map(|v| format!("{:02x}", (v * 255.0).round() as u8)).collect(),
            cell: (self.shared.fonts.cell_width / scale as f32, self.shared.fonts.cell_height / scale as f32),
            pad: self.shared.config.padding,
            origin: {
                let l = self.cell_grid_in(&a);
                (l.origin.0 / scale as f32, l.origin.1 / scale as f32)
            },
            frames: self.frames,
            blinking: screen.is_some_and(|s| self.shared.config.blinks(&s.cursor)),
            cursor_on: self.cursor_on(),
            pointer: self.pointer.at,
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

fn logical(r: Rect, scale: f64) -> Xywh {
    let s = scale as f32;
    (r.x / s, r.y / s, r.w / s, r.h / s)
}
