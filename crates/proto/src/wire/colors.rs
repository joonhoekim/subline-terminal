//! The window's colours, as it tells them to the daemon.

use serde::{Deserialize, Serialize};

/// sRGB, 0–255.
pub type Rgb = [u8; 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Colors {
    pub foreground: Rgb,
    pub background: Rgb,
    pub cursor: Rgb,
    pub selection: Rgb,
    /// The 16 named colours.
    pub named: [Rgb; 16],
}

const fn hex(v: u32) -> Rgb {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

impl Default for Colors {
    /// Catppuccin Mocha.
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

impl Colors {
    /// Whether the background is a dark one, for programs that ask which scheme this is.
    pub fn dark(&self) -> bool {
        let [r, g, b] = self.background.map(|v| v as u32);
        r * 299 + g * 587 + b * 114 < 128 * 1000
    }

    /// Colour `i` of the 256: the named ones, the 6×6×6 cube and the greys.
    pub fn indexed(&self, i: u8) -> Rgb {
        match i {
            i if i < 16 => self.named[i as usize],
            i if i < 232 => {
                let i = i - 16;
                let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
                [level(i / 36), level(i / 6 % 6), level(i % 6)]
            }
            i => {
                let v = 8 + 10 * (i - 232);
                [v, v, v]
            }
        }
    }
}
