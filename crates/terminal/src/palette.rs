//! Colours: the 16 named ones and the defaults (Catppuccin Mocha for now), the 6×6×6 cube and
//! the greys.

use subline_terminal_proto::Color;

pub type Rgb = [f32; 3];

const fn hex(v: u32) -> Rgb {
    [((v >> 16) & 0xff) as f32 / 255.0, ((v >> 8) & 0xff) as f32 / 255.0, (v & 0xff) as f32 / 255.0]
}

#[derive(Debug, Clone)]
pub struct Palette {
    pub foreground: Rgb,
    pub background: Rgb,
    pub cursor: Rgb,
    pub selection: Rgb,
    named: [Rgb; 16],
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            foreground: hex(0xcdd6f4),
            background: hex(0x1e1e2e),
            cursor: hex(0xf5e0dc),
            selection: hex(0xb4befe),
            named: [
                hex(0x45475a),
                hex(0xf38ba8),
                hex(0xa6e3a1),
                hex(0xf9e2af),
                hex(0x89b4fa),
                hex(0xf5c2e7),
                hex(0x94e2d5),
                hex(0xbac2de),
                hex(0x585b70),
                hex(0xf38ba8),
                hex(0xa6e3a1),
                hex(0xf9e2af),
                hex(0x89b4fa),
                hex(0xf5c2e7),
                hex(0x94e2d5),
                hex(0xa6adc8),
            ],
        }
    }
}

impl Palette {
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
            Color::Indexed(i) if i < 232 => {
                let i = i - 16;
                let level = |v: u8| {
                    if v == 0 { 0.0 } else { (55.0 + 40.0 * v as f32) / 255.0 }
                };
                [level(i / 36), level(i / 6 % 6), level(i % 6)]
            }
            Color::Indexed(i) => {
                let v = (8.0 + 10.0 * (i - 232) as f32) / 255.0;
                [v, v, v]
            }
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
