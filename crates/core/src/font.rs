//! Text in cells: one monospace family (others fill in what it lacks), the cell it sets, and
//! each cluster of a cell shaped once into glyphs placed from the cell's corner.

use std::{collections::HashMap, sync::OnceLock};

use cosmic_text::{Attrs, Buffer, CacheKey, Family, FontSystem, Metrics, Shaping, Style, SwashCache, SwashContent, SwashImage, Weight, fontdb};

/// Families tried in order when none is asked for and the system names none.
const FAMILIES: &[&str] = &["JetBrains Mono", "DejaVu Sans Mono", "Noto Sans Mono", "Liberation Mono", "SF Mono", "Menlo", "Cascadia Mono", "Consolas"];

/// A family installed, and whether its faces are all of one width.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Installed {
    pub(crate) name: String,
    pub(crate) mono: bool,
}

/// The families installed, by name; read once, so one installed since shows after a restart.
pub(crate) fn installed() -> &'static [Installed] {
    static ALL: OnceLock<Vec<Installed>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        let mut all: Vec<Installed> = Vec::new();
        for face in db.faces() {
            let Some((name, _)) = face.families.first() else { continue };
            match all.iter_mut().find(|f| f.name == *name) {
                Some(f) => f.mono &= face.monospaced,
                None => all.push(Installed { name: name.clone(), mono: face.monospaced }),
            }
        }
        all.sort_by_key(|f| f.name.to_lowercase());
        all
    })
}

/// The family the system gives for `monospace`: fontconfig's answer where there is fontconfig
/// (its aliases are more than a font database reads of them), none elsewhere.
pub(crate) fn system_monospace() -> Option<&'static str> {
    static NAME: OnceLock<Option<String>> = OnceLock::new();
    NAME.get_or_init(|| {
        if cfg!(any(target_os = "macos", windows)) {
            return None;
        }
        let out = std::process::Command::new("fc-match").args(["-f", "%{family[0]}", "monospace"]).stdin(std::process::Stdio::null()).output().ok()?;
        let name = String::from_utf8(out.stdout).ok()?.trim().to_owned();
        (out.status.success() && !name.is_empty()).then_some(name)
    })
    .as_deref()
}

/// The family text is drawn in when the settings name none.
pub(crate) fn default_family() -> Option<&'static str> {
    let have = |name: &str| installed().iter().any(|f| f.name == name);
    system_monospace().filter(|f| have(f)).or_else(|| FAMILIES.iter().copied().find(|f| have(f)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Face {
    pub(crate) bold: bool,
    pub(crate) italic: bool,
}

/// How much wider than its cells a glyph may come before it is drawn smaller.
const OVER: f32 = 1.2;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Placed {
    pub(crate) key: CacheKey,
    /// From the cell's top left to the glyph's origin, in pixels.
    pub(crate) x: i32,
    pub(crate) y: i32,
}

/// A cell's width to the size in the core's tests, DejaVu Sans Mono's: what fits in a window is
/// counted in cells, and the tests give windows in pixels, so they count the same cells whatever
/// monospace the machine has. Glyphs are still shaped in that monospace.
const TEST_ADVANCE: f32 = 0.6;

pub(crate) struct Fonts {
    system: FontSystem,
    cache: SwashCache,
    /// In pixels on the buffer.
    pub(crate) size: f32,
    pub(crate) cell_width: f32,
    pub(crate) cell_height: f32,
    /// The size glyphs are drawn at: `size`, or larger in a magnified view; cells keep `size`'s.
    pub(crate) draw: f32,
    /// A row's height, times the size.
    pub(crate) line: f32,
    shaped: HashMap<(String, Face, u32), Vec<Placed>>,
    /// A colour emoji family, when there is one.
    emoji: Option<String>,
    /// The family text is in; empty when none of those asked for or tried is installed.
    pub(crate) family: String,
}

impl Fonts {
    pub(crate) fn new(family: Option<&str>, size: f32, line: f32) -> Self {
        let system = FontSystem::new();
        let have = |name: &str, system: &FontSystem| system.db().faces().any(|f| f.families.iter().any(|(n, _)| n == name));
        let family = family
            .filter(|f| have(f, &system))
            .or_else(|| system_monospace().filter(|f| have(f, &system)))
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
            db.set_monospace_family(family.as_str());
        }
        let system = FontSystem::new_with_locale_and_db(locale, db);
        let mut fonts =
            Self { system, cache: SwashCache::new(), emoji, family, draw: size, line, size, cell_width: 0.0, cell_height: 0.0, shaped: HashMap::new() };
        fonts.set_size(size);
        fonts
    }

    pub(crate) fn set_size(&mut self, size: f32) {
        self.size = size;
        self.draw = size;
        self.cell_height = (size * self.line).round();
        self.shaped.clear();
        self.cell_width = if cfg!(test) { (size * TEST_ADVANCE).round().max(1.0) } else { self.measured_width(size) };
    }

    /// The family's advance at `size`, as a whole number of pixels: a cell's width.
    fn measured_width(&mut self, size: f32) -> f32 {
        let mut buffer = Buffer::new(&mut self.system, Metrics::new(size, self.cell_height));
        let attrs = Attrs::new().family(Family::Monospace);
        buffer.set_text("MMMMMMMMMM", &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.system, false);
        let width = buffer.layout_runs().next().map_or(size * 6.0, |r| r.line_w);
        (width / 10.0).round().max(1.0)
    }

    /// `text` (one cell's character and its marks) as glyphs from the cell's corner.
    pub(crate) fn shape(&mut self, text: &str, face: Face) -> &[Placed] {
        let key = (text.to_owned(), face, self.draw.to_bits());
        if !self.shaped.contains_key(&key) {
            // A glyph wider than its cells (a fallback family's symbol, drawn at a wide
            // character's width for a narrow one) would lie over the next cell: it is drawn
            // smaller, as wide as its cells.
            let room = crate::tui::width(text).max(1) as f32 * self.cell_width * self.draw / self.size;
            let (mut placed, wide) = self.shape_at(text, face, self.draw);
            if wide > room * OVER {
                placed = self.shape_at(text, face, self.draw * room / wide).0;
            }
            self.shaped.insert(key.clone(), placed);
        }
        &self.shaped[&key]
    }

    /// `text` shaped at `size`, and how wide it came.
    fn shape_at(&mut self, text: &str, face: Face, size: f32) -> (Vec<Placed>, f32) {
        let line = self.cell_height * self.draw / self.size;
        let mut buffer = Buffer::new(&mut self.system, Metrics::new(size, line));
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
        let wide = buffer.layout_runs().map(|run| run.line_w).fold(0.0, f32::max);
        let placed = buffer
            .layout_runs()
            .flat_map(|run| {
                run.glyphs.iter().map(move |g| {
                    let p = g.physical((0.0, run.line_y), 1.0);
                    Placed { key: p.cache_key, x: p.x, y: p.y }
                })
            })
            .collect();
        (placed, wide)
    }

    pub(crate) fn image(&mut self, key: CacheKey) -> Option<&SwashImage> {
        self.cache.get_image(&mut self.system, key).as_ref()
    }
}

/// Whether a cell's text is drawn as an emoji: pictographs, or a symbol asked to look like one
/// (U+FE0F after it).
fn is_emoji(c: char, text: &str) -> bool {
    (0x1F000..=0x1FAFF).contains(&(c as u32)) || text.contains('\u{FE0F}')
}

/// An image as RGBA rows, and whether it carries its own colours (emoji) or is a mask to tint.
pub(crate) fn rgba(image: &SwashImage) -> (Vec<u8>, bool) {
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

    #[test]
    fn a_cell_is_the_familys_advance_measured_and_in_tests_a_fixed_share_of_the_size() {
        let mut fonts = Fonts::new(None, 28.0, 1.2);
        assert_eq!(fonts.cell_width, 17.0, "the share the tests count cells by");
        if !fonts.family.is_empty() {
            let measured = fonts.measured_width(28.0);
            assert!((28.0 * 0.4..=28.0 * 0.8).contains(&measured), "{} is {measured} wide at 28", fonts.family);
        }
    }

    #[test]
    fn the_families_installed_are_listed_once_each_by_name() {
        let all = installed();
        assert!(all.windows(2).all(|w| w[0].name.to_lowercase() <= w[1].name.to_lowercase() && w[0].name != w[1].name));
        if let Some(family) = default_family() {
            assert!(all.iter().any(|f| f.name == family), "{family} is one of them");
            assert_eq!(Fonts::new(None, 13.0, 1.2).system.db().family_name(&fontdb::Family::Monospace), family);
        }
    }
}
