//! Drawing in cells for the terminal's own screens (the session list, the settings): text,
//! fills, framed ribbons, and where a press lands; and a fuzzy match for their searches.

use std::ops::Range;

use subline_terminal_proto::{Cell, Color, flags};
use unicode_width::UnicodeWidthChar;

use crate::keys::{self, Key, Keysym, Modifiers};

pub(crate) const ACCENT: Color = Color::Indexed(12);
pub(crate) const DIM: Color = Color::Indexed(8);
/// Behind what is chosen: not a colour of the palette (the window makes it from the background
/// and the text, so it suits light themes too).
pub(crate) const SURFACE: Color = Color::Rgb(1, 2, 3);
/// A step and two steps further from the background than SURFACE: what the pointer is over,
/// and what is held pressed.
pub(crate) const RAISED: Color = Color::Rgb(1, 2, 4);
pub(crate) const PRESSED: Color = Color::Rgb(1, 2, 5);
pub(crate) const GREEN: Color = Color::Indexed(10);
pub(crate) const YELLOW: Color = Color::Indexed(11);
pub(crate) const RED: Color = Color::Indexed(9);
/// Powerline's right-pointing solid triangle, drawn by the terminal itself.
pub(crate) const ARROW: char = '\u{e0b0}';

pub(crate) fn width(text: &str) -> usize {
    text.chars().map(|c| c.width().unwrap_or(0)).sum()
}

/// `text` cut to `w` cells, with an ellipsis when it was longer.
pub(crate) fn fit(text: &str, w: usize) -> String {
    if width(text) <= w {
        return text.to_owned();
    }
    let mut out = String::new();
    for c in text.chars() {
        if width(&out) + c.width().unwrap_or(0) + 1 > w {
            break;
        }
        out.push(c);
    }
    out.push('…');
    out
}

/// `text` cut to `w` cells from the start, with an ellipsis there when it was longer: a path
/// keeps the folder it ends in.
pub(crate) fn fit_end(text: &str, w: usize) -> String {
    if width(text) <= w {
        return text.to_owned();
    }
    let mut kept = Vec::new();
    for c in text.chars().rev() {
        if width(&kept.iter().collect::<String>()) + c.width().unwrap_or(0) + 1 > w {
            break;
        }
        kept.push(c);
    }
    std::iter::once('…').chain(kept.into_iter().rev()).collect()
}

/// `path` with the home folder at its start as `~`.
pub(crate) fn tilde(path: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    match path.strip_prefix(&home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => format!("~{rest}"),
        _ => path.to_owned(),
    }
}

/// A title cut to `w` cells: one with a path in it from the start, as the path's end tells
/// sessions apart; the others from the end.
pub(crate) fn fit_title(text: &str, w: usize) -> String {
    if text.contains('/') { fit_end(text, w) } else { fit(text, w) }
}

/// `text` in lines of at most `w` cells, broken at spaces; a word longer than a line (text
/// written without spaces) is broken where the line ends.
pub(crate) fn wrap(text: &str, w: usize) -> Vec<String> {
    let w = w.max(2);
    let mut out = vec![String::new()];
    for word in text.split(' ') {
        let line = out.last_mut().expect("a line");
        if !line.is_empty() && width(line) + 1 + width(word) <= w {
            line.push(' ');
            line.push_str(word);
            continue;
        }
        if !line.is_empty() {
            out.push(String::new());
        }
        for c in word.chars() {
            let line = out.last_mut().expect("a line");
            if width(line) + c.width().unwrap_or(0) > w {
                out.push(c.to_string());
            } else {
                line.push(c);
            }
        }
    }
    out
}

/// How many of a list are out of sight above row `top` and below `bottom`, at the right of
/// the list's column ending at `end`.
pub(crate) fn more_marks<H: Copy>(c: &mut Canvas<H>, (top, bottom): (usize, usize), end: usize, above: usize, below: usize) {
    let mut mark = |row: usize, more: String| c.put(row, end.saturating_sub(width(&more) + 1)..end, &more, DIM, Color::Background, 0);
    if above > 0 {
        mark(top - 1, format!(" ↑ +{above} "));
    }
    if below > 0 {
        mark(bottom, format!(" ↓ +{below} "));
    }
}

/// Where the `room` shown from `first` on are among `all` of a list, down column `col` from row
/// `top` to `bottom`; nothing when all are shown.
pub(crate) fn scrollbar<H: Copy>(c: &mut Canvas<H>, col: usize, (top, bottom): (usize, usize), (first, room, all): (usize, usize, usize)) {
    if room == 0 || all <= room || bottom <= top || col >= c.cols {
        return;
    }
    let track = bottom - top;
    let thumb = (track * room / all).max(1);
    let at = top + (track - thumb) * first.min(all - room) / (all - room);
    for row in (at..at + thumb).filter(|row| *row < c.rows) {
        let cell = &mut c.cells[row * c.cols + col];
        (cell.c, cell.fg, cell.flags) = ('▐', Color::Foreground, 0);
    }
}

/// What is typed into a search line as [`fuzzy`] takes it: trimmed, in small letters.
pub(crate) fn query(typed: &str) -> Vec<char> {
    typed.trim().chars().flat_map(char::to_lowercase).collect()
}

/// Each word of `query` (small letters) found in `text`, the words in any order and each one's
/// letters in order, maybe apart: a score, higher for letters together and at a word's start,
/// and which characters of `text` they are.
pub(crate) fn fuzzy(query: &[char], text: &str) -> Option<(i32, Vec<usize>)> {
    let chars: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();
    let (mut score, mut found) = (0, Vec::new());
    for word in query.split(|c| c.is_whitespace()).filter(|w| !w.is_empty()) {
        let (s, at) = word_in(word, &chars)?;
        score += s;
        found.extend(at);
    }
    found.sort_unstable();
    found.dedup();
    Some((score - found.first().map_or(0, |&f| f as i32).min(10), found))
}

/// One word's letters in `chars`: where they come whole if they do anywhere, else the first of
/// each in order, whichever scores more.
fn word_in(word: &[char], chars: &[char]) -> Option<(i32, Vec<usize>)> {
    let score = |at: &[usize]| {
        at.iter()
            .enumerate()
            .map(|(n, &i)| 1 + if n > 0 && at[n - 1] + 1 == i { 5 } else { 0 } + if i == 0 || !chars[i - 1].is_alphanumeric() { 3 } else { 0 })
            .sum::<i32>()
    };
    let mut apart = Vec::new();
    for &q in word {
        let from = apart.last().map_or(0, |&l| l + 1);
        apart.push((from..chars.len()).find(|&i| chars[i] == q)?);
    }
    let whole = (0..=chars.len().saturating_sub(word.len())).filter(|&i| chars[i..].starts_with(word)).map(|i| (i..i + word.len()).collect::<Vec<_>>());
    std::iter::once(apart).chain(whole).map(|at| (score(&at), at)).max_by_key(|(s, at)| (*s, std::cmp::Reverse(at[0])))
}

/// A run of text in a reserved span. The columns determine the hit area, not the advances.
pub(crate) struct Heading {
    pub(crate) row: usize,
    pub(crate) cols: Range<usize>,
    pub(crate) text: String,
    pub(crate) fg: Color,
    pub(crate) bold: bool,
}

/// Cells being drawn, and what pressing each does.
pub(crate) struct Canvas<H> {
    pub(crate) cols: usize,
    pub(crate) rows: usize,
    pub(crate) cells: Vec<Cell>,
    pub(crate) hits: Vec<(usize, usize, usize, H)>,
    pub(crate) headings: Option<Vec<Heading>>,
}

impl<H: Copy> Canvas<H> {
    pub(crate) fn new(cols: usize, rows: usize) -> Self {
        Self { cols, rows, cells: vec![Self::blank(); cols * rows], hits: Vec::new(), headings: None }
    }

    /// Keep the original text for line shaping or draw the same heading in cells.
    pub(crate) fn heading(&mut self, row: usize, cols: Range<usize>, text: String, fg: Color, bg: Color, bold: bool) {
        if let Some(headings) = &mut self.headings {
            let cols = cols.start..cols.end.min(self.cols);
            if row < self.rows && !cols.is_empty() && !text.is_empty() {
                headings.push(Heading { row, cols, text, fg, bold });
            }
        } else {
            self.put(row, cols, &text, fg, bg, if bold { flags::BOLD } else { 0 });
        }
    }

    pub(crate) fn blank() -> Cell {
        Cell { c: ' ', extra: None, fg: Color::Foreground, bg: Color::Background, flags: 0, underline: None, link: None }
    }

    /// `text` in `row` from the first of `cols` on, kept within them; the column after it.
    pub(crate) fn put(&mut self, row: usize, cols: Range<usize>, text: &str, fg: Color, bg: Color, f: u16) -> usize {
        let (mut col, end) = (cols.start, cols.end);
        if row >= self.rows {
            return col;
        }
        let end = end.min(self.cols);
        for c in text.chars() {
            let w = c.width().unwrap_or(0);
            if w == 0 || col + w > end {
                continue;
            }
            let at = row * self.cols + col;
            self.cells[at] = Cell { c, extra: None, fg, bg, flags: f | if w == 2 { flags::WIDE } else { 0 }, underline: None, link: None };
            if w == 2 {
                self.cells[at + 1] = Cell { c: ' ', extra: None, fg, bg, flags: flags::WIDE_SPACER, underline: None, link: None };
            }
            col += w;
        }
        col
    }

    pub(crate) fn fill(&mut self, row: usize, cols: Range<usize>, bg: Color) {
        let (from, to) = (cols.start, cols.end);
        if row < self.rows {
            for c in &mut self.cells[row * self.cols + from.min(self.cols)..row * self.cols + to.min(self.cols)] {
                *c = Cell { bg, ..Self::blank() };
            }
        }
    }

    pub(crate) fn hit(&mut self, row: usize, cols: Range<usize>, what: H) {
        let (from, to) = (cols.start, cols.end);
        self.hits.push((row, from, to, what));
    }

    /// What a press on cell (row, col) does: the last hit put there.
    pub(crate) fn at(&self, row: usize, col: usize) -> Option<H> {
        self.hits.iter().rev().find(|(r, a, z, _)| *r == row && (*a..*z).contains(&col)).map(|h| h.3)
    }

    /// A button as a ribbon: the key on the accent, the words after, an arrow into the
    /// background; the column after it.
    pub(crate) fn ribbon(&mut self, row: usize, cols: Range<usize>, key: &str, words: &str, colour: Color, what: Option<H>) -> usize {
        let (col, end) = (cols.start, cols.end);
        let start = col;
        let col = self.put(row, col..end, &format!(" {key} "), Color::Background, colour, flags::BOLD);
        let col = self.put(row, col..end, &format!(" {words} "), Color::Foreground, SURFACE, 0);
        let col = self.put(row, col..end, &ARROW.to_string(), SURFACE, Color::Background, 0);
        if let Some(what) = what {
            self.hit(row, start..col, what);
        }
        col
    }
}

impl<H: Copy + PartialEq> Canvas<H> {
    /// The cells where a press does `what` lifted, a step while the pointer is over them and two
    /// while they are held: a ribbon's surface when they have one, else the background.
    pub(crate) fn lift(&mut self, what: H, pressed: bool) {
        let cells: Vec<usize> = (self.hits.iter())
            .filter(|h| h.3 == what)
            .flat_map(|&(row, from, to, _)| (from..to.min(self.cols)).map(move |col| (row, col)))
            .filter(|&(row, col)| row < self.rows && self.at(row, col) == Some(what))
            .map(|(row, col)| row * self.cols + col)
            .collect();
        let ribbon = cells.iter().any(|&i| self.cells[i].bg == SURFACE);
        let (from, to) = match (ribbon, pressed) {
            (true, false) => (SURFACE, RAISED),
            (true, true) => (SURFACE, PRESSED),
            (false, false) => (Color::Background, SURFACE),
            (false, true) => (Color::Background, RAISED),
        };
        for i in cells {
            let cell = &mut self.cells[i];
            if cell.bg == from {
                cell.bg = to;
            }
            if ribbon && cell.fg == from {
                cell.fg = to;
            }
        }
    }
}

/// How far PageUp and PageDown go in a list that shows `room` of its items: a screen of them,
/// the one at its edge kept in sight.
pub(crate) fn page_of(room: usize) -> usize {
    room.saturating_sub(1).max(1)
}

/// The row after `selected` (`down`) or before it in a list of `len` rows, going round from one
/// end to the other; `selected` past the end counts as the last.
pub(crate) fn step(selected: usize, len: usize, down: bool) -> usize {
    let at = selected.min(len.saturating_sub(1));
    match len {
        0 => 0,
        _ if down => (at + 1) % len,
        _ => (at + len - 1) % len,
    }
}

/// Where a list's choice goes on `sym`: Up and Down a row, round at the ends ([`step`]);
/// PageUp and PageDown `page` rows, stopping at the ends. None for another key.
pub(crate) fn moved(sym: Keysym, selected: usize, len: usize, page: usize) -> Option<usize> {
    let last = len.saturating_sub(1);
    let at = selected.min(last);
    Some(match sym {
        Keysym::Up => step(at, len, false),
        Keysym::Down => step(at, len, true),
        Keysym::Page_Up => at.saturating_sub(page),
        Keysym::Page_Down => (at + page).min(last),
        _ => return None,
    })
}

/// What a key did to a line being typed (a name, a value).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Edit {
    /// Enter: the line is to be taken.
    Commit,
    /// Esc: the line is to be dropped.
    Cancel,
    /// Backspace took a character off, or the key typed text.
    Changed,
    /// A key that does nothing to the line.
    Ignored,
}

/// `event` done to `text`, a line being typed: Backspace takes the last character off, a key
/// that types text adds it; Enter and Esc are the caller's to do.
pub(crate) fn edit_line(text: &mut String, event: &Key, m: &Modifiers) -> Edit {
    match event.keysym {
        Keysym::Return | Keysym::KP_Enter => Edit::Commit,
        Keysym::Escape => Edit::Cancel,
        Keysym::BackSpace => {
            text.pop();
            Edit::Changed
        }
        _ => match keys::line_text(event, m) {
            Some(typed) => {
                text.push_str(typed);
                Edit::Changed
            }
            None => Edit::Ignored,
        },
    }
}

#[cfg(test)]
#[test]
fn a_lifted_hit_covers_its_cells_and_a_ribbon_keeps_its_shape() {
    let mut c = Canvas::<u8>::new(20, 2);
    c.hit(0, 0..5, 1);
    c.hit(1, 0..5, 1);
    c.hit(0, 3..5, 2);
    c.lift(1, false);
    let bg = |c: &Canvas<u8>, row: usize| (0..20).map(|col| c.cells[row * 20 + col].bg).collect::<Vec<_>>();
    assert_eq!(bg(&c, 0)[..4], [SURFACE, SURFACE, SURFACE, Color::Background], "not where another hit is on top");
    assert_eq!(bg(&c, 1)[..6], [SURFACE, SURFACE, SURFACE, SURFACE, SURFACE, Color::Background]);

    let mut c = Canvas::<u8>::new(20, 1);
    let end = c.ribbon(0, 0..20, "a", "b", ACCENT, Some(1));
    c.lift(1, true);
    assert_eq!(c.cells[0].bg, ACCENT, "the key keeps its colour");
    assert_eq!(c.cells[4].bg, PRESSED);
    let arrow = &c.cells[end - 1];
    assert_eq!((arrow.fg, arrow.bg), (PRESSED, Color::Background), "the arrow keeps its point");
}

impl<H: Copy> Canvas<H> {
    /// The keys along a row from `col`: those a press does as ribbons (their words dropped when
    /// they do not all fit), then the others as plain words, each while it fits.
    pub(crate) fn keys(&mut self, row: usize, cols: Range<usize>, keys: &[(&str, &str, Option<H>)]) {
        let (mut col, end) = (cols.start, cols.end);
        let buttons: Vec<_> = keys.iter().filter_map(|&(k, w, what)| what.map(|what| (k, w, what))).collect();
        let full: usize = buttons.iter().map(|(k, w, _)| width(k) + width(w) + 5).sum();
        let fit = col + full <= end;
        for &(key, words, what) in &buttons {
            col = if fit { self.ribbon(row, col..end, key, words, DIM, Some(what)) } else { self.key_ribbon(row, col..end, key, Some(what)) };
        }
        for &(key, words, _) in keys.iter().filter(|k| k.2.is_none()) {
            let w = width(key) + 1 + width(words);
            if col + 2 + w > end {
                break;
            }
            let at = self.put(row, col + 2..end, key, DIM, Color::Background, flags::BOLD);
            col = self.put(row, at + 1..end, words, DIM, Color::Background, 0);
        }
    }
}

impl<H: Copy> Canvas<H> {
    /// A key alone as a ribbon, when the words do not fit.
    pub(crate) fn key_ribbon(&mut self, row: usize, cols: Range<usize>, key: &str, what: Option<H>) -> usize {
        let (col, end) = (cols.start, cols.end);
        let start = col;
        let col = self.put(row, col..end, &format!(" {key} "), Color::Background, DIM, flags::BOLD);
        let col = self.put(row, col..end, &ARROW.to_string(), DIM, Color::Background, 0);
        if let Some(what) = what {
            self.hit(row, start..col, what);
        }
        col
    }
}

#[cfg(test)]
#[test]
fn keys_a_press_does_are_ribbons_first_and_the_rest_plain_words_while_they_fit() {
    let keys = [("↑↓", "choose", None), ("Enter", "edit", Some(1)), ("Esc", "back", Some(2))];
    let mut c = Canvas::<u8>::new(60, 1);
    c.keys(0, 0..60, &keys);
    let row: String = c.cells.iter().map(|c| c.c).collect();
    assert!(row.starts_with(" Enter  edit ") && row.contains(" Esc  back "), "the last one's words too: {row:?}");
    assert!(row.trim_end().ends_with("↑↓ choose"), "{row:?}");
    assert_eq!(c.hits.iter().map(|h| h.3).collect::<Vec<_>>(), [1, 2], "only the buttons are pressed");
    let mut c = Canvas::<u8>::new(16, 1);
    c.keys(0, 0..16, &keys);
    let row: String = c.cells.iter().map(|c| c.c).collect();
    assert!(row.contains(" Enter ") && row.contains(" Esc ") && !row.contains("edit") && !row.contains("↑↓"), "{row:?}");
}

#[cfg(test)]
#[test]
fn a_path_is_cut_from_its_start_and_other_words_from_their_end() {
    assert_eq!(fit_end("~/git/subline-terminal", 12), "…ne-terminal");
    assert_eq!(width(&fit_end("~/git/subline-terminal", 12)), 12);
    assert_eq!(fit_end("short", 12), "short");
    assert_eq!(fit_title("me@host: /home/me/git/subline", 10), "…t/subline");
    assert_eq!(fit_title("vim notes.txt", 6), "vim n…");
}

#[cfg(test)]
#[test]
fn sgr_colours_and_bold_go_to_the_cells() {
    let mut c = Canvas::<()>::new(20, 3);
    let next = c.put_sgr(0, 1..20, "\x1b[1;38;5;4;48;2;1;2;3ma\x1b[0m b\n\x1b[91mc");
    assert_eq!(next, 2);
    let a = &c.cells[1];
    assert_eq!((a.c, a.fg, a.bg, a.flags & flags::BOLD), ('a', Color::Indexed(4), Color::Rgb(1, 2, 3), flags::BOLD));
    assert_eq!((c.cells[3].c, c.cells[3].fg, c.cells[3].bg), ('b', Color::Foreground, Color::Background));
    assert_eq!((c.cells[21].c, c.cells[21].fg), ('c', Color::Indexed(9)));
}

impl<H: Copy> Canvas<H> {
    /// Text with SGR escapes (colours, bold) from (row, col), kept before `end`; a newline goes
    /// on to the next row at `col`. The row after the last.
    pub(crate) fn put_sgr(&mut self, mut row: usize, cols: Range<usize>, text: &str) -> usize {
        let (col, end) = (cols.start, cols.end);
        let (mut fg, mut bg, mut f) = (Color::Foreground, Color::Background, 0);
        let mut at = col;
        let mut rest = text;
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix("\x1b[") {
                let stop = after.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(after.len());
                if after[stop..].starts_with('m') {
                    let codes: Vec<u32> = after[..stop].split(';').map(|c| c.parse().unwrap_or(0)).collect();
                    let mut i = 0;
                    while i < codes.len() {
                        match codes[i] {
                            0 => (fg, bg, f) = (Color::Foreground, Color::Background, 0),
                            1 => f |= flags::BOLD,
                            22 => f &= !flags::BOLD,
                            n @ 30..=37 => fg = Color::Indexed((n - 30) as u8),
                            39 => fg = Color::Foreground,
                            n @ 40..=47 => bg = Color::Indexed((n - 40) as u8),
                            49 => bg = Color::Background,
                            n @ 90..=97 => fg = Color::Indexed((n - 90 + 8) as u8),
                            n @ 100..=107 => bg = Color::Indexed((n - 100 + 8) as u8),
                            n @ (38 | 48) => {
                                let colour = match codes.get(i + 1) {
                                    Some(5) => codes.get(i + 2).map(|&c| (Color::Indexed(c as u8), 3)),
                                    Some(2) if i + 4 < codes.len() => Some((Color::Rgb(codes[i + 2] as u8, codes[i + 3] as u8, codes[i + 4] as u8), 5)),
                                    _ => None,
                                };
                                if let Some((colour, used)) = colour {
                                    if n == 38 {
                                        fg = colour
                                    } else {
                                        bg = colour
                                    }
                                    i += used - 1;
                                }
                            }
                            _ => {}
                        }
                        i += 1;
                    }
                }
                rest = &after[(stop + 1).min(after.len())..];
                continue;
            }
            let c = rest.chars().next().expect("not empty");
            rest = &rest[c.len_utf8()..];
            if c == '\n' {
                row += 1;
                at = col;
                continue;
            }
            at = self.put(row, at..end, &c.to_string(), fg, bg, f);
        }
        row + 1
    }
}

#[cfg(test)]
#[test]
fn text_wraps_at_spaces_and_a_word_longer_than_a_line_where_the_line_ends() {
    assert_eq!(wrap("one two three", 7), ["one two", "three"]);
    assert_eq!(wrap("a 가나다라마 b", 6), ["a", "가나다", "라마 b"]);
    assert_eq!(wrap("", 5), [""]);
}

#[cfg(test)]
#[test]
fn up_and_down_go_round_the_ends_and_a_page_stops_at_them() {
    let at = |sym, selected| (moved(sym, selected, 5, 3), moved(sym, selected, 0, 3));
    assert_eq!(at(Keysym::Up, 0), (Some(4), Some(0)), "Up from the first to the last");
    assert_eq!(at(Keysym::Down, 4), (Some(0), Some(0)), "Down from the last to the first");
    assert_eq!(at(Keysym::Down, 9), (Some(0), Some(0)), "past the end is the last");
    assert_eq!((at(Keysym::Up, 2).0, at(Keysym::Down, 2).0), (Some(1), Some(3)));
    assert_eq!((at(Keysym::Page_Up, 1).0, at(Keysym::Page_Down, 3).0), (Some(0), Some(4)), "a page stops");
    assert_eq!((at(Keysym::Page_Up, 4).0, at(Keysym::Page_Down, 0).0), (Some(1), Some(3)));
    assert_eq!(at(Keysym::Home, 2), (None, None), "not a key of the list's");
    assert_eq!((step(0, 5, false), step(4, 5, true), step(0, 0, true)), (4, 0, 0));
}

#[cfg(test)]
#[test]
fn a_line_takes_what_is_typed_and_backspace_and_leaves_enter_and_esc_to_the_caller() {
    let key = |keysym, utf8: &str| Key { keysym, utf8: (!utf8.is_empty()).then(|| utf8.to_owned()) };
    let none = Modifiers::default();
    let mut text = String::from("ab");
    assert_eq!(edit_line(&mut text, &key(Keysym::c, "c"), &none), Edit::Changed);
    assert_eq!(edit_line(&mut text, &key(Keysym::BackSpace, "\u{8}"), &none), Edit::Changed);
    assert_eq!(edit_line(&mut text, &key(Keysym::BackSpace, ""), &none), Edit::Changed);
    assert_eq!(text, "a");
    assert_eq!(edit_line(&mut text, &key(Keysym::c, "c"), &Modifiers { ctrl: true, ..none }), Edit::Ignored, "a shortcut");
    assert_eq!(edit_line(&mut text, &key(Keysym::Left, ""), &none), Edit::Ignored);
    assert_eq!(edit_line(&mut text, &key(Keysym::KP_Enter, "\r"), &none), Edit::Commit);
    assert_eq!(edit_line(&mut text, &key(Keysym::Escape, "\u{1b}"), &none), Edit::Cancel);
    assert_eq!(text, "a", "Enter and Esc leave the line as it is");
}
