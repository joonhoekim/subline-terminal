//! Colours: the 16 named ones and the defaults (the protocol's: Catppuccin Mocha, the theme a
//! window has when the settings name none), the 6×6×6 cube and the greys.

use subline_terminal_proto::{Color, Colors, flags};

pub type Rgb = [f32; 3];

fn float(c: [u8; 3]) -> Rgb {
    c.map(|v| v as f32 / 255.0)
}

pub fn byte(c: Rgb) -> [u8; 3] {
    c.map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8)
}

#[derive(Debug, Clone)]
pub struct Palette {
    pub foreground: Rgb,
    pub background: Rgb,
    pub cursor: Rgb,
    pub selection: Rgb,
    named: [Rgb; 16],
    /// The background's opacity.
    pub opacity: f32,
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
    pub fn colors(&self) -> Colors {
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
    pub fn mix(&self, by: f32) -> Rgb {
        std::array::from_fn(|i| self.background[i] + (self.foreground[i] - self.background[i]) * by)
    }

    pub fn set_named(&mut self, i: usize, rgb: Rgb) {
        if let Some(c) = self.named.get_mut(i) {
            *c = rgb;
        }
    }

    pub fn rgb(&self, color: Color) -> Rgb {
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
    pub fn over(&self, text: Rgb, behind: Rgb) -> Rgb {
        if contrast(text, behind) >= contrast(self.background, behind) { text } else { self.background }
    }

    /// Apply intensity and reverse video before selection, cursor and picture overlays.
    pub fn cell(&self, fg: Color, bg: Color, attrs: u16) -> (Rgb, Rgb) {
        let mut fg = if attrs & flags::BOLD != 0 { self.bold(fg) } else { self.rgb(fg) };
        let mut bg = self.rgb(bg);
        if attrs & flags::INVERSE != 0 {
            std::mem::swap(&mut fg, &mut bg);
        }
        if attrs & flags::DIM != 0 {
            fg = std::array::from_fn(|i| (fg[i] + bg[i]) / 2.0);
        }
        (fg, bg)
    }

    /// A bold text's colour: the bright one of the first eight.
    pub fn bold(&self, color: Color) -> Rgb {
        match color {
            Color::Indexed(i) if i < 8 => self.named[i as usize + 8],
            c => self.rgb(c),
        }
    }
}

/// WCAG's contrast ratio of two colours, 1 to 21.
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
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
fn contrast_is_wcags() {
    assert!((contrast([1.0; 3], [0.0; 3]) - 21.0).abs() < 1e-3);
    assert_eq!(contrast([0.5; 3], [0.5; 3]), 1.0);
    // #777777 on white is 4.48:1, just under the 4.5 of text.
    let grey = float([0x77; 3]);
    assert!((contrast(grey, [1.0; 3]) - 4.48).abs() < 0.01, "{}", contrast(grey, [1.0; 3]));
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

#[test]
fn faint_inverse_text_blends_towards_the_bright_background() {
    let mut palette = Palette::default();
    palette.set_named(9, [1., 0., 0.]);
    let (fg, bg) = palette.cell(Color::Indexed(1), Color::Rgb(0, 0, 255), flags::BOLD | flags::INVERSE | flags::DIM);
    assert_eq!(bg, [1., 0., 0.]);
    assert_eq!(fg, [0.5, 0., 0.5]);
}
