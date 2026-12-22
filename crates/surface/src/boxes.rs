//! Box drawing (U+2500–257F), block elements (U+2580–259F) and powerline's separators
//! (U+E0B0–E0BF) drawn to fit the cell rather than taken from the font, so lines meet across
//! cells without seams and a missing glyph is no gap.

/// A shape in buffer pixels: a rectangle with its opacity, or a triangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Rect(f32, f32, f32, f32, f32),
    Tri([(f32, f32); 3]),
}

/// Whether a character is drawn for its shape and its colour rather than read: boxes, blocks,
/// geometric triangles that end a bar, braille's dots, powerline's separators and the legacy
/// computing blocks, whether they are drawn here or come from the font.
pub fn is_drawing(c: char) -> bool {
    matches!(c, '\u{2500}'..='\u{259f}' | '\u{25e2}'..='\u{25e5}' | '\u{2800}'..='\u{28ff}' | '\u{e0b0}'..='\u{e0d7}' | '\u{1cc00}'..='\u{1ceaf}' | '\u{1fb00}'..='\u{1fbff}')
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
pub fn shapes(c: char, (x, y, w, h): (f32, f32, f32, f32)) -> Option<Vec<Shape>> {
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
}
