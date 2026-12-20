//! The topbar icons drawn in button coordinates.

pub(crate) use subline_terminal_surface::boxes::{Shape, shapes};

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
