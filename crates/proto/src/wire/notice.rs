//! What the daemon tells a client.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[cfg(doc)]
use super::{Act, Request};
use super::{
    Activity, Decision, Exit, LockInfo, Locker, Over, Pending, Rows, SavedLayout, Screen, SessionId, SessionInfo, Ticket,
    layout::{Place, WindowLayout},
};

/// What the daemon tells a client. The first two are the same in every version
/// ([`crate::compat`]); the rest are, in this order, about the daemon and its sessions, and
/// about the session the connection shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Notice {
    /// The answer to [`Request::Hello`]: the daemon's protocol, and its program as it was on
    /// disk when it started ([`crate::program::stamp`]).
    Hello { version: u32, build: String },
    /// What was asked for was not done, and why.
    Error(String),

    /// The sessions, in the list's order: the answer to [`Request::List`], and to subscribers
    /// whenever they change.
    Sessions(Vec<SessionInfo>),
    /// What [`Request::RedrawPrompts`] did.
    Redrawn(Redrawn),
    /// What [`Request::TakeLayouts`] took: a batch, empty when none was kept.
    Layouts(Vec<SavedLayout>),
    /// The answer to [`Act::ShowBeside`] of session `id`: shown, or why not (no window shows
    /// the session it is beside, no room there, the window gone before it answered).
    Shown { id: SessionId, result: Result<(), String> },
    /// What [`Act::Peek`] saw of session `name`: the screen's `offset` is where it looked,
    /// clamped, and its `history` how far up it can look; None when there is no such session.
    Peek { name: String, screen: Option<Screen> },
    /// A notification of a session no window shows (to one window, [`Request::Notifies`]).
    Elsewhere { name: String, title: String, body: String },
    /// A command the shell ran in session `name` ended after `ms` milliseconds (a second or
    /// more): to the window that owns the session, or to one window when none shows it.
    CommandEnded { name: String, command: String, status: Option<i32>, ms: u64 },

    /// The connection shows session `name` from now on, or the session it shows has that name
    /// now.
    Attached { name: String },
    /// The screen, whole.
    Screen(Screen),
    /// The screen last sent with only the rows that changed sent again.
    Rows(Rows),
    /// The session shown with [`Request::AttachBytes`], to write as it is to the terminal.
    Bytes(Vec<u8>),
    /// The title the program gave the terminal.
    Title(String),
    /// The program rang the bell.
    Bell,
    /// The session's program ended.
    Exited(Exit),
    /// The program put text on the clipboard (OSC 52).
    Clipboard(String),
    /// The program asked for a desktop notification (OSC 9, 777, 99).
    Notify { title: String, body: String },
    /// To the pane that shows the session an [`Act::ShowBeside`] is beside: session `name` to
    /// be shown in a pane beside it (at `place`, its pane split for it, when given), taking the
    /// keys when `focus`; answered with [`Request::Shown`] and `ticket`.
    ShowBeside { name: String, focus: bool, ticket: Ticket, place: Option<Place> },
    /// What [`Request::Find`] found, the newest first.
    Found(Found),
    /// The prompts' lines, the newest first: the answer to [`Request::Prompts`].
    Prompts(Vec<usize>),
    /// The commands typed at the prompts, the newest first: the answer to
    /// [`Request::History`] and [`Act::History`].
    History(Vec<Command>),
    /// A command's output: the answer to [`Request::CommandOutput`] and
    /// [`Act::CommandOutput`].
    CommandOutput(String),
    /// What [`Request::TextRows`] asked for, from the top: each row's text, and whether its
    /// line goes on in the next row.
    TextRows(Vec<(String, bool)>),
    /// What [`Request::Image`] asked for: `width` × `height` pixels of RGBA, row by row; no
    /// pixels (and a size of 0) when the session has no such picture.
    Image { id: u32, version: u32, width: u32, height: u32, rgba: Vec<u8> },
    /// The session's folder: the answer to [`Request::Cwd`].
    Cwd(Option<PathBuf>),
    /// To the clients that show the session something passed to, from the session named `from`:
    /// what a program in `from` typed into it ([`Act::Send`]), or what a program in it read of
    /// `from` ([`Act::Read`]). A window that shows both draws it going from one to the other.
    Message { from: String, kind: MessageKind },
    /// To a pane of the window that shows the session an [`Act::Layout`] asks about: the
    /// window's panes asked for, answered with [`Request::Layout`] and `ticket`.
    TellLayout { ticket: Ticket },
    /// The answer to [`Act::Layout`]: the window's panes, or why not (no window shows the
    /// session, the window gone before it answered).
    Layout(Result<WindowLayout, String>),
    /// The answer to [`Act::Hold`]: whether it was taken, and whether the user has typed text
    /// into the session that is not sent, as far as the keys tell.
    Held { taken: bool, draft: bool },
    /// To a pane of the window that shows the session an [`Act::Arrange`] is of: the window's
    /// panes to be arranged by what their sessions are, answered with [`Request::Layout`] and
    /// `ticket`, the panes as they are then or why they were left as they were.
    Arrange { ticket: Ticket },
    /// To the clients that asked for [`Request::Events`]: something passed from session `from`
    /// to session `to` ([`Notice::Message`]), at `ms` milliseconds since the Unix epoch.
    Passed { from: SessionId, to: SessionId, kind: MessageKind, ms: u64 },
    /// The answer to [`Request::Lock`] `name`: whether this connection holds it, and who does.
    /// Sent again when it takes the lock.
    Lock { name: String, held: bool, holder: Locker },
    /// The locks held, by name: the answer to [`Request::Locks`].
    Locks(Vec<LockInfo>),
    /// The answer to [`Request::Permission`]: it is held, under this number.
    AskHeld { id: u64 },
    /// To the connection that holds a request: what was decided; none when nobody did, and the
    /// agent asks as it would.
    Decided(Option<Decision>),
    /// The requests held, the oldest first: the answer to [`Request::Permissions`].
    Permissions(Vec<Pending>),
    /// To the clients that watch the requests: another is held.
    Asked(Pending),
    /// To the clients that watch the requests: request `id` is no longer held.
    AskOver { id: u64, how: Over },
    /// Session `id` came to wait, finished or failed and stayed so for a moment, with nobody
    /// looking at it: to one client that said [`Request::Notifies`], a pane that shows the
    /// session when there is one, else a window's own connection. `ran_ms` is how long the turn
    /// that ended was, when its start was told. A `worker` was started by another session.
    State { id: SessionId, name: String, state: Activity, note: String, ran_ms: Option<u64>, worker: bool },
    /// The pane on this connection takes the keys and its window comes to the front, with
    /// `token` where the desktop asks for one.
    Raise { token: Option<String> },
    /// No window shows the session to be raised: the client that asked opens one on it.
    Unshown { name: String, token: Option<String> },
    /// What became of the message asked to be sent ([`Request::Push`]).
    Pushed(Pushed),
    /// Something a setting asks the daemon for could not be done, and why: to one window.
    Trouble(String),
    /// The session [`Request::Make`] made.
    Made { id: SessionId, name: String },
    /// To a window's pane, before the screen it is about: the user came back to the session, and
    /// what it put out since they left begins `up` lines up from the bottom, counted as the
    /// pane's view counts them; none once they typed into it or left it again.
    New { up: Option<usize> },
    /// The windows, the first opened first: the answer to [`Request::Windows`].
    Windows(Vec<WindowInfo>),
    /// The answer to [`Request::Alive`].
    Alive,
}

/// A window on this daemon's sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowInfo {
    /// By which it is named to the daemon; it stays while the window and the daemon run.
    pub number: u64,
    /// It has the keys.
    pub focused: bool,
    /// Milliseconds since the Unix epoch it was last typed into or given the keys; 0 when never.
    pub used_ms: u64,
    /// The sessions its panes show, by number. The first is the one used last.
    pub sessions: Vec<SessionId>,
}

/// What passed from one session to another ([`Notice::Message`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MessageKind {
    /// Bytes a program in the one typed into the other.
    Typed,
    /// Text of the one that a program in the other read.
    Read,
}

/// A command typed at a prompt: the prompt's line up from the bottom (as [`Notice::Prompts`]
/// counts it), what was typed, and once the next prompt came, how it ended and how long it ran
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

/// The answer to [`Request::Find`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    pub matches: Vec<Match>,
    /// Why these are not all of them.
    pub why: Option<Unfound>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unfound {
    /// What was asked for is no regular expression, and why.
    Pattern(String),
    /// The pattern's time was over before the oldest lines were looked at.
    TooLong,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_between_sessions_names_its_sender_and_its_kind() {
        let typed = Notice::Message { from: "lead".into(), kind: MessageKind::Typed };
        assert_eq!(postcard::to_stdvec(&typed).unwrap(), [26, 4, b'l', b'e', b'a', b'd', 0]);
        let read = Notice::Message { from: "w".into(), kind: MessageKind::Read };
        let bytes = [26, 1, b'w', 1];
        assert_eq!(postcard::to_stdvec(&read).unwrap(), bytes);
        assert_eq!(postcard::from_bytes::<Notice>(&bytes).unwrap(), read);
    }
}

/// What became of a message sent with the command of the settings ([`Notice::Pushed`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pushed {
    /// The command took it.
    Sent,
    /// It waits its turn, and goes with the others that wait as one.
    Later,
    /// It was not sent, and why.
    Failed(String),
}
