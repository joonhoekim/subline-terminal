//! A session as the list tells it, and the numbers the daemon and its clients tell things by.

use std::fmt;

use serde::{Deserialize, Serialize};

#[cfg(doc)]
use super::{Act, Notice, Request};

/// A session's number, which it keeps under any name, through a respawn and a hot restart
/// (`$SUBLINE_TERMINAL_ID` in its programs' environment).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SessionId(pub u64);

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::str::FromStr for SessionId {
    type Err = std::num::ParseIntError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.parse().map(Self)
    }
}

/// The number a window is asked with to show a session beside another
/// ([`Notice::ShowBeside`]), and answers with ([`Request::Shown`]): each greater than the one
/// before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Ticket(pub u64);

/// How a session's program ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exit {
    /// Its exit code; none when it gave none (it was killed, or what held it was lost).
    pub code: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub name: String,
    pub title: String,
    /// Windows showing it now.
    pub attached: u32,
    /// How its program ended, once it has.
    pub ended: Option<Exit>,
    /// Milliseconds since the Unix epoch of the last output.
    pub active_ms: u64,
    /// Milliseconds since the Unix epoch it was last attached, typed into or given the keys.
    pub used_ms: u64,
    /// Output came since a window last showed it.
    pub unseen: bool,
    /// It rang while no window showed it.
    pub bell: bool,
    /// The folder its shell is in, and the program in front: none while that is a shell at
    /// its prompt, and the program the session was started with while that is.
    pub cwd: Option<String>,
    pub program: Option<String>,
    pub id: SessionId,
    /// What its program last said it is doing ([`Act::SetStatus`]).
    pub status: Option<Status>,
    /// Milliseconds since the Unix epoch it last rang or asked for a notification, shown or not
    /// (0: not since the daemon started).
    pub notified_ms: u64,
    /// How far its program says it has come (OSC 9;4), while it says.
    pub progress: Option<Progress>,
    /// The session it is listed under: the one whose program asked for it to be shown beside
    /// it ([`Act::ShowBeside`]), or as [`Act::SetParent`] set it. Always a running session in
    /// the list, never itself or a descendant of its own.
    pub parent: Option<SessionId>,
    /// The last lines of what it shows, up to [`TAIL_LINES`] with anything on them: as its
    /// program said them ([`Act::Say`]), else the end of the newest command's output, else
    /// of its screen.
    pub tail: Vec<String>,
    /// Its descendants are not drawn under it in the lists ([`Act::Fold`]); only while it has
    /// children.
    pub folded: bool,
    /// The process of its program, while it runs: another one once the program is replaced
    /// ([`Act::Respawn`]), the same through a hot restart.
    pub pid: Option<u32>,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parent_comes_before_the_tail_the_folding_and_the_process_last() {
        let info = SessionInfo {
            name: "w".into(),
            title: String::new(),
            attached: 0,
            ended: None,
            active_ms: 0,
            used_ms: 0,
            unseen: false,
            bell: false,
            cwd: None,
            program: None,
            id: SessionId(4),
            status: None,
            notified_ms: 0,
            progress: None,
            parent: Some(SessionId(3)),
            tail: vec!["x".into()],
            folded: true,
            pid: Some(7),
        };
        let bytes = postcard::to_stdvec(&info).unwrap();
        assert!(bytes.ends_with(&[1, 3, 1, 1, b'x', 1, 1, 7]), "{bytes:?}");
        assert_eq!(postcard::from_bytes::<SessionInfo>(&bytes).unwrap(), info);
    }
}
