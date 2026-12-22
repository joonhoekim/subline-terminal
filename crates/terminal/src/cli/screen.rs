//! `capture NAME --json [-n ROWS] [--watch]`: the end of a session as rows with their colours,
//! for a program that draws them. It reads as `capture` does: the session keeps its size, its
//! owner and what is unseen of it.

use std::{
    io::Write,
    time::{Duration, Instant},
};

use serde_json::{Map, Value, json};
use subline_terminal_core::config::hex_text;
use subline_terminal_proto::{self as proto, Act, Cell, Color, IMAGE_CELL, Notice, Request, Screen, Target, flags};

use super::{Result, ask};

/// How soon a screen that changes is looked at again, for each so many rows of it: a program
/// that writes without end does not have the daemon cut its screen without end.
const BUSY: Duration = Duration::from_millis(100);
const ROWS_A_LOOK: u32 = 250;

/// How soon one is that has not changed for [`SETTLED`].
const QUIET: Duration = Duration::from_millis(300);
const SETTLED: Duration = Duration::from_secs(3);

fn color(c: Color) -> Option<Value> {
    match c {
        Color::Foreground | Color::Background => None,
        Color::Indexed(i) => Some(json!(i)),
        Color::Rgb(r, g, b) => Some(json!(hex_text([r, g, b]))),
    }
}

/// What cells next to each other have in common to be one run.
#[derive(PartialEq, Clone, Copy)]
struct Style<'a> {
    fg: Color,
    bg: Color,
    underline: Option<Color>,
    flags: u16,
    link: Option<&'a str>,
    wide: bool,
    picture: bool,
}

const UNDERLINES: u16 = flags::UNDERLINE | flags::DOUBLE_UNDERLINE | flags::UNDERCURL | flags::DOTTED_UNDERLINE | flags::DASHED_UNDERLINE;
const DRAWN: u16 = flags::BOLD | flags::ITALIC | flags::DIM | flags::INVERSE | flags::STRIKEOUT | UNDERLINES;

impl<'a> Style<'a> {
    fn of(cell: &Cell, links: &'a [String]) -> Self {
        let picture = cell.c == IMAGE_CELL;
        Self {
            // A picture's colours are its number.
            fg: if picture { Color::Foreground } else { cell.fg },
            bg: cell.bg,
            underline: cell.underline,
            flags: cell.flags & DRAWN,
            link: cell.link.and_then(|i| links.get(i as usize)).map(String::as_str),
            wide: cell.flags & flags::WIDE != 0,
            picture,
        }
    }

    fn plain(&self) -> bool {
        self.bg == Color::Background && self.flags & (flags::INVERSE | flags::STRIKEOUT | UNDERLINES) == 0 && !self.picture
    }

    fn json(&self, text: String) -> Value {
        let mut run = Map::new();
        run.insert("text".into(), text.into());
        for (key, value) in [("fg", color(self.fg)), ("bg", color(self.bg)), ("underline_color", self.underline.and_then(color))] {
            if let Some(value) = value {
                run.insert(key.into(), value);
            }
        }
        for (key, on) in [
            ("bold", self.flags & flags::BOLD != 0),
            ("italic", self.flags & flags::ITALIC != 0),
            ("dim", self.flags & flags::DIM != 0),
            ("inverse", self.flags & flags::INVERSE != 0),
            ("strike", self.flags & flags::STRIKEOUT != 0),
            ("underline", self.flags & UNDERLINES != 0),
            ("wide", self.wide),
            ("picture", self.picture),
        ] {
            if on {
                run.insert(key.into(), true.into());
            }
        }
        if let Some(link) = self.link {
            run.insert("link".into(), link.into());
        }
        Value::Object(run)
    }
}

/// A row as its runs, and whether its line goes on in the next. The blanks at the line's end
/// are left out.
fn row(cells: &[Cell], links: &[String]) -> Value {
    let mut runs: Vec<(Style, String)> = Vec::new();
    for cell in cells.iter().filter(|c| c.flags & flags::WIDE_SPACER == 0) {
        let style = Style::of(cell, links);
        // What the program hides (a password typed) is not handed on.
        let shown = !style.picture && cell.flags & flags::HIDDEN == 0;
        let text = match runs.last_mut() {
            Some((last, text)) if *last == style => text,
            _ => &mut runs.push_mut((style, String::new())).1,
        };
        match shown {
            true => {
                text.push(cell.c);
                text.extend(cell.extra.as_deref());
            }
            false => text.push_str(if style.wide { "  " } else { " " }),
        }
    }
    let wrapped = cells.last().is_some_and(|c| c.flags & flags::WRAPPED != 0);
    while let Some((style, text)) = runs.last_mut()
        && !wrapped
        && style.plain()
    {
        text.truncate(text.trim_end_matches(' ').len());
        if !text.is_empty() {
            break;
        }
        runs.pop();
    }
    let mut row = json!({ "runs": runs.into_iter().map(|(style, text)| style.json(text)).collect::<Vec<_>>() });
    if wrapped {
        row["wrapped"] = true.into();
    }
    row
}

fn to_json(name: &str, screen: &Screen) -> Value {
    let cols = screen.cols.max(1) as usize;
    let first = screen.history.saturating_sub(screen.offset);
    // Fewer rows than were asked for stand at the top, blank ones under them.
    let mut rows: Vec<Value> = screen.cells.chunks(cols).map(|cells| row(cells, &screen.links)).collect();
    let cursor = screen.cursor;
    let least = if cursor.visible { cursor.row as usize + 1 } else { 0 };
    while rows.len() > least && rows.last().is_some_and(|r| r["runs"].as_array().is_some_and(Vec::is_empty)) {
        rows.pop();
    }
    json!({
        "name": name,
        "cols": screen.cols,
        "first": first,
        "full_screen": screen.modes.alt_screen,
        "cursor": cursor.visible.then(|| json!({ "row": cursor.row, "col": cursor.col })),
        "rows": rows,
    })
}

fn look(daemon: &mut proto::Stream, target: &Target, rows: u16) -> Result<Option<(String, Screen)>> {
    ask(daemon, &Request::Session(target.clone(), Act::Peek { offset: 0, rows }), |n| match n {
        Notice::Peek { name, screen } => Some(screen.map(|s| (name, s))),
        _ => None,
    })
}

/// How many rows are looked at when it is not said.
const ROWS: u16 = 100;

/// The last `rows` rows, once.
pub fn print(word: &str, target: &Target, rows: Option<usize>) -> Result<()> {
    let mut daemon = super::connect()?;
    let rows = asked(&mut daemon, target, rows)?;
    let (name, screen) = look(&mut daemon, target, rows)?.ok_or_else(|| format!("no session {word}"))?;
    println!("{}", to_json(&name, &screen));
    super::read(&mut daemon, target.clone());
    Ok(())
}

/// As many rows as are asked for and there are: those past them would come as blank cells.
fn asked(daemon: &mut proto::Stream, target: &Target, rows: Option<usize>) -> Result<u16> {
    let there = look(daemon, target, 1)?.map_or(1, |(_, s)| s.history + 1);
    Ok(rows.unwrap_or(ROWS as usize).clamp(1, there.min(u16::MAX as usize)) as u16)
}

/// The last `rows` rows as a line of JSON now and whenever they change, through the daemon's
/// hot restarts, until the session is gone, which is no error.
pub fn watch(word: &str, target: &Target, rows: Option<usize>) -> Result<()> {
    let mut out = std::io::stdout();
    let mut last = None;
    let mut found = false;
    while let Some(mut daemon) = super::list::connect_again() {
        let mut changed = Instant::now();
        while !reader_gone() {
            let started = Instant::now();
            let seen = match asked(&mut daemon, target, rows).and_then(|rows| look(&mut daemon, target, rows)) {
                Ok(Some(seen)) => seen,
                Ok(None) => break,
                // The connection ended, or the daemon says there is no such session.
                Err(e) if e.is::<std::io::Error>() || e.to_string() == super::HUNG_UP => break,
                Err(_) if found => return Ok(()),
                Err(e) => return Err(e),
            };
            found = true;
            if last.as_ref() != Some(&seen) {
                writeln!(out, "{}", to_json(&seen.0, &seen.1)).and_then(|()| out.flush())?;
                changed = Instant::now();
            }
            let busy = BUSY * (1 + u32::from(seen.1.rows) / ROWS_A_LOOK);
            last = Some(seen);
            let wait = if changed.elapsed() < SETTLED { busy } else { busy.max(QUIET) };
            std::thread::sleep(wait.saturating_sub(started.elapsed()));
        }
        if reader_gone() {
            return Ok(());
        }
        // By name a session that is gone is answered without a screen, not with an error.
        if look(&mut daemon, target, 1).is_ok_and(|s| s.is_none()) {
            return if found { Ok(()) } else { Err(format!("no session {word}").into()) };
        }
    }
    Err("no daemon".into())
}

/// Whether what reads standard output closed it: a command that watches and has nothing new
/// writes nothing that would tell.
#[cfg(unix)]
pub(super) fn reader_gone() -> bool {
    let mut out = libc::pollfd { fd: libc::STDOUT_FILENO, events: 0, revents: 0 };
    // Safety: one pollfd, which lives through the call.
    unsafe { libc::poll(&mut out, 1, 0) > 0 && out.revents & (libc::POLLERR | libc::POLLHUP) != 0 }
}

#[cfg(not(unix))]
pub(super) fn reader_gone() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(c: char) -> Cell {
        Cell { c, extra: None, fg: Color::Foreground, bg: Color::Background, flags: 0, underline: None, link: None }
    }

    #[test]
    fn cells_alike_are_a_run_and_blanks_at_the_end_are_left_out() {
        let red = |c| Cell { fg: Color::Indexed(1), flags: flags::BOLD, ..cell(c) };
        assert_eq!(
            row(&[cell('a'), cell(' '), red('b'), red('c'), cell(' '), cell(' ')], &[]),
            json!({ "runs": [{ "text": "a " }, { "text": "bc", "fg": 1, "bold": true }] })
        );
        let bar = Cell { bg: Color::Rgb(1, 2, 255), ..cell(' ') };
        assert_eq!(row(&[bar.clone(), bar], &[]), json!({ "runs": [{ "text": "  ", "bg": "#0102ff" }] }));
        assert_eq!(row(&[cell(' '), cell(' ')], &[]), json!({ "runs": [] }));
    }

    #[test]
    fn wide_characters_are_runs_of_their_own_with_their_marks() {
        let wide = |c| Cell { flags: flags::WIDE, ..cell(c) };
        let spacer = Cell { flags: flags::WIDE_SPACER, ..cell(' ') };
        let marked = Cell { extra: Some("\u{301}".into()), ..cell('e') };
        assert_eq!(
            row(&[marked, wide('한'), spacer.clone(), wide('글'), spacer, cell('.')], &[]),
            json!({ "runs": [{ "text": "e\u{301}" }, { "text": "한글", "wide": true }, { "text": "." }] })
        );
    }

    #[test]
    fn links_are_told_and_what_is_hidden_and_pictures_are_not_text() {
        let linked = Cell { link: Some(0), ..cell('x') };
        let hidden = Cell { flags: flags::HIDDEN, ..cell('s') };
        let picture = Cell { fg: Color::Indexed(7), extra: Some("\u{305}".into()), ..cell(IMAGE_CELL) };
        let last = Cell { flags: flags::WRAPPED, ..cell('y') };
        assert_eq!(
            row(&[linked, hidden, picture, last], &["https://a.b".into()]),
            json!({ "runs": [{ "text": "x", "link": "https://a.b" }, { "text": " " }, { "text": " ", "picture": true }, { "text": "y" }], "wrapped": true })
        );
    }
}
