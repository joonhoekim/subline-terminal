//! Drawing in cells for the terminal's own screens (the session list, the settings): text,
//! fills, framed ribbons, and where a press lands; and a fuzzy match for their searches.

use subline_terminal_proto::{Cell, Color, flags};
use unicode_width::UnicodeWidthChar;

pub const ACCENT: Color = Color::Indexed(12);
pub const DIM: Color = Color::Indexed(8);
pub const SURFACE: Color = Color::Indexed(0);
pub const GREEN: Color = Color::Indexed(10);
pub const YELLOW: Color = Color::Indexed(11);
pub const RED: Color = Color::Indexed(9);
/// Powerline's right-pointing solid triangle, drawn by the terminal itself.
pub const ARROW: char = '\u{e0b0}';


pub fn width(text: &str) -> usize {
    text.chars().map(|c| c.width().unwrap_or(0)).sum()
}

/// `text` cut to `w` cells, with an ellipsis when it was longer.
pub fn fit(text: &str, w: usize) -> String {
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


/// `query` (small letters) found in `text` in order, maybe apart: a score, higher for letters
/// together and at a word's start, and which characters of `text` they are.
pub fn fuzzy(query: &[char], text: &str) -> Option<(i32, Vec<usize>)> {
    if query.is_empty() {
        return Some((0, Vec::new()));
    }
    let chars: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();
    let (mut at, mut score, mut last, mut found) = (0, 0, None::<usize>, Vec::new());
    for &q in query {
        let i = (at..chars.len()).find(|&i| chars[i] == q)?;
        score += 1;
        if last.is_some_and(|l| l + 1 == i) {
            score += 5;
        }
        if i == 0 || !chars[i - 1].is_alphanumeric() {
            score += 3;
        }
        found.push(i);
        last = Some(i);
        at = i + 1;
    }
    Some((score - (found[0] as i32).min(10), found))
}


/// Cells being drawn, and what pressing each does.
pub struct Canvas<H> {
    pub cols: usize,
    pub rows: usize,
    pub cells: Vec<Cell>,
    pub hits: Vec<(usize, usize, usize, H)>,
}

impl<H: Copy> Canvas<H> {
    pub fn new(cols: usize, rows: usize) -> Self {
        Self { cols, rows, cells: vec![Self::blank(); cols * rows], hits: Vec::new() }
    }

    pub fn blank() -> Cell {
        Cell { c: ' ', extra: None, fg: Color::Foreground, bg: Color::Background, flags: 0, underline: None, link: None }
    }

    /// `text` from (row, col) on, kept before `end`; the column after it.
    pub fn put(&mut self, row: usize, mut col: usize, end: usize, text: &str, fg: Color, bg: Color, f: u16) -> usize {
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

    pub fn fill(&mut self, row: usize, from: usize, to: usize, bg: Color) {
        if row < self.rows {
            for c in &mut self.cells[row * self.cols + from.min(self.cols)..row * self.cols + to.min(self.cols)] {
                *c = Cell { bg, ..Self::blank() };
            }
        }
    }

    pub fn hit(&mut self, row: usize, from: usize, to: usize, what: H) {
        self.hits.push((row, from, to, what));
    }

    /// A button as a ribbon: the key on the accent, the words after, an arrow into the
    /// background; the column after it.
    pub fn ribbon(&mut self, row: usize, col: usize, end: usize, key: &str, words: &str, colour: Color, what: Option<H>) -> usize {
        let start = col;
        let col = self.put(row, col, end, &format!(" {key} "), Color::Background, colour, flags::BOLD);
        let col = self.put(row, col, end, &format!(" {words} "), Color::Foreground, SURFACE, 0);
        let col = self.put(row, col, end, &ARROW.to_string(), SURFACE, Color::Background, 0);
        if let Some(what) = what {
            self.hit(row, start, col, what);
        }
        col
    }
}

impl<H: Copy> Canvas<H> {
    /// A key alone as a ribbon, when the words do not fit.
    pub fn key_ribbon(&mut self, row: usize, col: usize, end: usize, key: &str, what: Option<H>) -> usize {
        let start = col;
        let col = self.put(row, col, end, &format!(" {key} "), Color::Background, DIM, flags::BOLD);
        let col = self.put(row, col, end, &ARROW.to_string(), DIM, Color::Background, 0);
        if let Some(what) = what {
            self.hit(row, start, col, what);
        }
        col
    }
}

