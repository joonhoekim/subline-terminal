//! Pictures as the terminal's cells: the cells written for one, and which picture a cell shows.

use std::collections::HashSet;

use alacritty_terminal::{
    Term,
    event::EventListener,
    grid::Dimensions,
    index::{Column, Line},
    term::cell::{Cell, Flags},
    vte::ansi::{Color, Handler, Rgb},
};
use subline_terminal_proto::{IMAGE_CELL, image};

/// The picture a terminal's cell shows.
pub(super) fn id_of(cell: &Cell) -> Option<u32> {
    if cell.c != IMAGE_CELL {
        return None;
    }
    let low = match cell.fg {
        Color::Indexed(n) => n as u32,
        Color::Named(n) if (n as usize) < 16 => n as u32,
        Color::Spec(rgb) => (rgb.r as u32) << 16 | (rgb.g as u32) << 8 | rgb.b as u32,
        Color::Named(_) => return None,
    };
    let high = cell.zerowidth().and_then(|z| z.get(2)).and_then(|&m| image::number(m)).unwrap_or(0) as u32;
    Some(high << 24 | low)
}

/// The pictures the terminal's cells show, the history's too.
pub(super) fn referenced<T>(term: &Term<T>) -> HashSet<u32> {
    let grid = term.grid();
    let mut ids = HashSet::new();
    for line in -(grid.history_size() as i32)..grid.screen_lines() as i32 {
        let row = &grid[Line(line)];
        ids.extend((0..grid.columns()).filter_map(|col| id_of(&row[Column(col)])));
    }
    ids
}

/// Writes picture `id`'s cells, `cols` by `rows`, from the cursor: cut at the right edge, the
/// screen moving up at the bottom; the cursor ends after the last row's last cell as kitty
/// leaves it, or where it was.
pub(super) fn place<T: EventListener>(term: &mut Term<T>, id: u32, cols: usize, rows: usize, stay: bool) {
    let start = term.grid().cursor.point;
    let width = term.grid().columns();
    let fg = match id {
        0..=0xff => Color::Indexed(id as u8),
        _ => Color::Spec(Rgb { r: (id >> 16) as u8, g: (id >> 8) as u8, b: id as u8 }),
    };
    let high = Some(id >> 24).filter(|&h| h != 0).and_then(|h| image::mark(h as usize));
    let end = (start.column.0 + cols).min(width);
    for k in 0..rows {
        let line = term.grid().cursor.point.line;
        let row = &mut term.grid_mut()[line];
        // Half a wide character is not left behind.
        if row[start.column].flags.contains(Flags::WIDE_CHAR_SPACER) && start.column.0 > 0 {
            row[start.column - 1] = Cell::default();
        }
        if end < width && row[Column(end)].flags.contains(Flags::WIDE_CHAR_SPACER) {
            row[Column(end)] = Cell::default();
        }
        for col in start.column.0..end {
            let mut cell = Cell { c: IMAGE_CELL, fg, ..Cell::default() };
            cell.flags = row[Column(col)].flags & Flags::WRAPLINE;
            for mark in [image::mark(k), image::mark(col - start.column.0), high].into_iter().flatten() {
                cell.push_zerowidth(mark);
            }
            row[Column(col)] = cell;
        }
        if k + 1 < rows {
            term.linefeed();
        }
    }
    let cursor = &mut term.grid_mut().cursor;
    cursor.input_needs_wrap = false;
    if stay {
        cursor.point = start;
    } else if start.column.0 + cols < width {
        cursor.point.column = Column(start.column.0 + cols);
    } else {
        cursor.point.column = Column(0);
        term.linefeed();
    }
}
