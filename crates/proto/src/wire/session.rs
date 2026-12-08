//! A session as the list tells it.

use serde::{Deserialize, Serialize};

#[cfg(doc)]
use super::Request;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub name: String,
    pub title: String,
    /// Windows showing it now.
    pub attached: u32,
    /// Its program ended, with this code if it exited rather than was killed.
    pub ended: Option<Option<i32>>,
    /// Milliseconds since the Unix epoch of the last output.
    pub active_ms: u64,
    /// Milliseconds since the Unix epoch it was last attached, typed into or given the keys.
    pub used_ms: u64,
    /// Output came since a window last showed it.
    pub unseen: bool,
    /// It rang while no window showed it.
    pub bell: bool,
    /// The folder its shell is in, and the program in front of the shell while one runs.
    pub cwd: Option<String>,
    pub program: Option<String>,
    /// The daemon's number for it, which a rename leaves (`$SUBLINE_TERMINAL_ID` in it).
    pub id: u64,
    /// What its program last said it is doing ([`Request::SetStatus`]).
    pub status: Option<Status>,
    /// Milliseconds since the Unix epoch it last rang or asked for a notification, shown or not
    /// (0: not since the daemon started).
    pub notified_ms: u64,
    /// How far its program says it has come (OSC 9;4), while it says.
    pub progress: Option<Progress>,
    /// The session (its id) whose program asked for it to be shown beside it
    /// ([`Request::ShowBeside`]), while that one is in the list.
    pub beside: Option<u64>,
    /// The last lines of what it shows, up to [`TAIL_LINES`] with anything on them: as its
    /// program said them ([`Request::Say`]), else the end of the newest command's output, else
    /// of its screen.
    pub tail: Vec<String>,
}

/// How many lines [`SessionInfo::tail`] has at most.
pub const TAIL_LINES: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    pub kind: ProgressKind,
    /// 0 to 100; nothing told is 0.
    pub percent: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProgressKind {
    Normal,
    Error,
    /// At work, how far not known.
    Indeterminate,
    Paused,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub state: Activity,
    pub note: String,
    /// Milliseconds since the Unix epoch it was said.
    pub since_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Activity {
    Busy,
    Idle,
    /// For a person: a permission asked, a question.
    Waiting,
    /// Finished, and nobody has used the session since.
    Done,
    /// Stopped on an error, and nobody has used the session since.
    Error,
}

impl Activity {
    pub fn word(self) -> &'static str {
        match self {
            Self::Busy => "busy",
            Self::Idle => "idle",
            Self::Waiting => "waiting",
            Self::Done => "done",
            Self::Error => "error",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        [Self::Busy, Self::Idle, Self::Waiting, Self::Done, Self::Error].into_iter().find(|s| s.word() == word)
    }
}
