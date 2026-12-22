//! Where the new output begins for the user who comes back to a session: at the first row that
//! is not as it was when they last had it before them. A program that draws its last rows again
//! under what it adds (a prompt box, a progress line) is told apart so too, which the cursor's
//! place alone does not do.

use std::hash::{DefaultHasher, Hash, Hasher};

use alacritty_terminal::{
    Term,
    grid::Dimensions,
    index::{Column, Line},
    term::{TermMode, cell::Flags},
};

#[cfg(doc)]
use crate::program::Program;
use crate::{screen, text::Lines};

/// A line of the session, counted from its first (as [`Program::scrolled`] counts them).
type At = i64;

/// What the user saw last of a session, or where what they did not see begins.
#[derive(Default)]
pub(crate) enum Returning {
    /// They have it before them and saw it all, or a full-screen program had it.
    #[default]
    Seen,
    /// They left: the rows of the screen then, from the line of its first.
    Left { top: At, rows: Vec<u64> },
    /// New output begins on this line. `back` once the user is.
    New { at: At, back: bool },
}

/// A full-screen program draws: there is no line to tell from another.
fn full_screen<T>(term: &Term<T>) -> bool {
    term.mode().contains(TermMode::ALT_SCREEN)
}

fn row_hash<T>(term: &Term<T>, line: Line) -> u64 {
    let row = &term.grid()[line];
    let mut hash = DefaultHasher::new();
    let cells = (0..term.grid().columns()).map(|c| &row[Column(c)]);
    cells.filter(|c| !c.flags.contains(Flags::WIDE_CHAR_SPACER)).for_each(|c| c.c.hash(&mut hash));
    hash.finish()
}

/// The first row since `top` that is not as `rows` has it and has something on it, or something
/// under it.
fn first_changed<T>(term: &Term<T>, scrolled: u64, top: At, rows: &[u64]) -> Option<At> {
    let (history, screen) = (term.grid().history_size() as i64, term.grid().screen_lines() as i64);
    let scrolled = scrolled as i64;
    let first = top.max(scrolled - history);
    let differs = |at: &At| rows.get((at - top) as usize).is_none_or(|was| *was != row_hash(term, Line((at - scrolled) as i32)));
    let at = (first..scrolled + screen).find(differs)?;
    let written = |at: At| (0..term.grid().columns()).any(|c| term.grid()[Line((at - scrolled) as i32)][Column(c)].c != ' ');
    (at..scrolled + screen).any(written).then_some(at)
}

impl Returning {
    /// The user turns away from the session, all of it seen; `scrolled` lines went into its
    /// history so far.
    pub(crate) fn left<T>(&mut self, term: &Term<T>, scrolled: u64) {
        *self = if full_screen(term) {
            Self::Seen
        } else {
            Self::Left { top: scrolled as i64, rows: (0..term.grid().screen_lines() as i32).map(|l| row_hash(term, Line(l))).collect() }
        };
    }

    /// The user is back.
    pub(crate) fn back<T>(&mut self, term: &Term<T>, scrolled: u64) {
        self.settle(term, scrolled);
        match self {
            Self::New { back, .. } => *back = true,
            _ => *self = Self::Seen,
        }
    }

    /// The user is back and there is a place to tell.
    pub(crate) fn is_back(&self) -> bool {
        matches!(self, Self::New { back: true, .. })
    }

    /// The user goes on with the session: whether a place was told until now.
    pub(crate) fn read(&mut self) -> bool {
        matches!(std::mem::take(self), Self::New { back: true, .. })
    }

    /// What began meanwhile is known by its line from now on.
    fn settle<T>(&mut self, term: &Term<T>, scrolled: u64) {
        if let Self::Left { top, rows } = self
            && !full_screen(term)
            && let Some(at) = first_changed(term, scrolled, *top, rows)
        {
            *self = Self::New { at, back: false };
        }
    }

    /// How many lines up from the bottom, counted `by`, the new output begins, for a user who is
    /// back; none when it is not in the history any more either.
    pub(crate) fn up<T>(&self, term: &Term<T>, scrolled: u64, by: Lines) -> Option<usize> {
        let Self::New { at, back: true } = *self else { return None };
        if full_screen(term) {
            return None;
        }
        let line = at - scrolled as i64;
        if line < -(term.grid().history_size() as i64) || line >= term.grid().screen_lines() as i64 {
            return None;
        }
        Some(match by {
            Lines::Rows => (term.grid().screen_lines() as i64 - 1 - line) as usize,
            Lines::Joined => {
                let lines = screen::logical(term);
                lines.iter().rev().take_while(|(start, _)| i64::from(start.0) > line).count()
            }
        })
    }
}

/// The place of what is new through a change of the size, which wraps the lines anew.
pub(crate) enum Resizing {
    Nothing,
    /// Nothing is new yet: the rows are looked at again after.
    Unchanged,
    /// The logical line it begins on, counted from the top.
    Line {
        nth: usize,
        back: bool,
    },
}

impl Returning {
    pub(crate) fn before_resize<T>(&mut self, term: &Term<T>, scrolled: u64) -> Resizing {
        self.settle(term, scrolled);
        match self {
            Self::Seen => Resizing::Nothing,
            Self::Left { .. } => Resizing::Unchanged,
            Self::New { at, back } => {
                let line = *at - scrolled as i64;
                let lines = screen::logical(term);
                let nth = lines.iter().rposition(|(start, _)| i64::from(start.0) <= line).unwrap_or(0);
                Resizing::Line { nth, back: *back }
            }
        }
    }

    pub(crate) fn after_resize<T>(&mut self, was: Resizing, term: &Term<T>, scrolled: u64) {
        match was {
            Resizing::Nothing => {}
            Resizing::Unchanged => self.left(term, scrolled),
            Resizing::Line { nth, back } => {
                *self = match screen::logical(term).get(nth) {
                    Some((start, _)) => Self::New { at: scrolled as i64 + i64::from(start.0), back },
                    None => Self::Seen,
                }
            }
        }
    }
}
