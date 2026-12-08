//! What a client asks of the daemon.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{Activity, Colors, Layout, Size};
#[cfg(doc)]
use super::{ImageRef, Notice, SessionInfo};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Request {
    /// Stays the first request in every version, unchanged (see [`crate::compat`]).
    Hello {
        version: u32,
    },
    List,
    /// A new session, attached at once; a name taken or empty gets one of its own.
    New {
        name: Option<String>,
        size: Size,
        cwd: Option<PathBuf>,
    },
    Attach {
        name: String,
        size: Size,
    },
    /// Bytes for the attached session's program, as typed.
    Input(Vec<u8>),
    /// Bytes for a session's program without attaching to it, as tmux's send-keys.
    Send {
        name: String,
        bytes: Vec<u8>,
    },
    Resize(Size),
    /// How many lines up from the bottom this client looks (0 is the live screen), and how many
    /// lines above that to send too, for a view scrolled part of a line. While it looks back,
    /// new output does not move what it sees.
    Scroll {
        offset: usize,
        above: u16,
    },
    Detach,
    /// Ends the session's program, or forgets a session that has ended.
    Kill {
        name: String,
    },
    Rename {
        from: String,
        to: String,
    },
    /// Become `program` (a newer daemon), keeping every session; the connections close and the
    /// clients come back. Stays the twelfth request in every version, unchanged: a client asks
    /// a daemon of another version for it (see [`crate::compat`]).
    Upgrade {
        program: PathBuf,
    },
    /// The window's colours, which the attached session answers programs' questions with.
    Colors(Colors),
    /// Where `query` is in the attached session's lines, history and screen; small letters
    /// alone match either case.
    Find {
        query: String,
    },
    /// The lines the shell marked as prompts (OSC 133).
    Prompts,
    /// The output of the last command whose prompt is at or above line `below` (lines up from
    /// the bottom), as text.
    CommandOutput {
        below: usize,
    },
    /// The attached session's folder.
    Cwd,
    /// Lines the terminal wrapped shown joined back (true) or as they wrapped; offsets, finds
    /// and prompts are then counted in joined lines.
    Unwrap(bool),
    /// Every session's prompt drawn again now, where the shell can (the prompt theme changed).
    RedrawPrompts,
    /// The client's environment (`KEY=value` each), for the sessions it starts: theirs, not the
    /// daemon's, which has whatever started it first.
    Environment(Vec<Vec<u8>>),
    /// A new session running `command` (a program and its arguments) instead of the shell,
    /// attached at once; named as `New` names, after the program when no name is given.
    Run {
        name: Option<String>,
        size: Size,
        cwd: Option<PathBuf>,
        command: Vec<String>,
    },
    /// A look at a session without attaching to it: `rows` lines ending `offset` lines above
    /// the bottom of what it shows (its blank rows under the cursor left out).
    Peek {
        name: String,
        offset: usize,
        rows: u16,
    },
    /// The sessions sent again whenever they change (made, ended, renamed, titled, attached,
    /// output unseen, a bell), and notifications of sessions no window shows.
    Subscribe,
    /// This client has the keys (true) or lost them. Having them, the session it shows takes
    /// its size, and its bells, notifications and clipboard go to it. Either way the program
    /// hears it (`CSI I`, `CSI O`) when it asked to (mode 1004).
    Focus(bool),
    /// The attached session's history goes, and the screen above its prompt (or above the
    /// cursor's line while a program runs) with it; a full-screen program's screen stays.
    ClearHistory,
    /// The commands typed at the attached session's prompts.
    History,
    /// Attach to draw the session in a terminal of the client's own: it is sent as bytes
    /// ([`Notice::Bytes`]), first all of it, then its output as it comes. With `cwd`, a session
    /// of that name is made there when there is none.
    AttachBytes {
        name: String,
        size: Size,
        cwd: Option<PathBuf>,
    },
    /// [`Request::History`] of the session `name`, for a client attached to none; its lines are
    /// rows, not joined.
    HistoryOf {
        name: String,
    },
    /// The output of the command whose prompt is row `below` up from the bottom of the session
    /// `name`, as [`Request::HistoryOf`] counts it: empty when that command wrote none, unlike
    /// [`Request::CommandOutput`], which goes on up to one that did.
    CommandOutputOf {
        name: String,
        below: usize,
    },
    /// What the program in session `id` (its [`SessionInfo::id`]) says it is doing, or nothing
    /// to say again; the session forgets it once another program comes in front.
    SetStatus {
        id: u64,
        status: Option<(Activity, String)>,
    },
    /// A picture of the attached session ([`ImageRef::id`]), answered with [`Notice::Image`].
    Image {
        id: u32,
    },
    /// The attached session's rows from `top` to `bottom`, rows up from the bottom of its
    /// screen (as wrapped, not joined), as text: answered with [`Notice::TextRows`].
    TextRows {
        top: usize,
        bottom: usize,
    },
    /// The layouts of windows that closed together, a batch for a window opened later to take
    /// back. The daemon keeps the newest few batches, the panes of sessions renamed renamed and
    /// those of sessions gone taken out.
    KeepLayouts(Vec<Layout>),
    /// The newest batch [`Request::KeepLayouts`] kept, no longer kept: answered with
    /// [`Notice::Layouts`], so no two windows take the same batch.
    TakeLayouts,
    /// Session `name` shown in a pane beside session `of` (its [`SessionInfo::id`]) in a window
    /// that shows `of`, taking the keys when `focus`: the daemon tells one window's pane
    /// ([`Notice::ShowBeside`]) and hands its answer on ([`Notice::Shown`]). `name` is beside
    /// `of` from now on ([`SessionInfo::beside`]), shown or not. The client that asks need not
    /// show a session.
    ShowBeside {
        of: u64,
        name: String,
        focus: bool,
    },
    /// A window's answer to [`Notice::ShowBeside`] `ticket`, on the connection it came on: the
    /// pane opened (or the session shown already), or why not.
    Shown {
        ticket: u64,
        result: Result<(), String>,
    },
    /// Session `name` runs `command` (a program and its arguments; none: the shell) in place of
    /// its program, which ends untold: the session keeps its number, name, size and what it is
    /// beside, and its screen and history start empty.
    Respawn {
        name: String,
        command: Vec<String>,
    },
    /// `act` done to session `id` (its [`SessionInfo::id`]), by its number, which a rename
    /// leaves: a session renamed in between, and another given its old name, are not mixed up.
    /// Refused with [`Notice::Error`] when there is no such session; done, not answered.
    OfSession {
        id: u64,
        act: Act,
    },
    /// The last lines of what the program in session `id` has to show, as it says them itself
    /// (one whose screen does not end in them: an agent's answer above its input box), or none
    /// to leave them to its screen again; the session forgets them once another program comes
    /// in front.
    Say {
        id: u64,
        lines: Vec<String>,
    },
    /// Session `id` moved in the list to just before session `before`, or to its end: the order
    /// every list and the keys that go by it follow. Refused with [`Notice::Error`] when there
    /// is no such session; done, not answered.
    Move {
        id: u64,
        before: Option<u64>,
    },
}

/// What [`Request::OfSession`] does to a session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Act {
    /// As [`Request::Respawn`], in `cwd` when given, else in the session's folder.
    Respawn { command: Vec<String>, cwd: Option<PathBuf> },
    /// As [`Request::Send`].
    Send(Vec<u8>),
    /// As [`Request::Kill`].
    Kill,
    /// Named `to`, or when another session has that name `to-1`, `to-2`, and so on; a name it
    /// already has of those stays.
    Rename { to: String },
    /// Text on the clipboard of the window the session takes its size from, as its program's
    /// OSC 52 would put it there.
    Clipboard(String),
}
