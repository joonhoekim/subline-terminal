//! A selection of cells on the screen shown, from where it began to where it is now, by
//! characters, words or lines; and its text, wrapped lines joined.

use subline_terminal_proto::{Screen, flags};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unit {
    Char,
    Word,
    Line,
}

/// A cell, as (row, col).
pub(crate) type Point = (usize, usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Selection {
    pub(crate) anchor: Point,
    pub(crate) head: Point,
    pub(crate) unit: Unit,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || "_-./~:@%+#?&=".contains(c)
}

impl Selection {
    pub(crate) fn new(at: Point, unit: Unit) -> Self {
        Self { anchor: at, head: at, unit }
    }

    /// From and to, inclusive, in reading order and widened to the unit.
    pub(crate) fn span(&self, screen: &Screen) -> (Point, Point) {
        let (mut a, mut b) = if self.anchor <= self.head { (self.anchor, self.head) } else { (self.head, self.anchor) };
        let cols = screen.cols as usize;
        let at = |(r, c): Point| screen.cells.get(r * cols + c).map_or(' ', |cell| cell.c);
        match self.unit {
            Unit::Char => {}
            Unit::Word => {
                if is_word(at(a)) {
                    while a.1 > 0 && is_word(at((a.0, a.1 - 1))) {
                        a.1 -= 1;
                    }
                }
                if is_word(at(b)) {
                    while b.1 + 1 < cols && is_word(at((b.0, b.1 + 1))) {
                        b.1 += 1;
                    }
                }
            }
            Unit::Line => {
                a.1 = 0;
                b.1 = cols.saturating_sub(1);
            }
        }
        (a, b)
    }

    pub(crate) fn text(&self, screen: &Screen) -> String {
        let (a, b) = self.span(screen);
        let cols = screen.cols as usize;
        let mut out = String::new();
        for row in a.0..=b.0 {
            let from = if row == a.0 { a.1 } else { 0 };
            let to = if row == b.0 { b.1 } else { cols.saturating_sub(1) };
            let cells = &screen.cells[row * cols..(row + 1) * cols];
            let mut line: String = cells[from..=to.min(cols - 1)]
                .iter()
                .filter(|c| c.flags & flags::WIDE_SPACER == 0)
                .flat_map(|c| {
                    let picture = crate::picture::is_picture(c);
                    std::iter::once(if picture { ' ' } else { c.c }).chain(c.extra.iter().filter(move |_| !picture).flat_map(|e| e.chars()))
                })
                .collect();
            let wrapped = cells.last().is_some_and(|c| c.flags & flags::WRAPPED != 0) && to == cols - 1;
            if !wrapped {
                line.truncate(line.trim_end().len());
            }
            out.push_str(&line);
            if row != b.0 && !wrapped {
                out.push('\n');
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use subline_terminal_proto::{Cell, Color, Cursor, CursorShape, Modes};

    fn screen(rows: &[&str], wrapped: &[usize]) -> Screen {
        let cols = 12;
        let mut cells = Vec::new();
        for (r, text) in rows.iter().enumerate() {
            let mut row: Vec<Cell> = text
                .chars()
                .chain(std::iter::repeat(' '))
                .take(cols)
                .map(|c| Cell { c, extra: None, fg: Color::Foreground, bg: Color::Background, flags: 0, underline: None, link: None })
                .collect();
            if wrapped.contains(&r) {
                row[cols - 1].flags |= flags::WRAPPED;
            }
            cells.extend(row);
        }
        Screen {
            cols: cols as u16,
            rows: rows.len() as u16,
            cells,
            cursor: Cursor { col: 0, row: 0, shape: CursorShape::Block, visible: false, blinking: false },
            modes: Modes::default(),
            offset: 0,
            history: 0,
            above: 0,
            links: Vec::new(),
            scrolled: 0,
            images: vec![],
        }
    }

    #[test]
    fn characters_words_and_lines() {
        let s = screen(&["ls -la /tmp", "two words"], &[]);
        let mut sel = Selection::new((0, 3), Unit::Char);
        sel.head = (1, 2);
        assert_eq!(sel.text(&s), "-la /tmp\ntwo");
        assert_eq!(Selection::new((0, 5), Unit::Word).text(&s), "-la");
        assert_eq!(Selection::new((0, 8), Unit::Word).text(&s), "/tmp");
        assert_eq!(Selection::new((1, 1), Unit::Line).text(&s), "two words");
        let mut back = Selection::new((1, 2), Unit::Char);
        back.head = (0, 3);
        assert_eq!(back.text(&s), sel.text(&s), "dragged backwards");
    }

    #[test]
    fn wrapped_lines_are_joined() {
        let s = screen(&["0123456789AB", "abc"], &[0]);
        let mut sel = Selection::new((0, 0), Unit::Char);
        sel.head = (1, 11);
        assert_eq!(sel.text(&s), "0123456789ABabc");
    }

    #[test]
    fn a_pictures_cells_are_copied_as_blanks() {
        let mut s = screen(&["    ok", ""], &[]);
        for (i, cell) in crate::picture::tests::placed(1, 3, 2, 12).into_iter().enumerate().filter(|(_, c)| crate::picture::is_picture(c)) {
            s.cells[i] = cell;
        }
        let mut sel = Selection::new((0, 0), Unit::Char);
        sel.head = (1, 11);
        assert_eq!(sel.text(&s), "    ok\n");
    }
}
