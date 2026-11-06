//! Colours: the 16 named ones and the defaults (the protocol's, Catppuccin Mocha for now), the
//! 6×6×6 cube and the greys.

use subline_terminal_proto::{Color, Colors};

pub type Rgb = [f32; 3];

fn float(c: [u8; 3]) -> Rgb {
    c.map(|v| v as f32 / 255.0)
}

fn byte(c: Rgb) -> [u8; 3] {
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

    /// A bold text's colour: the bright one of the first eight.
    pub fn bold(&self, color: Color) -> Rgb {
        match color {
            Color::Indexed(i) if i < 8 => self.named[i as usize + 8],
            c => self.rgb(c),
        }
    }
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
