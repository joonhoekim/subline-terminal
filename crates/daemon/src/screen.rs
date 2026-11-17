//! A session's terminal as the protocol carries it: the cells a client looks at, its cursor
//! and the modes that change how keys are sent.

use alacritty_terminal::{
    Term,
    grid::Dimensions,
    index::{Column, Line},
    term::{
        TermMode,
        cell::{Cell as TermCell, Flags},
    },
    vte::ansi::{Color as TermColor, CursorShape as TermShape, NamedColor},
};
use subline_terminal_proto::{Cell, Color, Cursor, CursorShape, Modes, Screen, flags, kitty};

use crate::pictures::Pictures;

fn color(c: TermColor) -> Color {
    match c {
        TermColor::Spec(rgb) => Color::Rgb(rgb.r, rgb.g, rgb.b),
        TermColor::Indexed(i) => Color::Indexed(i),
        TermColor::Named(named) => match named {
            NamedColor::Background => Color::Background,
            n if (n as usize) < 16 => Color::Indexed(n as u8),
            NamedColor::DimBlack => Color::Indexed(0),
            NamedColor::DimRed => Color::Indexed(1),
            NamedColor::DimGreen => Color::Indexed(2),
            NamedColor::DimYellow => Color::Indexed(3),
            NamedColor::DimBlue => Color::Indexed(4),
            NamedColor::DimMagenta => Color::Indexed(5),
            NamedColor::DimCyan => Color::Indexed(6),
            NamedColor::DimWhite => Color::Indexed(7),
            _ => Color::Foreground,
        },
    }
}

fn cell(c: &TermCell, links: &mut Vec<String>) -> Cell {
    let f = c.flags;
    let mut out = 0;
    for (from, to) in [
        (Flags::BOLD, flags::BOLD),
        (Flags::ITALIC, flags::ITALIC),
        (Flags::UNDERLINE, flags::UNDERLINE),
        (Flags::DOTTED_UNDERLINE, flags::DOTTED_UNDERLINE),
        (Flags::DASHED_UNDERLINE, flags::DASHED_UNDERLINE),
        (Flags::DOUBLE_UNDERLINE, flags::DOUBLE_UNDERLINE),
        (Flags::UNDERCURL, flags::UNDERCURL),
        (Flags::INVERSE, flags::INVERSE),
        (Flags::DIM, flags::DIM),
        (Flags::HIDDEN, flags::HIDDEN),
        (Flags::STRIKEOUT, flags::STRIKEOUT),
        (Flags::WIDE_CHAR, flags::WIDE),
        (Flags::WIDE_CHAR_SPACER, flags::WIDE_SPACER),
        (Flags::LEADING_WIDE_CHAR_SPACER, flags::WIDE_SPACER),
        (Flags::WRAPLINE, flags::WRAPPED),
    ] {
        if f.contains(from) {
            out |= to;
        }
    }
    let link = c.hyperlink().filter(|h| crate::notes::mark(h.uri()).is_none()).map(|h| match links.iter().position(|l| l == h.uri()) {
        Some(i) => i as u16,
        None => {
            links.push(h.uri().to_owned());
            links.len() as u16 - 1
        }
    });
    Cell {
        c: c.c,
        extra: c.zerowidth().map(|z| z.iter().collect()),
        fg: color(c.fg),
        bg: color(c.bg),
        flags: out,
        underline: c.underline_color().map(color),
        link,
    }
}

/// The screen `offset` lines up from the bottom (clamped to the history there is), with `above`
/// lines more over it where there are.
pub fn snapshot<T>(term: &Term<T>, offset: usize, above: usize, pictures: &Pictures) -> Screen {
    let grid = term.grid();
    let (cols, rows) = (grid.columns(), grid.screen_lines());
    let history = grid.history_size();
    let offset = offset.min(history);
    let above = above.min(history - offset);
    let mut cells = Vec::with_capacity(cols * (rows + above));
    let mut links = Vec::new();
    for row in 0..rows + above {
        let line = &grid[Line(row as i32 - offset as i32 - above as i32)];
        cells.extend((0..cols).map(|col| cell(&line[Column(col)], &mut links)));
    }
    let point = grid.cursor.point;
    let row = (point.line.0 + offset as i32 + above as i32).clamp(0, (rows + above) as i32 - 1) as u16;
    let shown = point.line.0 + (offset as i32) < rows as i32;
    let cursor = cursor(term, point.column.0 as u16, row, shown);
    let images = pictures.shown(&cells);
    Screen {
        cols: cols as u16,
        rows: (rows + above) as u16,
        cells,
        cursor,
        modes: modes(term),
        offset,
        history,
        above: above as u16,
        links,
        scrolled: 0,
        images,
    }
}

/// `rows` lines of the screen ending `offset` lines up from its last that has something on it
/// (or the cursor), clamped to the history; fewer lines than that stand at the top. `offset` in
/// the screen is the one used, `history` the most there is.
pub fn peek<T>(term: &Term<T>, offset: usize, rows: usize, pictures: &Pictures) -> Screen {
    let grid = term.grid();
    let (cols, screen_rows) = (grid.columns(), grid.screen_lines() as i32);
    let history = grid.history_size() as i32;
    let point = grid.cursor.point;
    let blank = TermCell::default();
    let filled = |l: i32| {
        (0..cols).any(|c| {
            let cell = &grid[Line(l)][Column(c)];
            cell.c != ' ' || cell.bg != blank.bg
        })
    };
    let last = (point.line.0..screen_rows).rev().find(|&l| filled(l)).unwrap_or(point.line.0);
    let most = (last + history + 1 - rows as i32).max(0);
    let offset = (offset as i32).min(most);
    let top = (last - offset - rows as i32 + 1).max(-history);
    let mut cells = Vec::with_capacity(cols * rows);
    let mut links = Vec::new();
    for l in top..top + rows as i32 {
        if l < screen_rows {
            cells.extend((0..cols).map(|col| cell(&grid[Line(l)][Column(col)], &mut links)));
        } else {
            cells.extend((0..cols).map(|_| cell(&blank, &mut links)));
        }
    }
    let row = point.line.0 - top;
    let shown = (0..rows as i32).contains(&row);
    let cursor = cursor(term, point.column.0 as u16, row.clamp(0, rows as i32 - 1) as u16, shown);
    let images = pictures.shown(&cells);
    Screen {
        cols: cols as u16,
        rows: rows as u16,
        cells,
        cursor,
        modes: modes(term),
        offset: offset as usize,
        history: most as usize,
        above: 0,
        links,
        scrolled: 0,
        images,
    }
}

/// The lines as they would be with no wrapping: each run of rows the terminal wrapped, as one
/// line from the top, by the row it starts on and how many rows it takes.
pub fn logical<T>(term: &Term<T>) -> Vec<(Line, usize)> {
    let grid = term.grid();
    let (cols, rows) = (grid.columns(), grid.screen_lines() as i32);
    let mut out: Vec<(Line, usize)> = Vec::new();
    let mut joined = false;
    for l in -(grid.history_size() as i32)..rows {
        match out.last_mut() {
            Some((_, n)) if joined => *n += 1,
            _ => out.push((Line(l), 1)),
        }
        joined = grid[Line(l)][Column(cols - 1)].flags.contains(Flags::WRAPLINE);
    }
    out
}

/// The screen with wrapped lines joined back, `offset` of them up from the bottom and `above`
/// more over it: as wide as its widest line (at most `widest` cells), the rows as many as the
/// terminal's.
pub fn unwrapped<T>(term: &Term<T>, lines: &[(Line, usize)], offset: usize, above: usize, widest: usize, pictures: &Pictures) -> Screen {
    let grid = term.grid();
    let (cols, rows) = (grid.columns(), grid.screen_lines());
    let history = lines.len().saturating_sub(rows);
    let offset = offset.min(history);
    let above = above.min(history - offset);
    // Fewer lines than rows (once joined) stand at the top, blank rows under them.
    let shown = &lines[lines.len().saturating_sub(rows + offset + above)..lines.len() - offset];
    let blank = TermCell::default();
    let row_cells = |&(start, n): &(Line, usize)| {
        (0..n).flat_map(move |k| {
            let line = &grid[start + k as i32];
            (0..cols).map(move |c| &line[Column(c)]).filter(|c| !c.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER))
        })
    };
    let width = shown
        .iter()
        .map(|l| row_cells(l).enumerate().filter(|(_, c)| c.c != ' ' || c.bg != blank.bg).map(|(i, _)| i + 1).last().unwrap_or(0))
        .max()
        .unwrap_or(0)
        .clamp(cols, widest.max(cols));
    let mut cells = Vec::with_capacity(width * shown.len());
    let mut links = Vec::new();
    for l in shown {
        let start = cells.len();
        cells.extend(row_cells(l).take(width).map(|c| {
            let mut cell = cell(c, &mut links);
            cell.flags &= !flags::WRAPPED;
            cell
        }));
        cells.resize(start + width, cell(&blank, &mut links));
    }
    let height = rows + above;
    cells.resize(width * height, cell(&blank, &mut links));
    let point = grid.cursor.point;
    let at = shown.iter().position(|&(start, n)| point.line >= start && point.line < start + n as i32);
    let (row, col) = match at {
        Some(i) => (i as u16, ((point.line - shown[i].0).0 as usize * cols + point.column.0).min(width - 1) as u16),
        None => (height as u16 - 1, 0),
    };
    let cursor = cursor(term, col, row, at.is_some() && offset == 0);
    let images = pictures.shown(&cells);
    Screen { cols: width as u16, rows: height as u16, cells, cursor, modes: modes(term), offset, history, above: above as u16, links, scrolled: 0, images }
}

fn cursor<T>(term: &Term<T>, col: u16, row: u16, shown: bool) -> Cursor {
    let style = term.cursor_style();
    Cursor {
        col,
        row,
        shape: match style.shape {
            TermShape::Underline => CursorShape::Underline,
            TermShape::Beam => CursorShape::Beam,
            _ => CursorShape::Block,
        },
        visible: term.mode().contains(TermMode::SHOW_CURSOR) && style.shape != TermShape::Hidden && shown,
        blinking: style.blinking,
    }
}

fn modes<T>(term: &Term<T>) -> Modes {
    let mode = *term.mode();
    let kitty = [
        (TermMode::DISAMBIGUATE_ESC_CODES, kitty::DISAMBIGUATE),
        (TermMode::REPORT_EVENT_TYPES, kitty::EVENT_TYPES),
        (TermMode::REPORT_ALTERNATE_KEYS, kitty::ALTERNATE_KEYS),
        (TermMode::REPORT_ALL_KEYS_AS_ESC, kitty::ALL_AS_ESCAPES),
        (TermMode::REPORT_ASSOCIATED_TEXT, kitty::ASSOCIATED_TEXT),
    ]
    .into_iter()
    .filter(|(m, _)| mode.contains(*m))
    .fold(0, |bits, (_, b)| bits | b);
    Modes {
        app_cursor: mode.contains(TermMode::APP_CURSOR),
        app_keypad: mode.contains(TermMode::APP_KEYPAD),
        bracketed_paste: mode.contains(TermMode::BRACKETED_PASTE),
        alt_screen: mode.contains(TermMode::ALT_SCREEN),
        mouse: mode.intersects(TermMode::MOUSE_MODE),
        mouse_motion: mode.contains(TermMode::MOUSE_MOTION),
        sgr_mouse: mode.contains(TermMode::SGR_MOUSE),
        focus_events: mode.contains(TermMode::FOCUS_IN_OUT),
        kitty,
        mouse_drag: mode.contains(TermMode::MOUSE_DRAG),
        sgr_pixels: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::{
        event::VoidListener,
        term::{Config, test::TermSize},
        vte::ansi::{Processor, StdSyncHandler},
    };

    fn term(input: &[u8]) -> Term<VoidListener> {
        let mut t = Term::new(Config { scrolling_history: 100, ..Config::default() }, &TermSize::new(10, 4), VoidListener);
        Processor::<StdSyncHandler>::new().advance(&mut t, input);
        t
    }

    #[test]
    fn wrapped_rows_join_into_one_line_as_wide_as_it_is() {
        let t = term(b"short\r\n0123456789abcdefghijKLM\r\n$ ");
        let lines = logical(&t);
        assert_eq!(lines.iter().map(|l| l.1).collect::<Vec<_>>(), [1, 3, 1]);
        let s = unwrapped(&t, &lines, 0, 0, 1000, &Pictures::default());
        assert_eq!(s.cols, 23);
        assert_eq!(s.text(), ["short", "0123456789abcdefghijKLM", "$", ""]);
        assert_eq!((s.cursor.row, s.cursor.col, s.cursor.visible), (2, 2, true));
        assert_eq!(unwrapped(&t, &lines, 0, 0, 15, &Pictures::default()).cols, 15, "no wider than asked");
    }

    #[test]
    fn looking_back_counts_joined_lines() {
        let t = term(b"a\r\n0123456789abcdefghij\r\nb\r\nc\r\nd\r\ne");
        let lines = logical(&t);
        let s = unwrapped(&t, &lines, 1, 0, 1000, &Pictures::default());
        assert_eq!(s.history, lines.len() - 4);
        assert_eq!(s.text(), ["0123456789abcdefghij", "b", "c", "d"]);
        assert!(!s.cursor.visible);
    }
}
