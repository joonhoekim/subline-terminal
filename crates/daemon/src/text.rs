//! A session's lines as text, history and screen together, counted up from the bottom: finding
//! in them, the prompts the shell marked, and a command's output.

use alacritty_terminal::{
    Term,
    grid::Dimensions,
    index::{Column, Line},
    term::cell::Flags,
};
use subline_terminal_proto::Match;

use crate::scan::{Mark, mark};

/// At most this many matches are told.
const MOST: usize = 10_000;

/// Line `up` from the bottom as the grid counts it.
fn line<T>(term: &Term<T>, up: usize) -> Line {
    Line(term.grid().screen_lines() as i32 - 1 - up as i32)
}

fn lines<T>(term: &Term<T>) -> usize {
    term.grid().screen_lines() + term.grid().history_size()
}

/// The characters of `n` rows from `start` as one line, and the column each starts at in it
/// (as `screen::unwrapped` lays the cells: a wide character's leading spacer has no cell).
fn text<T>(term: &Term<T>, (start, n): (Line, usize)) -> (Vec<char>, Vec<u16>) {
    let (mut chars, mut cols) = (Vec::new(), Vec::new());
    let mut at = 0u16;
    for k in 0..n {
        let r = &term.grid()[start + k as i32];
        for c in 0..term.grid().columns() {
            let cell = &r[Column(c)];
            if cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            if !cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                chars.push(cell.c);
                cols.push(at);
            }
            at = at.saturating_add(1);
        }
    }
    (chars, cols)
}

/// What counts as a line.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lines {
    /// Each row of the terminal.
    Rows,
    /// Each run of rows the terminal wrapped, joined back.
    Joined,
}

/// The lines counted from the top.
fn units<T>(term: &Term<T>, by: Lines) -> Vec<(Line, usize)> {
    if by == Lines::Joined {
        return crate::screen::logical(term);
    }
    (0..lines(term)).rev().map(|up| (line(term, up), 1)).collect()
}

pub fn find<T>(term: &Term<T>, query: &str, by: Lines) -> Vec<Match> {
    let fold = !query.chars().any(char::is_uppercase);
    let query: Vec<char> = query.chars().map(|c| if fold { c.to_lowercase().next().unwrap_or(c) } else { c }).collect();
    let mut found = Vec::new();
    if query.is_empty() {
        return found;
    }
    let units = units(term, by);
    for (i, &unit) in units.iter().enumerate().rev() {
        let up = units.len() - 1 - i;
        let (chars, cols) = text(term, unit);
        let chars: Vec<char> = chars.into_iter().map(|c| if fold { c.to_lowercase().next().unwrap_or(c) } else { c }).collect();
        let mut i = 0;
        while i + query.len() <= chars.len() {
            if chars[i..i + query.len()] == query[..] {
                let end = cols.get(i + query.len()).copied().unwrap_or(cols[i + query.len() - 1] + 1);
                found.push(Match { line: up, col: cols[i], len: end - cols[i] });
                if found.len() == MOST {
                    return found;
                }
                i += query.len();
            } else {
                i += 1;
            }
        }
    }
    found
}

/// Whether row `up` has cells of a prompt's mark.
fn marked<T>(term: &Term<T>, up: usize) -> bool {
    (0..term.grid().columns()).any(|c| term.grid()[line(term, up)][Column(c)].hyperlink().is_some_and(|h| mark(h.uri()).is_some_and(|m| !m.typed)))
}

/// Whether a prompt begins on row `up`: not the rows a prompt wider than the terminal wraps on to.
fn prompt_on<T>(term: &Term<T>, up: usize) -> bool {
    marked(term, up) && !(up + 1 < lines(term) && wrapped(term, up + 1) && marked(term, up + 1))
}

/// The lines a prompt begins on, counted up from the bottom.
pub fn prompts<T>(term: &Term<T>, by: Lines) -> Vec<usize> {
    let rows = term.grid().screen_lines() as i32;
    let units = units(term, by);
    let begins = |(start, n): (Line, usize)| (0..n as i32).any(|k| prompt_on(term, (rows - 1 - (start.0 + k)) as usize));
    (0..units.len()).filter(|&up| begins(units[units.len() - 1 - up])).collect()
}

/// How far up from the bottom [`tail`] looks for prompts, and the characters it keeps of a line.
const NEAR: usize = 400;
const TAIL_CHARS: usize = 200;

/// The last `most` lines with a letter or a digit on them of what the terminal shows: of the
/// output of the newest command that wrote any, when the shell marked a prompt near the
/// bottom (the prompt waiting under it is not what the session last showed); else of the screen.
/// A line is what the program wrote as one, the rows it was wrapped into joined back.
pub fn tail<T>(term: &Term<T>, most: usize) -> Vec<String> {
    let prompts: Vec<usize> = (0..lines(term).min(NEAR)).filter(|&up| prompt_on(term, up)).collect();
    let text = if prompts.is_empty() {
        // The top row's line begins above the screen when the row over it wrapped.
        let mut top = term.grid().screen_lines();
        while top < lines(term) && wrapped(term, top) {
            top += 1;
        }
        joined(term, 0..top)
    } else {
        (0..prompts.len()).map(|i| output_after(term, &prompts, i)).find(|t| !t.trim().is_empty()).unwrap_or_default()
    };
    // Collapse a picture before applying the line and character limits so its
    // cells cannot displace the caption. Captures keep the original grid.
    let text = subline_terminal_proto::image::preview(&text);
    // Columns of words apart become words a space apart: a list shows them in less room.
    let said = text.lines().rev().filter(|l| l.chars().any(char::is_alphanumeric)).map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "));
    let mut last: Vec<String> = said.take(most).map(|l| l.chars().take(TAIL_CHARS).collect()).collect();
    last.reverse();
    last
}

/// The newest prompt's mark: whether its shell draws it again on the terminal's key; none when
/// no prompt was marked.
pub fn newest_prompt<T>(term: &Term<T>) -> Option<bool> {
    let cols = term.grid().columns();
    (0..lines(term)).find_map(|up| {
        (0..cols).find_map(|c| term.grid()[line(term, up)][Column(c)].hyperlink().and_then(|h| mark(h.uri())).filter(|m| !m.typed).map(|m| m.redo))
    })
}

/// The prompt's mark on row `up`, if any, and what was typed there (through the rows it wraps on
/// to): after the mark, or marked typed on a row below a prompt of many lines.
fn prompt_row<T>(term: &Term<T>, up: usize) -> (Option<Mark>, String) {
    let cols = term.grid().columns();
    let mut found = None;
    let mut typed = String::new();
    let mut row = up;
    loop {
        for c in 0..cols {
            let cell = &term.grid()[line(term, row)][Column(c)];
            if cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            match cell.hyperlink().and_then(|h| mark(h.uri())) {
                Some(m) if m.typed => typed.push(cell.c),
                Some(m) => found = Some(m),
                None if found.is_some() => typed.push(cell.c),
                None => {}
            }
        }
        if row == 0 || !wrapped(term, row) {
            break;
        }
        row -= 1;
    }
    (found, typed.trim().to_owned())
}

/// What was typed from row `up`, the first marked typed under a prompt of many lines: after the
/// column the prompt ended at, through the rows it wraps on to. The column is counted along the
/// prompt's last line, which goes on over the rows above when it is wider than the terminal, or
/// from the start of this row when readline wrote a carriage return where it wrapped: either
/// way it is where this row's part of the prompt ends. Not the marked cells alone — readline
/// draws the prompt's last line again after a \r (a redraw, a line brought back from the
/// history) while the mark is open.
fn typed_text<T>(term: &Term<T>, up: usize) -> Option<String> {
    let cols = term.grid().columns();
    let at = (0..cols).find_map(|c| term.grid()[line(term, up)][Column(c)].hyperlink().and_then(|h| mark(h.uri())).filter(|m| m.typed))?.at?;
    let mut typed = String::new();
    let (mut row, mut from) = (up, at % cols);
    loop {
        for c in from..cols {
            let cell = &term.grid()[line(term, row)][Column(c)];
            if !cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                typed.push(cell.c);
            }
        }
        if row == 0 || !wrapped(term, row) {
            break;
        }
        (row, from) = (row - 1, 0);
    }
    Some(typed.trim().to_owned())
}

/// The row prompt `i` of `prompts` was typed at: the one marked typed under it when the prompt
/// took many lines, else the prompt's own.
fn command_row<T>(term: &Term<T>, prompts: &[usize], i: usize) -> usize {
    let cols = term.grid().columns();
    let typed_on = |up: usize| (0..cols).any(|c| term.grid()[line(term, up)][Column(c)].hyperlink().and_then(|h| mark(h.uri())).is_some_and(|m| m.typed));
    let lowest = if i == 0 { 0 } else { prompts[i - 1] + 1 };
    (lowest..prompts[i]).rev().find(|&up| typed_on(up)).unwrap_or(prompts[i])
}

/// The commands typed at the prompts, newest first: each prompt's line (as `prompts` counts it,
/// joined or not), what was typed, and how it ended as the next prompt's mark tells.
pub fn history<T>(term: &Term<T>, by: Lines) -> Vec<subline_terminal_proto::Command> {
    let rows = prompts(term, Lines::Rows);
    let lines = prompts(term, by);
    let marked: Vec<(Option<Mark>, String)> = (0..rows.len())
        .map(|i| match prompt_row(term, rows[i]) {
            (Some(m), t) if t.is_empty() => (Some(m), typed_text(term, command_row(term, &rows, i)).unwrap_or_default()),
            found => found,
        })
        .collect();
    (0..rows.len())
        .filter_map(|i| {
            let (own, text) = marked[i].clone();
            let own = own?;
            let after = if i == 0 { None } else { marked[i - 1].0 };
            (!text.is_empty()).then(|| subline_terminal_proto::Command {
                line: lines.get(i).copied().unwrap_or(rows[i]),
                text,
                status: after.and_then(|m| m.status),
                ms: after.and_then(|m| m.ms),
                done: after.is_some(),
                n: own.n,
            })
        })
        .collect()
}

/// Line `below` up from the bottom as rows: itself, or the lowest row of that joined line.
pub fn row_below<T>(term: &Term<T>, below: usize, by: Lines) -> usize {
    if by == Lines::Rows {
        return below;
    }
    let units = crate::screen::logical(term);
    let rows = term.grid().screen_lines() as i32;
    units.len().checked_sub(below + 1).map_or(below, |i| {
        let (start, n) = units[i];
        (rows - 1 - (start.0 + n as i32 - 1)).max(0) as usize
    })
}

fn wrapped<T>(term: &Term<T>, up: usize) -> bool {
    let cols = term.grid().columns();
    term.grid()[line(term, up)][Column(cols - 1)].flags.contains(Flags::WRAPLINE)
}

/// Rows `top` down to `bottom` (rows up from the bottom) as text, each with whether its line
/// goes on in the next row; no more than the terminal keeps.
pub fn rows<T>(term: &Term<T>, top: usize, bottom: usize) -> Vec<(String, bool)> {
    let top = top.min(lines(term).saturating_sub(1));
    (bottom..=top).rev().map(|up| (row_text(term, up), wrapped(term, up))).collect()
}

/// The output of the newest command whose prompt is at or above `below` and that wrote any.
pub fn command_output<T>(term: &Term<T>, below: usize) -> String {
    let prompts = prompts(term, Lines::Rows);
    (0..prompts.len()).filter(|&i| prompts[i] >= below).map(|i| output_after(term, &prompts, i)).find(|t| !t.trim().is_empty()).unwrap_or_default()
}

/// The output of the command whose prompt is row `prompt` up from the bottom: empty when it wrote
/// none or there is no prompt there.
pub fn output_of<T>(term: &Term<T>, prompt: usize) -> String {
    let prompts = prompts(term, Lines::Rows);
    prompts.iter().position(|&p| p == prompt).map(|i| output_after(term, &prompts, i)).unwrap_or_default()
}

/// Row `up` as text with its combining marks, which [`text`] leaves out as `find` counts columns.
fn row_text<T>(term: &Term<T>, up: usize) -> String {
    let r = &term.grid()[line(term, up)];
    let mut s = String::new();
    for c in 0..term.grid().columns() {
        let cell = &r[Column(c)];
        if !cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
            s.push(cell.c);
            s.extend(cell.zerowidth().into_iter().flatten());
        }
    }
    s
}

/// The rows after prompt `i`, up to the next prompt (or the bottom).
fn output_after<T>(term: &Term<T>, prompts: &[usize], i: usize) -> String {
    // A prompt nothing was typed at has none: under a prompt of many lines are its own lines.
    let mut first = command_row(term, prompts, i);
    let typed = if first == prompts[i] { prompt_row(term, first).1 } else { typed_text(term, first).unwrap_or_default() };
    if typed.is_empty() {
        return String::new();
    }
    // The command's line goes on through its wrapped rows; the output is after it.
    while first > 0 && wrapped(term, first) {
        first -= 1;
    }
    let last = if i == 0 { 0 } else { prompts[i - 1] + 1 };
    if first == 0 || first - 1 < last {
        return String::new();
    }
    joined(term, last..first)
}

/// Rows `ups` (up from the bottom) from the top down as lines: the rows the terminal wrapped a
/// line into joined back, trailing blanks and the blank lines at the end cut.
fn joined<T>(term: &Term<T>, ups: std::ops::Range<usize>) -> String {
    let mut text = String::new();
    for up in ups.rev() {
        let s = row_text(term, up);
        if wrapped(term, up) {
            text.push_str(&s);
        } else {
            text.push_str(s.trim_end());
            text.push('\n');
        }
    }
    text.trim_end_matches('\n').to_owned()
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
        let mut scan = crate::scan::Scan::default();
        let mut out = Vec::new();
        scan.feed(input, &mut out, &mut |_| {});
        let mut t = Term::new(Config { scrolling_history: 100, ..Config::default() }, &TermSize::new(10, 4), VoidListener);
        Processor::<StdSyncHandler>::new().advance(&mut t, &out);
        t
    }

    const P: &str = "\x1b]133;A\x07$ \x1b]133;B\x07";

    #[test]
    fn found_in_the_history_too_and_by_case_when_asked() {
        let t = term(b"needle 1\r\nNeedle 2\r\na\r\nb\r\nc\r\nd\r\n\xed\x95\x9cneedle");
        let all: Vec<_> = find(&t, "needle", Lines::Rows).iter().map(|m| (m.line, m.col, m.len)).collect();
        assert_eq!(all, [(0, 2, 6), (5, 0, 6), (6, 0, 6)], "after a wide character, the column it is drawn in");
        assert_eq!(find(&t, "Needle", Lines::Rows).len(), 1);
    }

    #[test]
    fn prompts_and_the_output_between_them() {
        let input = format!("{P}ls\r\none\r\ntwo\r\n{P}true\r\n{P}echo 0123456789abc\r\n0123456789abc\r\n{P}");
        let t = term(input.as_bytes());
        let p = prompts(&t, Lines::Rows);
        assert_eq!(p.len(), 4);
        assert_eq!(p[0], 0);
        assert_eq!(command_output(&t, 0), "0123456789abc", "the newest that wrote anything");
        assert_eq!(command_output(&t, p[1] + 1), "one\ntwo", "true wrote nothing");
        assert_eq!(output_of(&t, p[1]), "0123456789abc");
        assert_eq!(output_of(&t, p[2]), "", "true's own, not the one before it");
        assert_eq!(output_of(&t, p[3]), "one\ntwo");
        assert_eq!(output_of(&t, p[1] + 1), "", "no prompt there");
        let t = term(format!("{P}ls\r\n\u{1100}\u{1161}.txt\r\n{P}").as_bytes());
        assert_eq!(output_of(&t, prompts(&t, Lines::Rows)[1]), "\u{1100}\u{1161}.txt", "a decomposed syllable whole");
    }

    #[test]
    fn a_prompt_of_many_lines_has_its_command_below_and_the_output_after_that() {
        let two = "\x1b]133;A;redo\x07\r\nrepo\r\n> \x1b]133;B\x07";
        let input = format!("{two}echo hi\r\n\x1b]133;C\x07hi\r\n\x1b]133;D;0\x07{two}true\r\n\x1b]133;C\x07\x1b]133;D;0\x07{two}");
        let t = term(input.as_bytes());
        let p = prompts(&t, Lines::Rows);
        assert_eq!(p.len(), 3, "the typed rows are not prompts");
        let h = history(&t, Lines::Rows);
        let typed: Vec<_> = h.iter().map(|c| (c.text.as_str(), c.done)).collect();
        assert_eq!(typed, [("true", true), ("echo hi", true)]);
        assert_eq!(output_of(&t, h[1].line), "hi", "not the line the command was typed on");
        assert_eq!(output_of(&t, h[0].line), "");
        assert_eq!(command_output(&t, 0), "hi", "not the lines of the prompt waiting under it");
        // readline draws the last line again after a \r: an idle prompt, and a line from the history.
        let redrawn = format!("{two}echo hi\r\n\x1b]133;C\x07hi\r\n\x1b]133;D;0\x07{two}\r> \x1b]133;B\x07");
        let t = term(redrawn.as_bytes());
        let h = history(&t, Lines::Rows);
        assert_eq!(h.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["echo hi"], "nothing typed at the newest");
        assert_eq!(command_output(&t, 0), "hi");
        let recalled = format!("{two}ls /t\r> echo ok\x1b[K\r\n\x1b]133;C\x07ok\r\n\x1b]133;D;0\x07{two}");
        let t = term(recalled.as_bytes());
        assert_eq!(history(&t, Lines::Rows)[0].text, "echo ok");
        // A last line wider than the terminal (10 columns) wraps; the command is after it.
        let wide = "\x1b]133;A\x07\r\nrepo\r\n~/abcdefghij> \x1b]133;B\x07";
        let t = term(format!("{wide}ls\r\n\x1b]133;C\x07\x1b]133;D;0\x07{wide}").as_bytes());
        assert_eq!(history(&t, Lines::Rows)[0].text, "ls");
        // readline writes the character that wraps, a carriage return, and that row from its start.
        let wide = "\x1b]133;A\x07\r\nrepo\r\n~/abcdefghi\rij> \x1b]133;B\x07";
        let t = term(format!("{wide}ls\r\n\x1b]133;C\x07\x1b]133;D;0\x07{wide}").as_bytes());
        assert_eq!(history(&t, Lines::Rows)[0].text, "ls");
    }

    #[test]
    fn a_prompt_wider_than_the_terminal_is_one_prompt_with_what_is_typed_after_it() {
        // As the terminal wraps it, and as readline writes it: the character that wraps, a
        // carriage return, and that row from its start.
        for wide in ["\x1b]133;A\x07host:/a/long$ \x1b]133;B\x07", "\x1b]133;A\x07host:/a/lon\rng$ \x1b]133;B\x07"] {
            let input = format!("{wide}echo hi\r\n\x1b]133;C\x07hi\r\n\x1b]133;D;0\x07{wide}false\r\n\x1b]133;C\x07\x1b]133;D;1\x07{wide}");
            let t = term(input.as_bytes());
            assert_eq!(prompts(&t, Lines::Rows), [1, 3, 7], "the rows the prompts begin on: {wide:?}");
            assert_eq!(prompts(&t, Lines::Joined), [0, 1, 3]);
            let h = history(&t, Lines::Rows);
            let typed: Vec<_> = h.iter().map(|c| (c.text.as_str(), c.status, c.line)).collect();
            assert_eq!(typed, [("false", Some(1), 3), ("echo hi", Some(0), 7)], "not the prompt's last row with it: {wide:?}");
            assert_eq!(history(&t, Lines::Joined).iter().map(|c| c.line).collect::<Vec<_>>(), [1, 3]);
            assert_eq!(output_of(&t, 7), "hi");
            assert_eq!(output_of(&t, 3), "");
            assert_eq!(command_output(&t, 0), "hi");
            assert_eq!(tail(&t, 4), ["hi"]);
        }
    }

    #[test]
    fn the_tail_is_the_end_of_the_newest_output_not_the_prompt_under_it_and_of_the_screen_without_prompts() {
        let t = term(format!("{P}ls\r\none\r\n\r\n--\r\ntwo\r\n{P}true\r\n{P}").as_bytes());
        assert_eq!(tail(&t, 4), ["one", "two"], "true wrote nothing, and rules and blanks are left out");
        assert_eq!(tail(&t, 1), ["two"]);
        let t = term(format!("{P}make\r\na\r\n  b   c\r\n").as_bytes());
        assert_eq!(tail(&t, 4), ["a", "b c"], "a command still running; the space between words is one");
        let t = term(b"x\r\ny\r\nz");
        assert_eq!(tail(&t, 2), ["y", "z"], "no prompt marked: the screen");
        assert_eq!(tail(&term(P.as_bytes()), 4), Vec::<String>::new());
        // 10 columns: a line wrapped into rows is one line, a row filled to its end is its own.
        let t = term(b"result: 2 files\r\n0123456789\r\nz");
        assert_eq!(tail(&t, 4), ["result: 2 files", "0123456789", "z"], "not `result: 2` and `files`");
        let t = term(b"a\r\nb\r\nc\r\nresult: 2 files\r\ny\r\nz");
        assert_eq!(tail(&t, 4), ["result: 2 files", "y", "z"], "from where its line begins, above the screen");
    }

    #[test]
    fn joined_lines_are_found_across_their_wrap_and_counted_as_one() {
        let t = term(b"x\r\n0123456needle\r\ny");
        assert!(find(&t, "needle", Lines::Rows).is_empty(), "split by the wrap");
        let joined: Vec<_> = find(&t, "needle", Lines::Joined).iter().map(|m| (m.line, m.col, m.len)).collect();
        assert_eq!(joined, [(1, 7, 6)]);
        assert_eq!(row_below(&t, 1, Lines::Joined), 1, "the joined line's lowest row");
        assert_eq!(row_below(&t, 2, Lines::Joined), 3);
    }
}
