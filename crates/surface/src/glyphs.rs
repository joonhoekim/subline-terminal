//! Text supplied to a shaper for one terminal cell. Joining never changes the grid.

use std::collections::HashMap;
use subline_terminal_proto::{Cell, Screen, flags};

/// Most cells stand alone. Only joined cells need entries, with the whole string
/// at the head and an empty string marking each subsequent component.
pub struct Glyphs<'a> {
    cells: &'a [Cell],
    joined: HashMap<usize, String>,
}

impl<'a> Glyphs<'a> {
    pub fn new(screen: &'a Screen) -> Self {
        Self::from_cells(&screen.cells, screen.cols.max(1) as usize)
    }

    fn from_cells(cells: &'a [Cell], cols: usize) -> Self {
        let mut joined = HashMap::new();
        for (row, line) in cells.chunks(cols).enumerate() {
            let mut chars = line.iter().enumerate().filter(|(_, c)| c.flags & flags::WIDE_SPACER == 0).peekable();
            let flag = |cell: &Cell| ('\u{1f1e6}'..='\u{1f1ff}').contains(&cell.c) && cell.extra.is_none();
            while let Some((first, head)) = chars.next() {
                let mut previous = head;
                let mut text = None;
                while let Some(&(col, cell)) = chars.peek() {
                    let join = if flag(head) {
                        text.is_none() && flag(cell)
                    } else {
                        ('\u{1f3fb}'..='\u{1f3ff}').contains(&cell.c) || (cell.c != ' ' && previous.extra.as_deref().is_some_and(|e| e.ends_with('\u{200d}')))
                    };
                    if !join {
                        break;
                    }
                    append(text.get_or_insert_with(|| text_of(head)), cell);
                    joined.insert(row * cols + col, String::new());
                    previous = cell;
                    chars.next();
                }
                if let Some(text) = text {
                    joined.insert(row * cols + first, text);
                }
            }
        }
        Self { cells, joined }
    }

    /// A continuation has no glyph of its own. Hosts still draw its background.
    pub fn text(&self, index: usize) -> Option<String> {
        let cell = self.cells.get(index)?;
        if cell.flags & flags::WIDE_SPACER != 0 {
            return None;
        }
        match self.joined.get(&index) {
            Some(text) => (!text.is_empty()).then(|| text.clone()),
            None => Some(text_of(cell)),
        }
    }
}

fn append(text: &mut String, cell: &Cell) {
    text.push(cell.c);
    text.extend(cell.extra.as_deref());
}

fn text_of(cell: &Cell) -> String {
    let mut text = String::new();
    append(&mut text, cell);
    text
}

#[test]
fn a_flags_two_cells_and_emoji_joined_by_zwj_are_one_glyphs_text() {
    let cell = |c: char, extra: Option<&str>, flags: u16| Cell {
        c,
        extra: extra.map(str::to_owned),
        flags,
        fg: subline_terminal_proto::Color::Foreground,
        bg: subline_terminal_proto::Color::Background,
        underline: None,
        link: None,
    };
    let wide = |c: char, extra: Option<&str>| [cell(c, extra, flags::WIDE), cell(' ', None, flags::WIDE_SPACER)];
    let zwj = Some("\u{200d}");
    let mut cells: Vec<Cell> = [wide('🇰', None), wide('🇷', None), wide('🇯', None)].concat();
    cells.extend([cell('a', None, 0), cell(' ', None, 0), cell(' ', None, 0), cell('🇵', None, 0)]);
    cells.extend([wide('👩', None), wide('\u{1f3fd}', zwj), wide('🚀', None), wide('👨', zwj), wide('👧', None)].concat());
    let glyphs = Glyphs::from_cells(&cells, 10);
    assert_eq!(glyphs.text(0).as_deref(), Some("🇰🇷"));
    assert_eq!(glyphs.text(2), None);
    assert_eq!(glyphs.text(4).as_deref(), Some("🇯"));
    assert_eq!(glyphs.text(9).as_deref(), Some("🇵"));
    assert_eq!(glyphs.text(10).as_deref(), Some("👩🏽‍🚀"));
    assert_eq!((glyphs.text(12), glyphs.text(14)), (None, None));
    assert_eq!(glyphs.text(16).as_deref(), Some("👨‍👧"));
    assert_eq!(glyphs.text(17), None);
    assert_eq!(glyphs.text(18), None);
}
