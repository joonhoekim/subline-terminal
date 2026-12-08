//! The glyph atlas: where each glyph drawn is in the one texture, and the texture as the GPU API
//! keeps it.

use super::*;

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
    pub(super) slots: HashMap<CacheKey, Option<Slot>>,
    /// The texture's side, pixels.
    pub(super) side: i32,
    x: i32,
    pub(super) y: i32,
    row: i32,
    /// A glyph did not fit since the frame began.
    pub(super) overflowed: bool,
    /// The sharp sizes (pane and glyph size) whose glyphs did not fit even in an empty atlas:
    /// their panes are stretched until how far one is magnified or the font's size changes.
    pub(super) stretched: Option<Vec<(u32, f32)>>,
}

impl Default for Atlas {
    fn default() -> Self {
        Self::sized(ATLAS)
    }
}

impl Atlas {
    pub(super) fn sized(side: i32) -> Self {
        Self { slots: HashMap::new(), side, x: 0, y: 0, row: 0, overflowed: false, stretched: None }
    }

    /// Forgets the glyphs drawn: another font is coming.
    pub fn forget(&mut self, texture: &mut dyn Texture) {
        self.stretched = None;
        self.start_over(texture);
    }

    /// Empties the atlas for the glyphs to come.
    pub(super) fn start_over(&mut self, texture: &mut dyn Texture) {
        self.slots.clear();
        (self.x, self.y, self.row) = (0, 0, 0);
        texture.clear();
    }

    pub(super) fn get(&mut self, texture: &mut dyn Texture, fonts: &mut Fonts, key: CacheKey) -> Option<Slot> {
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
