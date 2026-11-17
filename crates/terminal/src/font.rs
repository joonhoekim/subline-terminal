//! Text in cells: one monospace family (others fill in what it lacks), the cell it sets, and
//! each cluster of a cell shaped once into glyphs placed from the cell's corner.

use std::collections::HashMap;

use cosmic_text::{Attrs, Buffer, CacheKey, Family, FontSystem, Metrics, Shaping, Style, SwashCache, SwashContent, SwashImage, Weight, fontdb};

/// Families tried in order when none is asked for.
const FAMILIES: &[&str] = &["JetBrains Mono", "DejaVu Sans Mono", "Noto Sans Mono", "Liberation Mono", "SF Mono", "Menlo", "Cascadia Mono", "Consolas"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Face {
    pub bold: bool,
    pub italic: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Placed {
    pub key: CacheKey,
    /// From the cell's top left to the glyph's origin, in pixels.
    pub x: i32,
    pub y: i32,
}

pub struct Fonts {
    system: FontSystem,
    cache: SwashCache,
    /// In pixels on the buffer.
    pub size: f32,
    pub cell_width: f32,
    pub cell_height: f32,
    /// The size glyphs are drawn at: `size`, or larger in a zoomed view; cells keep `size`'s.
    pub draw: f32,
    /// A row's height, times the size.
    pub line: f32,
    shaped: HashMap<(String, Face, u32), Vec<Placed>>,
    /// A colour emoji family, when there is one.
    emoji: Option<String>,
}

impl Fonts {
    pub fn new(family: Option<&str>, size: f32, line: f32) -> Self {
        let system = FontSystem::new();
        let have = |name: &str, system: &FontSystem| system.db().faces().any(|f| f.families.iter().any(|(n, _)| n == name));
        let family = family
            .filter(|f| have(f, &system))
            .map(str::to_owned)
            .or_else(|| FAMILIES.iter().find(|f| have(f, &system)).map(|f| f.to_string()))
            .unwrap_or_default();
        let emoji = ["Noto Color Emoji", "Twemoji", "JoyPixels", "Apple Color Emoji"].iter().find(|f| have(f, &system)).map(|f| f.to_string());
        // cosmic-text picks a monospace fallback without looking at the style: with Sarasa Mono
        // installed, Hangul came out in its italic. Only the chosen family keeps slanted faces.
        let (locale, mut db) = system.into_locale_and_db();
        let slanted: Vec<_> = db.faces().filter(|f| f.style != fontdb::Style::Normal && !f.families.iter().any(|(n, _)| *n == family)).map(|f| f.id).collect();
        for id in slanted {
            db.remove_face(id);
        }
        if !family.is_empty() {
            db.set_monospace_family(&family);
        }
        let system = FontSystem::new_with_locale_and_db(locale, db);
        let mut fonts = Self { system, cache: SwashCache::new(), emoji, draw: size, line, size, cell_width: 0.0, cell_height: 0.0, shaped: HashMap::new() };
        fonts.set_size(size);
        fonts
    }

    pub fn set_size(&mut self, size: f32) {
        self.size = size;
        self.draw = size;
        self.cell_height = (size * self.line).round();
        self.shaped.clear();
        let mut buffer = Buffer::new(&mut self.system, Metrics::new(size, self.cell_height));
        let attrs = Attrs::new().family(Family::Monospace);
        buffer.set_text("MMMMMMMMMM", &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.system, false);
        let width = buffer.layout_runs().next().map_or(size * 6.0, |r| r.line_w);
        self.cell_width = (width / 10.0).round().max(1.0);
    }

    /// `text` (one cell's character and its marks) as glyphs from the cell's corner.
    pub fn shape(&mut self, text: &str, face: Face) -> &[Placed] {
        let key = (text.to_owned(), face, self.draw.to_bits());
        if !self.shaped.contains_key(&key) {
            let line = self.cell_height * self.draw / self.size;
            let mut buffer = Buffer::new(&mut self.system, Metrics::new(self.draw, line));
            let family = match (&self.emoji, text.chars().next()) {
                (Some(emoji), Some(c)) if is_emoji(c, text) => Family::Name(emoji),
                _ => Family::Monospace,
            };
            let attrs = Attrs::new().family(family).weight(if face.bold { Weight::BOLD } else { Weight::NORMAL }).style(if face.italic {
                Style::Italic
            } else {
                Style::Normal
            });
            buffer.set_text(text, &attrs, Shaping::Advanced, None);
            buffer.shape_until_scroll(&mut self.system, false);
            let placed = buffer
                .layout_runs()
                .flat_map(|run| {
                    run.glyphs.iter().map(move |g| {
                        let p = g.physical((0.0, run.line_y), 1.0);
                        Placed { key: p.cache_key, x: p.x, y: p.y }
                    })
                })
                .collect();
            self.shaped.insert(key.clone(), placed);
        }
        &self.shaped[&key]
    }

    pub fn image(&mut self, key: CacheKey) -> Option<&SwashImage> {
        self.cache.get_image(&mut self.system, key).as_ref()
    }
}

/// Whether a cell's text is drawn as an emoji: pictographs, or a symbol asked to look like one
/// (U+FE0F after it).
fn is_emoji(c: char, text: &str) -> bool {
    (0x1F000..=0x1FAFF).contains(&(c as u32)) || text.contains('\u{FE0F}')
}

/// An image as RGBA rows, and whether it carries its own colours (emoji) or is a mask to tint.
pub fn rgba(image: &SwashImage) -> (Vec<u8>, bool) {
    match image.content {
        SwashContent::Mask => (image.data.iter().flat_map(|&a| [255, 255, 255, a]).collect(), false),
        SwashContent::SubpixelMask => (image.data.as_chunks::<4>().0.iter().flat_map(|p| [255, 255, 255, p[0].max(p[1]).max(p[2])]).collect(), false),
        SwashContent::Color => (image.data.clone(), true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_the_family_lacks_comes_upright() {
        let mut fonts = Fonts::new(None, 13.0, 1.2);
        for text in ["한", "漢", "い"] {
            let keys: Vec<_> = fonts.shape(text, Face { bold: false, italic: false }).iter().map(|p| p.key.font_id).collect();
            for id in keys {
                let face = fonts.system.db().face(id).unwrap();
                assert_eq!(face.style, fontdb::Style::Normal, "{text} in {}", face.post_script_name);
            }
        }
    }
}
