//! A terminal written out as the bytes that draw it again: every line of the history and the
//! screen with its colours, then the cursor, the modes and the title. A hot restarted daemon feeds
//! them to a fresh terminal of the same size. A full-screen program's screen is kept; the
//! screen under it is not (the program draws again when told the size).

use std::fmt::Write;

use subline_terminal_proto::IMAGE_CELL;

use crate::screen::UNCHOSEN;

use alacritty_terminal::{
    Term,
    grid::Charsets,
    grid::Dimensions,
    index::{Column, Line},
    term::{
        TermMode,
        cell::{Cell, Flags},
    },
    vte::ansi::{CharsetIndex, Color, CursorShape, NamedColor, StandardCharset},
};

fn color(out: &mut String, c: Color, fg: bool) {
    let base = if fg { 30 } else { 40 };
    match c {
        Color::Named(NamedColor::Foreground) if fg => out.push_str(";39"),
        Color::Named(NamedColor::Background) if !fg => out.push_str(";49"),
        Color::Named(n) if (n as usize) < 8 => {
            let _ = write!(out, ";{}", base + n as usize);
        }
        Color::Named(n) if (n as usize) < 16 => {
            let _ = write!(out, ";{}", base + 60 + n as usize - 8);
        }
        Color::Named(_) => out.push_str(if fg { ";39" } else { ";49" }),
        Color::Indexed(i) => {
            let _ = write!(out, ";{};5;{i}", base + 8);
        }
        Color::Spec(rgb) => {
            let _ = write!(out, ";{};2;{};{};{}", base + 8, rgb.r, rgb.g, rgb.b);
        }
    }
}

/// Designates the four character sets as `sets` has them.
fn charsets(out: &mut String, sets: &Charsets) {
    for (index, intro) in [(CharsetIndex::G0, '('), (CharsetIndex::G1, ')'), (CharsetIndex::G2, '*'), (CharsetIndex::G3, '+')] {
        let set = match sets[index] {
            StandardCharset::Ascii => 'B',
            StandardCharset::SpecialCharacterAndLineDrawing => '0',
        };
        let _ = write!(out, "\x1b{intro}{set}");
    }
}

pub(crate) fn sgr(cell: &Cell) -> String {
    let mut out = String::from("\x1b[0");
    for (flag, code) in [
        (Flags::BOLD, "1"),
        (Flags::DIM, "2"),
        (Flags::ITALIC, "3"),
        (Flags::UNDERLINE, "4"),
        (Flags::DOUBLE_UNDERLINE, "21"),
        (Flags::UNDERCURL, "4:3"),
        (Flags::DOTTED_UNDERLINE, "4:4"),
        (Flags::DASHED_UNDERLINE, "4:5"),
        (Flags::INVERSE, "7"),
        (Flags::HIDDEN, "8"),
        (Flags::STRIKEOUT, "9"),
    ] {
        if cell.flags.contains(flag) {
            out.push(';');
            out.push_str(code);
        }
    }
    color(&mut out, cell.fg, true);
    color(&mut out, cell.bg, false);
    match cell.underline_color() {
        Some(Color::Spec(rgb)) => {
            let _ = write!(out, ";58;2;{};{};{}", rgb.r, rgb.g, rgb.b);
        }
        Some(Color::Indexed(i)) => {
            let _ = write!(out, ";58;5;{i}");
        }
        Some(Color::Named(n)) if (n as usize) < 16 => {
            let _ = write!(out, ";58;5;{}", n as usize);
        }
        _ => {}
    }
    out.push('m');
    out
}

/// The cursor's shape as DECSCUSR numbers it: 0 while the program has not chosen one.
pub(crate) fn cursor_style<T>(term: &Term<T>) -> i32 {
    let style = term.cursor_style();
    match style.shape {
        UNCHOSEN => 0,
        CursorShape::Underline => 4 - i32::from(style.blinking),
        CursorShape::Beam => 6 - i32::from(style.blinking),
        _ => 2 - i32::from(style.blinking),
    }
}

const STYLE: Flags =
    Flags::BOLD.union(Flags::DIM).union(Flags::ITALIC).union(Flags::ALL_UNDERLINES).union(Flags::INVERSE).union(Flags::HIDDEN).union(Flags::STRIKEOUT);

fn same_style(a: &Cell, b: &Cell) -> bool {
    a.fg == b.fg && a.bg == b.bg && (a.flags & STYLE) == (b.flags & STYLE) && a.underline_color() == b.underline_color()
}

/// Whose terminal a dump is fed to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum For {
    /// A daemon's own, which keeps the session's pictures: all of it.
    Daemon,
    /// A client's, which draws the bytes and did not see the pictures sent: their cells are
    /// blanks, and what only this terminal's parser sets differently is left out.
    Client,
}

pub fn dump<T>(term: &Term<T>, title: &str, reader: For) -> Vec<u8> {
    let pictures = reader == For::Daemon;
    let grid = term.grid();
    let (cols, rows) = (grid.columns(), grid.screen_lines());
    let history = grid.history_size() as i32;
    let mode = *term.mode();
    let mut out = String::new();
    if mode.contains(TermMode::ALT_SCREEN) {
        out.push_str("\x1b[?1049h\x1b[H");
    }
    let mut pen = Cell::default();
    let mut link: Option<alacritty_terminal::term::cell::Hyperlink> = None;
    out.push_str("\x1b[0m");
    let first = if mode.contains(TermMode::ALT_SCREEN) { 0 } else { -history };
    for line in first..rows as i32 {
        let row = &grid[Line(line)];
        let wrapped = row[Column(cols - 1)].flags.contains(Flags::WRAPLINE);
        let end = if wrapped {
            cols
        } else {
            (0..cols).rev().find(|&c| row[Column(c)].c != ' ' || !same_style(&row[Column(c)], &Cell::default())).map_or(0, |c| c + 1)
        };
        for col in 0..end {
            let cell = &row[Column(col)];
            if cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            if !same_style(cell, &pen) {
                out.push_str(&sgr(cell));
                pen = cell.clone();
            }
            if cell.hyperlink() != link {
                link = cell.hyperlink();
                match &link {
                    Some(h) => {
                        let _ = write!(out, "\x1b]8;id={};{}\x1b\\", h.id(), h.uri());
                    }
                    None => out.push_str("\x1b]8;;\x1b\\"),
                }
            }
            if cell.c == IMAGE_CELL && !pictures {
                out.push(' ');
                continue;
            }
            out.push(cell.c);
            out.extend(cell.zerowidth().into_iter().flatten());
        }
        if !wrapped && line + 1 < rows as i32 {
            if link.take().is_some() {
                out.push_str("\x1b]8;;\x1b\\");
            }
            if !same_style(&pen, &Cell::default()) {
                out.push_str("\x1b[0m");
                pen = Cell::default();
            }
            out.push_str("\r\n");
        }
    }
    if link.is_some() {
        out.push_str("\x1b]8;;\x1b\\");
    }
    out.push_str("\x1b[0m");
    // Origin mode puts the cursor home: before it is placed. The scroll region is not dumped
    // (alacritty keeps it to itself), so positions are the screen's either way.
    if mode.contains(TermMode::ORIGIN) && pictures {
        out.push_str("\x1b[?6h");
    }
    let saved = &grid.saved_cursor;
    let save = saved.point != Default::default() || !same_style(&saved.template, &Cell::default()) || saved.charsets != Default::default();
    if save {
        let _ = write!(out, "\x1b[{};{}H", saved.point.line.0 + 1, saved.point.column.0 + 1);
        out.push_str(&sgr(&saved.template));
        charsets(&mut out, &saved.charsets);
        out.push_str("\x1b7");
    }
    if save || grid.cursor.charsets != Default::default() {
        charsets(&mut out, &grid.cursor.charsets);
    }
    let cursor = grid.cursor.point;
    let _ = write!(out, "\x1b[{};{}H", cursor.line.0 + 1, cursor.column.0 + 1);
    out.push_str(&sgr(&grid.cursor.template));
    let shape = cursor_style(term);
    let _ = write!(out, "\x1b[{shape} q");
    if shape == 0 && term.cursor_style().blinking {
        out.push_str("\x1b[?12h");
    }
    for (m, on) in [
        (TermMode::APP_CURSOR, "\x1b[?1h"),
        (TermMode::APP_KEYPAD, "\x1b="),
        (TermMode::BRACKETED_PASTE, "\x1b[?2004h"),
        (TermMode::MOUSE_REPORT_CLICK, "\x1b[?1000h"),
        (TermMode::MOUSE_DRAG, "\x1b[?1002h"),
        (TermMode::MOUSE_MOTION, "\x1b[?1003h"),
        (TermMode::SGR_MOUSE, "\x1b[?1006h"),
        (TermMode::FOCUS_IN_OUT, "\x1b[?1004h"),
        (TermMode::UTF8_MOUSE, "\x1b[?1005h"),
        (TermMode::INSERT, "\x1b[4h"),
        (TermMode::LINE_FEED_NEW_LINE, "\x1b[20h"),
    ] {
        if mode.contains(m) {
            out.push_str(on);
        }
    }
    // On unless a program turned them off.
    if !mode.contains(TermMode::LINE_WRAP) {
        out.push_str("\x1b[?7l");
    }
    // A terminal of a client's own starts with these as it likes: not known how to put them back.
    for (m, off) in [(TermMode::ALTERNATE_SCROLL, "\x1b[?1007l"), (TermMode::URGENCY_HINTS, "\x1b[?1042l")].into_iter().filter(|_| pictures) {
        if !mode.contains(m) {
            out.push_str(off);
        }
    }
    // The colours a program set (the window's own are not in the terminal).
    for (i, rgb) in (0..259).filter_map(|i| term.colors()[i].map(|rgb| (i, rgb))) {
        let rgb = format!("rgb:{:02x}/{:02x}/{:02x}", rgb.r, rgb.g, rgb.b);
        let _ = if i < 256 { write!(out, "\x1b]4;{i};{rgb}\x1b\\") } else { write!(out, "\x1b]{};{rgb}\x1b\\", i - 246) };
    }
    let kitty = [
        (TermMode::DISAMBIGUATE_ESC_CODES, 1),
        (TermMode::REPORT_EVENT_TYPES, 2),
        (TermMode::REPORT_ALTERNATE_KEYS, 4),
        (TermMode::REPORT_ALL_KEYS_AS_ESC, 8),
        (TermMode::REPORT_ASSOCIATED_TEXT, 16),
    ]
    .into_iter()
    .filter(|(m, _)| mode.contains(*m))
    .fold(0, |bits, (_, b)| bits | b);
    if kitty != 0 {
        let _ = write!(out, "\x1b[>{kitty}u");
    }
    if !mode.contains(TermMode::SHOW_CURSOR) {
        out.push_str("\x1b[?25l");
    }
    if !title.is_empty() {
        let _ = write!(out, "\x1b]2;{title}\x07");
    }
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::{
        event::VoidListener,
        term::{Config, test::TermSize},
        vte::ansi::{Processor, StdSyncHandler},
    };

    fn term(cols: usize, rows: usize, input: &[u8]) -> Term<VoidListener> {
        let mut t = Term::new(Config { scrolling_history: 100, ..Config::default() }, &TermSize::new(cols, rows), VoidListener);
        let mut p: Processor<StdSyncHandler> = Processor::new();
        p.advance(&mut t, input);
        t
    }

    fn lines<T>(t: &Term<T>) -> Vec<String> {
        let g = t.grid();
        (-(g.history_size() as i32)..g.screen_lines() as i32)
            .map(|l| (0..g.columns()).map(|c| g[Line(l)][Column(c)].c).collect::<String>().trim_end().to_owned())
            .collect()
    }

    #[test]
    fn a_dump_draws_the_same_terminal_again() {
        let mut input = Vec::new();
        for i in 0..30 {
            input.extend(format!("\x1b[3{}mline {i} 한글\x1b[0m\r\n", i % 8).bytes());
        }
        input.extend(b"0123456789abcdefghij-wrapped\x1b[1;5H\x1b[?2004h");
        let a = term(20, 8, &input);
        let b = term(20, 8, &dump(&a, "t", For::Daemon));
        assert_eq!(lines(&a), lines(&b));
        assert_eq!(a.grid().cursor.point, b.grid().cursor.point);
        assert!(b.mode().contains(TermMode::BRACKETED_PASTE));
        let (ga, gb) = (a.grid(), b.grid());
        for l in -(ga.history_size() as i32)..8 {
            for c in 0..20 {
                let (x, y) = (&ga[Line(l)][Column(c)], &gb[Line(l)][Column(c)]);
                assert!(x.c == y.c && x.fg == y.fg && (x.flags & !Flags::WRAPLINE) == (y.flags & !Flags::WRAPLINE), "line {l} col {c}: {x:?} {y:?}");
            }
        }
    }

    #[test]
    fn a_terminal_drawn_on_is_put_back() {
        let set = b"\x1b[?7l\x1b[4h\x1b[20h\x1b[?6h\x1b[?1005h\x1b[?1007l\x1b[?1042l\x1b(0\x1b)0\x1b]4;3;rgb:01/02/03\x07\x1b]11;rgb:10/20/30\x07";
        let drawn = dump(&term(20, 6, set), "", For::Client);
        let before = term(20, 6, b"\r\n\r\nab");
        let mut outer = term(20, 6, b"\r\n\r\nab");
        let mut p: Processor<StdSyncHandler> = Processor::new();
        p.advance(&mut outer, &drawn);
        let at = outer.grid().cursor.point;
        p.advance(&mut outer, subline_terminal_proto::RESET.as_bytes());
        assert_eq!(outer.mode(), before.mode());
        assert_eq!((outer.colors()[3], outer.colors()[257]), (None, None));
        assert_eq!(outer.grid().cursor.charsets, before.grid().cursor.charsets);
        assert_eq!(outer.grid().cursor.point, at, "the shell goes on below");
    }

    #[test]
    fn a_cursor_no_program_shaped_goes_across_as_one() {
        let told = |input: &str| {
            let mut t = Term::new(crate::program::configured(100), &TermSize::new(20, 4), VoidListener);
            Processor::<StdSyncHandler>::new().advance(&mut t, input.as_bytes());
            t
        };
        let round = |input: &str| told(std::str::from_utf8(&dump(&told(input), "", For::Daemon)).unwrap());
        for (input, shape, number) in
            [("", UNCHOSEN, 0), ("\x1b[5 q", CursorShape::Beam, 5), ("\x1b[5 q\x1b[0 q", UNCHOSEN, 0), ("\x1b[2 q", CursorShape::Block, 2)]
        {
            let again = round(input);
            assert_eq!((again.cursor_style().shape, cursor_style(&again)), (shape, number), "{input:?}");
        }
        // Blinking turned on with no shape chosen, and off again as every curses program does.
        assert!(round("\x1b[?12h").cursor_style().blinking);
        let off = round("\x1b[?12h\x1b[?12l").cursor_style();
        assert_eq!((off.shape, off.blinking), (UNCHOSEN, false));
    }

    #[test]
    fn modes_the_saved_cursor_the_pen_and_a_programs_colours_go_across() {
        let a = term(
            20,
            6,
            b"ab\x1b[3;4H\x1b[1;31m\x1b)0\x1b7\x1b[0m\x1b)B\x1b(0\x1b[5;2H\x1b[4m\x1b[?7l\x1b[4h\x1b[20h\x1b[?1005h\x1b[?1007l\x1b[?1042l\x1b]4;3;rgb:01/02/03\x07\x1b]11;rgb:10/20/30\x07\x1b[?6h\x1b[2;3H",
        );
        let b = term(20, 6, &dump(&a, "", For::Daemon));
        assert_eq!(b.mode(), a.mode());
        let (ga, gb) = (a.grid(), b.grid());
        assert_eq!((gb.cursor.point, gb.cursor.charsets), (ga.cursor.point, ga.cursor.charsets));
        assert!(same_style(&gb.cursor.template, &ga.cursor.template), "the pen");
        assert_eq!((gb.saved_cursor.point, gb.saved_cursor.charsets), (ga.saved_cursor.point, ga.saved_cursor.charsets));
        assert!(same_style(&gb.saved_cursor.template, &ga.saved_cursor.template), "the saved pen");
        assert_eq!((b.colors()[3], b.colors()[257]), (a.colors()[3], a.colors()[257]));
        assert!(a.colors()[257].is_some() && a.mode().contains(TermMode::ORIGIN));
        assert_eq!(lines(&a), lines(&b));
    }

    #[test]
    fn the_keyboard_protocol_and_underline_colours_go_across() {
        let kitty = |cols, rows, input: &[u8]| {
            let mut t = Term::new(Config { kitty_keyboard: true, ..Config::default() }, &TermSize::new(cols, rows), VoidListener);
            Processor::<StdSyncHandler>::new().advance(&mut t, input);
            t
        };
        let a = kitty(20, 4, b"\x1b[>9u\x1b[4;58;2;255;0;0mred\x1b[0m");
        let b = kitty(20, 4, &dump(&a, "", For::Daemon));
        assert!(b.mode().contains(TermMode::DISAMBIGUATE_ESC_CODES | TermMode::REPORT_ALL_KEYS_AS_ESC));
        assert_eq!(b.grid()[Line(0)][Column(0)].underline_color(), a.grid()[Line(0)][Column(0)].underline_color());
        assert!(a.grid()[Line(0)][Column(0)].underline_color().is_some());
    }

    #[test]
    fn links_and_prompts_go_across() {
        let a = term(30, 4, b"\x1b]8;id=prompt;subline-terminal:prompt\x1b\\$ \x1b]8;;\x1b\\ls \x1b]8;;https://x.org/\x1b\\x\x1b]8;;\x1b\\");
        let b = term(30, 4, &dump(&a, "", For::Daemon));
        let uri = |t: &Term<VoidListener>, c: usize| t.grid()[Line(0)][Column(c)].hyperlink().map(|h| h.uri().to_owned());
        for c in [0, 1, 2, 5] {
            assert_eq!(uri(&b, c), uri(&a, c), "column {c}");
        }
        assert_eq!(uri(&b, 0).as_deref(), Some("subline-terminal:prompt"));
        assert_eq!(uri(&b, 5).as_deref(), Some("https://x.org/"));
    }

    #[test]
    fn pictures_go_across_and_are_blanks_for_a_terminal_that_draws_the_bytes() {
        let a = term(20, 4, "a\x1b[38;2;1;2;3m\u{10EEEE}\u{305}\u{30D}\u{310}\u{10EEEE}\x1b[38;5;9m\u{10EEEE}\u{30D}\u{305}\x1b[mb".as_bytes());
        let b = term(20, 4, &dump(&a, "", For::Daemon));
        for c in 0..5 {
            let (x, y) = (&a.grid()[Line(0)][Column(c)], &b.grid()[Line(0)][Column(c)]);
            assert_eq!((x.c, x.fg, x.zerowidth()), (y.c, y.fg, y.zerowidth()), "column {c}");
        }
        assert_eq!(a.grid()[Line(0)][Column(1)].zerowidth().map(<[char]>::len), Some(3));
        let plain = String::from_utf8(dump(&a, "", For::Client)).unwrap();
        assert!(!plain.contains(IMAGE_CELL) && !plain.contains('\u{305}'));
        assert_eq!(lines(&term(20, 4, plain.as_bytes()))[0], "a   b");
    }
}
