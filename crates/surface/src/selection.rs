//! A selection of cells on the screen shown, from where it began to where it is now, by
//! characters, words or lines; and its text, wrapped lines joined.

use subline_terminal_proto::{Screen, flags};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Char,
    Word,
    Line,
}

/// A cell, as (row, col).
pub type Point = (usize, usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Point,
    pub head: Point,
    pub unit: Unit,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || "_-./~:@%+#?&=".contains(c)
}

/// Consecutive presses in the same cell widen the selection, then start again.
#[derive(Default)]
pub struct Clicks(Option<(std::time::Instant, Point, u8)>);

impl Clicks {
    /// Starts a selection in the unit of this press.
    pub fn begin(&mut self, cell: Point, now: std::time::Instant) -> Selection {
        Selection::new(cell, self.press(cell, now))
    }

    pub fn press(&mut self, cell: Point, now: std::time::Instant) -> Unit {
        let count = match self.0 {
            Some((t, was, n)) if was == cell && now.duration_since(t).as_millis() < 400 => n % 3 + 1,
            _ => 1,
        };
        self.0 = Some((now, cell, count));
        [Unit::Char, Unit::Word, Unit::Line][count as usize - 1]
    }
}

impl Selection {
    /// Releasing a single click without dragging leaves no selection.
    pub fn is_click(&self) -> bool {
        self.unit == Unit::Char && self.anchor == self.head
    }

    pub fn new(at: Point, unit: Unit) -> Self {
        Self { anchor: at, head: at, unit }
    }

    /// Moves the head to the cell and reports whether it moved.
    pub fn extend(&mut self, cell: Point) -> bool {
        if self.head == cell {
            return false;
        }
        self.head = cell;
        true
    }

    /// Ends the gesture and reports whether a plain click cleared the selection.
    pub fn finish(selection: &mut Option<Self>) -> bool {
        selection.take_if(|s| s.is_click()).is_some()
    }

    /// From and to, inclusive, in reading order and widened to the unit.
    pub fn span(&self, screen: &Screen) -> (Point, Point) {
        let (mut a, mut b) = if self.anchor <= self.head { (self.anchor, self.head) } else { (self.head, self.anchor) };
        let cols = screen.cols as usize;
        let at = |(r, c): Point| {
            if r < screen.rows as usize && c < cols { screen.cells.get(r * cols + c).map_or(' ', |cell| cell.c) } else { ' ' }
        };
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

    /// Copies only cells still on the screen when its dimensions change during a selection.
    pub fn text(&self, screen: &Screen) -> String {
        let cols = screen.cols as usize;
        if cols == 0 {
            return String::new();
        }
        let (a, b) = self.span(screen);
        let rows = screen.cells.chunks(cols).take(screen.rows as usize);
        let end = b.0.min(rows.len().saturating_sub(1));
        let mut out = String::new();
        for (row, cells) in rows.enumerate().take(end + 1).skip(a.0) {
            let from = if row == a.0 { a.1 } else { 0 };
            let to = if row == b.0 { b.1.min(cells.len() - 1) } else { cells.len() - 1 };
            if from > to {
                continue;
            }
            let mut line: String = cells[from..=to]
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
            if row != end && !wrapped {
                out.push('\n');
            }
        }
        out
    }
}

/// A tab stop is every so many columns.
const TAB: usize = 8;

/// `text`, copied from the screen, without the indentation all its lines share: what they are
/// indented by beyond it is kept, and blank lines do not count. The first line may begin
/// further on in its row: `start` is the column it begins at when only blanks are before it,
/// none when words are, and then it stays as it is and does not count either.
///
/// A tab on the screen is a cell with a tab and blanks up to its stop, so indentation is
/// counted in columns. Tabs left over stay tabs when the lines move by whole stops, and are
/// blanks otherwise.
pub fn without_indent(text: &str, start: Option<usize>) -> String {
    let lines: Vec<(Option<usize>, &str)> = text.split('\n').enumerate().map(|(i, line)| (if i == 0 { start } else { Some(0) }, line)).collect();
    let blanks = |line: &str| line.bytes().take_while(|b| matches!(b, b' ' | b'\t')).count();
    let shared = lines.iter().filter(|(_, line)| !line.trim().is_empty()).filter_map(|(from, line)| from.map(|from| from + blanks(line))).min().unwrap_or(0);
    if shared == 0 {
        return text.into();
    }
    let mut out = String::new();
    for (i, (from, line)) in lines.into_iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let Some(from) = from else {
            out.push_str(line);
            continue;
        };
        let (indent, words) = line.split_at(blanks(line));
        // The column up to which a tab taken over stands for the blanks after it.
        let mut covered = shared;
        for (col, c) in (from..).zip(indent.chars()) {
            if col < covered {
                continue;
            }
            let stop = (col / TAB + 1) * TAB;
            if c == '\t' && shared.is_multiple_of(TAB) && from + indent.len() >= stop {
                out.push('\t');
                covered = stop;
            } else {
                out.push(' ');
            }
        }
        out.push_str(words);
    }
    out
}

impl Selection {
    /// The text as `text` gives it, without the indentation its lines share.
    pub fn text_without_indent(&self, screen: &Screen) -> String {
        let cols = screen.cols as usize;
        let (row, col) = self.span(screen).0;
        let cells = |row: usize| screen.cells.chunks(cols.max(1)).nth(row).unwrap_or_default();
        let goes_on = row > 0 && cells(row - 1).last().is_some_and(|c| c.flags & flags::WRAPPED != 0);
        let blank = cells(row).iter().take(col).all(|c| matches!(c.c, ' ' | '\t' | '\0'));
        without_indent(&self.text(screen), (blank && !goes_on).then_some(col))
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
    fn the_indentation_lines_share_is_dropped_and_what_is_beyond_it_kept() {
        assert_eq!(without_indent("  if a {\n    b\n\n  }\n", Some(0)), "if a {\n  b\n\n}\n", "blank lines do not count");
        assert_eq!(without_indent("a\n  b", Some(0)), "a\n  b", "one without any leaves all as they are");
        assert_eq!(without_indent("    한글\n      b", Some(0)), "한글\n  b");
        assert_eq!(without_indent("   \n  ", Some(0)), "   \n  ", "nothing but blanks");
    }

    #[test]
    fn a_first_line_begun_further_on_counts_by_its_column_or_not_at_all() {
        assert_eq!(without_indent("  one\n    two\n      three", Some(2)), "one\ntwo\n  three", "begun inside its indentation");
        assert_eq!(without_indent("one\n  two", Some(4)), "one\ntwo", "what was not selected is not made up");
        assert_eq!(without_indent("one\n    two\n      three", None), "one\ntwo\n  three", "begun after words");
    }

    #[test]
    fn tabs_count_as_the_columns_they_take() {
        let tab = "\t       ";
        assert_eq!(without_indent(&format!("{tab}a\n{tab}{tab}b"), Some(0)), "a\n\tb", "whole stops: tabs stay tabs");
        assert_eq!(without_indent(&format!("{tab}a\n        b"), Some(0)), "a\nb", "a tab and eight blanks are the same");
        assert_eq!(without_indent(&format!("    a\n{tab}b"), Some(0)), "a\n    b", "part of a tab is blanks");
        assert_eq!(without_indent(&format!("{tab}  \t     a\n{tab}b"), Some(0)), "  \ta\nb", "a tab after blanks goes to the same stop");
    }

    #[test]
    fn a_selection_knows_what_is_before_its_first_line() {
        let s = screen(&["  fn a() {", "    b", "  }"], &[]);
        let from = |at| Selection { anchor: at, head: (2, 11), unit: Unit::Char }.text_without_indent(&s);
        assert_eq!(from((0, 0)), "fn a() {\n  b\n}");
        assert_eq!(from((0, 1)), "fn a() {\n  b\n}", "begun inside the indentation");
        assert_eq!(from((0, 5)), "a() {\n  b\n}", "begun in the middle of the line");
        // The second row carries on the first: it has no indentation of its own.
        let s = screen(&["one two thre", "  e four", "    b"], &[0]);
        assert_eq!(Selection { anchor: (1, 0), head: (2, 11), unit: Unit::Char }.text_without_indent(&s), "  e four\nb");
    }

    #[test]
    fn multiple_clicks_require_the_same_cell_within_the_interval() {
        let mut clicks = Clicks::default();
        let at = std::time::Instant::now();
        for unit in [Unit::Char, Unit::Word, Unit::Line, Unit::Char] {
            assert_eq!(clicks.press((0, 1), at), unit);
        }
        assert_eq!(clicks.press((1, 1), at), Unit::Char);
        assert_eq!(clicks.press((1, 1), at + std::time::Duration::from_millis(400)), Unit::Char);
    }

    #[test]
    fn release_clears_only_a_plain_click() {
        let mut clicks = Clicks::default();
        let now = std::time::Instant::now();
        for unit in [Unit::Char, Unit::Word, Unit::Line] {
            let mut selection = Some(clicks.begin((1, 2), now));
            let expected = Selection::new((1, 2), unit);
            assert_eq!(selection, Some(expected));
            assert_eq!(Selection::finish(&mut selection), unit == Unit::Char);
            assert_eq!(selection, (unit != Unit::Char).then_some(expected));
        }
        assert!(!Selection::finish(&mut None));
    }

    #[test]
    fn dragging_moves_only_the_head_and_keeps_the_selection_on_release() {
        let mut sel = Clicks::default().begin((2, 3), std::time::Instant::now());
        assert!(sel.extend((0, 1)));
        assert!(!sel.extend((0, 1)));
        let mut selection = Some(sel);
        assert!(!Selection::finish(&mut selection));
        assert_eq!(selection, Some(Selection { anchor: (2, 3), head: (0, 1), unit: Unit::Char }));
    }

    #[test]
    fn copying_after_a_resize_reads_only_the_remaining_cells() {
        let mut s = screen(&["first", "second"], &[]);
        let mut sel = Selection::new((usize::MAX, usize::MAX), Unit::Word);
        sel.extend((0, 12));
        assert_eq!(sel.text(&s), "second");
        s.cells.truncate(15);
        assert_eq!(sel.text(&s), "sec");
        s.rows = 1;
        assert_eq!(sel.text(&s), "");
        s.cols = 0;
        assert_eq!(sel.text(&s), "");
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
        for cell in &mut s.cells[..3] {
            cell.c = subline_terminal_proto::IMAGE_CELL;
            cell.extra = Some("\u{305}".into());
        }
        let mut sel = Selection::new((0, 0), Unit::Char);
        sel.head = (1, 11);
        assert_eq!(sel.text(&s), "    ok\n");
    }
}
