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
        (Flags::DOTTED_UNDERLINE, flags::UNDERLINE),
        (Flags::DASHED_UNDERLINE, flags::UNDERLINE),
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
    let link = c.hyperlink().filter(|h| h.uri() != crate::notes::PROMPT).map(|h| match links.iter().position(|l| l == h.uri()) {
        Some(i) => i as u16,
        None => {
            links.push(h.uri().to_owned());
            links.len() as u16 - 1
        }
    });
    Cell { c: c.c, extra: c.zerowidth().map(|z| z.iter().collect()), fg: color(c.fg), bg: color(c.bg), flags: out, underline: c.underline_color().map(color), link }
}

/// The screen `offset` lines up from the bottom (clamped to the history there is), with `above`
/// lines more over it where there are.
pub fn snapshot<T>(term: &Term<T>, offset: usize, above: usize) -> Screen {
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
    let mode = *term.mode();
    let point = grid.cursor.point;
    let style = term.cursor_style();
    let cursor = Cursor {
        col: point.column.0 as u16,
        row: (point.line.0 + offset as i32 + above as i32).clamp(0, (rows + above) as i32 - 1) as u16,
        shape: match style.shape {
            TermShape::Underline => CursorShape::Underline,
            TermShape::Beam => CursorShape::Beam,
            _ => CursorShape::Block,
        },
        visible: mode.contains(TermMode::SHOW_CURSOR) && style.shape != TermShape::Hidden && point.line.0 + (offset as i32) < rows as i32,
        blinking: style.blinking,
    };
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
    let modes = Modes {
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
    };
    Screen { cols: cols as u16, rows: (rows + above) as u16, cells, cursor, modes, offset, history, above: above as u16, links, scrolled: 0 }
}
