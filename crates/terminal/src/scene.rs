//! A frame as the GPU draws it, whichever API that is: cell backgrounds and decorations as flat
//! quads, glyphs as quads from one RGBA atlas. Each vertex is position, atlas position, colour
//! and mode (0 flat, 1 a glyph mask tinted, 2 a glyph's own colours), FLOATS floats. Pictures in
//! cells are quads of the same kind (mode 2), each picture's from a texture of its own.

use std::{collections::HashMap, sync::Arc};

use cosmic_text::CacheKey;
use subline_terminal_proto::{CursorShape, Screen, flags};

use crate::{
    font::{self, Face, Fonts},
    palette::{Palette, Rgb},
    picture::{self, Pictures},
};

pub const ATLAS: i32 = 2048;
pub const FLOATS: usize = 9;

/// Text on a patch of colour over the screen, buffer pixels.
pub struct Label {
    pub text: String,
    pub rect: (f32, f32, f32, f32),
    pub bg: Rgb,
    pub fg: Rgb,
    pub bold: bool,
    /// The patch's opacity.
    pub alpha: f32,
}

/// Where the grid starts and how big a cell is, in buffer pixels.
#[derive(Debug, Clone, Copy)]
pub struct Layout {
    /// Where the first cell's corner is.
    pub origin: (f32, f32),
    /// The margin kept clear around the rows.
    pub pad: f32,
    /// The title bar's height above it all, when the window draws one.
    pub top: f32,
    pub cell: (f32, f32),
    pub scale: f32,
    /// How far down the rows are drawn: part of a line scrolled, or pulled past an end.
    pub shift: f32,
}

/// What the frame shows, besides the fonts, the palette and the atlas.
pub struct Content<'a> {
    pub screen: Option<&'a Screen>,
    /// Buffer pixels.
    pub size: (i32, i32),
    pub layout: Layout,
    pub focused: bool,
    pub cursor_on: bool,
    pub preedit: &'a str,
    pub selected: Option<((usize, usize), (usize, usize))>,
    pub found: &'a [(usize, usize, usize, bool)],
    /// Rows' cells to draw a box round (row, first and last column): what hints label.
    pub boxed: &'a [(usize, usize, usize)],
    pub box_color: subline_terminal_proto::Color,
    /// The zoom, and where the zoomed page sits.
    pub view: (f32, f32, f32),
    pub labels: &'a [Label],
    /// Cells beside the screen (the sessions), where they go, what is composed in them, and
    /// whether they lie over the screen: drawn as the labels are, the screen clipped right of
    /// them unless they lie over it.
    pub side: Option<(&'a Screen, Layout, &'a str, bool)>,
    /// The pictures the window holds, and whether they are this screen's: another session's
    /// cells looked at name pictures by the same ids.
    pub pictures: &'a Pictures,
    pub pictured: bool,
}

/// A frame: the screen drawn through the view and clipped to the margin, then the labels over
/// it as they are.
pub struct Frame {
    /// Premultiplied by its alpha, as Wayland and Core Animation take it.
    pub clear: [f32; 4],
    pub screen: Vec<f32>,
    pub view: (f32, f32, f32),
    /// Top-left x, y, width and height, buffer pixels.
    pub clip: (i32, i32, i32, i32),
    /// Glyphs stretched while a pinch goes on are smoothed; drawn at their size, sharp.
    pub smooth: bool,
    pub labels: Vec<f32>,
    /// Every picture the window holds, by id: a texture each, those no longer here to be
    /// dropped. Their quads are drawn as `screen` is, after its first `under` floats (the
    /// cells' backgrounds) and before the rest.
    pub pictures: Vec<Drawn>,
    pub under: usize,
}

/// A picture in a frame: its pixels (RGBA, row by row, not premultiplied), told apart by id and
/// version, and the quads that show parts of it, their atlas positions in the picture.
pub struct Drawn {
    pub id: u32,
    pub version: u32,
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<Vec<u8>>,
    pub vertices: Vec<f32>,
}

/// Where a glyph's image is in the atlas.
#[derive(Clone, Copy)]
pub struct Slot {
    pub uv: [f32; 4],
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub color: bool,
}

/// The atlas texture, as the GPU API keeps it.
pub trait Texture {
    /// RGBA rows into the rectangle at `x`, `y`.
    fn upload(&mut self, x: i32, y: i32, w: i32, h: i32, pixels: &[u8]);
    /// All transparent: a stretched glyph samples the gap around it, which must be empty or it
    /// draws a box.
    fn clear(&mut self);
}

/// Glyph images packed in rows into one texture; a full atlas starts over.
#[derive(Default)]
pub struct Atlas {
    slots: HashMap<CacheKey, Option<Slot>>,
    x: i32,
    y: i32,
    row: i32,
}

impl Atlas {
    /// Forgets the glyphs drawn: another font is coming.
    pub fn forget(&mut self, texture: &mut dyn Texture) {
        self.slots.clear();
        (self.x, self.y, self.row) = (0, 0, 0);
        texture.clear();
    }

    fn get(&mut self, texture: &mut dyn Texture, fonts: &mut Fonts, key: CacheKey) -> Option<Slot> {
        if let Some(slot) = self.slots.get(&key) {
            return *slot;
        }
        let slot = fonts.image(key).filter(|i| i.placement.width > 0 && i.placement.height > 0).map(|image| {
            let (w, h) = (image.placement.width as i32, image.placement.height as i32);
            let (left, top) = (image.placement.left, image.placement.top);
            let (pixels, color) = font::rgba(image);
            (w, h, left, top, pixels, color)
        });
        let slot = slot.map(|(w, h, left, top, pixels, color)| {
            if self.x + w + 1 > ATLAS {
                self.x = 0;
                self.y += self.row + 1;
                self.row = 0;
            }
            if self.y + h + 1 > ATLAS {
                self.slots.clear();
                texture.clear();
                self.x = 0;
                self.y = 0;
                self.row = 0;
            }
            texture.upload(self.x, self.y, w, h, &pixels);
            let s = ATLAS as f32;
            let slot =
                Slot { uv: [self.x as f32 / s, self.y as f32 / s, (self.x + w) as f32 / s, (self.y + h) as f32 / s], left, top, width: w, height: h, color };
            self.x += w + 1;
            self.row = self.row.max(h);
            slot
        });
        self.slots.insert(key, slot);
        slot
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
    fn screen(&mut self, fonts: &mut Fonts, palette: &Palette, c: &Content, reach: Option<(f32, f32, f32)>) {
        let layout = c.layout;
        let (cw, ch) = layout.cell;
        if let Some(screen) = c.screen {
            let cols = screen.cols as usize;
            let places: HashMap<usize, picture::Place> = if c.pictured { picture::places(screen).into_iter().collect() } else { HashMap::new() };
            // Backgrounds first: a wide glyph reaches over the next cell, whose background would
            // cover its right half.
            for (front, (i, cell)) in [false, true].into_iter().flat_map(|front| screen.cells.iter().enumerate().map(move |c| (front, c))) {
                if front && i == 0 {
                    self.under = self.vertices.len();
                }
                let (col, row) = ((i % cols.max(1)) as f32, (i / cols.max(1)) as f32);
                let (x, y) = (layout.origin.0 + col * cw, layout.origin.1 + (row - screen.above as f32) * ch + layout.shift);
                // Long lines shown whole run far past the window.
                if c.view.0 == 1.0 && (x + 2.0 * cw < 0.0 || x > c.size.0 as f32) {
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
                let mut text = String::from(cell.c);
                if let Some(extra) = &cell.extra {
                    text.push_str(extra);
                }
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
            let (x, y, w, h) = label.rect;
            self.quad(label.rect, [0.0; 4], [label.bg[0], label.bg[1], label.bg[2], label.alpha], 0.0);
            let mut chars = label.text.chars();
            if let (Some(c), None) = (chars.next(), chars.next())
                && let Some(shapes) = crate::boxes::icon(c, label.rect)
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

/// The frame for `content`, glyphs not yet in the atlas put there on the way.
pub fn build(atlas: &mut Atlas, texture: &mut dyn Texture, fonts: &mut Fonts, palette: &Palette, content: &Content) -> Frame {
    let mut builder = Builder { atlas, texture, vertices: Vec::new(), pictures: HashMap::new(), under: 0 };
    builder.screen(fonts, palette, content, None);
    let screen = std::mem::take(&mut builder.vertices);
    let under = builder.under;
    let held = content.pictures.held().into_iter();
    let pictures = held
        .map(|(id, p)| Drawn {
            id,
            version: p.version,
            width: p.width,
            height: p.height,
            rgba: p.rgba.clone(),
            vertices: builder.pictures.remove(&id).unwrap_or_default(),
        })
        .collect();
    let mut left = 0;
    if let Some((side, layout, preedit, over)) = content.side {
        let zoomed = std::mem::replace(&mut fonts.draw, fonts.size);
        let w = side.cols as f32 * layout.cell.0;
        if over {
            builder.rect((0.0, layout.top, layout.origin.0 + w, content.size.1 as f32 - layout.top), palette.background);
        }
        let plain = Content {
            screen: Some(side),
            layout,
            focused: true,
            cursor_on: true,
            preedit,
            selected: None,
            found: &[],
            boxed: &[],
            box_color: subline_terminal_proto::Color::Indexed(3),
            view: (1.0, 0.0, 0.0),
            labels: &[],
            side: None,
            pictured: false,
            ..*content
        };
        // Its lines go on to the window's edges, through the margin.
        builder.screen(fonts, palette, &plain, Some((0.0, layout.top, content.size.1 as f32)));
        fonts.draw = zoomed;
        if !over {
            left = w as i32;
        }
    }
    builder.labels(fonts, content.labels);
    let (bg, a, size) = (palette.background, palette.opacity, content.size);
    let (pad, top) = (content.layout.pad as i32, content.layout.top as i32);
    Frame {
        clear: [bg[0] * a, bg[1] * a, bg[2] * a, a],
        screen,
        view: content.view,
        clip: (pad + left, pad + top, (size.0 - 2 * pad - left).max(0), (size.1 - 2 * pad - top).max(0)),
        smooth: content.view.0 != 1.0,
        labels: builder.vertices,
        pictures,
        under,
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
        let labels = [Label { text: "×".into(), rect: (0.0, 0.0, 30.0, 30.0), bg: palette.background, fg: palette.foreground, bold: true, alpha: 1.0 }];
        let shown = screen("abba");
        let content = |labels| Content {
            screen: Some(&shown),
            size: (400, 200),
            layout,
            focused: true,
            cursor_on: true,
            preedit: "",
            selected: None,
            found: &[],
            boxed: &[],
            box_color: subline_terminal_proto::Color::Indexed(3),
            view: (1.0, 0.0, 0.0),
            labels,
            side: None,
            pictures: &none,
            pictured: false,
        };
        let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content(&labels));
        // Four cells of background, four glyphs, the cursor's block.
        assert_eq!(frame.screen.len(), (4 + 4 + 1) * 6 * FLOATS);
        assert_eq!(frame.labels.len(), 2 * 6 * FLOATS);
        assert_eq!(texture.uploads, 3, "a, b and ×");
        assert_eq!(frame.clip, (4, 34, 392, 162));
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
        let content = Content {
            screen: None,
            size: (400, 200),
            layout,
            focused: true,
            cursor_on: true,
            preedit: "",
            selected: None,
            found: &[],
            boxed: &[],
            box_color: subline_terminal_proto::Color::Indexed(3),
            view: (1.0, 0.0, 0.0),
            labels: &[],
            side: Some((&side, layout, "", false)),
            pictures: &none,
            pictured: false,
        };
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
        let rect = (60.0, 0.0, 30.0, 30.0);
        let labels: Vec<Label> = [crate::boxes::SIDEBAR, crate::boxes::HISTORY, crate::boxes::FIND, crate::boxes::PALETTE, crate::boxes::CLOSE]
            .into_iter()
            .map(|c| Label { text: c.into(), rect, bg: palette.background, fg, bold: true, alpha: 1.0 })
            .collect();
        let content = Content {
            screen: None,
            size: (400, 200),
            layout,
            focused: true,
            cursor_on: true,
            preedit: "",
            selected: None,
            found: &[],
            boxed: &[],
            box_color: subline_terminal_proto::Color::Indexed(3),
            view: (1.0, 0.0, 0.0),
            labels: &labels,
            side: None,
            pictures: &none,
            pictured: false,
        };
        let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content);
        assert_eq!(texture.uploads, 0);
        let vertices: Vec<&[f32]> = frame.labels.chunks(FLOATS).collect();
        assert!(vertices.len() > labels.len() * 6 * 2, "the patches and the strokes");
        for v in vertices.iter().skip(6) {
            assert_eq!(v[8], 0.0, "flat");
            assert!(v[0] >= rect.0 && v[0] <= rect.0 + rect.2 && v[1] >= rect.1 && v[1] <= rect.1 + rect.3);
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
            let content = Content {
                screen: Some(&shown),
                size: (400, 200),
                layout,
                focused: true,
                cursor_on: false,
                preedit: "",
                selected: None,
                found: &[],
                boxed: &[],
                box_color: Color::Indexed(3),
                view: (1.0, 0.0, 0.0),
                labels: &[],
                side: None,
                pictures: &none,
                pictured: false,
            };
            let frame = build(&mut Atlas::default(), &mut Counted::default(), &mut fonts, &palette, &content);
            let halfway: Vec<f32> = (0..3).map(|i| (fg[i] + bg[i]) / 2.0).collect();
            let drawn = frame.screen.chunks(FLOATS).next().expect("the glyph");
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
        let content = |pictures, pictured, selected| Content {
            screen: Some(&shown),
            size: (400, 200),
            layout,
            focused: true,
            cursor_on: true,
            preedit: "",
            selected,
            found: &[],
            boxed: &[],
            box_color: subline_terminal_proto::Color::Indexed(3),
            view: (1.0, 0.0, 0.0),
            labels: &[],
            side: None,
            pictures,
            pictured,
        };
        let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content(&waiting, true, None));
        assert!(frame.screen.is_empty() && frame.pictures.is_empty(), "not here yet: its cells are blank");
        let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content(&pictures, true, None));
        assert!(frame.screen.is_empty());
        let [drawn] = &frame.pictures[..] else { panic!("one picture") };
        assert_eq!((drawn.id, drawn.version, drawn.width, drawn.height, drawn.rgba.len()), (1, 1, 40, 20, 40 * 20 * 4));
        let got = quads(&drawn.vertices);
        assert_eq!(got.len(), 8);
        assert_eq!(got[0], ((4.0, 34.0, cw, ch), [0.0, 0.0, 0.25, 0.5]));
        assert_eq!(got[6], ((4.0 + 2.0 * cw, 34.0 + ch, cw, ch), [0.5, 0.5, 0.75, 1.0]), "the row's first cell told the others theirs");
        assert!(drawn.vertices.chunks(FLOATS).all(|v| v[4..] == [1.0, 1.0, 1.0, 1.0, 2.0]), "its own colours");
        let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content(&pictures, true, Some(((0, 3), (0, 4)))));
        assert_eq!((frame.under, frame.screen.len()), (2 * 6 * FLOATS, 3 * 6 * FLOATS), "the selection under the picture, and over its cell");
        assert_eq!(frame.screen[frame.under + 7], 0.5, "seen through");
        let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content(&pictures, false, None));
        assert!(frame.screen.is_empty() && frame.pictures[0].vertices.is_empty(), "another session's cells: kept, not drawn");
        assert_eq!(texture.uploads, 0, "no glyph for the cells");
    }
}
