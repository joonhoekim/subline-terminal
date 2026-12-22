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
    rect::Rect,
};

mod atlas;
mod builder;
mod frame;
mod icons;
mod shapes;

pub use atlas::{Atlas, Texture};
use builder::Builder;
use frame::{Drawn, PaneFrame};
pub use frame::{Frame, Pass, PictureCache, Tex};

pub const ATLAS: i32 = 2048;
pub const FLOATS: usize = 9;

/// Text on a patch of colour over the screen, buffer pixels.
pub(crate) struct Label {
    pub(crate) lettering: crate::style::Lettering,
    pub(crate) text: String,
    pub(crate) rect: Rect,
    pub(crate) bg: Rgb,
    pub(crate) fg: Rgb,
    pub(crate) bold: bool,
    /// The patch's opacity.
    pub(crate) alpha: f32,
}

impl Label {
    pub(crate) fn shape(rect: Rect, colour: Rgb, shape: crate::style::Shape) -> Self {
        Self { lettering: crate::style::Lettering::Shape(shape), ..Self::patch(rect, colour, 0.0) }
    }

    pub(crate) fn patch(rect: Rect, bg: Rgb, alpha: f32) -> Self {
        Self { lettering: crate::style::Lettering::Cell, text: String::new(), rect, bg, fg: bg, bold: false, alpha }
    }
}

/// Where the grid starts and how big a cell is, in buffer pixels.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CellGrid {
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
/// magnified as it is and clipped to its own rectangle, then what lies over them as it is.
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
    pub(crate) side: Option<Sidebar<'a>>,
    pub(crate) panel: Option<&'a crate::picker::panel::Panel>,
}

pub(crate) struct Sidebar<'a> {
    pub(crate) palette: Option<&'a Palette>,
    pub(crate) screen: &'a Screen,
    pub(crate) grid: CellGrid,
    pub(crate) preedit: &'a str,
    pub(crate) over: bool,
    pub(crate) headings: &'a [crate::tui::Heading],
}

/// What a pane shows.
#[derive(Clone, Copy)]
pub(crate) struct PaneContent<'a> {
    /// Tells its pictures from another pane's, which name theirs by the same ids.
    pub(crate) id: u32,
    pub(crate) screen: Option<&'a Screen>,
    pub(crate) grid: CellGrid,
    /// What it is drawn inside, buffer pixels: left, top, width and height.
    pub(crate) clip: Rect,
    pub(crate) magnify: Magnify,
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
    pub(crate) look: Look,
}

/// How the settings have a program's screen drawn, where the program leaves it to them.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Look {
    /// The least contrast of text with what is behind it (WCAG's ratio); 1 asks for none.
    pub(crate) contrast: f32,
    /// The cursor's shape where the program chose none, and how opaque it is drawn.
    pub(crate) cursor: CursorShape,
    pub(crate) opacity: f32,
}

/// The window's own screens, which choose their colours and their cursor.
impl Default for Look {
    fn default() -> Self {
        Self { contrast: 1.0, cursor: CursorShape::Block, opacity: 1.0 }
    }
}

/// How a pane is magnified: a point `p` is drawn at `p * scale + offset` (`view` is the scale and
/// the offset across and down).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Magnify {
    pub(crate) view: (f32, f32, f32),
    /// Its glyphs are drawn at the magnified size, sharp, rather than stretched from the font's.
    pub(crate) sharp: bool,
}

impl Magnify {
    pub(crate) const NONE: Self = Self { view: (1.0, 0.0, 0.0), sharp: false };
}

impl CellGrid {
    /// The cells themselves drawn bigger, where magnifying puts them.
    fn magnified(self, (z, dx, dy): (f32, f32, f32)) -> Self {
        Self {
            origin: (self.origin.0 * z + dx, self.origin.1 * z + dy),
            cell: (self.cell.0 * z, self.cell.1 * z),
            scale: self.scale * z,
            shift: self.shift * z,
            ..self
        }
    }
}

/// The frame for `content`, glyphs not yet in the atlas put there on the way. When they do not
/// all fit, the atlas starts over and the frame is built again; when they still do not, the
/// magnified panes are drawn stretched from glyphs at the font's size.
pub(crate) fn build(atlas: &mut Atlas, texture: &mut dyn Texture, fonts: &mut Fonts, palette: &Palette, content: &Content) -> Frame {
    let magnified: Vec<(u32, f32)> = content.panes.iter().filter(|p| p.magnify.sharp).map(|p| (p.id, p.magnify.view.0 * fonts.size)).collect();
    let mut stretch = !magnified.is_empty() && atlas.stretched.as_ref() == Some(&magnified);
    let mut started_over = false;
    loop {
        atlas.overflowed = false;
        let frame = build_once(atlas, texture, fonts, palette, content, stretch);
        if !atlas.overflowed {
            return frame;
        }
        if !started_over {
            started_over = true;
        } else if !magnified.is_empty() && !stretch {
            stretch = true;
            atlas.stretched = Some(magnified.clone());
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
    if let Some(Sidebar { screen: side, grid, preedit, over, headings, palette: preview }) = content.side {
        let palette = preview.unwrap_or(palette);
        if preview.is_some() {
            builder.rect(
                (grid.origin.0 - grid.pad, grid.top, content.size.0 as f32 - grid.origin.0 + grid.pad, content.size.1 as f32 - grid.top),
                palette.background,
            );
        }
        let w = side.cols as f32 * grid.cell.0;
        if over {
            builder.rect((0.0, grid.top, grid.origin.0 + w, content.size.1 as f32 - grid.top), palette.background);
        }
        let none = Pictures::default();
        let plain = PaneContent {
            id: 0,
            screen: Some(side),
            grid,
            clip: Rect::new(0.0, 0.0, content.size.0 as f32, content.size.1 as f32),
            magnify: Magnify::NONE,
            focused: true,
            cursor_on: true,
            preedit,
            selected: None,
            found: &[],
            boxed: &[],
            box_color: subline_terminal_proto::Color::Indexed(3),
            pictures: &none,
            pictured: false,
            look: Look::default(),
        };
        // Its lines go on to the window's edges, through the margin.
        builder.screen(fonts, palette, &plain, Some((grid.origin.0 - grid.pad, grid.top, content.size.1 as f32)), (0.0, 0.0));
        for heading in headings {
            let (cw, ch) = grid.cell;
            let x = grid.origin.0 + heading.cols.start as f32 * cw;
            let y = grid.origin.1 + heading.row as f32 * ch;
            let rect = Rect::new(x, y, heading.cols.len() as f32 * cw, ch);
            let fg = if heading.bold { palette.bold(heading.fg) } else { palette.rgb(heading.fg) };
            builder.ui_line(fonts, &heading.text, heading.bold, rect, fg, false);
        }
    }
    if let Some(panel) = content.panel {
        builder.panel(fonts, panel, palette);
    }
    builder.labels(fonts, content.labels);
    let (bg, a) = (palette.background, palette.opacity);
    Frame { clear: [bg[0] * a, bg[1] * a, bg[2] * a, a], panes, labels: builder.vertices }
}

#[cfg(test)]
mod tests;
