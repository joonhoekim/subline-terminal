//! The vertices of a frame: a screen's cells, glyphs, cursor and pictures, and the labels.

use super::*;

pub(super) struct Builder<'a> {
    pub(super) atlas: &'a mut Atlas,
    pub(super) texture: &'a mut dyn Texture,
    pub(super) vertices: Vec<f32>,
    /// The pictures' quads by id, and how much of `vertices` lies under them.
    pub(super) pictures: HashMap<u32, Vec<f32>>,
    pub(super) under: usize,
}

/// A title and its annotations share a clip. A title that fills it leaves no space for annotations.
#[derive(Default)]
pub(super) struct Inline {
    end: Option<f32>,
}

impl Inline {
    pub(super) fn advance(&mut self, clip: Rect, width: f32, gap: f32) -> Rect {
        let x = self.end.map_or(clip.x, |end| end + gap).min(clip.right());
        let w = width.ceil().min(clip.right() - x);
        self.end = Some(x + w);
        Rect { x, w, ..clip }
    }
}

fn text_of(cell: &Cell) -> String {
    let mut text = String::from(cell.c);
    text.extend(cell.extra.as_deref());
    text
}

/// The cells that are one glyph together, which the grid keeps apart: a flag's two regional
/// indicators, and emoji joined by ZWJ (a family, a skin tone's profession). The first cell's
/// place has the whole text and the others' nothing; the glyph is drawn from the first.
pub(super) fn joined(screen: &Screen) -> HashMap<usize, String> {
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

    pub(super) fn rect(&mut self, r: (f32, f32, f32, f32), c: Rgb) {
        self.quad(r, [0.0; 4], [c[0], c[1], c[2], 1.0], 0.0);
    }

    fn glyphs(&mut self, fonts: &mut Fonts, text: &str, face: Face, at: (f32, f32), color: Rgb) {
        let placed = fonts.shape(text, face).to_vec();
        self.placed(fonts, &placed, at, color, None);
    }

    fn placed(&mut self, fonts: &mut Fonts, placed: &[font::Placed], at: (f32, f32), color: Rgb, clip: Option<Rect>) {
        for p in placed {
            let Some(slot) = self.atlas.get(self.texture, fonts, p.key) else {
                continue;
            };
            let x = at.0 + (p.x + slot.left) as f32;
            let y = at.1 + (p.y - slot.top) as f32;
            let mode = if slot.color { 2.0 } else { 1.0 };
            let mut rect = Rect::new(x, y, slot.width as f32, slot.height as f32);
            let mut uv = slot.uv;
            if let Some(area) = clip {
                if !rect.meets(&area) {
                    continue;
                }
                let (right, bottom) = (rect.right().min(area.right()), rect.bottom().min(area.bottom()));
                rect.x = rect.x.max(area.x);
                rect.y = rect.y.max(area.y);
                rect.w = right - rect.x;
                rect.h = bottom - rect.y;
                let pixel = 1.0 / ATLAS as f32;
                uv = [uv[0] + (rect.x - x) * pixel, uv[1] + (rect.y - y) * pixel, uv[0] + (right - x) * pixel, uv[1] + (bottom - y) * pixel];
            }
            self.quad(rect.tuple(), uv, [color[0], color[1], color[2], 1.0], mode);
        }
    }

    /// `reach`: the left edge, top and bottom the screen's lines go on to from its first column,
    /// first row and last row.
    pub(super) fn screen(&mut self, fonts: &mut Fonts, palette: &Palette, c: &PaneContent, reach: Option<(f32, f32, f32)>) {
        let grid = c.grid;
        let (cw, ch) = grid.cell;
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
                let (x, y) = (grid.origin.0 + col * cw, grid.origin.1 + (row - screen.above as f32) * ch + grid.shift);
                // Long lines shown whole run far past the pane.
                if c.magnify.view.0 == 1.0 && (x + 2.0 * cw < c.clip.x || x > c.clip.right()) {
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
                    let t = grid.scale.max(1.0) * 2.0;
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
                let line = grid.scale.max(1.0).round();
                let under = cell.underline.map_or(fg, |c| palette.rgb(c));
                let (low, w) = (y + ch - 2.0 * line, cw * width);
                // Pieces `on` long every `every`, counted from the screen's left so cells join;
                // each `rise(i)` lines up from the underline's place.
                let mut pieces = |on: f32, every: f32, rise: &dyn Fn(i32) -> f32| {
                    let mut i = ((x - grid.origin.0) / every).ceil() as i32;
                    while grid.origin.0 + i as f32 * every < x + w {
                        let at = grid.origin.0 + i as f32 * every;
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
            let line = grid.scale.max(1.0).round();
            let edge = palette.rgb(c.box_color);
            for &(row, from, to) in c.boxed {
                let (x, y) = (grid.origin.0 + from as f32 * cw, grid.origin.1 + (row as f32 - screen.above as f32) * ch + grid.shift);
                let w = (to + 1 - from) as f32 * cw;
                for r in [(x, y, w, line), (x, y + ch - line, w, line), (x, y, line, ch), (x + w - line, y, line, ch)] {
                    self.rect(r, edge);
                }
            }
        }
        if let Some(screen) = c.screen.filter(|_| !c.preedit.is_empty()) {
            let mut x = grid.origin.0 + screen.cursor.col as f32 * cw;
            let y = grid.origin.1 + (screen.cursor.row as f32 - screen.above as f32) * ch + grid.shift;
            let line = grid.scale.max(1.0).round();
            for ch_ in c.preedit.chars() {
                let width = unicode_width::UnicodeWidthChar::width(ch_).unwrap_or(1).max(1) as f32;
                self.rect((x, y, cw * width, ch), palette.background);
                self.glyphs(fonts, &ch_.to_string(), Face { bold: false, italic: false }, (x, y), palette.foreground);
                self.rect((x, y + ch - 2.0 * line, cw * width, line), palette.cursor);
                x += cw * width;
            }
        }
    }

    pub(super) fn panel(&mut self, fonts: &mut Fonts, panel: &crate::picker::panel::Panel) {
        use crate::picker::panel::Paint;
        for part in &panel.paint {
            match part {
                Paint::Shape(r, fg, shape) => super::shapes::draw(*shape, *r, |points| self.tri(points, *fg)),
                Paint::Fill(rect, fg) => self.rect(rect.tuple(), *fg),
                Paint::Text { rect, text, size, fg, mono, bold, right } => {
                    if text.is_empty() {
                        continue;
                    }
                    let preview = panel.preview_fonts.as_ref().map(|pair| pair[usize::from(*mono)].as_deref().unwrap_or_default());
                    let line = fonts.panel_family(text, *bold, *mono, *size, rect.h, preview);
                    let x = if *right { rect.right() - line.width } else { rect.x };
                    self.placed(fonts, &line.glyphs, (x.round(), rect.y), *fg, Some(*rect));
                }
            }
        }
    }

    pub(super) fn ui_line(&mut self, fonts: &mut Fonts, text: &str, bold: bool, rect: Rect, fg: Rgb, centre: bool) -> bool {
        let Some(line) = fonts.label(text, bold, rect.w, rect.h) else { return false };
        let offset = if centre { ((rect.w - line.width) / 2.0).max(0.0) } else { 0.0 };
        self.placed(fonts, &line.glyphs, ((rect.x + offset).round(), rect.y.round()), fg, Some(rect));
        true
    }

    /// Drawn over the screen as it is, not magnified with it.
    pub(super) fn labels(&mut self, fonts: &mut Fonts, labels: &[Label]) {
        let magnified = std::mem::replace(&mut fonts.draw, fonts.size);
        let mut inline = Inline::default();
        for label in labels {
            let (x, y, w, h) = label.rect.tuple();
            if !matches!(label.lettering, crate::style::Lettering::Inline { .. }) {
                inline = Inline::default();
            }
            if let crate::style::Lettering::Shape(shape) = label.lettering {
                super::shapes::draw(shape, label.rect, |points| self.tri(points, label.fg));
                continue;
            }
            self.quad(label.rect.tuple(), [0.0; 4], [label.bg[0], label.bg[1], label.bg[2], label.alpha], 0.0);
            if label.text.is_empty() || w <= 0.0 || h <= 0.0 {
                continue;
            }
            match label.lettering {
                crate::style::Lettering::Inline { size, mono, gap, underline } => {
                    let line = fonts.panel_line(&label.text, label.bold, mono, size.min(h), h);
                    let rect = inline.advance(label.rect, line.width, gap);
                    if rect.w > 0.0 {
                        self.placed(fonts, &line.glyphs, (rect.x, y.round()), label.fg, Some(rect));
                        if let Some((stroke, colour)) = underline {
                            self.rect((rect.x, rect.bottom() - stroke, rect.w, stroke), colour);
                        }
                    }
                    continue;
                }
                crate::style::Lettering::Icon(style) => {
                    if let Some(c) = label.text.chars().next()
                        && icons::draw(c, style, label.rect, |r| self.rect(r.tuple(), label.fg))
                    {
                        continue;
                    }
                }
                crate::style::Lettering::Text { size, mono } => {
                    let size = size.min(h);
                    let mut line = fonts.panel_line(&label.text, label.bold, mono, size, h);
                    if line.width > w {
                        line = fonts.panel_line(&label.text, label.bold, mono, (size * w / line.width).max(size * 0.8), h);
                    }
                    let start = (x + ((w - line.width) / 2.0).max(0.0)).round();
                    self.placed(fonts, &line.glyphs, (start, y.round()), label.fg, Some(label.rect));
                    continue;
                }
                crate::style::Lettering::Cell | crate::style::Lettering::Shape(_) => (),
            }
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
            if self.ui_line(fonts, &label.text, label.bold, label.rect, label.fg, true) {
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
        fonts.draw = magnified;
    }
}

impl Builder<'_> {
    /// Pane `c`, its magnified glyphs `stretch`ed from the font's size rather than drawn at the
    /// magnified size.
    pub(super) fn pane(&mut self, fonts: &mut Fonts, palette: &Palette, c: &PaneContent, stretch: bool) -> PaneFrame {
        let sharp = c.magnify.sharp && !stretch;
        let (grid, view) = if sharp { (c.grid.magnified(c.magnify.view), (1.0, 0.0, 0.0)) } else { (c.grid, c.magnify.view) };
        fonts.draw = if sharp { fonts.size * c.magnify.view.0 } else { fonts.size };
        let c = PaneContent { grid, magnify: Magnify { view, sharp: false }, ..*c };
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
        let (x, y, w, h) = c.clip.tuple();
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
