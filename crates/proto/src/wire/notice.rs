//! What the daemon tells a client.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[cfg(doc)]
use super::Request;
use super::{Layout, Rows, Screen, SessionInfo};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Notice {
    /// Stays the first notice in every version, unchanged (see [`crate::compat`]): the
    /// protocol, and the daemon's program as it was on disk when it started (see [`crate::program::stamp`]).
    Hello {
        version: u32,
        build: String,
    },
    Sessions(Vec<SessionInfo>),
    Attached {
        name: String,
    },
    Screen(Screen),
    Title(String),
    Bell,
    /// The attached session's program ended.
    Exited {
        code: Option<i32>,
    },
    /// Stays the eighth notice in every version, unchanged: a daemon of another version
    /// says with it why it did not upgrade (see [`crate::compat`]).
    Error(String),
    /// The program put text on the clipboard (OSC 52).
    Clipboard(String),
    /// The program asked for a desktop notification (OSC 9, 777, 99).
    Notify {
        title: String,
        body: String,
    },
    /// What `Find` found, the newest first.
    Found(Vec<Match>),
    /// The prompts' lines, the newest first.
    Prompts(Vec<usize>),
    CommandOutput(String),
    Cwd(Option<PathBuf>),
    /// The screen last sent with only the rows that changed sent again.
    Rows(Rows),
    Redrawn(Redrawn),
    /// What [`Request::Peek`] saw: the screen's `offset` is where it looked, clamped, and its
    /// `history` how far up it can look; None when there is no such session.
    Peek {
        name: String,
        screen: Option<Screen>,
    },
    /// A notification of a session no window shows (to subscribers).
    Elsewhere {
        name: String,
        title: String,
        body: String,
    },
    /// What [`Request::History`] asked for, the newest first.
    History(Vec<Command>),
    /// The session attached with [`Request::AttachBytes`], to write as it is to the terminal.
    Bytes(Vec<u8>),
    /// What [`Request::Image`] asked for: `width` × `height` pixels of RGBA, row by row; no
    /// pixels (and a size of 0) when the session has no such picture.
    Image {
        id: u32,
        version: u32,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
    /// A command the shell ran in session `name` ended after `ms` milliseconds (a second or
    /// more): to the window that owns the session, or to subscribers when none shows it.
    CommandEnded {
        name: String,
        command: String,
        status: Option<i32>,
        ms: u64,
    },
    /// What [`Request::TextRows`] asked for, from the top: each row's text, and whether its
    /// line goes on in the next row.
    TextRows(Vec<(String, bool)>),
    /// What [`Request::TakeLayouts`] took: a batch, empty when none was kept.
    Layouts(Vec<Layout>),
    /// To the pane that shows the session a [`Request::ShowBeside`] is beside: session `name`
    /// to be shown in a pane beside it, taking the keys when `focus`; answered with
    /// [`Request::Shown`] and `ticket`.
    ShowBeside {
        name: String,
        focus: bool,
        ticket: u64,
    },
    /// The answer to [`Request::ShowBeside`] of session `id`: shown, or why not (no window
    /// shows the session it is beside, no room there, the window gone before it answered).
    Shown {
        id: u64,
        result: Result<(), String>,
    },
}

/// A command typed at a prompt: the prompt's line up from the bottom (as `Prompts` counts it),
/// what was typed, and once the next prompt came, how it ended and how long it ran
/// (milliseconds) when the shell told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Command {
    pub line: usize,
    pub text: String,
    pub status: Option<i32>,
    pub ms: Option<u64>,
    pub done: bool,
    /// The prompt's number in the session (none for one an older daemon marked): tells two
    /// commands of the same text apart, as lines move while output comes.
    pub n: Option<u64>,
}

/// What [`Request::RedrawPrompts`] did, by session name.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Redrawn {
    /// Drawn again at once.
    pub now: Vec<String>,
    /// A program runs in front of the shell, or its integration is from before redrawing: the
    /// prompt changes when it next comes.
    pub next: Vec<String>,
    /// No integration seen: the prompt stays as the shell has it.
    pub without: Vec<String>,
}

/// Text found: `line` up from the bottom of the screen (0 is its last row), `len` cells from
/// `col`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Match {
    pub line: usize,
    pub col: u16,
    pub len: u16,
}

/// What a terminal is put back to before a session is drawn on it as bytes and after: the main
/// screen, no mouse, paste, focus or kitty keyboard reports, normal cursor keys and keypad, the
/// cursor shown, plain text, wrapped and not inserted, ASCII, its own colours.
pub const RESET: &str = "\x1b[?1049l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?2004l\x1b[?1004l\x1b[?1016l\x1b[?2031l\x1b[?2048l\x1b[=0;1u\x1b[?1l\x1b>\x1b[?25h\x1b[0 q\x1b[0m\x1b[?7h\x1b[4l\x1b[20l\x1b[?1005l\x1b(B\x1b)B\x1b*B\x1b+B\x0f\x1b]104\x1b\\\x1b]110\x1b\\\x1b]111\x1b\\\x1b]112\x1b\\";
