//! The terminal shapes one cluster per cell. UI text can use a separate family and shape
//! a whole line, sharing the font database and glyph atlas but not the terminal's advances.

use std::{collections::HashMap, rc::Rc, sync::OnceLock};

use cosmic_text::{Attrs, Buffer, CacheKey, CacheKeyFlags, Family, FontSystem, Metrics, Shaping, SubpixelBin, SwashCache, SwashContent, SwashImage, fontdb};

use subline_terminal_surface::font;
pub(crate) use subline_terminal_surface::font::rgba;

/// Families tried in order when none is asked for and the system names none.
const FAMILIES: &[&str] = &["JetBrains Mono", "DejaVu Sans Mono", "Noto Sans Mono", "Liberation Mono", "SF Mono", "Menlo", "Cascadia Mono", "Consolas"];

/// A family installed, and whether its faces are all of one width.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Installed {
    pub(crate) name: String,
    pub(crate) mono: bool,
}

/// The locale and the fonts installed, those beside the settings too. With some thousands of
/// files that takes long enough for a window to be seen to stand still.
fn read() -> (String, fontdb::Database) {
    #[cfg(test)]
    tests::READS.set(tests::READS.get() + 1);
    let (locale, mut db) = FontSystem::new().into_locale_and_db();
    db.load_fonts_dir(crate::config::path().with_file_name("fonts"));
    (locale, db)
}

/// What [`read`] gave the first time: a window has it before its first frame.
fn known() -> &'static (String, fontdb::Database) {
    static KNOWN: OnceLock<(String, fontdb::Database)> = OnceLock::new();
    KNOWN.get_or_init(read)
}

/// The families installed, by name; read once, so one installed since shows after a restart.
pub(crate) fn installed() -> &'static [Installed] {
    static ALL: OnceLock<Vec<Installed>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all: Vec<Installed> = Vec::new();
        for face in known().1.faces() {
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

/// NeoDunggeunmo Regular has square outline pixels, 64 design units each in a 1024-unit em.
const NEODGM_PPEM: f32 = 16.0;

/// Flag the raster key, not the shaping attributes: a fallback in the same run keeps its own raster.
fn pixel_key(mut key: CacheKey, postscript: &str) -> CacheKey {
    let size = f32::from_bits(key.font_size_bits);
    if postscript == "NeoDunggeunmo-Regular"
        && size >= NEODGM_PPEM
        && size % NEODGM_PPEM == 0.0
        && key.glyph_id != 0
        && !key.flags.contains(CacheKeyFlags::FAKE_ITALIC)
        && key.x_bin == SubpixelBin::Zero
        && key.y_bin == SubpixelBin::Zero
    {
        key.flags.insert(CacheKeyFlags::PIXEL_FONT);
    }
    key
}

/// A cell's width to the size in the core's tests, DejaVu Sans Mono's: what fits in a window is
/// counted in cells, and the tests give windows in pixels, so they count the same cells whatever
/// monospace the machine has. Glyphs are still shaped in that monospace.
const TEST_ADVANCE: f32 = 0.6;

/// A single line measured in pixels, not a number of terminal columns.
pub(crate) struct Line {
    pub(crate) glyphs: Vec<Placed>,
    pub(crate) width: f32,
}

struct Typography {
    family: String,
    scale: f32,
}

#[derive(PartialEq, Eq, Hash)]
enum LineKind {
    Label { width: u32 },
    Panel { mono: bool, size: u32, preview: Option<String> },
}

#[derive(PartialEq, Eq, Hash)]
struct LineKey {
    text: String,
    bold: bool,
    height: u32,
    kind: LineKind,
}

/// Session titles can change on every frame, so both UI line paths share an entry limit.
const LINE_LIMIT: usize = 512;

pub(crate) struct Fonts {
    ui: Option<Typography>,
    lines: HashMap<LineKey, Rc<Line>>,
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

fn have(name: &str, db: &fontdb::Database) -> bool {
    db.faces().any(|f| f.families.iter().any(|(n, _)| n == name))
}

impl Fonts {
    pub(crate) fn new(family: Option<&str>, size: f32, line: f32) -> Self {
        // One asked for and not known may be installed since.
        let (locale, db) = if family.is_some_and(|f| !have(f, &known().1)) { read() } else { known().clone() };
        let family = family
            .filter(|f| have(f, &db))
            .or_else(|| system_monospace().filter(|f| have(f, &db)))
            .map(str::to_owned)
            .or_else(|| FAMILIES.iter().find(|f| have(f, &db)).map(|f| f.to_string()))
            .unwrap_or_default();
        let system = FontSystem::new_with_locale_and_db(locale, db);
        let emoji = font::emoji_family(&system).map(str::to_owned);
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
        let mut fonts = Self {
            system,
            ui: None,
            lines: HashMap::new(),
            cache: SwashCache::new(),
            emoji,
            family,
            draw: size,
            line,
            size,
            cell_width: 0.0,
            cell_height: 0.0,
            shaped: HashMap::new(),
        };
        fonts.set_size(size);
        fonts
    }

    pub(crate) fn set_size(&mut self, size: f32) {
        self.size = size;
        self.draw = size;
        self.cell_height = (size * self.line).round();
        self.shaped.clear();
        self.lines.clear();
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
            let Line { glyphs: mut placed, width: wide } = self.shape_at(text, face, self.draw);
            if wide > room * OVER {
                placed = self.shape_at(text, face, self.draw * room / wide).glyphs;
            }
            self.shaped.insert(key.clone(), placed);
        }
        &self.shaped[&key]
    }

    fn shape_at(&mut self, text: &str, face: Face, size: f32) -> Line {
        let family = match &self.emoji {
            Some(emoji) if font::is_emoji(text) => Family::Name(emoji),
            _ => Family::Monospace,
        };
        let line = self.cell_height * self.draw / self.size;
        Self::layout(&mut self.system, text, face, family, size, line)
    }

    pub(crate) fn set_ui(&mut self, family: Option<&str>, scale: f32) {
        self.ui = family.filter(|name| have(name, self.system.db())).map(|name| Typography { family: name.into(), scale });
        self.lines.clear();
    }

    pub(crate) fn has_ui(&self) -> bool {
        self.ui.is_some()
    }

    /// UI text keeps its own advances and kerning. A long label shrinks as a unit to fit its hit area.
    pub(crate) fn label(&mut self, text: &str, bold: bool, width: f32, height: f32) -> Option<Rc<Line>> {
        let ui = self.ui.as_ref()?;
        if text.is_empty() || width < 1.0 || height < 1.0 {
            return None;
        }
        let key = LineKey { text: text.to_owned(), bold, height: height.to_bits(), kind: LineKind::Label { width: width.to_bits() } };
        let size = (self.size * ui.scale).min(height);
        let system = &mut self.system;
        Some(Self::cached_line(&mut self.lines, key, || {
            let mut shape = |size| Self::layout(system, text, Face { bold, italic: false }, Family::Name(&ui.family), size, height);
            let line = shape(size);
            if line.width > width { shape((size * width / line.width).max(1.0)) } else { line }
        }))
    }

    /// Shape at the given physical size and line height. The caller clips the line to its panel.
    pub(crate) fn panel_line(&mut self, text: &str, bold: bool, mono: bool, size: f32, height: f32) -> Rc<Line> {
        self.panel_family(text, bold, mono, size, height, None)
    }

    pub(crate) fn panel_family(&mut self, text: &str, bold: bool, mono: bool, size: f32, height: f32, preview: Option<&str>) -> Rc<Line> {
        let kind = LineKind::Panel { mono, size: size.to_bits(), preview: preview.map(str::to_owned) };
        let key = LineKey { text: text.to_owned(), bold, height: height.to_bits(), kind };
        let family = match preview {
            Some("") if !mono => Family::SansSerif,
            Some("") => default_family().map_or(Family::Monospace, Family::Name),
            Some(name) => Family::Name(name),
            None if mono => Family::Monospace,
            None => self.ui.as_ref().map_or(Family::SansSerif, |ui| Family::Name(&ui.family)),
        };
        let system = &mut self.system;
        Self::cached_line(&mut self.lines, key, || Self::layout(system, text, Face { bold, italic: false }, family, size, height))
    }

    fn cached_line(lines: &mut HashMap<LineKey, Rc<Line>>, key: LineKey, shape: impl FnOnce() -> Line) -> Rc<Line> {
        if let Some(line) = lines.get(&key) {
            return Rc::clone(line);
        }
        let line = Rc::new(shape());
        if lines.len() >= LINE_LIMIT {
            lines.clear();
        }
        lines.insert(key, Rc::clone(&line));
        line
    }

    fn layout(system: &mut FontSystem, text: &str, face: Face, family: Family<'_>, size: f32, line: f32) -> Line {
        let buffer = font::shape(system, text, family, size, line, face.bold, face.italic);
        let wide = buffer.layout_runs().map(|run| run.line_w).fold(0.0, f32::max);
        let db = system.db();
        let pixel_family = matches!(db.family_name(&family), "NeoDunggeunmo" | "Neo둥근모");
        let placed = buffer
            .layout_runs()
            .flat_map(|run| {
                run.glyphs.iter().map(move |g| {
                    let p = g.physical((0.0, run.line_y), 1.0);
                    let key = if pixel_family && let Some(face) = db.face(p.cache_key.font_id) {
                        pixel_key(p.cache_key, &face.post_script_name)
                    } else {
                        p.cache_key
                    };
                    Placed { key, x: p.x, y: p.y }
                })
            })
            .collect();
        Line { glyphs: placed, width: wide }
    }

    /// A native mask and its integer texel size, or the ordinary image at the shaped size.
    pub(crate) fn atlas_image(&mut self, mut key: CacheKey) -> Option<(&SwashImage, i32)> {
        if key.flags.contains(CacheKeyFlags::PIXEL_FONT) {
            key.flags.remove(CacheKeyFlags::PIXEL_FONT);
            let mut native = CacheKey { font_size_bits: NEODGM_PPEM.to_bits(), ..key };
            native.flags.insert(CacheKeyFlags::DISABLE_HINTING);
            if self.image(native).is_some_and(|i| i.content == SwashContent::Mask && i.data.iter().all(|&a| a == 0 || a == 255)) {
                let scale = (f32::from_bits(key.font_size_bits) / NEODGM_PPEM) as i32;
                return self.image(native).map(|i| (i, scale));
            }
        }
        self.image(key).map(|i| (i, 1))
    }

    pub(crate) fn image(&mut self, key: CacheKey) -> Option<&SwashImage> {
        self.cache.get_image(&mut self.system, key).as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic_text::Weight;

    thread_local! {
        /// How often this thread read the fonts installed.
        pub(super) static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    #[test]
    fn a_window_that_has_its_fonts_lists_those_installed_and_takes_another_without_reading_them_again() {
        Fonts::new(None, 13.0, 1.2);
        let before = READS.get();
        let all = installed();
        if let Some(other) = all.iter().rfind(|f| f.mono) {
            assert_eq!(Fonts::new(Some(&other.name), 13.0, 1.2).family, other.name);
        }
        default_family();
        assert_eq!(READS.get(), before);
        // Not among them, it may be new.
        Fonts::new(Some("no such family"), 13.0, 1.2);
        assert_eq!(READS.get(), before + 1);
    }

    #[test]
    fn only_aligned_glyphs_of_the_regular_pixel_face_use_its_native_mask() {
        let key = |size| CacheKey::new(fontdb::ID::dummy(), 1, size, (0.0, 0.0), Weight::NORMAL, CacheKeyFlags::empty()).0;
        let flagged = |key| pixel_key(key, "NeoDunggeunmo-Regular").flags.contains(CacheKeyFlags::PIXEL_FONT);
        for size in [16.0, 32.0, 48.0] {
            assert!(flagged(key(size)));
        }
        for size in [8.0, 16.25, 24.0, 31.999] {
            assert!(!flagged(key(size)));
        }
        let key = key(32.0);
        assert_eq!(pixel_key(key, "Other-Regular"), key);
        assert!(!flagged(CacheKey { glyph_id: 0, ..key }));
        assert!(!flagged(CacheKey { x_bin: SubpixelBin::Two, ..key }));
        assert!(!flagged(CacheKey { flags: CacheKeyFlags::FAKE_ITALIC, ..key }));
    }

    #[test]
    fn neodgm_latin_and_hangul_keep_their_native_masks_and_target_advances() {
        let file = std::env::var_os("SUBLINE_TEST_NEODGM").map(|path| {
            let dir = crate::config::path().with_file_name("fonts");
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join("neodgm.ttf");
            std::fs::copy(path, &file).unwrap();
            file
        });
        let mut fonts = Fonts::new(Some("NeoDunggeunmo"), 16.0, 1.25);
        if file.is_some() {
            assert_eq!(fonts.family, "NeoDunggeunmo");
        } else if !have("NeoDunggeunmo", fonts.system.db()) {
            eprintln!("skipped: NeoDunggeunmo is not installed and SUBLINE_TEST_NEODGM is unset");
            return;
        }
        let line = |fonts: &mut Fonts, size| {
            Fonts::layout(&mut fonts.system, "M한", Face { bold: false, italic: false }, Family::Name("NeoDunggeunmo"), size, size * 1.25)
        };
        let native = line(&mut fonts, 16.0);
        let chosen = Fonts::layout(&mut fonts.system, "M한", Face { bold: true, italic: false }, Family::Monospace, 16.0, 20.0);
        assert_eq!(chosen.glyphs[0].key.font_id, native.glyphs[0].key.font_id);
        if let Some(path) = file {
            std::fs::remove_file(path).unwrap();
        }
        assert_eq!(native.width, 24.0);
        assert_eq!(native.glyphs.len(), 2);
        for scale in [2, 3] {
            let large = line(&mut fonts, 16.0 * scale as f32);
            assert_eq!(large.width, native.width * scale as f32);
            assert_eq!(large.glyphs.len(), native.glyphs.len());
            for (p, n) in large.glyphs.iter().zip(&native.glyphs) {
                assert_eq!((p.x, p.y), (n.x * scale, n.y * scale));
                let (image, factor) = fonts.atlas_image(n.key).unwrap();
                assert_eq!(factor, 1);
                assert!(image.data.contains(&255));
                let mask = image.data.clone();
                let (image, factor) = fonts.atlas_image(p.key).unwrap();
                assert_eq!(factor, scale);
                assert_eq!(image.data, mask);
            }
        }
    }

    #[test]
    fn changing_ui_scale_replaces_the_line_without_changing_cell_metrics() {
        let mut fonts = Fonts::new(None, 24.0, 1.25);
        let cell = (fonts.cell_width, fonts.cell_height);
        let family = fonts.family.clone();
        fonts.set_ui(Some(&family), 0.75);
        let line = |f: &mut Fonts| f.label("studio", false, 400.0, 30.0).unwrap();
        let small = line(&mut fonts);
        assert!(Rc::ptr_eq(&small, &line(&mut fonts)));
        fonts.set_ui(Some(&family), 1.25);
        assert!(line(&mut fonts).width > small.width);
        assert_eq!((fonts.cell_width, fonts.cell_height), cell);
        fonts.set_size(12.0);
        assert!(line(&mut fonts).width < small.width);
        fonts.set_ui(Some("Missing UI family"), 1.0);
        assert!(!fonts.has_ui());
    }

    #[test]
    fn panel_lines_use_the_requested_pixel_sizes() {
        let mut fonts = Fonts::new(None, 24.0, 1.25);
        let family = fonts.family.clone();
        if family.is_empty() {
            eprintln!("skipped: no terminal font family");
            return;
        }
        fonts.set_ui(Some(&family), 1.5);
        let small = fonts.panel_line("studio", false, false, 13.25, 32.0);
        let large = fonts.panel_line("studio", false, false, 21.75, 32.0);
        assert!(large.width > small.width);
        assert_eq!(small.glyphs[0].key.font_size_bits, 13.25_f32.to_bits());
        assert_eq!(large.glyphs[0].key.font_size_bits, 21.75_f32.to_bits());
    }

    #[test]
    fn panel_lines_are_cached_until_font_settings_change() {
        let mut fonts = Fonts::new(None, 24.0, 1.25);
        fonts.set_ui(Some("Missing UI family"), 1.0);
        assert!(fonts.label("studio", false, 400.0, 24.0).is_none());
        let line = |f: &mut Fonts| f.panel_line("studio", false, false, 16.0, 24.0);
        let initial = line(&mut fonts);
        assert!(Rc::ptr_eq(&initial, &line(&mut fonts)));
        assert!(!Rc::ptr_eq(&initial, &fonts.panel_line("studio", false, true, 16.0, 24.0)));
        assert!(!Rc::ptr_eq(&initial, &fonts.panel_line("studio", false, false, 16.0, 25.0)));
        let family = fonts.family.clone();
        fonts.set_ui(Some(&family), 1.0);
        let updated = line(&mut fonts);
        assert!(!Rc::ptr_eq(&initial, &updated));
        fonts.set_size(32.0);
        assert!(!Rc::ptr_eq(&updated, &line(&mut fonts)));
    }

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
