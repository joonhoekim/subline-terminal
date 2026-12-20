//! Theme settings and colour conversion for the settings editor.

use subline_terminal_proto::Color;
pub use subline_terminal_surface::palette::Rgb;
pub(crate) use subline_terminal_surface::palette::{Palette, contrast};

use crate::choice::choice;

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

/// A colour in OKLCH: its lightness (0 to 1), chroma (0 and up) and hue (degrees). OKLab, of
/// which it is the polar form, is made so that a distance looks like about the same difference
/// anywhere (Björn Ottosson's).
pub(crate) type Lch = [f64; 3];

/// sRGB's channel (0 to 1) as light, linear.
fn linear(v: f64) -> f64 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// Linear light as sRGB's channel.
fn encoded(v: f64) -> f64 {
    if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

/// The OKLCH of an sRGB colour. A grey's hue is whatever the rounding leaves: 0 chroma has none.
pub(crate) fn oklch(rgb: [u8; 3]) -> Lch {
    let [r, g, b] = rgb.map(|v| linear(f64::from(v) / 255.0));
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    let lightness = 0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s;
    let a = 1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s;
    let b = 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s;
    [lightness, a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.0)]
}

/// The linear sRGB of an OKLCH colour: a channel outside 0 to 1 where sRGB has no such colour.
fn linear_of([lightness, chroma, hue]: Lch) -> [f64; 3] {
    let (a, b) = (chroma * hue.to_radians().cos(), chroma * hue.to_radians().sin());
    let l = (lightness + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m = (lightness - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s = (lightness - 0.089_484_177_5 * a - 1.291_485_548 * b).powi(3);
    [
        4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
        -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
        -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701 * s,
    ]
}

/// How far outside 0 to 1 a linear channel may be and still count as sRGB's: less than its
/// byte's rounding.
const GAMUT_EDGE: f64 = 1e-6;

/// sRGB has the colour.
pub(crate) fn in_srgb(lch: Lch) -> bool {
    linear_of(lch).iter().all(|v| (-GAMUT_EDGE..=1.0 + GAMUT_EDGE).contains(v))
}

/// The colour as sRGB's bytes, brought into sRGB when it is outside by reducing its chroma at
/// the same lightness and hue; and the chroma it has then.
pub(crate) fn srgb([lightness, chroma, hue]: Lch) -> ([u8; 3], f64) {
    let lightness = lightness.clamp(0.0, 1.0);
    let chroma = chroma.max(0.0);
    let used = if in_srgb([lightness, chroma, hue]) {
        chroma
    } else {
        // Along a hue from the greys, sRGB's colours end at one chroma: halved toward it.
        let (mut inside, mut outside) = (0.0, chroma);
        for _ in 0..32 {
            let mid = (inside + outside) / 2.0;
            if in_srgb([lightness, mid, hue]) {
                inside = mid;
            } else {
                outside = mid;
            }
        }
        inside
    };
    (linear_of([lightness, used, hue]).map(|v| (encoded(v.clamp(0.0, 1.0)) * 255.0).round() as u8), used)
}

#[cfg(test)]
#[test]
fn oklch_has_the_known_values_and_comes_back_to_the_same_bytes() {
    let near = |a: Lch, b: Lch| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3);
    let [l, c, _] = oklch([255, 255, 255]);
    assert!((l - 1.0).abs() < 1e-3 && c < 1e-3, "white: {l} {c}");
    let [l, c, _] = oklch([0, 0, 0]);
    assert!(l.abs() < 1e-9 && c < 1e-9, "black");
    assert!(near(oklch([255, 0, 0]), [0.627_955, 0.257_683, 29.233_885]), "{:?}", oklch([255, 0, 0]));
    assert!(near(oklch([0, 255, 0]), [0.866_440, 0.294_827, 142.495_339]), "{:?}", oklch([0, 255, 0]));
    assert!(near(oklch([0, 0, 255]), [0.452_014, 0.313_214, 264.052_021]), "{:?}", oklch([0, 0, 255]));
    for r in (0..=255).step_by(15) {
        for g in (0..=255).step_by(15) {
            for b in (0..=255).step_by(15) {
                let rgb = [r as u8, g as u8, b as u8];
                let lch = oklch(rgb);
                assert!(in_srgb(lch), "{rgb:?}");
                assert_eq!(srgb(lch).0, rgb, "{lch:?}");
            }
        }
    }
}

#[cfg(test)]
#[test]
fn a_colour_outside_srgb_loses_chroma_and_keeps_its_lightness_and_hue() {
    // A light, deep green is past sRGB's edge.
    let wanted = [0.9, 0.33, 145.0];
    assert!(!in_srgb(wanted));
    let (rgb, used) = srgb(wanted);
    assert!(used < 0.33 && used > 0.1, "{used}");
    assert!(!in_srgb([0.9, used + 0.002, 145.0]), "at the edge: a little more is outside");
    let [l, c, h] = oklch(rgb);
    assert!((l - 0.9).abs() < 0.005 && (h - 145.0).abs() < 1.0 && (c - used).abs() < 0.005, "{:?}", [l, c, h]);
    // In sRGB: as it is.
    assert_eq!(srgb([0.5, 0.05, 250.0]).1, 0.05);
    // Past the ends of lightness: black and white.
    assert_eq!(srgb([1.2, 0.1, 30.0]).0, [255; 3]);
    assert_eq!(srgb([-0.1, 0.1, 30.0]).0, [0; 3]);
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
