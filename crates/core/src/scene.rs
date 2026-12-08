//! A frame as the GPU draws it, whichever API that is: cell backgrounds and decorations as flat
//! quads, glyphs as quads from one RGBA atlas. Each vertex is position, atlas position, colour
//! and mode (0 flat, 1 a glyph mask tinted, 2 a glyph's own colours), FLOATS floats. Pictures in
//! cells are quads of the same kind (mode 2), each picture's from a texture of its own.

use std::{collections::HashMap, sync::Arc};

use cosmic_text::CacheKey;
use subline_terminal_proto::{Cell, CursorShape, Screen, flags};

use crate::{
    font::{self, Face, Fonts},
    palette::{Palette, Rgb},
    panes::Rect,
    picture::{self, Pictures},
};

pub const ATLAS: i32 = 2048;
pub const FLOATS: usize = 9;

/// Text on a patch of colour over the screen, buffer pixels.
pub(crate) struct Label {
    pub(crate) text: String,
    pub(crate) rect: Rect,
    pub(crate) bg: Rgb,
    pub(crate) fg: Rgb,
    pub(crate) bold: bool,
    /// The patch's opacity.
    pub(crate) alpha: f32,
}

/// Where the grid starts and how big a cell is, in buffer pixels.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Layout {
    /// Where the first cell's corner is.
    pub(crate) origin: (f32, f32),
    /// The margin kept clear around the rows.
    pub(crate) pad: f32,
    /// The title bar's height above it all, when the window draws one.
    pub(crate) top: f32,
    pub(crate) cell: (f32, f32),
    pub(crate) scale: f32,
    /// How far down the rows are drawn: part of a line scrolled, or pulled past an end.
    pub(crate) shift: f32,
}

/// What the frame shows, besides the fonts, the palette and the atlas: the panes, each drawn
/// through its own zoom and clipped to its own rectangle, then what lies over them as it is.
pub(crate) struct Content<'a> {
    /// Buffer pixels.
    pub(crate) size: (i32, i32),
    pub(crate) panes: Vec<PaneContent<'a>>,
    /// Over the panes and under the sidebar: the panes' headers, the borders between them, the
    /// panes without the keys dimmed, and where a pane dragged would dock.
    pub(crate) chrome: &'a [Label],
    pub(crate) labels: &'a [Label],
    /// Cells beside the screen (the sessions), where they go, what is composed in them, and
    /// whether they lie over the panes: drawn as the labels are.
    pub(crate) side: Option<(&'a Screen, Layout, &'a str, bool)>,
}

/// What a pane shows.
#[derive(Clone, Copy)]
pub(crate) struct PaneContent<'a> {
    /// Tells its pictures from another pane's, which name theirs by the same ids.
    pub(crate) id: u32,
    pub(crate) screen: Option<&'a Screen>,
    pub(crate) layout: Layout,
    /// What it is drawn inside, buffer pixels: left, top, width and height.
    pub(crate) clip: (f32, f32, f32, f32),
    pub(crate) zoom: Zoom,
    pub(crate) focused: bool,
    pub(crate) cursor_on: bool,
    pub(crate) preedit: &'a str,
    pub(crate) selected: Option<((usize, usize), (usize, usize))>,
    pub(crate) found: &'a [(usize, usize, usize, bool)],
    /// Rows' cells to draw a box round (row, first and last column): what hints label.
    pub(crate) boxed: &'a [(usize, usize, usize)],
    pub(crate) box_color: subline_terminal_proto::Color,
    /// The pictures the pane holds, and whether they are this screen's: another session's
    /// cells looked at name pictures by the same ids.
    pub(crate) pictures: &'a Pictures,
    pub(crate) pictured: bool,
}

/// How a pane is zoomed: a point `p` is drawn at `p * scale + offset` (`view` is the scale and
/// the offset across and down).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Zoom {
    pub(crate) view: (f32, f32, f32),
    /// Its glyphs are drawn at the zoom's size, sharp, rather than stretched from the font's.
    pub(crate) sharp: bool,
}

impl Zoom {
    pub(crate) const NONE: Self = Self { view: (1.0, 0.0, 0.0), sharp: false };
}

impl Layout {
    /// The cells themselves drawn bigger, where the zoom puts them.
    fn zoomed(self, (z, dx, dy): (f32, f32, f32)) -> Self {
        Self {
            origin: (self.origin.0 * z + dx, self.origin.1 * z + dy),
            cell: (self.cell.0 * z, self.cell.1 * z),
            scale: self.scale * z,
            shift: self.shift * z,
            ..self
        }
    }
}

/// A frame: each pane drawn through its view and clipped to its rectangle, then the labels over
/// them as they are. A renderer clears to `clear`, keeps a texture for each of its pictures
/// (`PictureCache::sync`) and draws its `passes` in order.
pub struct Frame {
    /// Premultiplied by its alpha, as Wayland and Core Animation take it.
    pub clear: [f32; 4],
    pub(crate) panes: Vec<PaneFrame>,
    /// The headers, borders, sidebar and labels, unclipped.
    pub(crate) labels: Vec<f32>,
}

/// A pane in a frame.
pub(crate) struct PaneFrame {
    pub(crate) id: u32,
    pub(crate) vertices: Vec<f32>,
    pub(crate) view: (f32, f32, f32),
    /// Top-left x, y, width and height, buffer pixels.
    pub(crate) clip: (i32, i32, i32, i32),
    /// Glyphs stretched by the view are smoothed; drawn at their size, sharp.
    pub(crate) smooth: bool,
    /// Every picture the pane holds, by id: a texture each (told apart by the pane's id and
    /// theirs), those no longer here to be dropped. Their quads are drawn as `vertices` are,
    /// after its first `under` floats (the cells' backgrounds) and before the rest.
    pub(crate) pictures: Vec<Drawn>,
    pub(crate) under: usize,
}

/// A picture in a frame: its pixels (RGBA, row by row, not premultiplied), told apart by id and
/// version, and the quads that show parts of it, their atlas positions in the picture.
pub(crate) struct Drawn {
    pub(crate) id: u32,
    pub(crate) version: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Arc<Vec<u8>>,
    pub(crate) vertices: Vec<f32>,
}

/// The texture a pass's quads take their pixels from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tex {
    /// The glyphs' atlas.
    Atlas,
    /// A picture's own, by its pane's id and its own (`PictureCache::get`); a pass whose
    /// picture has no texture is not drawn.
    Picture((u32, u32)),
}

/// One draw call of a frame: triangles of `FLOATS` floats a vertex.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pass<'a> {
    pub vertices: &'a [f32],
    pub texture: Tex,
    /// The scale and shift the positions go through, to buffer pixels.
    pub view: (f32, f32, f32),
    /// The texture is sampled smoothed, not at its nearest pixel.
    pub smooth: bool,
    /// What is drawn outside it is cut: top-left x, y, width and height, buffer pixels, which
    /// may reach past the target. None: the whole target.
    pub clip: Option<(i32, i32, i32, i32)>,
}

impl Frame {
    /// The frame's draw calls, in the order they are drawn: for each pane, clipped to it, the
    /// cells' backgrounds, its pictures each from its own texture (stretched to their cells, so
    /// always smoothed), then the rest; and last the labels over the whole target. A pass with
    /// nothing to draw is left out.
    pub fn passes(&self) -> impl Iterator<Item = Pass<'_>> {
        let panes = self.panes.iter().flat_map(|pane| {
            let clip = Some(pane.clip);
            let (under, over) = pane.vertices.split_at(pane.under.min(pane.vertices.len()));
            let glyphs = move |vertices| Pass { vertices, texture: Tex::Atlas, view: pane.view, smooth: pane.smooth, clip };
            let pictures =
                pane.pictures.iter().map(move |p| Pass { vertices: &p.vertices, texture: Tex::Picture((pane.id, p.id)), view: pane.view, smooth: true, clip });
            std::iter::once(glyphs(under)).chain(pictures).chain([glyphs(over)])
        });
        let labels = Pass { vertices: &self.labels, texture: Tex::Atlas, view: (1.0, 0.0, 0.0), smooth: false, clip: None };
        panes.chain([labels]).filter(|pass| !pass.vertices.is_empty())
    }
}

/// A renderer's texture for each picture of the frames it draws, of the version it was made
/// from.
pub struct PictureCache<T> {
    held: HashMap<(u32, u32), (u32, T)>,
}

impl<T> Default for PictureCache<T> {
    fn default() -> Self {
        Self { held: HashMap::new() }
    }
}

impl<T> PictureCache<T> {
    /// A texture for each of `frame`'s pictures: `make` makes one from RGBA rows of a width and
    /// height for a picture that is new or of a new version, made smaller first when a side is
    /// longer than `max`. A picture `make` gives nothing for keeps the texture it had. The
    /// textures no longer wanted are given back, for a renderer that has to free them: those of
    /// pictures gone from the frame, and those a new version took the place of.
    pub fn sync(&mut self, frame: &Frame, max: u32, mut make: impl FnMut(&[u8], u32, u32) -> Option<T>) -> Vec<T> {
        let pictures = || frame.panes.iter().flat_map(|pane| pane.pictures.iter().map(move |p| ((pane.id, p.id), p)));
        let gone: Vec<(u32, u32)> = self.held.keys().filter(|key| !pictures().any(|(k, _)| k == **key)).copied().collect();
        let mut unwanted: Vec<T> = gone.iter().filter_map(|key| self.held.remove(key)).map(|(_, texture)| texture).collect();
        for (key, p) in pictures() {
            if self.held.get(&key).is_some_and(|(version, _)| *version == p.version) {
                continue;
            }
            let small = picture::fitted(&p.rgba, p.width, p.height, max);
            let (pixels, w, h) = small.as_ref().map_or((p.rgba.as_slice(), p.width, p.height), |(pixels, w, h)| (pixels.as_slice(), *w, *h));
            if w == 0 || h == 0 || pixels.len() < w as usize * h as usize * 4 {
                continue;
            }
            if let Some(texture) = make(pixels, w, h) {
                unwanted.extend(self.held.insert(key, (p.version, texture)).map(|(_, old)| old));
            }
        }
        unwanted
    }

    /// The texture of a picture, by its pane's id and its own.
    pub fn get(&self, key: (u32, u32)) -> Option<&T> {
        self.held.get(&key).map(|(_, texture)| texture)
    }

    /// The pictures there are textures of, id and version, in order: what the probe tells.
    pub fn held(&self) -> Vec<(u32, u32)> {
        let mut held: Vec<_> = self.held.iter().map(|((_, id), (version, _))| (*id, *version)).collect();
        held.sort_unstable();
        held
    }
}

/// Where a glyph's image is in the atlas.
#[derive(Clone, Copy)]
pub(crate) struct Slot {
    pub(crate) uv: [f32; 4],
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) color: bool,
}

/// The atlas texture, as the GPU API keeps it.
pub trait Texture {
    /// RGBA rows into the rectangle at `x`, `y`.
    fn upload(&mut self, x: i32, y: i32, w: i32, h: i32, pixels: &[u8]);
    /// All transparent: a stretched glyph samples the gap around it, which must be empty or it
    /// draws a box.
    fn clear(&mut self);
}

/// Glyph images packed in rows into one texture. A glyph that does not fit is left out of the
/// frame and the frame marked: `build` starts the atlas over and builds the frame again, as
/// clearing it while building would leave the glyphs already placed pointing at what is gone.
pub struct Atlas {
    slots: HashMap<CacheKey, Option<Slot>>,
    /// The texture's side, pixels.
    side: i32,
    x: i32,
    y: i32,
    row: i32,
    /// A glyph did not fit since the frame began.
    overflowed: bool,
    /// The sharp sizes (pane and glyph size) whose glyphs did not fit even in an empty atlas:
    /// their panes are stretched until a zoom or the font's size changes.
    stretched: Option<Vec<(u32, f32)>>,
}

impl Default for Atlas {
    fn default() -> Self {
        Self::sized(ATLAS)
    }
}

impl Atlas {
    fn sized(side: i32) -> Self {
        Self { slots: HashMap::new(), side, x: 0, y: 0, row: 0, overflowed: false, stretched: None }
    }

    /// Forgets the glyphs drawn: another font is coming.
    pub fn forget(&mut self, texture: &mut dyn Texture) {
        self.stretched = None;
        self.start_over(texture);
    }

    /// Empties the atlas for the glyphs to come.
    fn start_over(&mut self, texture: &mut dyn Texture) {
        self.slots.clear();
        (self.x, self.y, self.row) = (0, 0, 0);
        texture.clear();
    }

    fn get(&mut self, texture: &mut dyn Texture, fonts: &mut Fonts, key: CacheKey) -> Option<Slot> {
        if let Some(slot) = self.slots.get(&key) {
            return *slot;
        }
        let image = fonts.image(key).filter(|i| i.placement.width > 0 && i.placement.height > 0).map(|image| {
            let (w, h) = (image.placement.width as i32, image.placement.height as i32);
            let (left, top) = (image.placement.left, image.placement.top);
            let (pixels, color) = font::rgba(image);
            (w, h, left, top, pixels, color)
        });
        let Some((w, h, left, top, pixels, color)) = image.filter(|(w, h, ..)| *w < self.side && *h < self.side) else {
            // Nothing to draw, or more than the whole atlas holds.
            self.slots.insert(key, None);
            return None;
        };
        if self.x + w + 1 > self.side {
            self.x = 0;
            self.y += self.row + 1;
            self.row = 0;
        }
        if self.y + h + 1 > self.side {
            self.overflowed = true;
            return None;
        }
        texture.upload(self.x, self.y, w, h, &pixels);
        let s = self.side as f32;
        let slot = Slot { uv: [self.x as f32 / s, self.y as f32 / s, (self.x + w) as f32 / s, (self.y + h) as f32 / s], left, top, width: w, height: h, color };
        self.x += w + 1;
        self.row = self.row.max(h);
        self.slots.insert(key, Some(slot));
        Some(slot)
    }
}

struct Builder<'a> {
    atlas: &'a mut Atlas,
    texture: &'a mut dyn Texture,
    vertices: Vec<f32>,
    /// The pictures' quads by id, and how much of `vertices` lies under them.
    pictures: HashMap<u32, Vec<f32>>,
    under: usize,
}

fn text_of(cell: &Cell) -> String {
    let mut text = String::from(cell.c);
    text.extend(cell.extra.as_deref());
    text
}

/// The cells that are one glyph together, which the grid keeps apart: a flag's two regional
/// indicators, and emoji joined by ZWJ (a family, a skin tone's profession). The first cell's
/// place has the whole text and the others' nothing; the glyph is drawn from the first.
fn joined(screen: &Screen) -> HashMap<usize, String> {
    const ZWJ: char = '\u{200d}';
    let cols = screen.cols.max(1) as usize;
    let cells = &screen.cells;
    let flag = |cell: &Cell| ('\u{1f1e6}'..='\u{1f1ff}').contains(&cell.c) && cell.extra.is_none();
    let mut out = HashMap::new();
    let mut i = 0;
    while i < cells.len() {
        let row_end = ((i / cols + 1) * cols).min(cells.len());
        let next = |from: usize| (from + 1..row_end).find(|&j| cells[j].flags & flags::WIDE_SPACER == 0);
        let mut parts = vec![i];
        if flag(&cells[i]) {
            parts.extend(next(i).filter(|&j| flag(&cells[j])));
        } else {
            // A skin tone has cells of its own after the emoji it colours.
            let tone = |cell: &Cell| ('\u{1f3fb}'..='\u{1f3ff}').contains(&cell.c);
            while let Some(j) = next(parts[parts.len() - 1])
                && (tone(&cells[j]) || (cells[j].c != ' ' && cells[parts[parts.len() - 1]].extra.as_deref().is_some_and(|e| e.ends_with(ZWJ))))
            {
                parts.push(j);
            }
        }
        if let [first, rest @ ..] = &parts[..]
            && !rest.is_empty()
        {
            out.insert(*first, parts.iter().map(|&j| text_of(&cells[j])).collect());
            out.extend(rest.iter().map(|&j| (j, String::new())));
        }
        i = parts[parts.len() - 1] + 1;
    }
    out
}

fn quad(vertices: &mut Vec<f32>, (x, y, w, h): (f32, f32, f32, f32), uv: [f32; 4], color: [f32; 4], mode: f32) {
    let [u0, v0, u1, v1] = uv;
    for (px, py, u, v) in [(x, y, u0, v0), (x + w, y, u1, v0), (x, y + h, u0, v1), (x + w, y, u1, v0), (x + w, y + h, u1, v1), (x, y + h, u0, v1)] {
        vertices.extend_from_slice(&[px, py, u, v, color[0], color[1], color[2], color[3], mode]);
    }
}

impl Builder<'_> {
    fn quad(&mut self, rect: (f32, f32, f32, f32), uv: [f32; 4], color: [f32; 4], mode: f32) {
        quad(&mut self.vertices, rect, uv, color, mode);
    }

    fn tri(&mut self, points: [(f32, f32); 3], c: Rgb) {
        for (px, py) in points {
            self.vertices.extend_from_slice(&[px, py, 0.0, 0.0, c[0], c[1], c[2], 1.0, 0.0]);
        }
    }

    fn rect(&mut self, r: (f32, f32, f32, f32), c: Rgb) {
        self.quad(r, [0.0; 4], [c[0], c[1], c[2], 1.0], 0.0);
    }

    fn glyphs(&mut self, fonts: &mut Fonts, text: &str, face: Face, at: (f32, f32), color: Rgb) {
        let placed = fonts.shape(text, face).to_vec();
        for p in placed {
            let Some(slot) = self.atlas.get(self.texture, fonts, p.key) else {
                continue;
            };
            let x = at.0 + (p.x + slot.left) as f32;
            let y = at.1 + (p.y - slot.top) as f32;
            let mode = if slot.color { 2.0 } else { 1.0 };
            self.quad((x, y, slot.width as f32, slot.height as f32), slot.uv, [color[0], color[1], color[2], 1.0], mode);
        }
    }

    /// `reach`: the left edge, top and bottom the screen's lines go on to from its first column,
    /// first row and last row.
    fn screen(&mut self, fonts: &mut Fonts, palette: &Palette, c: &PaneContent, reach: Option<(f32, f32, f32)>) {
        let layout = c.layout;
        let (cw, ch) = layout.cell;
        if let Some(screen) = c.screen {
            let cols = screen.cols as usize;
            let places: HashMap<usize, picture::Place> = if c.pictured { picture::places(screen).into_iter().collect() } else { HashMap::new() };
            let joined = joined(screen);
            // Backgrounds first: a wide glyph reaches over the next cell, whose background would
            // cover its right half.
            for (front, (i, cell)) in [false, true].into_iter().flat_map(|front| screen.cells.iter().enumerate().map(move |c| (front, c))) {
                if front && i == 0 {
                    self.under = self.vertices.len();
                }
                let (col, row) = ((i % cols.max(1)) as f32, (i / cols.max(1)) as f32);
                let (x, y) = (layout.origin.0 + col * cw, layout.origin.1 + (row - screen.above as f32) * ch + layout.shift);
                // Long lines shown whole run far past the pane.
                if c.zoom.view.0 == 1.0 && (x + 2.0 * cw < c.clip.0 || x > c.clip.0 + c.clip.2) {
                    continue;
                }
                let bold = cell.flags & flags::BOLD != 0;
                let mut fg = if bold { palette.bold(cell.fg) } else { palette.rgb(cell.fg) };
                let mut bg = palette.rgb(cell.bg);
                if cell.flags & flags::INVERSE != 0 {
                    std::mem::swap(&mut fg, &mut bg);
                }
                // Faint text goes halfway to what is behind it: toward black only on a dark
                // background, where on a light one it would stand out more.
                if cell.flags & flags::DIM != 0 {
                    fg = std::array::from_fn(|i| (fg[i] + bg[i]) / 2.0);
                }
                // A picture's cell: its foreground is the picture's id, no colour.
                let pictured = picture::is_picture(cell);
                if pictured {
                    (fg, bg) = (palette.foreground, palette.rgb(cell.bg));
                }
                let plain = bg;
                let at = (i / cols.max(1), i % cols.max(1));
                if c.selected.is_some_and(|(a, b)| a <= at && at <= b) {
                    bg = palette.selection;
                    fg = palette.over(fg, bg);
                } else if let Some(&(.., shown)) = c.found.iter().find(|(r, a, b, _)| *r == at.0 && *a <= at.1 && at.1 <= *b) {
                    bg = if shown { palette.cursor } else { palette.rgb(subline_terminal_proto::Color::Indexed(3)) };
                    fg = palette.over(fg, bg);
                }
                let width = if cell.flags & flags::WIDE != 0 { 2.0 } else { 1.0 };
                let cursor_here = screen.cursor.visible && c.cursor_on && screen.cursor.row as usize * cols + screen.cursor.col as usize == i;
                let block = cursor_here && screen.cursor.shape == CursorShape::Block && c.focused && c.preedit.is_empty();
                if block {
                    bg = palette.cursor;
                    fg = palette.background;
                }
                if !front {
                    if bg != palette.background {
                        self.rect((x, y, cw * width, ch), bg);
                    }
                    if let Some(place) = places.get(&i)
                        && let Some((_, cols, rows)) = c.pictures.get(place.id)
                        && place.col < cols
                        && place.row < rows
                    {
                        let (u, v) = (place.col as f32 / cols as f32, place.row as f32 / rows as f32);
                        let uv = [u, v, u + 1.0 / cols as f32, v + 1.0 / rows as f32];
                        quad(self.pictures.entry(place.id).or_default(), (x, y, cw, ch), uv, [1.0; 4], 2.0);
                    }
                    continue;
                }
                if cursor_here && !block {
                    let t = layout.scale.max(1.0) * 2.0;
                    match screen.cursor.shape {
                        CursorShape::Beam => self.rect((x, y, t, ch), palette.cursor),
                        CursorShape::Underline => self.rect((x, y + ch - t, cw, t), palette.cursor),
                        CursorShape::Block => {
                            for r in [(x, y, cw, t / 2.0), (x, y + ch - t / 2.0, cw, t / 2.0), (x, y, t / 2.0, ch), (x + cw - t / 2.0, y, t / 2.0, ch)] {
                                self.rect(r, palette.cursor);
                            }
                        }
                    }
                }
                // Never as text; selected, found or under the cursor it shows through that colour.
                if pictured {
                    if bg != plain {
                        self.quad((x, y, cw, ch), [0.0; 4], [bg[0], bg[1], bg[2], 0.5], 0.0);
                    }
                    continue;
                }
                if cell.flags & (flags::WIDE_SPACER | flags::HIDDEN) != 0 || (cell.c == ' ' && cell.extra.is_none()) {
                    continue;
                }
                if cell.extra.is_none()
                    && let Some(shapes) = crate::boxes::shapes(cell.c, (x, y, cw * width, ch))
                {
                    let line = ('\u{2500}'..='\u{257f}').contains(&cell.c);
                    for s in shapes {
                        match s {
                            crate::boxes::Shape::Rect(mut x0, mut y0, mut w, mut h, a) => {
                                if let Some((left, top, bottom)) = reach.filter(|_| line) {
                                    let near = |p: f32, q: f32| (p - q).abs() < 0.5;
                                    if at.0 == 0 && near(y0, y) {
                                        (y0, h) = (top, h + y0 - top);
                                    }
                                    if at.0 + 1 == screen.rows as usize && near(y0 + h, y + ch) {
                                        h = bottom - y0;
                                    }
                                    if at.1 == 0 && near(x0, x) {
                                        (x0, w) = (left, w + x0 - left);
                                    }
                                }
                                self.quad((x0, y0, w, h), [0.0; 4], [fg[0], fg[1], fg[2], a], 0.0)
                            }
                            crate::boxes::Shape::Tri(p) => self.tri(p, fg),
                        }
                    }
                    continue;
                }
                let text = match joined.get(&i) {
                    Some(text) if text.is_empty() => continue,
                    Some(text) => text.clone(),
                    None => text_of(cell),
                };
                let face = Face { bold, italic: cell.flags & flags::ITALIC != 0 };
                self.glyphs(fonts, &text, face, (x, y), fg);
                let line = layout.scale.max(1.0).round();
                let under = cell.underline.map_or(fg, |c| palette.rgb(c));
                let (low, w) = (y + ch - 2.0 * line, cw * width);
                // Pieces `on` long every `every`, counted from the screen's left so cells join;
                // each `rise(i)` lines up from the underline's place.
                let mut pieces = |on: f32, every: f32, rise: &dyn Fn(i32) -> f32| {
                    let mut i = ((x - layout.origin.0) / every).ceil() as i32;
                    while layout.origin.0 + i as f32 * every < x + w {
                        let at = layout.origin.0 + i as f32 * every;
                        self.rect((at, low - rise(i) * line, on.min(x + w - at), line), under);
                        i += 1;
                    }
                };
                if cell.flags & flags::UNDERCURL != 0 {
                    pieces(2.0 * line, 2.0 * line, &|i| (i % 2) as f32);
                } else if cell.flags & flags::DOTTED_UNDERLINE != 0 {
                    pieces(line, 2.0 * line, &|_| 0.0);
                } else if cell.flags & flags::DASHED_UNDERLINE != 0 {
                    pieces((cw * 0.5).round(), cw, &|_| 0.0);
                } else if cell.flags & (flags::UNDERLINE | flags::DOUBLE_UNDERLINE) != 0 {
                    self.rect((x, low, w, line), under);
                }
                if cell.flags & flags::DOUBLE_UNDERLINE != 0 {
                    self.rect((x, y + ch - 4.0 * line, cw * width, line), under);
                }
                if cell.flags & flags::STRIKEOUT != 0 {
                    self.rect((x, y + (ch / 2.0).round(), cw * width, line), fg);
                }
            }
            let line = layout.scale.max(1.0).round();
            let edge = palette.rgb(c.box_color);
            for &(row, from, to) in c.boxed {
                let (x, y) = (layout.origin.0 + from as f32 * cw, layout.origin.1 + (row as f32 - screen.above as f32) * ch + layout.shift);
                let w = (to + 1 - from) as f32 * cw;
                for r in [(x, y, w, line), (x, y + ch - line, w, line), (x, y, line, ch), (x + w - line, y, line, ch)] {
                    self.rect(r, edge);
                }
            }
        }
        if let Some(screen) = c.screen.filter(|_| !c.preedit.is_empty()) {
            let mut x = layout.origin.0 + screen.cursor.col as f32 * cw;
            let y = layout.origin.1 + (screen.cursor.row as f32 - screen.above as f32) * ch + layout.shift;
            let line = layout.scale.max(1.0).round();
            for ch_ in c.preedit.chars() {
                let width = unicode_width::UnicodeWidthChar::width(ch_).unwrap_or(1).max(1) as f32;
                self.rect((x, y, cw * width, ch), palette.background);
                self.glyphs(fonts, &ch_.to_string(), Face { bold: false, italic: false }, (x, y), palette.foreground);
                self.rect((x, y + ch - 2.0 * line, cw * width, line), palette.cursor);
                x += cw * width;
            }
        }
    }

    /// Drawn over the screen as it is, not zoomed with it.
    fn labels(&mut self, fonts: &mut Fonts, labels: &[Label]) {
        let zoomed = std::mem::replace(&mut fonts.draw, fonts.size);
        for label in labels {
            let (x, y, w, h) = label.rect.tuple();
            self.quad(label.rect.tuple(), [0.0; 4], [label.bg[0], label.bg[1], label.bg[2], label.alpha], 0.0);
            let mut chars = label.text.chars();
            if let (Some(c), None) = (chars.next(), chars.next())
                && let Some(shapes) = crate::boxes::icon(c, label.rect.tuple())
            {
                let fg = label.fg;
                for s in shapes {
                    match s {
                        crate::boxes::Shape::Rect(x, y, w, h, a) => self.quad((x, y, w, h), [0.0; 4], [fg[0], fg[1], fg[2], a], 0.0),
                        crate::boxes::Shape::Tri(p) => self.tri(p, fg),
                    }
                }
                continue;
            }
            let text_w = unicode_width::UnicodeWidthStr::width(label.text.as_str()) as f32 * fonts.cell_width;
            let at = (x + ((w - text_w) / 2.0).max(0.0), y + (h - fonts.cell_height) / 2.0);
            let mut col = 0.0;
            for c in label.text.chars() {
                let cx = at.0 + col * fonts.cell_width;
                if cx + fonts.cell_width > x + w {
                    break;
                }
                self.glyphs(fonts, &c.to_string(), Face { bold: label.bold, italic: false }, (cx, at.1), label.fg);
                col += unicode_width::UnicodeWidthChar::width(c).unwrap_or(1) as f32;
            }
        }
        fonts.draw = zoomed;
    }
}

/// The frame for `content`, glyphs not yet in the atlas put there on the way. When they do not
/// all fit, the atlas starts over and the frame is built again; when they still do not, the
/// zoomed panes are drawn stretched from glyphs at the font's size.
pub(crate) fn build(atlas: &mut Atlas, texture: &mut dyn Texture, fonts: &mut Fonts, palette: &Palette, content: &Content) -> Frame {
    let zooms: Vec<(u32, f32)> = content.panes.iter().filter(|p| p.zoom.sharp).map(|p| (p.id, p.zoom.view.0 * fonts.size)).collect();
    let mut stretch = !zooms.is_empty() && atlas.stretched.as_ref() == Some(&zooms);
    let mut started_over = false;
    loop {
        atlas.overflowed = false;
        let frame = build_once(atlas, texture, fonts, palette, content, stretch);
        if !atlas.overflowed {
            return frame;
        }
        if !started_over {
            started_over = true;
        } else if !zooms.is_empty() && !stretch {
            stretch = true;
            atlas.stretched = Some(zooms.clone());
        } else {
            return frame;
        }
        atlas.start_over(texture);
    }
}

fn build_once(atlas: &mut Atlas, texture: &mut dyn Texture, fonts: &mut Fonts, palette: &Palette, content: &Content, stretch: bool) -> Frame {
    let mut builder = Builder { atlas, texture, vertices: Vec::new(), pictures: HashMap::new(), under: 0 };
    let panes = content.panes.iter().map(|pane| builder.pane(fonts, palette, pane, stretch)).collect();
    fonts.draw = fonts.size;
    builder.labels(fonts, content.chrome);
    if let Some((side, layout, preedit, over)) = content.side {
        let w = side.cols as f32 * layout.cell.0;
        if over {
            builder.rect((0.0, layout.top, layout.origin.0 + w, content.size.1 as f32 - layout.top), palette.background);
        }
        let none = Pictures::default();
        let plain = PaneContent {
            id: 0,
            screen: Some(side),
            layout,
            clip: (0.0, 0.0, content.size.0 as f32, content.size.1 as f32),
            zoom: Zoom::NONE,
            focused: true,
            cursor_on: true,
            preedit,
            selected: None,
            found: &[],
            boxed: &[],
            box_color: subline_terminal_proto::Color::Indexed(3),
            pictures: &none,
            pictured: false,
        };
        // Its lines go on to the window's edges, through the margin.
        builder.screen(fonts, palette, &plain, Some((0.0, layout.top, content.size.1 as f32)));
    }
    builder.labels(fonts, content.labels);
    let (bg, a) = (palette.background, palette.opacity);
    Frame { clear: [bg[0] * a, bg[1] * a, bg[2] * a, a], panes, labels: builder.vertices }
}

impl Builder<'_> {
    /// Pane `c`, its zoomed glyphs `stretch`ed from the font's size rather than drawn at the
    /// zoom's.
    fn pane(&mut self, fonts: &mut Fonts, palette: &Palette, c: &PaneContent, stretch: bool) -> PaneFrame {
        let sharp = c.zoom.sharp && !stretch;
        let (layout, view) = if sharp { (c.layout.zoomed(c.zoom.view), (1.0, 0.0, 0.0)) } else { (c.layout, c.zoom.view) };
        fonts.draw = if sharp { fonts.size * c.zoom.view.0 } else { fonts.size };
        let c = PaneContent { layout, zoom: Zoom { view, sharp: false }, ..*c };
        self.screen(fonts, palette, &c, None);
        let held = c.pictures.held().into_iter();
        let pictures = held
            .map(|(id, p)| Drawn {
                id,
                version: p.version,
                width: p.width,
                height: p.height,
                rgba: p.rgba.clone(),
                vertices: self.pictures.remove(&id).unwrap_or_default(),
            })
            .collect();
        self.pictures.clear();
        let (x, y, w, h) = c.clip;
        let (left, top) = (x.floor(), y.floor());
        PaneFrame {
            id: c.id,
            vertices: std::mem::take(&mut self.vertices),
            view,
            clip: (left as i32, top as i32, ((x + w).ceil() - left).max(0.0) as i32, ((y + h).ceil() - top).max(0.0) as i32),
            smooth: view.0 != 1.0,
            pictures,
            under: std::mem::take(&mut self.under),
        }
    }
}

#[cfg(test)]
mod tests {
    use subline_terminal_proto::{Color, Cursor, Modes};

    use super::*;
    use crate::tui::Canvas;

    #[derive(Default)]
    struct Counted {
        uploads: usize,
        clears: usize,
    }

    impl Texture for Counted {
        fn upload(&mut self, x: i32, y: i32, w: i32, h: i32, pixels: &[u8]) {
            assert!(x + w <= ATLAS && y + h <= ATLAS && pixels.len() == (w * h * 4) as usize);
            self.uploads += 1;
        }

        fn clear(&mut self) {
            self.clears += 1;
        }
    }

    /// Pane 0 showing `screen` from `layout`, clipped to its margin in a window 400 × 200.
    fn shown<'a>(screen: Option<&'a Screen>, layout: Layout, pictures: &'a Pictures) -> PaneContent<'a> {
        let clip = (layout.pad, layout.pad + layout.top, 400.0 - 2.0 * layout.pad, 200.0 - 2.0 * layout.pad - layout.top);
        PaneContent {
            id: 0,
            screen,
            layout,
            clip,
            zoom: Zoom::NONE,
            focused: true,
            cursor_on: true,
            preedit: "",
            selected: None,
            found: &[],
            boxed: &[],
            box_color: Color::Indexed(3),
            pictures,
            pictured: false,
        }
    }

    fn window<'a>(panes: Vec<PaneContent<'a>>, labels: &'a [Label]) -> Content<'a> {
        Content { size: (400, 200), panes, chrome: &[], labels, side: None }
    }

    fn screen(text: &str) -> Screen {
        let mut canvas: Canvas<()> = Canvas::new(10, 2);
        canvas.put(0, 0..10, text, Color::Foreground, Color::Indexed(4), 0);
        let cursor = Cursor { col: 3, row: 1, shape: CursorShape::Block, visible: true, blinking: false };
        Screen {
            cols: 10,
            rows: 2,
            cells: canvas.cells,
            cursor,
            modes: Modes::default(),
            offset: 0,
            history: 0,
            above: 0,
            links: vec![],
            scrolled: 0,
            images: vec![],
        }
    }

    #[test]
    fn a_frame_has_its_quads_and_each_glyph_goes_into_the_atlas_once() {
        let mut fonts = Fonts::new(None, 26.0, 1.2);
        let palette = Palette::default();
        let (mut atlas, mut texture) = (Atlas::default(), Counted::default());
        let none = Pictures::default();
        let layout = Layout { origin: (4.0, 34.0), pad: 4.0, top: 30.0, cell: (fonts.cell_width, fonts.cell_height), scale: 2.0, shift: 0.0 };
        let labels =
            [Label { text: "×".into(), rect: Rect::new(0.0, 0.0, 30.0, 30.0), bg: palette.background, fg: palette.foreground, bold: true, alpha: 1.0 }];
        let shown = screen("abba");
        let content = |labels| window(vec![self::shown(Some(&shown), layout, &none)], labels);
        let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content(&labels));
        let [pane] = &frame.panes[..] else { panic!("one pane") };
        // Four cells of background, four glyphs, the cursor's block.
        assert_eq!(pane.vertices.len(), (4 + 4 + 1) * 6 * FLOATS);
        assert_eq!(frame.labels.len(), 2 * 6 * FLOATS);
        assert_eq!(texture.uploads, 3, "a, b and ×");
        assert_eq!((pane.clip, pane.view, pane.smooth), ((4, 34, 392, 162), (1.0, 0.0, 0.0), false));
        build(&mut atlas, &mut texture, &mut fonts, &palette, &content(&[]));
        assert_eq!(texture.uploads, 3, "drawn again from the atlas");
        atlas.forget(&mut texture);
        assert_eq!(texture.clears, 1);
    }

    #[test]
    fn the_sidebars_lines_go_on_to_the_windows_edges() {
        let mut fonts = Fonts::new(None, 26.0, 1.2);
        let palette = Palette::default();
        let (mut atlas, mut texture) = (Atlas::default(), Counted::default());
        let none = Pictures::default();
        let cell = (fonts.cell_width, fonts.cell_height);
        let layout = Layout { origin: (4.0, 34.0), pad: 4.0, top: 30.0, cell, scale: 2.0, shift: 0.0 };
        let mut canvas: Canvas<()> = Canvas::new(2, 2);
        canvas.put(0, 0..2, "─┤", Color::Foreground, Color::Background, 0);
        canvas.put(1, 1..2, "│", Color::Foreground, Color::Background, 0);
        let cursor = Cursor { col: 0, row: 0, shape: CursorShape::Beam, visible: false, blinking: false };
        let side = Screen {
            cols: 2,
            rows: 2,
            cells: canvas.cells,
            cursor,
            modes: Modes::default(),
            offset: 0,
            history: 0,
            above: 0,
            links: vec![],
            scrolled: 0,
            images: vec![],
        };
        let content = Content { side: Some((&side, layout, "", false)), ..window(vec![shown(None, layout, &none)], &[]) };
        let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content);
        let quads: Vec<(f32, f32, f32, f32)> = frame.labels.chunks(6 * FLOATS).map(|q| (q[0], q[1], q[4 * FLOATS], q[4 * FLOATS + 1])).collect();
        assert!(quads.iter().any(|q| q.0 == 0.0), "from the left edge: {quads:?}");
        assert!(quads.iter().any(|q| q.1 == 30.0), "from under the topbar: {quads:?}");
        assert!(quads.iter().any(|q| q.3 == 200.0), "to the bottom: {quads:?}");
    }

    #[test]
    fn an_icon_label_is_drawn_in_its_colour_without_the_atlas() {
        let mut fonts = Fonts::new(None, 26.0, 1.2);
        let palette = Palette::default();
        let (mut atlas, mut texture) = (Atlas::default(), Counted::default());
        let none = Pictures::default();
        let layout = Layout { origin: (0.0, 30.0), pad: 0.0, top: 30.0, cell: (fonts.cell_width, fonts.cell_height), scale: 1.0, shift: 0.0 };
        let fg = [0.25, 0.5, 0.75];
        let rect = Rect::new(60.0, 0.0, 30.0, 30.0);
        let labels: Vec<Label> = [crate::boxes::SIDEBAR, crate::boxes::HISTORY, crate::boxes::FIND, crate::boxes::PALETTE, crate::boxes::CLOSE]
            .into_iter()
            .map(|c| Label { text: c.into(), rect, bg: palette.background, fg, bold: true, alpha: 1.0 })
            .collect();
        let content = window(vec![shown(None, layout, &none)], &labels);
        let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content);
        assert_eq!(texture.uploads, 0);
        let vertices: Vec<&[f32]> = frame.labels.chunks(FLOATS).collect();
        assert!(vertices.len() > labels.len() * 6 * 2, "the patches and the strokes");
        for v in vertices.iter().skip(6) {
            assert_eq!(v[8], 0.0, "flat");
            assert!(v[0] >= rect.x && v[0] <= rect.right() && v[1] >= rect.y && v[1] <= rect.bottom());
        }
        assert!(vertices.iter().filter(|v| v[4..7] == fg).count() >= 5 * 6);
    }

    #[test]
    fn faint_text_goes_halfway_to_its_background_on_a_light_theme_too() {
        let mut fonts = Fonts::new(None, 26.0, 1.2);
        let none = Pictures::default();
        let layout = Layout { origin: (4.0, 34.0), pad: 4.0, top: 30.0, cell: (fonts.cell_width, fonts.cell_height), scale: 2.0, shift: 0.0 };
        let mut shown = screen("a");
        shown.cells[0].bg = Color::Background;
        shown.cells[0].flags = flags::DIM;
        shown.cursor.visible = false;
        for (fg, bg) in [([0.8, 0.8, 0.9], [0.1, 0.1, 0.2]), ([0.2, 0.2, 0.3], [0.9, 0.9, 1.0])] {
            let mut palette = Palette::default();
            (palette.foreground, palette.background) = (fg, bg);
            let content = window(vec![PaneContent { cursor_on: false, ..self::shown(Some(&shown), layout, &none) }], &[]);
            let frame = build(&mut Atlas::default(), &mut Counted::default(), &mut fonts, &palette, &content);
            let halfway: Vec<f32> = (0..3).map(|i| (fg[i] + bg[i]) / 2.0).collect();
            let drawn = frame.panes[0].vertices.chunks(FLOATS).next().expect("the glyph");
            for i in 0..3 {
                assert!((drawn[4 + i] - halfway[i]).abs() < 1e-6, "{:?} is not {halfway:?}", &drawn[4..7]);
            }
        }
    }

    /// A quad's place (x, y, width, height) and atlas positions.
    type Quad = ((f32, f32, f32, f32), [f32; 4]);

    fn quads(vertices: &[f32]) -> Vec<Quad> {
        let quads = vertices.chunks(6 * FLOATS);
        quads.map(|q| ((q[0], q[1], q[4 * FLOATS] - q[0], q[4 * FLOATS + 1] - q[1]), [q[2], q[3], q[4 * FLOATS + 2], q[4 * FLOATS + 3]])).collect()
    }

    #[test]
    fn a_pictures_cells_are_quads_of_its_texture_and_never_text() {
        use crate::picture::tests::{picture, placed, screen};
        use subline_terminal_proto::ImageRef;
        let mut fonts = Fonts::new(None, 26.0, 1.2);
        let palette = Palette::default();
        let (mut atlas, mut texture) = (Atlas::default(), Counted::default());
        let (cw, ch) = (fonts.cell_width, fonts.cell_height);
        let layout = Layout { origin: (4.0, 34.0), pad: 4.0, top: 30.0, cell: (cw, ch), scale: 2.0, shift: 0.0 };
        let mut cells = placed(1, 4, 2, 6);
        // The second row told by its first cell alone.
        for cell in &mut cells[7..10] {
            cell.extra = None;
        }
        cells[6].extra = Some(subline_terminal_proto::image::mark(1).unwrap().to_string());
        let shown = screen(6, cells, vec![ImageRef { id: 1, version: 1, width: 40, height: 20, cols: 0, rows: 0 }]);
        let (mut waiting, mut pictures) = (Pictures::default(), Pictures::default());
        waiting.screen(&shown);
        pictures.screen(&shown);
        assert!(pictures.arrived(1, picture(1, 40, 20)));
        let content = |pictures, pictured, selected| window(vec![PaneContent { selected, pictured, ..self::shown(Some(&shown), layout, pictures) }], &[]);
        let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content(&waiting, true, None));
        let pane = &frame.panes[0];
        assert!(pane.vertices.is_empty() && pane.pictures.is_empty(), "not here yet: its cells are blank");
        let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content(&pictures, true, None));
        assert!(frame.panes[0].vertices.is_empty());
        let [drawn] = &frame.panes[0].pictures[..] else { panic!("one picture") };
        assert_eq!((drawn.id, drawn.version, drawn.width, drawn.height, drawn.rgba.len()), (1, 1, 40, 20, 40 * 20 * 4));
        let got = quads(&drawn.vertices);
        assert_eq!(got.len(), 8);
        assert_eq!(got[0], ((4.0, 34.0, cw, ch), [0.0, 0.0, 0.25, 0.5]));
        assert_eq!(got[6], ((4.0 + 2.0 * cw, 34.0 + ch, cw, ch), [0.5, 0.5, 0.75, 1.0]), "the row's first cell told the others theirs");
        assert!(drawn.vertices.chunks(FLOATS).all(|v| v[4..] == [1.0, 1.0, 1.0, 1.0, 2.0]), "its own colours");
        let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content(&pictures, true, Some(((0, 3), (0, 4)))));
        let pane = &frame.panes[0];
        assert_eq!((pane.under, pane.vertices.len()), (2 * 6 * FLOATS, 3 * 6 * FLOATS), "the selection under the picture, and over its cell");
        assert_eq!(pane.vertices[pane.under + 7], 0.5, "seen through");
        let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content(&pictures, false, None));
        let pane = &frame.panes[0];
        assert!(pane.vertices.is_empty() && pane.pictures[0].vertices.is_empty(), "another session's cells: kept, not drawn");
        assert_eq!(texture.uploads, 0, "no glyph for the cells");
    }

    #[test]
    fn each_pane_is_clipped_to_its_rectangle_and_zoomed_by_its_own_view() {
        let mut fonts = Fonts::new(None, 26.0, 1.2);
        let palette = Palette::default();
        let (mut atlas, mut texture) = (Atlas::default(), Counted::default());
        let none = Pictures::default();
        let cell = (fonts.cell_width, fonts.cell_height);
        let left = Layout { origin: (4.0, 4.0), pad: 4.0, top: 0.0, cell, scale: 1.0, shift: 0.0 };
        let right = Layout { origin: (204.0, 4.0), ..left };
        let shown = screen("a");
        let zoom = Zoom { view: (2.0, -204.0, -4.0), sharp: false };
        let panes = |sharp| {
            vec![
                PaneContent { clip: (4.0, 4.0, 191.5, 192.0), ..self::shown(Some(&shown), left, &none) },
                PaneContent { id: 7, clip: (204.0, 4.0, 192.0, 192.0), zoom: Zoom { sharp, ..zoom }, ..self::shown(Some(&shown), right, &none) },
            ]
        };
        let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &window(panes(false), &[]));
        let [one, two] = &frame.panes[..] else { panic!("two panes") };
        assert_eq!((one.id, one.clip, one.view, one.smooth), (0, (4, 4, 192, 192), (1.0, 0.0, 0.0), false), "the clip rounded outward");
        assert_eq!((two.id, two.clip, two.view, two.smooth), (7, (204, 4, 192, 192), zoom.view, true), "stretched by its view");
        assert_eq!(quads(&two.vertices)[0].0, (204.0, 4.0, cell.0, cell.1), "its cells where its layout puts them");
        assert_eq!(texture.uploads, 1, "one glyph at the font's size");
        let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &window(panes(true), &[]));
        let [one, two] = &frame.panes[..] else { panic!("two panes") };
        assert_eq!((one.view, two.view, two.smooth), ((1.0, 0.0, 0.0), (1.0, 0.0, 0.0), false), "drawn at the zoom");
        let ((x, y, w, h), _) = quads(&two.vertices)[0];
        assert_eq!((x, y, w, h), (204.0 * 2.0 - 204.0, 4.0 * 2.0 - 4.0, cell.0 * 2.0, cell.1 * 2.0), "its cells twice as big where the view puts them");
        assert_eq!(quads(&one.vertices)[0].0, (4.0, 4.0, cell.0, cell.1), "the other pane as it was");
        assert_eq!(texture.uploads, 2, "the glyph again at twice the size, for that pane only");
    }

    #[test]
    fn a_flags_two_cells_and_emoji_joined_by_zwj_are_one_glyphs_text() {
        let cell = |c: char, extra: Option<&str>, flags: u16| Cell { c, extra: extra.map(str::to_owned), flags, ..screen("").cells[0].clone() };
        let wide = |c: char, extra: Option<&str>| [cell(c, extra, flags::WIDE), cell(' ', None, flags::WIDE_SPACER)];
        let mut shown = screen("");
        let zwj = Some("\u{200d}");
        let mut cells: Vec<Cell> = [wide('🇰', None), wide('🇷', None), wide('🇯', None)].concat();
        cells.extend([cell('a', None, 0), cell(' ', None, 0), cell(' ', None, 0), cell('🇵', None, 0)]);
        cells.extend([wide('👩', None), wide('\u{1f3fd}', zwj), wide('🚀', None), wide('👨', zwj), wide('👧', None)].concat());
        shown.cells = cells;
        let joined = joined(&shown);
        assert_eq!(joined.get(&0).map(String::as_str), Some("🇰🇷"));
        assert_eq!(joined.get(&2).map(String::as_str), Some(""), "the second is drawn with the first");
        assert!(!joined.contains_key(&4) && !joined.contains_key(&9), "one alone, and one at the row's end with its pair on the next");
        assert_eq!(joined.get(&10).map(String::as_str), Some("👩\u{1f3fd}\u{200d}🚀"), "a skin tone has its own cells");
        assert_eq!((joined.get(&12).map(String::as_str), joined.get(&14).map(String::as_str)), (Some(""), Some("")));
        assert_eq!(joined.get(&16).map(String::as_str), Some("👨\u{200d}👧"));
        assert_eq!(joined.len(), 7);
    }

    /// The images glyph `c` has at `size`.
    fn glyph(fonts: &mut Fonts, c: &str, size: f32) -> (i32, i32) {
        fonts.draw = size;
        let key = fonts.shape(c, Face { bold: false, italic: false })[0].key;
        let image = fonts.image(key).expect("an image");
        let size = (image.placement.width as i32, image.placement.height as i32);
        fonts.draw = fonts.size;
        size
    }

    #[test]
    fn a_full_atlas_starts_over_after_the_frame_and_the_frame_is_built_again() {
        let mut fonts = Fonts::new(None, 26.0, 1.2);
        let palette = Palette::default();
        let (mut atlas, mut texture) = (Atlas::default(), Counted::default());
        let none = Pictures::default();
        let layout = Layout { origin: (4.0, 4.0), pad: 4.0, top: 0.0, cell: (fonts.cell_width, fonts.cell_height), scale: 1.0, shift: 0.0 };
        let mut shown = screen("ab");
        shown.cursor.visible = false;
        let content = window(vec![self::shown(Some(&shown), layout, &none)], &[]);
        let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content);
        let all = frame.panes[0].vertices.clone();
        // Earlier frames' glyphs fill it.
        atlas.slots.clear();
        atlas.y = atlas.side;
        let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content);
        assert_eq!(texture.clears, 1, "started over once");
        assert_eq!(frame.panes[0].vertices, all, "no glyph left out, none where another went");
        assert_eq!(texture.uploads, 4, "a and b, then again");
    }

    #[test]
    fn when_the_zoomed_glyphs_do_not_fit_at_all_their_pane_is_stretched_from_the_fonts_size() {
        let mut fonts = Fonts::new(None, 26.0, 1.2);
        let palette = Palette::default();
        let big = [glyph(&mut fonts, "a", 104.0), glyph(&mut fonts, "b", 104.0)];
        // Room for either zoomed glyph, not both; the font's fit.
        let side = big.iter().map(|(w, h)| *w.max(h)).max().unwrap() + 2;
        let (mut atlas, mut texture) = (Atlas::sized(side), Counted::default());
        let none = Pictures::default();
        let layout = Layout { origin: (4.0, 4.0), pad: 4.0, top: 0.0, cell: (fonts.cell_width, fonts.cell_height), scale: 1.0, shift: 0.0 };
        let mut shown = screen("ab");
        shown.cursor.visible = false;
        let zoom = Zoom { view: (4.0, -12.0, -12.0), sharp: true };
        let panes = |zoom| vec![self::shown(Some(&shown), layout, &none), PaneContent { id: 1, zoom, ..self::shown(Some(&shown), layout, &none) }];
        let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &window(panes(zoom), &[]));
        assert_eq!(texture.clears, 2, "started over, then over again for the font's size alone");
        let [one, two] = &frame.panes[..] else { panic!("two panes") };
        assert_eq!((two.view, two.smooth), (zoom.view, true), "stretched");
        let glyphs = |vertices: &[f32]| vertices.chunks(6 * FLOATS).filter(|q| q[8] != 0.0).count();
        assert_eq!((glyphs(&one.vertices), glyphs(&two.vertices)), (2, 2), "every glyph drawn");
        assert_eq!(fonts.draw, fonts.size);
        build(&mut atlas, &mut texture, &mut fonts, &palette, &window(panes(zoom), &[]));
        assert_eq!(texture.clears, 2, "stretched at once while the zoom stays");
        let uploads = texture.uploads;
        build(&mut atlas, &mut texture, &mut fonts, &palette, &window(panes(Zoom { view: (3.0, -8.0, -8.0), ..zoom }), &[]));
        assert!(texture.uploads > uploads, "another zoom tried sharp again");
    }

    /// A picture of `side` pixels a side, with `quads` quads' worth of vertices.
    fn drawn(id: u32, version: u32, side: u32, quads: usize) -> Drawn {
        Drawn {
            id,
            version,
            width: side,
            height: side,
            rgba: Arc::new(vec![id as u8; (side * side * 4) as usize]),
            vertices: vec![id as f32; quads * 6 * FLOATS],
        }
    }

    fn pane_frame(id: u32, pictures: Vec<Drawn>) -> PaneFrame {
        let quad = 6 * FLOATS;
        let vertices: Vec<f32> = (0..3 * quad).map(|i| (i / quad) as f32).collect();
        PaneFrame { id, vertices, view: (2.0, id as f32, 5.0), clip: (10 * id as i32, 20, 300, 200), smooth: id == 2, pictures, under: quad }
    }

    #[test]
    fn a_frames_passes_are_each_panes_backgrounds_pictures_and_rest_then_the_labels() {
        let quad = 6 * FLOATS;
        let frame = Frame {
            clear: [0.0; 4],
            panes: vec![pane_frame(1, vec![drawn(7, 1, 2, 1), drawn(8, 1, 2, 0), drawn(9, 1, 2, 2)]), pane_frame(2, Vec::new())],
            labels: vec![9.0; quad],
        };
        let passes: Vec<Pass> = frame.passes().collect();
        let told: Vec<_> = passes.iter().map(|p| (p.texture, p.vertices.len() / quad, p.vertices[0], p.smooth, p.clip)).collect();
        let (first, second) = (Some((10, 20, 300, 200)), Some((20, 20, 300, 200)));
        assert_eq!(
            told,
            [
                (Tex::Atlas, 1, 0.0, false, first),
                (Tex::Picture((1, 7)), 1, 7.0, true, first),
                (Tex::Picture((1, 9)), 2, 9.0, true, first),
                (Tex::Atlas, 2, 1.0, false, first),
                (Tex::Atlas, 1, 0.0, true, second),
                (Tex::Atlas, 2, 1.0, true, second),
                (Tex::Atlas, 1, 9.0, false, None),
            ],
            "a picture with no quads has no pass, a pane stretched is smoothed, the labels are not clipped"
        );
        assert_eq!(passes[1].view, (2.0, 1.0, 5.0), "a picture through its pane's view");
        assert_eq!(passes[6].view, (1.0, 0.0, 0.0), "the labels as they are");

        let bare = Frame { clear: [0.0; 4], panes: vec![PaneFrame { vertices: Vec::new(), under: 0, ..pane_frame(1, Vec::new()) }], labels: Vec::new() };
        assert_eq!(bare.passes().count(), 0, "nothing to draw, no pass");
        let all_under = Frame { clear: [0.0; 4], panes: vec![PaneFrame { under: 99 * quad, ..pane_frame(1, Vec::new()) }], labels: Vec::new() };
        assert_eq!(all_under.passes().map(|p| p.vertices.len() / quad).collect::<Vec<_>>(), [3], "an `under` past the end is the whole");
    }

    #[test]
    fn the_picture_cache_makes_a_texture_for_a_new_picture_or_version_and_gives_back_those_no_longer_wanted() {
        let frame = |pictures: Vec<(u32, Vec<Drawn>)>| Frame {
            clear: [0.0; 4],
            panes: pictures.into_iter().map(|(id, p)| pane_frame(id, p)).collect(),
            labels: Vec::new(),
        };
        let mut cache = PictureCache::<String>::default();
        let mut made = Vec::new();
        let mut sync = |cache: &mut PictureCache<String>, frame: &Frame, max: u32| {
            cache.sync(frame, max, |pixels, w, h| {
                assert_eq!(pixels.len(), (w * h * 4) as usize);
                made.push((pixels[0], w, h));
                Some(format!("{}@{w}x{h}#{}", pixels[0], made.len()))
            })
        };
        // The same picture id in two panes is two textures.
        let first = frame(vec![(1, vec![drawn(7, 1, 4, 1), drawn(8, 3, 2, 0)]), (2, vec![drawn(7, 1, 4, 1)])]);
        assert!(sync(&mut cache, &first, 64).is_empty());
        assert_eq!(cache.held(), [(7, 1), (7, 1), (8, 3)], "one with no quads to draw is kept too");
        assert_eq!(cache.get((1, 7)).map(String::as_str), Some("7@4x4#1"));
        assert_eq!(cache.get((2, 7)).map(String::as_str), Some("7@4x4#3"));
        assert!(sync(&mut cache, &first, 64).is_empty());
        assert_eq!(cache.get((2, 7)).map(String::as_str), Some("7@4x4#3"), "nothing made again while the versions stay");

        // A new version takes the old one's place, and a picture gone is given back.
        let second = frame(vec![(1, vec![drawn(7, 2, 4, 1)]), (2, vec![drawn(7, 1, 4, 1)])]);
        let mut unwanted = sync(&mut cache, &second, 64);
        unwanted.sort();
        assert_eq!(unwanted, ["7@4x4#1", "8@2x2#2"]);
        assert_eq!(cache.held(), [(7, 1), (7, 2)]);
        assert_eq!(cache.get((1, 7)).map(String::as_str), Some("7@4x4#4"));
        assert_eq!(cache.get((1, 8)), None);

        // One with a side longer than the renderer takes is made smaller first.
        let big = frame(vec![(1, vec![drawn(5, 1, 8, 1)])]);
        sync(&mut cache, &big, 4);
        assert_eq!(cache.get((1, 5)).map(String::as_str), Some("5@4x4#5"));

        // What cannot be made keeps the texture it had, and pixels short of their size make none.
        let newer = frame(vec![(1, vec![drawn(5, 2, 8, 1)])]);
        assert!(cache.sync(&newer, 4, |_, _, _| None).is_empty());
        assert_eq!((cache.held(), cache.get((1, 5)).map(String::as_str)), (vec![(5, 1)], Some("5@4x4#5")));
        let short = frame(vec![(1, vec![Drawn { rgba: Arc::new(vec![0; 8]), ..drawn(6, 1, 4, 1) }, Drawn { width: 0, ..drawn(4, 1, 4, 1) }])]);
        let unwanted = cache.sync(&short, 64, |_, _, _| panic!("not asked to make them"));
        assert_eq!(unwanted, ["5@4x4#5"]);
        assert!(cache.held().is_empty());
    }
}
