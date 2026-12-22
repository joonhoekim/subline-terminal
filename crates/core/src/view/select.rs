//! Selecting with the keys: a cursor of the terminal's own moves over the screen and the
//! history, as vi moves, and what lies between it and where selecting began is copied.

use super::*;

/// A place in the session's text: the row, counted up from the bottom of its screen, and the
/// column.
type Mark = (usize, usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Span {
    Chars,
    Lines,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Select {
    pub(super) cursor: Mark,
    /// Where selecting began, and whether by characters or whole lines.
    pub(super) anchor: Option<(Mark, Span)>,
}

/// What is copied once the rows asked for come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Cut {
    /// The columns the first and the last row are cut at, none for whole lines.
    columns: Option<(usize, usize)>,
    /// Without the indentation the lines share.
    unindented: bool,
    /// The row above was asked for too: whether its line goes on in the first row.
    above: bool,
    /// For a session instead of the clipboard.
    sent: bool,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `text` from column `from` on, or up to and with column `to`, counting a wide character two.
fn columns(text: &str, from: usize, to: Option<usize>) -> String {
    let mut col = 0usize;
    let mut out = String::new();
    for c in text.chars() {
        let width = unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
        let at = if width == 0 { col.saturating_sub(1) } else { col };
        if at >= from && to.is_none_or(|to| at <= to) {
            out.push(c);
        }
        col += width;
    }
    out
}

/// The rows the daemon sent as the text selected: cut at the columns, lines the terminal wrapped
/// joined again, what is blank at a line's end left out.
fn selected_text(rows: &[(String, bool)], cut: Cut) -> String {
    if cut.unindented {
        let (above, rows) = rows.split_at(usize::from(cut.above && rows.len() > 1));
        let start = cut.columns.map_or(0, |(from, _)| from);
        let before = rows.first().zip(start.checked_sub(1)).map(|((row, _), last)| columns(row, 0, Some(last))).unwrap_or_default();
        let begins = before.trim().is_empty() && !above.first().is_some_and(|(_, goes_on)| *goes_on);
        return selection::without_indent(&selected_text(rows, Cut { unindented: false, ..cut }), begins.then_some(start));
    }
    let mut out = String::new();
    for (i, (text, goes_on)) in rows.iter().enumerate() {
        let (first, last) = (i == 0, i + 1 == rows.len());
        let line = match cut.columns {
            Some((from, to)) => columns(text, if first { from } else { 0 }, last.then_some(to)),
            None => text.clone(),
        };
        if *goes_on && !last {
            out.push_str(&line);
        } else {
            out.push_str(line.trim_end());
            if !last || cut.columns.is_none() {
                out.push('\n');
            }
        }
    }
    out
}

impl View {
    /// Selecting with the keys begins in the focused pane, or ends.
    pub(super) fn toggle_select(&mut self) {
        if self.pane().select.is_none() {
            self.commit_preedit();
        }
        let live = self.sidebar.browse.is_none() && self.page.is_none();
        let (pane, shared) = self.parts();
        pane.toggle_select(shared, live);
    }

    /// A key while selecting with the keys.
    pub(super) fn select_key(&mut self, event: &Key) {
        let (place, ctrl) = (self.place(), self.modifiers.ctrl);
        let (pane, shared) = self.parts();
        pane.select_key(shared, &place, event, ctrl);
    }
}

impl Pane {
    /// Selecting with the keys begins, at the terminal's cursor when it is shown, or ends; it
    /// begins only on the session's own screen (`live`).
    pub(super) fn toggle_select(&mut self, shared: &mut Shared, live: bool) {
        if self.select.take().is_some() || self.unwrap {
            return shared.changed();
        }
        let Some(screen) = self.screen.as_ref().filter(|_| live) else { return };
        let rows = screen.rows as usize;
        let row =
            if screen.offset == 0 && screen.cursor.visible { screen.cursor.row as usize } else { screen.above as usize + (rows - screen.above as usize) / 2 };
        let col = if screen.offset == 0 && screen.cursor.visible { screen.cursor.col as usize } else { 0 };
        self.selection = None;
        self.select = Some(Select { cursor: (screen.offset + rows - 1 - row.min(rows - 1), col), anchor: None });
        shared.changed();
    }

    /// The screen's row a place is on, when it is on the screen.
    fn select_row(screen: &Screen, up: usize) -> Option<usize> {
        let rows = screen.rows as usize;
        up.checked_sub(screen.offset).filter(|&from_bottom| from_bottom < rows).map(|from_bottom| rows - 1 - from_bottom)
    }

    /// What of the selection the screen shows, as the frame marks a selection: the cursor's
    /// cell alone while nothing is selected.
    pub(super) fn select_span(&self, screen: &Screen) -> Option<(selection::Point, selection::Point)> {
        let select = self.select.as_ref()?;
        let (rows, cols) = (screen.rows as usize, screen.cols as usize);
        let (anchor, span) = select.anchor.unwrap_or((select.cursor, Span::Chars));
        // Reading order: the higher place first.
        let (first, last) = if (std::cmp::Reverse(anchor.0), anchor.1) <= (std::cmp::Reverse(select.cursor.0), select.cursor.1) {
            (anchor, select.cursor)
        } else {
            (select.cursor, anchor)
        };
        if last.0 >= screen.offset + rows || first.0 < screen.offset {
            return None;
        }
        let from = Self::select_row(screen, first.0).map_or((0, 0), |row| (row, if span == Span::Lines { 0 } else { first.1 }));
        let to = Self::select_row(screen, last.0).map_or((rows - 1, cols - 1), |row| (row, if span == Span::Lines { cols - 1 } else { last.1 }));
        Some((from, to))
    }

    /// The view scrolled, no further than it must, so that row `up` is on it.
    fn select_show(&mut self, shared: &Shared, place: &Place, up: usize) {
        let covered = place.covered;
        let Some(screen) = &self.screen else { return };
        let rows = (screen.rows - screen.above) as usize;
        let offset = if up < self.history.offset() + covered {
            up.saturating_sub(covered)
        } else if up >= self.history.offset() + rows {
            up + 1 - rows
        } else {
            return;
        };
        let offset = offset.min(screen.history);
        self.history.motion.jump(offset as f64 * shared.fonts.cell_height as f64 - self.history.motion.px, self.max_scroll(shared));
        self.follow_scroll(shared, place);
    }

    /// A key while selecting: a movement, a selection begun or turned round, the copy, or the end.
    fn select_key(&mut self, shared: &mut Shared, place: &Place, event: &Key, ctrl: bool) {
        if event.keysym.is_modifier_key() {
            return;
        }
        let (Some(mut select), Some(screen)) = (self.select.take(), self.screen.as_ref()) else { return };
        let cols = screen.cols as usize;
        let shown = (screen.rows - screen.above) as usize;
        let top = screen.history + shown - 1;
        let (up, col) = select.cursor;
        let row = Self::select_row(screen, up);
        let cell = |row: usize, col: usize| screen.cells.get(row * cols + col).map_or(' ', |c| if c.c == '\0' { ' ' } else { c.c });
        let last_col = |row: usize| (0..cols).rev().find(|&c| !cell(row, c).is_whitespace()).unwrap_or(0);
        let typed = event.utf8.as_deref().filter(|_| !ctrl).unwrap_or("");
        let mut ends = false;
        match (event.keysym, typed) {
            (Keysym::Escape, _) if select.anchor.take().is_none() => ends = true,
            (Keysym::Escape, _) => {}
            (Keysym::Left, _) | (_, "h") => select.cursor.1 = col.saturating_sub(1),
            (Keysym::Right, _) | (_, "l") => select.cursor.1 = (col + 1).min(cols - 1),
            (Keysym::Up, _) | (_, "k") => select.cursor.0 = (up + 1).min(top),
            (Keysym::Down, _) | (_, "j") => select.cursor.0 = up.saturating_sub(1),
            (Keysym::Page_Up, _) => select.cursor.0 = (up + shown.saturating_sub(1)).min(top),
            (Keysym::Page_Down, _) => select.cursor.0 = up.saturating_sub(shown.saturating_sub(1)),
            (Keysym::u, _) if ctrl => select.cursor.0 = (up + shown / 2).min(top),
            (Keysym::d, _) if ctrl => select.cursor.0 = up.saturating_sub(shown / 2),
            (Keysym::Home, _) | (_, "0") => select.cursor.1 = 0,
            (Keysym::End, _) | (_, "$") => select.cursor.1 = row.map_or(col, last_col),
            (_, "^") => select.cursor.1 = row.and_then(|r| (0..cols).find(|&c| !cell(r, c).is_whitespace())).unwrap_or(0),
            (_, "g") => select.cursor = (top, 0),
            (_, "G") => select.cursor = (0, 0),
            (_, "H") => select.cursor.0 = (screen.offset + shown - 1).min(top),
            (_, "M") => select.cursor.0 = screen.offset + shown / 2,
            (_, "L") => select.cursor.0 = screen.offset,
            (_, "w" | "e" | "b") => {
                if let Some(row) = row {
                    // The row's words: where each starts and ends.
                    let words: Vec<(usize, usize)> = (0..cols)
                        .filter(|&c| is_word(cell(row, c)) && (c == 0 || !is_word(cell(row, c - 1))))
                        .map(|start| (start, (start..cols).take_while(|&c| is_word(cell(row, c))).last().unwrap_or(start)))
                        .collect();
                    let to = match typed {
                        "w" => words.iter().map(|w| w.0).find(|&start| start > col),
                        "e" => words.iter().map(|w| w.1).find(|&end| end > col),
                        _ => words.iter().rev().map(|w| w.0).find(|&start| start < col),
                    };
                    match (to, typed) {
                        (Some(to), _) => select.cursor.1 = to,
                        // Past the row's last word, or before its first: the next row's start, the row above's end.
                        (None, "b") if up < top => select.cursor = (up + 1, Self::select_row(screen, up + 1).map_or(0, last_col)),
                        (None, "w" | "e") if up > 0 => select.cursor = (up - 1, 0),
                        _ => {}
                    }
                }
            }
            (_, "v") => {
                select.anchor =
                    if matches!(select.anchor, Some((_, Span::Chars))) { None } else { Some((select.anchor.map_or(select.cursor, |a| a.0), Span::Chars)) }
            }
            (_, "V") => {
                select.anchor =
                    if matches!(select.anchor, Some((_, Span::Lines))) { None } else { Some((select.anchor.map_or(select.cursor, |a| a.0), Span::Lines)) }
            }
            (_, "o") => {
                if let Some((anchor, _)) = &mut select.anchor {
                    std::mem::swap(anchor, &mut select.cursor);
                }
            }
            (Keysym::Return | Keysym::KP_Enter, _) | (_, "y" | "Y" | "s") => {
                let (anchor, span) = select.anchor.unwrap_or((select.cursor, Span::Chars));
                let (first, last) = if (std::cmp::Reverse(anchor.0), anchor.1) <= (std::cmp::Reverse(select.cursor.0), select.cursor.1) {
                    (anchor, select.cursor)
                } else {
                    (select.cursor, anchor)
                };
                let unindented = typed == "Y";
                let above = unindented && first.0 < top;
                self.select_cut = Some(Cut { columns: (span == Span::Chars).then_some((first.1, last.1)), unindented, above, sent: typed == "s" });
                self.send(Request::TextRows { top: first.0 + usize::from(above), bottom: last.0 });
                ends = true;
            }
            _ => {}
        }
        if !ends {
            let up = select.cursor.0;
            self.select = Some(select);
            self.select_show(shared, place, up);
        }
        shared.changed();
    }

    /// The rows asked for when the selection was copied came.
    pub(super) fn select_rows_came(&mut self, shared: &mut Shared, rows: Vec<(String, bool)>) {
        if let Some(cut) = self.select_cut.take() {
            let text = selected_text(&rows, cut);
            match cut.sent {
                true => self.to_send = Some(text),
                false => shared.set_clipboard(text),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(columns: Option<(usize, usize)>) -> Cut {
        Cut { columns, unindented: false, above: false, sent: false }
    }

    #[test]
    fn without_the_indentation_the_rows_lines_share() {
        let rows = |rows: &[(&str, bool)]| rows.iter().map(|(text, on)| (text.to_string(), *on)).collect::<Vec<_>>();
        let unindented = |columns, above| Cut { columns, unindented: true, above, sent: false };
        let block = rows(&[("$ cat a   ", false), ("  if a    ", false), ("    b     ", false)]);
        assert_eq!(selected_text(&block, unindented(None, true)), "if a\n  b\n", "the row above is not copied");
        assert_eq!(selected_text(&block, unindented(Some((3, 9)), true)), "f a\nb", "begun after words");
        assert_eq!(selected_text(&block[1..], unindented(Some((1, 9)), false)), "if a\n  b", "begun inside the indentation");
        let wrapped = rows(&[("a long line", true), ("  goes on  ", false), ("    b      ", false)]);
        assert_eq!(selected_text(&wrapped, unindented(None, true)), "  goes on\nb\n", "the row carries on a line");
    }

    #[test]
    fn rows_are_cut_at_the_selections_columns_and_wrapped_lines_joined() {
        let rows = |rows: &[(&str, bool)]| rows.iter().map(|(text, on)| (text.to_string(), *on)).collect::<Vec<_>>();
        let three = rows(&[("$ echo one   ", false), ("one two three", false), ("$            ", false)]);
        assert_eq!(selected_text(&three, cut(Some((2, 6)))), "echo one\none two three\n$", "from a column to a column, blanks at the ends left out");
        assert_eq!(selected_text(&three[1..2], cut(Some((4, 6)))), "two", "inside one row");
        assert_eq!(selected_text(&three[..2], cut(None)), "$ echo one\none two three\n", "whole lines end in one");
        let wrapped = rows(&[("a long line that goes ", true), ("on here      ", false)]);
        assert_eq!(selected_text(&wrapped, cut(Some((2, 1)))), "long line that goes on", "a line the terminal wrapped is one");
        let wide = rows(&[("한글 abc", false)]);
        assert_eq!(selected_text(&wide, cut(Some((2, 5)))), "글 a", "a wide character is two columns");
    }
}
