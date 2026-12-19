//! Picture ids and grid coordinates of kitty Unicode placeholder cells.

use subline_terminal_proto::{Cell, Color, IMAGE_CELL, Screen, image};

/// The part of a picture a cell shows: the row and column of the picture's grid of cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub id: u32,
    pub row: usize,
    pub col: usize,
}

/// Whether the cell is a kitty Unicode placeholder.
pub fn is_picture(cell: &Cell) -> bool {
    cell.c == IMAGE_CELL
}

/// The screen's picture cells, by their place in `cells`, in order. A cell without all its
/// marks goes on from the picture cell at its left of the same colours, as kitty has it.
pub fn places(screen: &Screen) -> Vec<(usize, Place)> {
    let cols = screen.cols.max(1) as usize;
    let mut out = Vec::new();
    for (r, row) in screen.cells.chunks(cols).enumerate() {
        let mut left: Option<(&Cell, usize, usize, u32)> = None;
        for (c, cell) in row.iter().enumerate() {
            if !is_picture(cell) {
                left = None;
                continue;
            }
            let mut marks = cell.extra.iter().flat_map(|e| e.chars()).map(image::number);
            let mut mark = || marks.next().flatten();
            let (m_row, m_col, m_high) = (mark(), mark(), mark());
            let left_same = left.filter(|(l, ..)| l.fg == cell.fg && l.underline == cell.underline);
            let (row, col, high) = match (m_row, m_col, m_high) {
                (None, ..) => left_same.map_or((0, 0, 0), |(_, row, col, high)| (row, col + 1, high)),
                (Some(row), None, _) => left_same.filter(|l| l.1 == row).map_or((row, 0, 0), |(_, _, col, high)| (row, col + 1, high)),
                (Some(row), Some(col), None) => (row, col, left_same.filter(|l| l.1 == row && l.2 + 1 == col).map_or(0, |l| l.3)),
                (Some(row), Some(col), Some(high)) => (row, col, high as u32 & 0xff),
            };
            let low = match cell.fg {
                Color::Indexed(n) => n as u32,
                Color::Rgb(r, g, b) => (r as u32) << 16 | (g as u32) << 8 | b as u32,
                _ => 0,
            };
            left = Some((cell, row, col, high));
            out.push((r * cols + c, Place { id: low | high << 24, row, col }));
        }
    }
    out
}
