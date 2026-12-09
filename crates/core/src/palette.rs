//! Colours: the 16 named ones and the defaults (the protocol's: Catppuccin Mocha, the theme a
//! window has when the settings name none), the 6×6×6 cube and the greys.

use subline_terminal_proto::{Color, Colors};

use crate::config::choice;

pub type Rgb = [f32; 3];

choice! {
    /// One of the colour theme's 16 named colours as a setting names it, so that the setting
    /// follows the theme.
    pub(crate) enum ThemeColor {
        #[default]
        Black = "black",
        Red = "red",
        Green = "green",
        Yellow = "yellow",
        Blue = "blue",
        Magenta = "magenta",
        Cyan = "cyan",
        White = "white",
        BrightBlack = "bright-black",
        BrightRed = "bright-red",
        BrightGreen = "bright-green",
        BrightYellow = "bright-yellow",
        BrightBlue = "bright-blue",
        BrightMagenta = "bright-magenta",
        BrightCyan = "bright-cyan",
        BrightWhite = "bright-white",
    }
}

impl ThemeColor {
    /// The named colour, as cells have it: its place in the palette.
    pub(crate) fn color(self) -> Color {
        Color::Indexed(Self::ALL.iter().position(|c| *c == self).unwrap_or_default() as u8)
    }
}

fn float(c: [u8; 3]) -> Rgb {
    c.map(|v| v as f32 / 255.0)
}

fn byte(c: Rgb) -> [u8; 3] {
    c.map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8)
}

#[derive(Debug, Clone)]
pub(crate) struct Palette {
    pub(crate) foreground: Rgb,
    pub(crate) background: Rgb,
    pub(crate) cursor: Rgb,
    pub(crate) selection: Rgb,
    named: [Rgb; 16],
    /// The background's opacity.
    pub(crate) opacity: f32,
}

impl Default for Palette {
    fn default() -> Self {
        let c = Colors::default();
        Self {
            foreground: float(c.foreground),
            background: float(c.background),
            cursor: float(c.cursor),
            selection: float(c.selection),
            named: c.named.map(float),
            opacity: 1.0,
        }
    }
}

impl Palette {
    /// As the daemon hears them, for programs that ask.
    pub(crate) fn colors(&self) -> Colors {
        Colors {
            foreground: byte(self.foreground),
            background: byte(self.background),
            cursor: byte(self.cursor),
            selection: byte(self.selection),
            named: self.named.map(byte),
        }
    }

    /// The background `by` of the way to the text: patches and quiet words that suit light
    /// themes as well as dark.
    pub(crate) fn mix(&self, by: f32) -> Rgb {
        std::array::from_fn(|i| self.background[i] + (self.foreground[i] - self.background[i]) * by)
    }

    pub(crate) fn set_named(&mut self, i: usize, rgb: Rgb) {
        if let Some(c) = self.named.get_mut(i) {
            *c = rgb;
        }
    }

    pub(crate) fn rgb(&self, color: Color) -> Rgb {
        match color {
            Color::Foreground => self.foreground,
            Color::Background => self.background,
            Color::Rgb(r, g, b) => [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0],
            Color::Indexed(i) if i < 16 => self.named[i as usize],
            Color::Indexed(i) => float(Colors::default().indexed(i)),
        }
    }

    /// The colour for text of colour `text` over `behind` (a selection, a match): its own, or
    /// the background's where that reads better. Themes have it either way: a quiet selection
    /// under the text as it is, or a bright one under the background's colour.
    pub(crate) fn over(&self, text: Rgb, behind: Rgb) -> Rgb {
        if contrast(text, behind) >= contrast(self.background, behind) { text } else { self.background }
    }

    /// A bold text's colour: the bright one of the first eight.
    pub(crate) fn bold(&self, color: Color) -> Rgb {
        match color {
            Color::Indexed(i) if i < 8 => self.named[i as usize + 8],
            c => self.rgb(c),
        }
    }
}

/// `rgb` with its hue turned `hue` degrees and its saturation and lightness (HSL's, 0 to 1)
/// moved by that much, each kept within what it can be.
pub(crate) fn shifted(rgb: [u8; 3], hue: f32, saturation: f32, lightness: f32) -> [u8; 3] {
    let [r, g, b] = float(rgb);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (l, d) = ((max + min) / 2.0, max - min);
    let s = if d == 0.0 { 0.0 } else { d / (1.0 - (2.0 * l - 1.0).abs()) };
    let h = match () {
        _ if d == 0.0 => 0.0,
        _ if max == r => 60.0 * ((g - b) / d).rem_euclid(6.0),
        _ if max == g => 60.0 * ((b - r) / d + 2.0),
        _ => 60.0 * ((r - g) / d + 4.0),
    };
    let (h, s, l) = ((h + hue).rem_euclid(360.0), (s + saturation).clamp(0.0, 1.0), (l + lightness).clamp(0.0, 1.0));
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match (h / 60.0) as u8 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    byte([r, g, b].map(|v| v + l - c / 2.0))
}

/// WCAG's contrast ratio of two colours, 1 to 21.
fn contrast(a: Rgb, b: Rgb) -> f32 {
    let light = |c: Rgb| {
        let [r, g, b] = c.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    };
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}

#[cfg(test)]
#[test]
fn text_over_a_selection_is_its_own_or_the_backgrounds_as_reads_better() {
    let hex = |v: u32| float([(v >> 16) as u8, (v >> 8) as u8, v as u8]);
    // Catppuccin Mocha: a bright selection, the text in the background's colour.
    let mocha = Palette::default();
    assert_eq!(mocha.over(mocha.foreground, mocha.selection), mocha.background);
    // Nord: a quiet selection, the text as it is, red or plain.
    let nord = Palette { background: hex(0x2e3440), foreground: hex(0xd8dee9), selection: hex(0x434c5e), ..Palette::default() };
    assert_eq!(nord.over(nord.foreground, nord.selection), nord.foreground);
    assert_eq!(nord.over(hex(0xbf616a), nord.selection), hex(0xbf616a));
    // A light theme, and text the selection would swallow.
    let light = Palette { background: hex(0xfafafa), foreground: hex(0x383a42), selection: hex(0xe5e5e6), ..Palette::default() };
    assert_eq!(light.over(light.foreground, light.selection), light.foreground);
    assert_eq!(nord.over(nord.selection, nord.selection), nord.background);
}

#[cfg(test)]
#[test]
fn a_colour_shifted_keeps_what_was_not_moved() {
    let red = [0xc3, 0x40, 0x43];
    assert_eq!(shifted(red, 0.0, 0.0, 0.0), red);
    let lighter = shifted(red, 0.0, 0.0, 0.1);
    assert!(lighter.iter().zip(red).all(|(a, b)| *a > b), "{lighter:?}");
    assert_eq!(shifted(lighter, 0.0, 0.0, -0.1).map(|v| v.abs_diff(0x43) < 0x90), [true; 3]);
    let green = shifted([255, 0, 0], 120.0, 0.0, 0.0);
    assert_eq!(green, [0, 255, 0]);
    assert_eq!(shifted([255, 0, 0], -120.0, 0.0, 0.0), [0, 0, 255], "round the other way");
    assert_eq!(shifted([255, 0, 0], 0.0, -1.0, 0.0), [128, 128, 128]);
    assert_eq!(shifted([128, 128, 128], 90.0, 0.0, 0.0), [128, 128, 128], "a grey has no hue to turn");
    assert_eq!((shifted([10, 10, 10], 0.0, 0.0, -1.0), shifted([10, 10, 10], 0.0, 0.0, 1.0)), ([0; 3], [255; 3]));
}

#[cfg(test)]
#[test]
fn a_named_colour_is_the_palettes_at_its_place() {
    assert_eq!(ThemeColor::ALL.len(), 16);
    assert_eq!(
        (ThemeColor::Black.color(), ThemeColor::BrightGreen.color(), ThemeColor::BrightBlue.color()),
        (Color::Indexed(0), Color::Indexed(10), Color::Indexed(12))
    );
    assert_eq!(ThemeColor::BrightWhite.color(), Color::Indexed(15));
}

#[cfg(test)]
#[test]
fn a_mix_goes_from_the_background_toward_the_text_in_light_themes_too() {
    let light = Palette { background: [1.0; 3], foreground: [0.2; 3], ..Palette::default() };
    assert_eq!(light.mix(0.0), [1.0; 3]);
    assert!(light.mix(0.55)[0] < 0.6, "quiet words still show on white");
    let dark = Palette::default();
    assert!(dark.mix(0.1)[0] > dark.background[0]);
}
