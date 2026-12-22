//! A session as the list tells it, and the numbers the daemon and its clients tell things by.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::SessionLock;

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
    /// Windows showing it now; for a while after a hot restart, also those that showed it
    /// before and are not back yet.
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
    /// What its program last said it is doing ([`Act::SetStatus`], OSC 7501).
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
    /// The folder its program said it works in ([`Told::dir`]), while that program is in
    /// front. [`Self::cwd`] stays the session's own.
    pub dir: Option<String>,
    /// Milliseconds since the Unix epoch its program said the last lines of [`Self::tail`]
    /// ([`Act::Say`]), while it says them.
    pub said_ms: Option<u64>,
    /// How [`Self::status`] was told, while there is one.
    pub told: Option<Telling>,
    /// Milliseconds since the Unix epoch a hook last told its status ([`Teller::Hook`]); none
    /// when never.
    pub hook_ms: Option<u64>,
    /// The agent conversations its programs said they ran ([`Told::agent`]), the newest first,
    /// at most [`AGENTS`]. They stay through a respawn.
    pub agents: Vec<Agent>,
    /// The locks its programs hold or wait for (`subline-terminal lock`), in the order they
    /// asked.
    pub locks: Vec<SessionLock>,
    /// The requests its agent holds for an answer ([`Pending::id`]), the oldest first.
    pub permissions: Vec<u64>,
    /// Milliseconds since the Unix epoch a hook last told that the program in front took a
    /// prompt ([`Told::taken`]); 0 when it told of that program and of no prompt yet, none
    /// while no hook has told of it: then what it took is not known.
    pub taken_ms: Option<u64>,
    /// Nothing of it is told to the user but in the list ([`Act::Mute`]).
    pub muted: bool,
    /// Its program ended as the kernel killed it for lack of memory. Known on Linux only.
    pub out_of_memory: bool,
    /// What its program waits for while it is done or idle ([`Told::background`]): it goes on
    /// by itself when that ends.
    pub background: Option<String>,
}

impl SessionInfo {
    /// A session nothing is known of but its number and name. A client's tests fill in what they
    /// are about, and go on compiling when a field is added.
    pub fn named(id: SessionId, name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            title: String::new(),
            attached: 0,
            ended: None,
            active_ms: 0,
            used_ms: 0,
            unseen: false,
            bell: false,
            cwd: None,
            program: None,
            id,
            status: None,
            notified_ms: 0,
            progress: None,
            parent: None,
            tail: Vec::new(),
            folded: false,
            pid: None,
            dir: None,
            said_ms: None,
            told: None,
            hook_ms: None,
            agents: Vec::new(),
            locks: Vec::new(),
            permissions: Vec::new(),
            taken_ms: None,
            muted: false,
            out_of_memory: false,
            background: None,
        }
    }
}

/// How many agent conversations a session keeps ([`SessionInfo::agents`]).
pub const AGENTS: usize = 5;

/// What told a session's status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Teller {
    /// The `status` command.
    Command,
    /// The program's own report (OSC 7501).
    Report,
    /// A hook of an agent (`subline-terminal hook`).
    Hook,
}

impl Teller {
    pub fn word(self) -> &'static str {
        match self {
            Self::Command => "command",
            Self::Report => "report",
            Self::Hook => "hook",
        }
    }
}

/// How a session's status was told ([`SessionInfo::told`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Telling {
    pub by: Teller,
    /// The process group in front when it was told: the status goes once another is in front.
    pub group: i32,
    /// Milliseconds since the Unix epoch its state became what it is. [`Status::since_ms`] is
    /// when it was last told, the same state or not.
    pub changed_ms: u64,
}

/// An agent conversation a session's program said it runs ([`Told::agent`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agent {
    /// The file the conversation is written to.
    pub transcript: Option<String>,
    /// The command line that opens it again.
    pub resume: Option<String>,
    /// The folder it was told in: the one the program said it works in, else the session's.
    pub cwd: Option<String>,
    /// Milliseconds since the Unix epoch it was last told.
    pub at_ms: u64,
}

/// What a program tells of itself with the `status` command or a hook ([`Act::SetStatus`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Told {
    /// What it is doing, or none to say nothing again.
    pub status: Option<(Activity, String)>,
    pub by: Teller,
    /// The folder it works in ([`SessionInfo::dir`]); none keeps the one told before. Saying
    /// nothing again forgets it.
    pub dir: Option<String>,
    /// The conversation it runs, kept in [`SessionInfo::agents`]: its transcript and the
    /// command that opens it again, either or both.
    pub agent: Option<(Option<String>, Option<String>)>,
    /// It took what was typed: a prompt, or a command that starts the conversation anew.
    pub taken: bool,
    /// The work it left running in the background as it came to rest, empty for none. None
    /// keeps what was told before while it stays at rest.
    pub background: Option<String>,
}

impl Told {
    /// A status told by the `status` command, and nothing else.
    pub fn status(status: Option<(Activity, String)>) -> Self {
        Self { status, by: Teller::Command, dir: None, agent: None, taken: false, background: None }
    }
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
    fn the_parent_comes_before_the_tail_the_folding_the_process_what_was_told_and_the_locks() {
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
            dir: None,
            said_ms: None,
            told: None,
            hook_ms: None,
            agents: Vec::new(),
            locks: Vec::new(),
            permissions: vec![9],
            taken_ms: Some(5),
            muted: true,
            out_of_memory: true,
            background: None,
        };
        let bytes = postcard::to_stdvec(&info).unwrap();
        assert!(bytes.ends_with(&[1, 3, 1, 1, b'x', 1, 1, 7, 0, 0, 0, 0, 0, 0, 1, 9, 1, 5, 1, 1, 0]), "{bytes:?}");
        assert_eq!(postcard::from_bytes::<SessionInfo>(&bytes).unwrap(), info);
    }
}
