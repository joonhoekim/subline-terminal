//! Terminal font selection, shaping and glyph pixels, independent of the GPU atlas.

use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Style, SwashCache, SwashContent, SwashImage, Weight};

/// A pictograph or a symbol explicitly requesting emoji presentation.
pub fn is_emoji(text: &str) -> bool {
    matches!(text.chars().next(), Some('\u{1f000}'..='\u{1faff}')) || text.contains('\u{fe0f}')
}

pub fn emoji_family(system: &FontSystem) -> Option<&'static str> {
    ["Noto Color Emoji", "Twemoji", "JoyPixels", "Apple Color Emoji"]
        .into_iter()
        .find(|f| system.db().faces().any(|face| face.families.iter().any(|(name, _)| name == f)))
}

/// Resolve the face and shape before collecting glyphs for an atlas or a single image.
pub fn shape(system: &mut FontSystem, text: &str, family: Family<'_>, size: f32, line: f32, bold: bool, italic: bool) -> Buffer {
    let mut buffer = Buffer::new(system, Metrics::new(size, line));
    let regular_only = matches!(system.db().family_name(&family), "NeoDunggeunmo" | "Neo둥근모" | "GalmuriMono11");
    let attrs = Attrs::new().family(family).weight(if bold && !regular_only { Weight::BOLD } else { Weight::NORMAL }).style(if italic {
        Style::Italic
    } else {
        Style::Normal
    });
    buffer.set_text(text, &attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(system, false);
    buffer
}

/// An image as RGBA rows, and whether it carries its own colours (emoji) or is a mask to tint.
pub fn rgba(image: &SwashImage) -> (Vec<u8>, bool) {
    match image.content {
        SwashContent::Mask => (image.data.iter().flat_map(|&a| [255, 255, 255, a]).collect(), false),
        SwashContent::SubpixelMask => (image.data.as_chunks::<4>().0.iter().flat_map(|p| [255, 255, 255, p[0].max(p[1]).max(p[2])]).collect(), false),
        SwashContent::Color => (image.data.clone(), true),
    }
}

/// For hosts whose main atlas cannot draw colour bitmaps. The host caches the resulting texture.
pub struct Emoji {
    system: FontSystem,
    family: Option<&'static str>,
    cache: SwashCache,
}

impl Default for Emoji {
    fn default() -> Self {
        let system = FontSystem::new();
        Self { family: emoji_family(&system), system, cache: SwashCache::new() }
    }
}

impl Emoji {
    /// One complete colour glyph, without the surrounding cell whitespace.
    /// Never return just the first component of an unsupported sequence.
    pub fn raster(&mut self, text: &str, size: u16) -> Option<((u32, u32), Vec<u8>)> {
        if !is_emoji(text) || text.len() > 256 || !(1..=128).contains(&size) {
            return None;
        }
        let size = f32::from(size);
        let buffer = shape(&mut self.system, text, Family::Name(self.family?), size, size, false, false);
        let mut glyphs = buffer.layout_runs().flat_map(|run| run.glyphs.iter());
        let glyph = glyphs.next()?;
        if glyph.glyph_id == 0 || glyphs.next().is_some() {
            return None;
        }
        let key = glyph.physical((0., 0.), 1.).cache_key;
        let image = self.cache.get_image_uncached(&mut self.system, key)?;
        let (w, h) = (image.placement.width, image.placement.height);
        if image.content != SwashContent::Color || w.min(h) == 0 || w.max(h) > 512 {
            return None;
        }
        Some(((w, h), rgba(&image).0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presentation_selectors_and_flags_request_an_emoji_face() {
        assert!(is_emoji("🇰🇷"));
        assert!(is_emoji("☀️"));
        assert!(!is_emoji("☀"));
        assert!(!is_emoji(""));
    }

    #[test]
    fn a_pair_of_independent_emoji_is_not_a_single_bitmap() {
        let mut fonts = Emoji::default();
        assert!(fonts.raster("😀😀", 26).is_none());
        if fonts.family.is_none() {
            eprintln!("skipped: no colour emoji family");
            return;
        }
        let Some(((w, h), pixels)) = fonts.raster("😀", 26) else {
            eprintln!("skipped: no supported colour bitmap");
            return;
        };
        assert_eq!(pixels.len(), (w * h * 4) as usize);
        assert!(pixels.as_chunks::<4>().0.iter().any(|c| c[3] > 0 && c[0] != c[2]));
    }
}
