//! Box drawing (U+2500–257F), block elements (U+2580–259F) and powerline's separators
//! (U+E0B0–E0BF) drawn to fit the cell rather than taken from the font, so lines meet across
//! cells without seams and a missing glyph is no gap.

/// A shape in buffer pixels: a rectangle with its opacity, or a triangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Shape {
    Rect(f32, f32, f32, f32, f32),
    Tri([(f32, f32); 3]),
}

/// No line, light, heavy, double.
const N: u8 = 0;
const L: u8 = 1;
const H: u8 = 2;
const D: u8 = 3;

/// U+2500–257F as the line going up, right, down and left, and dashes in each (0: solid).
fn lines(c: char) -> Option<([u8; 4], u8)> {
    let i = (c as u32).checked_sub(0x2500).filter(|&i| i < 0x80)? as usize;
    #[rustfmt::skip]
    const TABLE: [[u8; 4]; 128] = [
        // ─ ━ │ ┃ ┄ ┅ ┆ ┇ ┈ ┉ ┊ ┋
        [N,L,N,L],[N,H,N,H],[L,N,L,N],[H,N,H,N],[N,L,N,L],[N,H,N,H],[L,N,L,N],[H,N,H,N],[N,L,N,L],[N,H,N,H],[L,N,L,N],[H,N,H,N],
        // ┌ ┍ ┎ ┏ ┐ ┑ ┒ ┓ └ ┕ ┖ ┗ ┘ ┙ ┚ ┛
        [N,L,L,N],[N,H,L,N],[N,L,H,N],[N,H,H,N],[N,N,L,L],[N,N,L,H],[N,N,H,L],[N,N,H,H],
        [L,L,N,N],[L,H,N,N],[H,L,N,N],[H,H,N,N],[L,N,N,L],[L,N,N,H],[H,N,N,L],[H,N,N,H],
        // ├ ┝ ┞ ┟ ┠ ┡ ┢ ┣
        [L,L,L,N],[L,H,L,N],[H,L,L,N],[L,L,H,N],[H,L,H,N],[H,H,L,N],[L,H,H,N],[H,H,H,N],
        // ┤ ┥ ┦ ┧ ┨ ┩ ┪ ┫
        [L,N,L,L],[L,N,L,H],[H,N,L,L],[L,N,H,L],[H,N,H,L],[H,N,L,H],[L,N,H,H],[H,N,H,H],
        // ┬ ┭ ┮ ┯ ┰ ┱ ┲ ┳
        [N,L,L,L],[N,L,L,H],[N,H,L,L],[N,H,L,H],[N,L,H,L],[N,L,H,H],[N,H,H,L],[N,H,H,H],
        // ┴ ┵ ┶ ┷ ┸ ┹ ┺ ┻
        [L,L,N,L],[L,L,N,H],[L,H,N,L],[L,H,N,H],[H,L,N,L],[H,L,N,H],[H,H,N,L],[H,H,N,H],
        // ┼ ┽ ┾ ┿ ╀ ╁ ╂ ╃ ╄ ╅ ╆ ╇ ╈ ╉ ╊ ╋
        [L,L,L,L],[L,L,L,H],[L,H,L,L],[L,H,L,H],[H,L,L,L],[L,L,H,L],[H,L,H,L],[H,L,L,H],
        [H,H,L,L],[L,L,H,H],[L,H,H,L],[H,H,L,H],[L,H,H,H],[H,L,H,H],[H,H,H,L],[H,H,H,H],
        // ╌ ╍ ╎ ╏
        [N,L,N,L],[N,H,N,H],[L,N,L,N],[H,N,H,N],
        // ═ ║ ╒ ╓ ╔ ╕ ╖ ╗ ╘ ╙ ╚ ╛ ╜ ╝
        [N,D,N,D],[D,N,D,N],[N,D,L,N],[N,L,D,N],[N,D,D,N],[N,N,L,D],[N,N,D,L],[N,N,D,D],
        [L,D,N,N],[D,L,N,N],[D,D,N,N],[L,N,N,D],[D,N,N,L],[D,N,N,D],
        // ╞ ╟ ╠ ╡ ╢ ╣ ╤ ╥ ╦ ╧ ╨ ╩ ╪ ╫ ╬
        [L,D,L,N],[D,L,D,N],[D,D,D,N],[L,N,L,D],[D,N,D,L],[D,N,D,D],[N,D,L,D],[N,L,D,L],
        [N,D,D,D],[L,D,N,D],[D,L,N,L],[D,D,N,D],[L,D,L,D],[D,L,D,L],[D,D,D,D],
        // ╭ ╮ ╯ ╰ (as corners) ╱ ╲ ╳ (drawn apart)
        [N,L,L,N],[N,N,L,L],[L,N,N,L],[L,L,N,N],[N,N,N,N],[N,N,N,N],[N,N,N,N],
        // ╴ ╵ ╶ ╷ ╸ ╹ ╺ ╻ ╼ ╽ ╾ ╿
        [N,N,N,L],[L,N,N,N],[N,L,N,N],[N,N,L,N],[N,N,N,H],[H,N,N,N],[N,H,N,N],[N,N,H,N],
        [N,H,N,L],[L,N,H,N],[N,L,N,H],[H,N,L,N],
    ];
    let dashes = match i {
        0x04..=0x07 => 3,
        0x08..=0x0b => 4,
        0x4c..=0x4f => 2,
        _ => 0,
    };
    let arms = TABLE[i];
    (arms != [N; 4]).then_some((arms, dashes))
}

/// The shapes that draw `c` in the cell at (x, y) of w × h, or None for the font to draw it.
pub(crate) fn shapes(c: char, (x, y, w, h): (f32, f32, f32, f32)) -> Option<Vec<Shape>> {
    let mut out = Vec::new();
    let light = (h / 16.0).round().max(1.0);
    let rect = |out: &mut Vec<Shape>, x0: f32, y0: f32, x1: f32, y1: f32, a: f32| {
        if x1 > x0 && y1 > y0 {
            out.push(Shape::Rect(x0, y0, x1 - x0, y1 - y0, a));
        }
    };
    match c as u32 {
        0x2571..=0x2573 => {
            // Diagonals as thin parallelograms, corner to corner.
            let t = light * 0.75;
            if c != '╲' {
                out.push(Shape::Tri([(x, y + h), (x + t, y + h), (x + w, y)]));
                out.push(Shape::Tri([(x + w, y), (x + w - t, y), (x, y + h)]));
            }
            if c != '╱' {
                out.push(Shape::Tri([(x, y), (x + t, y), (x + w, y + h)]));
                out.push(Shape::Tri([(x + w, y + h), (x + w - t, y + h), (x, y)]));
            }
        }
        0x256d..=0x2570 => {
            // Rounded corners: a quarter ring between the two arms' lines, of their thickness.
            let (sx, sy) = match c {
                '╭' => (1.0, 1.0),
                '╮' => (-1.0, 1.0),
                '╯' => (-1.0, -1.0),
                _ => (1.0, -1.0),
            };
            let t = light;
            let (mx, my) = ((x + w / 2.0).floor() - (t / 2.0).floor() + t / 2.0, (y + h / 2.0).floor() - (t / 2.0).floor() + t / 2.0);
            let r = (w / 2.0).min(h / 2.0).floor().max(1.0);
            let (ox, oy) = (mx + sx * r, my + sy * r);
            let steps = 10;
            let at = |k: usize, rad: f32| {
                let a = std::f32::consts::FRAC_PI_2 * k as f32 / steps as f32;
                (ox - sx * rad * a.cos(), oy - sy * rad * a.sin())
            };
            for k in 0..steps {
                let (i0, i1, o0, o1) = (at(k, r - t / 2.0), at(k + 1, r - t / 2.0), at(k, r + t / 2.0), at(k + 1, r + t / 2.0));
                out.push(Shape::Tri([i0, o0, o1]));
                out.push(Shape::Tri([i0, o1, i1]));
            }
            let (vx, hy) = (mx - t / 2.0, my - t / 2.0);
            let (vy0, vy1) = if sy > 0.0 { (oy, y + h) } else { (y, oy) };
            let (hx0, hx1) = if sx > 0.0 { (ox, x + w) } else { (x, ox) };
            rect(&mut out, vx, vy0, vx + t, vy1, 1.0);
            rect(&mut out, hx0, hy, hx1, hy + t, 1.0);
        }
        0x2500..=0x257f => {
            let (arms, dashes) = lines(c)?;
            let (cx, cy) = ((x + w / 2.0).floor(), (y + h / 2.0).floor());
            let thick = |k: u8| if k == H { light * 2.0 } else { light };
            let d = light;
            let [up, right, down, left] = arms;
            // Each arm from the middle to its edge; a double one as two lines a line apart,
            // stopped short where they would cross another arm's inside.
            let seg = |out: &mut Vec<Shape>, horizontal: bool, from: f32, to: f32, at: f32, t: f32| {
                let (from, to) = (from.min(to), from.max(to));
                let parts = if dashes > 0 { dashes as usize } else { 1 };
                let len = (to - from) / parts as f32;
                for p in 0..parts {
                    let a = from + len * p as f32;
                    let b = if dashes > 0 { a + len * 0.6 } else { a + len };
                    if horizontal {
                        rect(out, a, at - (t / 2.0).floor(), b, at - (t / 2.0).floor() + t, 1.0);
                    } else {
                        rect(out, at - (t / 2.0).floor(), a, at - (t / 2.0).floor() + t, b, 1.0);
                    }
                }
            };
            let full = dashes > 0;
            for (arm, k) in [(0, up), (1, right), (2, down), (3, left)] {
                if k == N {
                    continue;
                }
                let horizontal = arm % 2 == 1;
                let edge = match arm {
                    0 => y,
                    1 => x + w,
                    2 => y + h,
                    _ => x,
                };
                let center = if horizontal { cx } else { cy };
                if full {
                    // A dashed line runs the whole cell.
                    let (a, b) = if horizontal { (x, x + w) } else { (y, y + h) };
                    if arm < 2 {
                        seg(&mut out, horizontal, a, b, if horizontal { cy } else { cx }, thick(k));
                    }
                    continue;
                }
                if k != D {
                    let t = thick(k);
                    // Reaching over the middle by the widest crossing arm's half joins them.
                    let over = [up, right, down, left]
                        .iter()
                        .filter(|&&o| o != N)
                        .map(|&o| if o == D { d + light / 2.0 } else { thick(o) / 2.0 })
                        .fold(t / 2.0, f32::max);
                    let start = if edge < center { center + over } else { center - over };
                    seg(&mut out, horizontal, start, edge, if horizontal { cy } else { cx }, t);
                    continue;
                }
                // The two lines of a double arm: on each side, inside the arm across from it
                // when there is one there.
                let (side_a, side_b) = if horizontal { (up, down) } else { (left, right) };
                for (offset, across) in [(-d, side_a), (d, side_b)] {
                    let at = if horizontal { cy + offset } else { cx + offset };
                    let toward = if edge < center { -1.0 } else { 1.0 };
                    let start = if across != N { center + toward * d } else { center - toward * d };
                    seg(&mut out, horizontal, start, edge, at, light);
                }
            }
        }
        0x2580..=0x259f => {
            let i = c as u32 - 0x2580;
            let eighth = |n: f32| n / 8.0;
            let (hw, hh) = ((w / 2.0).round(), (h / 2.0).round());
            match i {
                0x00 => rect(&mut out, x, y, x + w, y + hh, 1.0),
                0x01..=0x08 => rect(&mut out, x, y + h - (h * eighth(i as f32)).round(), x + w, y + h, 1.0),
                0x09..=0x0f => rect(&mut out, x, y, x + (w * eighth((16 - i) as f32)).round(), y + h, 1.0),
                0x10 => rect(&mut out, x + hw, y, x + w, y + h, 1.0),
                0x11..=0x13 => rect(&mut out, x, y, x + w, y + h, (i - 0x10) as f32 * 0.25),
                0x14 => rect(&mut out, x, y, x + w, y + (h / 8.0).round(), 1.0),
                0x15 => rect(&mut out, x + w - (w / 8.0).round(), y, x + w, y + h, 1.0),
                _ => {
                    // Quadrants: upper left, upper right, lower left, lower right.
                    let quads = [0b0010, 0b0001, 0b1000, 0b1011, 0b1001, 0b1110, 0b1101, 0b0100, 0b0110, 0b0111][(i - 0x16) as usize];
                    for (bit, (x0, y0, x1, y1)) in
                        [(8, (x, y, x + hw, y + hh)), (4, (x + hw, y, x + w, y + hh)), (2, (x, y + hh, x + hw, y + h)), (1, (x + hw, y + hh, x + w, y + h))]
                    {
                        if quads & bit != 0 {
                            rect(&mut out, x0, y0, x1, y1, 1.0);
                        }
                    }
                }
            }
        }
        0xe0b0..=0xe0bf => {
            let (r, b, my) = (x + w, y + h, y + h / 2.0);
            let t = light * 1.5;
            match c as u32 {
                0xe0b0 => out.push(Shape::Tri([(x, y), (r, my), (x, b)])),
                0xe0b2 => out.push(Shape::Tri([(r, y), (x, my), (r, b)])),
                0xe0b1 | 0xe0b3 => {
                    // A chevron of two thin bars.
                    let (tip, base) = if c as u32 == 0xe0b1 { (r, x) } else { (x, r) };
                    let inward = if c as u32 == 0xe0b1 { -t } else { t };
                    for (end, dir) in [(y, 1.0), (b, -1.0)] {
                        out.push(Shape::Tri([(base, end), (tip, my), (tip + inward, my)]));
                        out.push(Shape::Tri([(base, end), (base, end + dir * t), (tip + inward, my)]));
                    }
                }
                0xe0b4 | 0xe0b6 => {
                    // A filled half circle as a fan.
                    let (cx, sign) = if c as u32 == 0xe0b4 { (x, 1.0) } else { (r, -1.0) };
                    let steps = 16;
                    for s in 0..steps {
                        let a0 = std::f32::consts::PI * (s as f32 / steps as f32 - 0.5);
                        let a1 = std::f32::consts::PI * ((s + 1) as f32 / steps as f32 - 0.5);
                        let p = |a: f32| (cx + sign * w * a.cos(), my + h / 2.0 * a.sin());
                        out.push(Shape::Tri([(cx, my), p(a0), p(a1)]));
                    }
                }
                0xe0b8 => out.push(Shape::Tri([(x, y), (r, b), (x, b)])),
                0xe0ba => out.push(Shape::Tri([(r, y), (r, b), (x, b)])),
                0xe0bc => out.push(Shape::Tri([(x, y), (r, y), (x, b)])),
                0xe0be => out.push(Shape::Tri([(x, y), (r, y), (r, b)])),
                _ => return None,
            }
        }
        _ => return None,
    }
    Some(out)
}

/// The topbar's icons: private-use characters (outside the range Nerd Fonts take) that a
/// label's whole text can be, drawn by [`icon`] rather than from a font.
pub(crate) const SIDEBAR: char = '\u{10fff0}';
pub(crate) const HISTORY: char = '\u{10fff1}';
pub(crate) const FIND: char = '\u{10fff2}';
pub(crate) const PALETTE: char = '\u{10fff3}';
pub(crate) const CLOSE: char = '\u{10fff4}';
pub(crate) const SPLIT: char = '\u{10fff5}';
pub(crate) const RESIZE: char = '\u{10fff6}';
pub(crate) const FOLD: char = '\u{10fff7}';
pub(crate) const UNFOLD: char = '\u{10fff8}';
pub(crate) const MACHINE: char = '\u{10fff9}';

/// A stroke of an icon, in the icon's box from 0 to 1.
enum Stroke {
    Line((f32, f32), (f32, f32)),
    Ring((f32, f32), f32),
    /// A rectangle's corners and their radius.
    Frame((f32, f32), (f32, f32), f32),
}

/// The shapes that draw icon `c` centred in the button at (x, y) of w × h, or None when `c` is
/// no icon. The strokes are covered pixel by pixel, each pixel a rectangle as opaque as the
/// stroke covers it: the GPU draws triangles without smoothing, and circles of a few pixels
/// would be jagged.
pub(crate) fn icon(c: char, (x, y, w, h): (f32, f32, f32, f32)) -> Option<Vec<Shape>> {
    use Stroke::*;
    let strokes: &[Stroke] = match c {
        SIDEBAR => &[Frame((0.0, 0.1), (1.0, 0.9), 0.14), Line((0.38, 0.1), (0.38, 0.9))],
        HISTORY => &[Ring((0.5, 0.5), 0.5), Line((0.5, 0.5), (0.5, 0.24)), Line((0.5, 0.5), (0.7, 0.62))],
        FIND => &[Ring((0.42, 0.42), 0.4), Line((0.72, 0.72), (1.0, 1.0))],
        PALETTE => &[Line((0.08, 0.22), (0.42, 0.5)), Line((0.42, 0.5), (0.08, 0.78)), Line((0.56, 0.84), (0.96, 0.84))],
        CLOSE => &[Line((0.12, 0.12), (0.88, 0.88)), Line((0.88, 0.12), (0.12, 0.88))],
        SPLIT => &[Frame((0.0, 0.1), (1.0, 0.9), 0.14), Line((0.5, 0.1), (0.5, 0.9))],
        // A border between two panes, an arrow out to either side of it.
        RESIZE => &[
            Line((0.5, 0.1), (0.5, 0.9)),
            Line((0.0, 0.5), (0.34, 0.5)),
            Line((0.0, 0.5), (0.16, 0.34)),
            Line((0.0, 0.5), (0.16, 0.66)),
            Line((0.66, 0.5), (1.0, 0.5)),
            Line((1.0, 0.5), (0.84, 0.34)),
            Line((1.0, 0.5), (0.84, 0.66)),
        ],
        // Arrows in to a line from above and below it, and out from it.
        FOLD => &[
            Line((0.05, 0.5), (0.95, 0.5)),
            Line((0.5, 0.0), (0.5, 0.32)),
            Line((0.34, 0.16), (0.5, 0.32)),
            Line((0.66, 0.16), (0.5, 0.32)),
            Line((0.5, 1.0), (0.5, 0.68)),
            Line((0.34, 0.84), (0.5, 0.68)),
            Line((0.66, 0.84), (0.5, 0.68)),
        ],
        // A screen on its stand.
        MACHINE => &[Frame((0.0, 0.08), (1.0, 0.7), 0.12), Line((0.5, 0.7), (0.5, 0.9)), Line((0.24, 0.92), (0.76, 0.92))],
        UNFOLD => &[
            Line((0.05, 0.5), (0.95, 0.5)),
            Line((0.5, 0.0), (0.5, 0.32)),
            Line((0.5, 0.0), (0.34, 0.16)),
            Line((0.5, 0.0), (0.66, 0.16)),
            Line((0.5, 1.0), (0.5, 0.68)),
            Line((0.5, 1.0), (0.34, 0.84)),
            Line((0.5, 1.0), (0.66, 0.84)),
        ],
        _ => return None,
    };
    let side = w.min(h);
    let t = (side / 20.0).round().max(1.0);
    let size = (side * 0.5).round();
    let (ox, oy) = ((x + (w - size) / 2.0).round(), (y + (h - size) / 2.0).round());
    // The strokes' middles a half stroke inside the box, on the pixel grid where the stroke
    // runs straight: its edges then fall between pixels.
    let snap = |v: f32| ((v - t / 2.0).round() + t / 2.0).clamp(t / 2.0, size - t / 2.0);
    let at = |(u, v): (f32, f32)| (snap(u * size), snap(v * size));
    let len = |(a, b): (f32, f32)| (a * a + b * b).sqrt();
    let distance = |(px, py): (f32, f32)| {
        strokes
            .iter()
            .map(|s| match *s {
                Line(a, b) => {
                    let (a, b) = (at(a), at(b));
                    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                    let k = (((px - a.0) * dx + (py - a.1) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
                    len((px - a.0 - k * dx, py - a.1 - k * dy))
                }
                Ring((cx, cy), r) => {
                    let (cx, cy) = (cx * size, cy * size);
                    let r = r * size - t / 2.0;
                    (len((px - cx, py - cy)) - r).abs()
                }
                Frame(a, b, r) => {
                    let (a, b) = (at(a), at(b));
                    let (cx, cy) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
                    let r = r * size;
                    let (hw, hh) = ((b.0 - a.0) / 2.0 - r, (b.1 - a.1) / 2.0 - r);
                    let (qx, qy) = ((px - cx).abs() - hw, (py - cy).abs() - hh);
                    (len((qx.max(0.0), qy.max(0.0))) + qx.max(qy).min(0.0) - r).abs()
                }
            })
            .fold(f32::MAX, f32::min)
    };
    let mut out = Vec::new();
    let n = size as i32;
    for row in 0..n {
        let mut run: Option<(i32, f32)> = None;
        for col in 0..=n {
            let a = if col < n { ((t / 2.0 + 0.5 - distance((col as f32 + 0.5, row as f32 + 0.5))).clamp(0.0, 1.0) * 16.0).round() / 16.0 } else { 0.0 };
            if run.is_some_and(|(_, ra)| ra != a) {
                let (start, ra) = run.take().unwrap();
                out.push(Shape::Rect(ox + start as f32, oy + row as f32, (col - start) as f32, 1.0, ra));
            }
            if run.is_none() && a > 0.0 {
                run = Some((col, a));
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(shapes: &[Shape]) -> (f32, f32, f32, f32) {
        let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        let mut grow = |x: f32, y: f32| b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
        for s in shapes {
            match *s {
                Shape::Rect(x, y, w, h, _) => {
                    grow(x, y);
                    grow(x + w, y + h);
                }
                Shape::Tri(p) => p.iter().for_each(|&(x, y)| grow(x, y)),
            }
        }
        b
    }

    const CELL: (f32, f32, f32, f32) = (10.0, 20.0, 9.0, 19.0);

    #[test]
    fn lines_reach_the_edges_they_go_to_and_stay_in_the_cell() {
        assert_eq!(bounds(&shapes('─', CELL).unwrap()).0, 10.0);
        assert_eq!(bounds(&shapes('─', CELL).unwrap()).2, 19.0);
        let v = bounds(&shapes('│', CELL).unwrap());
        assert_eq!((v.1, v.3), (20.0, 39.0));
        let corner = bounds(&shapes('┌', CELL).unwrap());
        assert_eq!((corner.2, corner.3), (19.0, 39.0), "right and down");
        assert!(corner.0 > 10.0 && corner.1 > 20.0, "not left or up");
        for c in (0x2500..=0x259f).chain(0xe0b0..=0xe0b3).filter_map(char::from_u32) {
            let Some(s) = shapes(c, CELL) else { continue };
            let b = bounds(&s);
            assert!(b.0 >= 10.0 && b.1 >= 20.0 && b.2 <= 19.0 && b.3 <= 39.0, "{c} {b:?}");
        }
        assert!(shapes('a', CELL).is_none());
    }

    #[test]
    fn the_lines_of_a_tree_and_a_bar_meet_from_cell_to_cell_at_any_origin_and_height() {
        let rects = |c: char, cell| -> Vec<(f32, f32, f32, f32)> {
            shapes(c, cell).unwrap().iter().map(|s| if let Shape::Rect(x, y, w, h, _) = *s { (x, y, w, h) } else { panic!("{c} {s:?}") }).collect()
        };
        let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
        for cell @ (x, y, w, h) in [CELL, (10.5, 47.5, 10.63, 17.0), (3.25, 0.75, 8.5, 31.0), (12.0, 57.0, 12.75, 23.0)] {
            let line = rects('│', cell)[0];
            for (c, down) in [('│', true), ('├', true), ('└', false)] {
                // The strokes in the line's column, from the top: none leaves a gap before the next.
                let mut column: Vec<_> = rects(c, cell).into_iter().filter(|r| near(r.0, line.0) && near(r.2, line.2)).collect();
                column.sort_by(|a, b| a.1.total_cmp(&b.1));
                let mut reached = y;
                for r in &column {
                    assert!(r.1 <= reached + 1e-3, "{c} {cell:?} {column:?}");
                    reached = reached.max(r.1 + r.3);
                }
                assert!(if down { near(reached, y + h) } else { reached < y + h }, "{c} {cell:?} {column:?}");
                // Its branch ends where the next cell's line begins, at its height and thickness.
                let rule = rects('─', (x + w, y, w, h)).into_iter().find(|r| near(r.0, x + w)).expect("from the cell's left edge");
                assert!(c == '│' || rects(c, cell).iter().any(|r| near(r.0 + r.2, rule.0) && near(r.1, rule.1) && near(r.3, rule.3)), "{c} {cell:?}");
            }
            let [bar] = rects('▌', cell)[..] else { panic!("one block") };
            assert!(near(bar.0, x) && near(bar.1, y) && near(bar.1 + bar.3, y + h), "{cell:?} {bar:?}");
        }
    }

    #[test]
    fn blocks_and_shades() {
        assert_eq!(shapes('█', CELL).unwrap(), [Shape::Rect(10.0, 20.0, 9.0, 19.0, 1.0)]);
        assert_eq!(shapes('▒', CELL).unwrap(), [Shape::Rect(10.0, 20.0, 9.0, 19.0, 0.5)]);
        assert_eq!(shapes('▚', CELL).unwrap().len(), 2);
    }

    #[test]
    fn rounded_corners_reach_the_edges_their_lines_go_to() {
        let b = bounds(&shapes('╭', CELL).unwrap());
        assert_eq!((b.2, b.3), (19.0, 39.0), "right and down");
        let b = bounds(&shapes('╯', CELL).unwrap());
        assert_eq!((b.0, b.1), (10.0, 20.0), "left and up");
        assert!(shapes('╯', CELL).unwrap().iter().any(|s| matches!(s, Shape::Tri(_))), "curved");
    }

    #[test]
    fn icons_stay_in_their_button_and_are_only_icons() {
        for side in [30.0, 45.0, 60.0] {
            let button = (100.0, 4.0, side, side);
            for c in [SIDEBAR, HISTORY, FIND, PALETTE, CLOSE, SPLIT, RESIZE, FOLD, UNFOLD, MACHINE] {
                let s = icon(c, button).unwrap();
                assert!(!s.is_empty());
                let b = bounds(&s);
                assert!(b.0 >= 100.0 && b.1 >= 4.0 && b.2 <= 100.0 + side && b.3 <= 4.0 + side, "{c:?} {b:?}");
                let middle = (100.0 + side / 2.0, 4.0 + side / 2.0);
                assert!(((b.0 + b.2) / 2.0 - middle.0).abs() < 1.5 && ((b.1 + b.3) / 2.0 - middle.1).abs() < 1.5, "centred: {c:?} {b:?}");
                for shape in &s {
                    let Shape::Rect(x, y, w, h, a) = *shape else { panic!("{c:?} {shape:?}") };
                    assert!([x, y, w, h].iter().all(|v| v.fract() == 0.0) && a > 0.0 && a <= 1.0, "on pixels: {shape:?}");
                }
            }
        }
        assert!(icon('x', (0.0, 0.0, 30.0, 30.0)).is_none());
        assert!(shapes(CLOSE, CELL).is_none());
    }

    #[test]
    fn straight_strokes_are_solid_pixels() {
        // The close cross's arms are diagonal; the sidebar's divider runs straight down.
        let s = icon(SIDEBAR, (0.0, 0.0, 30.0, 30.0)).unwrap();
        let t = 2.0;
        assert!(s.iter().any(|s| matches!(*s, Shape::Rect(_, _, w, 1.0, a) if w == t && a == 1.0)), "{s:?}");
    }
}
