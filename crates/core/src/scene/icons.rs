//! Pixel-snapped icons for chrome buttons. Classic keeps the shapes in `boxes`.

use crate::boxes::{CLOSE, FIND, FOLD, HISTORY, MACHINE, PALETTE, RESIZE, SIDEBAR, SPLIT, UNFOLD};
use crate::{config::Style, rect::Rect};

/// Draw a recognised label on the integer pixel grid inside its button.
pub(super) fn draw(c: char, style: Style, rect: Rect, mut fill: impl FnMut(Rect)) -> bool {
    let tiles = match c {
        SIDEBAR => "......../########/#.#....#/###....#/#.#....#/#.#....#/########/........",
        FOLD => "..####../...##.../......../########/########/......../...##.../..####..",
        UNFOLD => "...##.../..####../......../########/########/......../..####../...##...",
        RESIZE => "...##.../...##.../.#....#./##.##.##/##.##.##/.#....#./...##.../...##...",
        MACHINE => "########/#......#/#......#/#......#/##....##/########/...##.../..####..",
        SPLIT => "......../########/#..##..#/#..##..#/#..##..#/#..##..#/########/........",
        HISTORY => "..####../.#....#./#..#...#/#..#...#/#..##..#/#....#.#/.#....#./..####..",
        FIND => ".####.../#....#../#....#../#....#../.####.../....###./.....###/......##",
        PALETTE => "......../.#....../..#...../...#..../..#...../.#....../....####/........",
        CLOSE => "......../.##..##./..####../...##.../...##.../..####../.##..##./........",
        _ => return false,
    };
    let bitmap = matches!(style, Style::Workstation | Style::Gameboy);
    let grid = match style {
        Style::Classic => return false,
        Style::Workstation | Style::Gameboy => 8.0,
        Style::Editorial | Style::Garden | Style::Silence | Style::Instrument => 15.0,
    };
    let (left, top, right, bottom) = (rect.x.ceil(), rect.y.ceil(), rect.right().floor(), rect.bottom().floor());
    let available = (right - left).min(bottom - top);
    let side = rect.w.min(rect.h);
    let size = if bitmap { (side / (2.0 * grid)).round() * grid } else { (side * 0.44).round() }.max(grid).min(available);
    if size < grid {
        return true;
    }
    let x = (rect.x + (rect.w - size) * 0.5).round().clamp(left, right - size);
    let y = (rect.y + (rect.h - size) * 0.5).round().clamp(top, bottom - size);
    let snap = |n: u8| (f32::from(n) * size / grid).round();
    let mut ink = |i, j, w, h| fill(Rect::new(x + snap(i), y + snap(j), snap(i + w) - snap(i), snap(j + h) - snap(j)));
    if bitmap {
        for (j, row) in tiles.split('/').enumerate() {
            let mut i = 0;
            for run in row.as_bytes().chunk_by(|a, b| a == b) {
                let width = run.len() as u8;
                if run[0] == b'#' {
                    ink(i, j as u8, width, 1);
                }
                i += width;
            }
        }
    } else {
        editorial(c, ink);
    }
    true
}

/// Thin rules on a 15-point grid, with short steps at chamfers and diagonal strokes.
fn editorial(c: char, mut ink: impl FnMut(u8, u8, u8, u8)) {
    let rules: &[(u8, u8, u8, u8)] = match c {
        SIDEBAR | SPLIT | MACHINE => {
            let h = if c == MACHINE { 9 } else { 10 };
            ink(0, 2, 15, 1);
            ink(0, 2 + h, 15, 1);
            ink(0, 3, 1, h - 1);
            ink(14, 3, 1, h - 1);
            match c {
                SIDEBAR => &[(5, 3, 1, 9)],
                SPLIT => &[(7, 3, 1, 9)],
                _ => &[(7, 12, 1, 2), (4, 14, 7, 1)],
            }
        }
        FOLD | UNFOLD => {
            for x in 5..=9 {
                let by = u8::abs_diff(x, 7);
                let y = if c == FOLD { 5 - by } else { 3 + by };
                ink(x, y, 1, 1);
                ink(x, 14 - y, 1, 1);
            }
            &[(1, 7, 13, 1)]
        }
        RESIZE => {
            for x in 2..=3 {
                for y in [8 - x, 6 + x] {
                    ink(x, y, 1, 1);
                    ink(14 - x, y, 1, 1);
                }
            }
            &[(7, 1, 1, 13), (1, 7, 5, 1), (9, 7, 5, 1)]
        }
        HISTORY | FIND => {
            let (at, width) = if c == HISTORY { (1, 13) } else { (0, 11) };
            let far = at + width - 1;
            ink(at + 2, at, width - 4, 1);
            ink(at + 2, far, width - 4, 1);
            for edge in [at, far] {
                ink(edge, at + 2, 1, width - 4);
                let inner = if edge == at { at + 1 } else { far - 1 };
                ink(inner, at + 1, 1, 1);
                ink(inner, far - 1, 1, 1);
            }
            if c == HISTORY {
                &[(7, 4, 1, 4), (8, 7, 2, 1)]
            } else {
                for i in 10..15 {
                    ink(i, i, 1, 1);
                }
                &[]
            }
        }
        PALETTE => {
            for i in 0..5 {
                ink(2 + i, 3 + i, 1, 1);
                if i < 4 {
                    ink(2 + i, 11 - i, 1, 1);
                }
            }
            &[(8, 11, 5, 1)]
        }
        CLOSE => {
            for i in 2..13 {
                ink(i, i, 1, 1);
                if i != 7 {
                    ink(14 - i, i, 1, 1);
                }
            }
            &[]
        }
        _ => &[],
    };
    for &(x, y, w, h) in rules {
        ink(x, y, w, h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ICONS: [char; 10] = [CLOSE, FIND, FOLD, HISTORY, MACHINE, PALETTE, RESIZE, SIDEBAR, SPLIT, UNFOLD];

    #[test]
    fn icons_fit_on_whole_pixels_inside_the_button() {
        for button in [Rect::new(2.7, 4.3, 24.0, 34.0), Rect::new(1.5, 3.2, 68.0, 70.0)] {
            for style in [Style::Workstation, Style::Editorial, Style::Gameboy] {
                for c in ICONS {
                    let mut count = 0;
                    assert!(draw(c, style, button, |r| {
                        count += 1;
                        assert!(r.x >= button.x && r.y >= button.y && r.right() <= button.right() && r.bottom() <= button.bottom());
                        assert!(r.w > 0.0 && r.h > 0.0);
                        assert!([r.x, r.y, r.w, r.h].iter().all(|n| n.fract() == 0.0));
                    }));
                    assert!(count > 0);
                }
            }
        }
    }

    #[test]
    fn editions_paint_different_pixels() {
        for c in ICONS {
            let paint = |style| {
                let mut pixels = [[false; 34]; 34];
                draw(c, style, Rect::new(0.0, 0.0, 34.0, 34.0), |r| {
                    for row in &mut pixels[r.y as usize..r.bottom() as usize] {
                        row[r.x as usize..r.right() as usize].fill(true);
                    }
                });
                pixels
            };
            assert_ne!(paint(Style::Workstation), paint(Style::Editorial), "{c:?}");
        }
    }

    #[test]
    fn classic_and_other_labels_fall_through() {
        let button = Rect::new(0.0, 0.0, 34.0, 34.0);
        assert!(!draw(SIDEBAR, Style::Classic, button, |_| panic!("classic")));
        assert!(!draw('A', Style::Editorial, button, |_| panic!("ordinary label")));
    }
}
