//! A session's screen as a client is shown it: cells, the cursor, and what the program asked of
//! the terminal.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
    /// A cell in pixels, for programs that ask (TIOCGWINSZ).
    pub cell_width: u16,
    pub cell_height: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Screen {
    pub cols: u16,
    pub rows: u16,
    /// Row by row from the top.
    pub cells: Vec<Cell>,
    pub cursor: Cursor,
    pub modes: Modes,
    /// Lines up from the bottom this screen shows, and how many there are to scroll through.
    pub offset: usize,
    pub history: usize,
    /// Rows at the top that lie above the view: `rows` counts them, the cursor's row too.
    pub above: u16,
    /// The hyperlinks' targets the cells point into.
    pub links: Vec<String>,
    /// Lines new output moved this view up by since the last screen, to keep it still while it
    /// looks back.
    pub scrolled: usize,
    /// The pictures its cells show ([`IMAGE_CELL`]).
    pub images: Vec<ImageRef>,
}

/// A cell of a picture (the kitty graphics protocol's Unicode placeholder): its `fg` is the
/// picture's id (`Indexed(n)` is n, `Rgb(r, g, b)` is r·65536 + g·256 + b), and its `extra` has
/// combining marks ([`crate::image`]): the first the row of the picture's grid this
/// cell shows, the second the column, a third the id's highest byte. A cell without them goes on
/// from the cell to its left, as kitty has it: the same row, the next column.
pub const IMAGE_CELL: char = '\u{10EEEE}';

/// A picture the session has: `version` goes up when the same id is given other pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageRef {
    pub id: u32,
    pub version: u32,
    /// Pixels.
    pub width: u32,
    pub height: u32,
    /// The cells it was last put over, which its cells' marks count in; 0 when it was not put
    /// by the terminal (a program wrote the cells itself): then the most the marks tell.
    pub cols: u16,
    pub rows: u16,
}

impl Screen {
    /// Each row's text as it is in its cells, and whether its line goes on in the next row.
    fn row_texts(&self) -> impl Iterator<Item = (String, bool)> + '_ {
        self.cells[self.above as usize * self.cols as usize..].chunks(self.cols.max(1) as usize).map(|row| {
            let mut s = String::new();
            for c in row.iter().filter(|c| c.flags & flags::WIDE_SPACER == 0) {
                s.push(c.c);
                s.extend(c.extra.as_deref());
            }
            (s, row.last().is_some_and(|c| c.flags & flags::WRAPPED != 0))
        })
    }

    /// The text, row by row with trailing blanks cut.
    pub fn text(&self) -> Vec<String> {
        self.row_texts().map(|(s, _)| s.trim_end().to_owned()).collect()
    }

    /// The text, line by line with trailing blanks cut: the rows the terminal wrapped a line
    /// into are one line again. The first line begins at the first row, also when its line
    /// began on a row above the screen.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        let mut line = String::new();
        for (s, goes_on) in self.row_texts() {
            line.push_str(&s);
            if !goes_on {
                lines.push(std::mem::take(&mut line).trim_end().to_owned());
            }
        }
        if !line.is_empty() {
            lines.push(line.trim_end().to_owned());
        }
        lines
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rows {
    pub rows: Vec<(u16, Vec<Cell>)>,
    pub cursor: Cursor,
    pub modes: Modes,
    pub offset: usize,
    pub history: usize,
    pub scrolled: usize,
}

impl Screen {
    /// What changed from `self` to `new`, when only rows did (the size, the rows above and the
    /// links the same); None when the whole screen must go.
    pub fn rows_to(&self, new: &Screen) -> Option<Rows> {
        if (self.cols, self.rows, self.above) != (new.cols, new.rows, new.above)
            || self.links != new.links
            || self.images != new.images
            || self.cells.len() != new.cells.len()
        {
            return None;
        }
        let cols = self.cols.max(1) as usize;
        let rows =
            self.cells.chunks(cols).zip(new.cells.chunks(cols)).enumerate().filter(|(_, (a, b))| a != b).map(|(i, (_, b))| (i as u16, b.to_vec())).collect();
        Some(Rows { rows, cursor: new.cursor, modes: new.modes, offset: new.offset, history: new.history, scrolled: new.scrolled })
    }

    /// The rows sent again, on this screen; false when they do not fit it.
    pub fn apply(&mut self, rows: Rows) -> bool {
        let cols = self.cols.max(1) as usize;
        if rows.rows.iter().any(|(i, cells)| cells.len() != cols || (*i as usize + 1) * cols > self.cells.len()) {
            return false;
        }
        for (i, cells) in rows.rows {
            let at = i as usize * cols;
            self.cells[at..at + cols].clone_from_slice(&cells);
        }
        (self.cursor, self.modes, self.offset, self.history, self.scrolled) = (rows.cursor, rows.modes, rows.offset, rows.history, rows.scrolled);
        true
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    pub c: char,
    /// Combining marks after `c`.
    pub extra: Option<String>,
    pub fg: Color,
    pub bg: Color,
    pub flags: u16,
    /// The underline's own colour (SGR 58), else the text's.
    pub underline: Option<Color>,
    /// The hyperlink (OSC 8) it is part of, an index into the screen's `links`.
    pub link: Option<u16>,
}

pub mod flags {
    pub const BOLD: u16 = 1;
    pub const ITALIC: u16 = 1 << 1;
    pub const UNDERLINE: u16 = 1 << 2;
    pub const INVERSE: u16 = 1 << 3;
    pub const DIM: u16 = 1 << 4;
    pub const HIDDEN: u16 = 1 << 5;
    pub const STRIKEOUT: u16 = 1 << 6;
    /// The left half of a double-width character; the next cell is its spacer.
    pub const WIDE: u16 = 1 << 7;
    pub const WIDE_SPACER: u16 = 1 << 8;
    pub const DOUBLE_UNDERLINE: u16 = 1 << 9;
    pub const UNDERCURL: u16 = 1 << 10;
    /// The line goes on in the next row: it was wrapped, not ended.
    pub const WRAPPED: u16 = 1 << 11;
    pub const DOTTED_UNDERLINE: u16 = 1 << 12;
    pub const DASHED_UNDERLINE: u16 = 1 << 13;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Color {
    /// The default foreground or background.
    Foreground,
    Background,
    /// 0–255: the 16 named colours, the cube and the greys.
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cursor {
    pub col: u16,
    pub row: u16,
    pub shape: CursorShape,
    pub visible: bool,
    pub blinking: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CursorShape {
    Block,
    Underline,
    Beam,
    /// The program chose none: the window draws the one its settings name, and blinks it when
    /// they say so.
    Default,
}

/// What the program asked of the terminal that changes how keys are sent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Modes {
    pub app_cursor: bool,
    pub app_keypad: bool,
    pub bracketed_paste: bool,
    pub alt_screen: bool,
    /// The program wants clicks (and maybe motion) as escape sequences.
    pub mouse: bool,
    pub mouse_motion: bool,
    pub sgr_mouse: bool,
    /// The kitty keyboard protocol's flags the program turned on (`kitty::*`).
    pub kitty: u8,
    /// Motion with a button held is wanted (1002); `mouse_motion` is any motion (1003).
    pub mouse_drag: bool,
    /// The mouse's place is wanted in pixels (1016), in the SGR form.
    pub sgr_pixels: bool,
}

/// The kitty keyboard protocol's progressive enhancements.
pub mod kitty {
    pub const DISAMBIGUATE: u8 = 1;
    pub const EVENT_TYPES: u8 = 2;
    pub const ALTERNATE_KEYS: u8 = 4;
    pub const ALL_AS_ESCAPES: u8 = 8;
    pub const ASSOCIATED_TEXT: u8 = 16;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(text: &[&str]) -> Screen {
        let cols = text[0].chars().count() as u16;
        let cells = text
            .iter()
            .flat_map(|row| row.chars().map(|c| Cell { c, extra: None, fg: Color::Foreground, bg: Color::Background, flags: 0, underline: None, link: None }))
            .collect();
        let cursor = Cursor { col: 0, row: 0, shape: CursorShape::Block, visible: true, blinking: false };
        Screen {
            cols,
            rows: text.len() as u16,
            cells,
            cursor,
            modes: Modes::default(),
            offset: 0,
            history: 0,
            above: 0,
            links: vec![],
            scrolled: 0,
            images: vec![],
        }
    }

    #[test]
    fn the_rows_a_line_was_wrapped_into_are_one_line_and_a_row_filled_to_its_end_is_its_own() {
        let mut s = screen(&["result: a", "b c      ", "full row.", "next     ", "         "]);
        s.cells[8].flags |= flags::WRAPPED;
        assert_eq!(s.text(), ["result: a", "b c", "full row.", "next", ""]);
        assert_eq!(s.lines(), ["result: ab c", "full row.", "next", ""], "the blank a row ends with at the wrap is the line's");
        s.cells[5 * 9 - 1].flags |= flags::WRAPPED;
        assert_eq!(s.lines().len(), 4, "a line that goes on under the last row ends there");
    }

    #[test]
    fn only_the_rows_that_changed_go_and_make_the_same_screen() {
        let a = screen(&["abc", "def", "ghi"]);
        let mut b = screen(&["abc", "dXf", "ghi"]);
        b.cursor.col = 2;
        let rows = a.rows_to(&b).unwrap();
        assert_eq!(rows.rows.len(), 1);
        assert_eq!(rows.rows[0].0, 1);
        let mut c = a.clone();
        assert!(c.apply(rows));
        assert_eq!(c, b);
        assert!(a.rows_to(&screen(&["abcd", "efgh", "ijkl"])).is_none(), "another size goes whole");
    }
}
