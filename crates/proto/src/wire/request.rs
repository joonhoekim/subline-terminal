//! What a client asks of the daemon.

use std::{fmt, path::PathBuf};

use serde::{Deserialize, Serialize};

use super::{
    Colors, Decision, Permission, SavedLayout, SessionId, Size, Ticket, Told,
    layout::{Place, WindowLayout},
};
#[cfg(doc)]
use super::{ImageRef, Notice, SessionInfo, WindowInfo};

/// A client's request. The first two are the same in every version ([`crate::compat`]); the
/// rest are, in this order, about the connection and the daemon as a whole, about the session
/// the connection shows, and about a session whether the connection shows it or not.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Request {
    /// The client's protocol, answered with [`Notice::Hello`]: the first message on a
    /// connection.
    Hello { version: u32 },
    /// The daemon becomes `program` (another build of it), keeping every session; the
    /// connections close and the clients come back. Refused with [`Notice::Error`].
    HotRestart { program: PathBuf },

    /// The client's environment (`KEY=value` each), for the sessions it starts: theirs, not the
    /// daemon's, which has whatever started it first.
    Environment(Vec<Vec<u8>>),
    /// The sessions, answered with [`Notice::Sessions`].
    List,
    /// The sessions sent now and again whenever they change (made, ended, renamed, titled,
    /// attached, output unseen, a bell).
    Subscribe,
    /// Every session's prompt drawn again now, where the shell can (the prompt theme changed):
    /// answered with [`Notice::Redrawn`].
    RedrawPrompts,
    /// The layouts of windows that closed together, a batch for a window opened later to take
    /// back. The daemon keeps the newest few batches, the panes of sessions renamed renamed and
    /// those of sessions gone taken out.
    KeepLayouts(Vec<SavedLayout>),
    /// The newest batch [`Request::KeepLayouts`] kept, no longer kept: answered with
    /// [`Notice::Layouts`], so no two windows take the same batch.
    TakeLayouts,
    /// A window's answer to [`Notice::ShowBeside`] `ticket`, on the connection it came on: the
    /// pane opened (or the session shown already), or why not.
    Shown { ticket: Ticket, result: Result<(), String> },

    /// A new session running `command` (a program and its arguments; none: the shell), shown
    /// at once. It is named `name`, else after the program, else by a number; a name taken gets
    /// a number after it.
    New { name: Option<String>, size: Size, cwd: Option<PathBuf>, command: Vec<String> },
    /// The connection shows session `name`, in cells ([`Notice::Screen`]).
    Attach { name: String, size: Size },
    /// The connection shows session `name` to draw it in a terminal of the client's own: it is
    /// sent as bytes ([`Notice::Bytes`]), first all of it, then its output as it comes. With
    /// `cwd`, a session of that name is made there when there is none.
    AttachBytes { name: String, size: Size, cwd: Option<PathBuf> },
    /// The connection shows no session.
    Detach,
    /// Bytes for the program, as typed.
    Input(Vec<u8>),
    /// The size of the client's view of the session, which the session takes when the client
    /// owns it.
    Resize(Size),
    /// How many lines up from the bottom this client looks (0 is the live screen), and how many
    /// lines above that to send too, for a view scrolled part of a line. While it looks back,
    /// new output does not move what it sees.
    Scroll { offset: usize, above: u16 },
    /// Lines the terminal wrapped shown joined back (true) or as they wrapped; offsets, finds
    /// and prompts are then counted in joined lines.
    Unwrap(bool),
    /// This client has the keys (true) or lost them. Having them, the session it shows takes
    /// its size, and its bells, notifications and clipboard go to it. Either way the program
    /// hears it (`CSI I`, `CSI O`) when it asked to (mode 1004).
    Focus(bool),
    /// The window's colours, which the session answers programs' questions with.
    Colors(Colors),
    /// Where `query` is in the session's lines, history and screen, looked for as `by` says.
    /// Answered with [`Notice::Found`].
    Find { query: String, by: FindBy },
    /// The lines the shell marked as prompts (OSC 133), answered with [`Notice::Prompts`].
    Prompts,
    /// The commands typed at the prompts, their lines counted as this client's view counts
    /// them: answered with [`Notice::History`].
    History,
    /// The output of the last command whose prompt is at or above line `below` (lines up from
    /// the bottom, as this client's view counts them) and that wrote any, as text: answered
    /// with [`Notice::CommandOutput`].
    CommandOutput { below: usize },
    /// The rows from `top` to `bottom`, rows up from the bottom of the screen (as wrapped, not
    /// joined), as text: answered with [`Notice::TextRows`].
    TextRows { top: usize, bottom: usize },
    /// A picture ([`ImageRef::id`]), answered with [`Notice::Image`].
    Image { id: u32 },
    /// The session's folder, answered with [`Notice::Cwd`].
    Cwd,
    /// The history goes, and the screen above the prompt (or above the cursor's line while a
    /// program runs) with it; a full-screen program's screen stays.
    ClearHistory,

    /// `act` done to a session, whether this connection shows it or not. Refused with
    /// [`Notice::Error`] when there is no such session.
    Session(Target, Act),
    /// A window's answer to [`Notice::TellLayout`] or [`Notice::Arrange`] `ticket`, on the connection it came on: its
    /// panes, or why not.
    Layout { ticket: Ticket, result: Result<WindowLayout, String> },
    /// As [`Request::Subscribe`], and each thing that passes between sessions as it passes
    /// ([`Notice::Passed`]). A client that does not read what it is sent soon enough is sent
    /// [`Notice::Error`] and no more: it has missed some of it.
    Events,
    /// The lock `name` taken by this connection, which holds it until it closes, or until
    /// `session` ends: it waits behind those that asked before it. Answered at once with
    /// [`Notice::Lock`], and again when it takes the lock. `token` is the asker's own number:
    /// asking again with it after a hot restart takes back the place it had.
    Lock { name: String, token: u64, session: Option<SessionId>, pid: u32, command: String },
    /// The locks held, answered with [`Notice::Locks`].
    Locks,
    /// An agent waits for this to be allowed or answered. The connection holds the request
    /// until it closes, at most `for_ms` ([`PERMISSION_MS`] at the longest). Answered at once
    /// with [`Notice::AskHeld`] (or refused: too large, too many), and once more with
    /// [`Notice::Decided`]. `again` is the number it had before a hot restart.
    Permission { asked: Permission, for_ms: u64, again: Option<u64> },
    /// The requests held, answered with [`Notice::Permissions`]; with `watch` each one that
    /// comes and goes after it is told too, to a client held to a pace as with
    /// [`Request::Events`].
    Permissions { watch: bool },
    /// Request `id` answered, by a program in session `from` when it says so: a session cannot
    /// answer its own. [`Notice::Error`] when it is gone or cannot be answered so.
    Answer { id: u64, decision: Decision, from: Option<SessionId> },
    /// The agent of `session` went on: its requests are over, or with `only` those for this
    /// tool with this input.
    PermissionsOver { session: SessionId, only: Option<(String, String)> },
    /// This client is a window's: it puts notifications up for the user. Of the clients that
    /// said so, one alone is told of each ([`Notice::State`], [`Notice::Elsewhere`],
    /// [`Notice::CommandEnded`]), and a parent it gives a session is the user's doing.
    Notifies,
    /// Session `id` is to be before the user, who clicked its notification: the window that shows
    /// it is told ([`Notice::Raise`]), else this client ([`Notice::Unshown`]). `token` is the
    /// desktop's leave to come to the front.
    Raise { id: SessionId, token: Option<String> },
    /// A message sent to the user with the command of the settings (`push.command`), answered
    /// with [`Notice::Pushed`]. `title` empty: the name of the session `from`.
    Push { title: String, text: String, from: Option<SessionId> },
    /// Whether somebody is at this client's window. Told when that changes, on the window's own
    /// connection.
    Present(Presence),
    /// As [`Request::New`], shown by nobody: the connection that asks does not either.
    /// Answered with [`Notice::Made`].
    Make { name: Option<String>, size: Size, cwd: Option<PathBuf>, command: Vec<String> },
    /// This connection is of the window that calls itself `0` on each of its connections, a
    /// number no other window has.
    Window(u64),
    /// The windows open, answered with [`Notice::Windows`].
    Windows,
    /// Window `number` ([`WindowInfo::number`]) is to come to the front, as with
    /// [`Request::Raise`]. Refused with [`Notice::Error`] when there is no such window.
    RaiseWindow { number: u64, token: Option<String> },
    /// Whether the daemon still sees to what it is asked: answered with [`Notice::Alive`].
    Alive,
    /// Whether this client's pane can be seen: its window is visible and shows it. A client that
    /// never says so, its system not telling, is taken to be.
    Visible(bool),
}

impl Request {
    /// `act` done to the session named `name`.
    pub fn named(name: impl Into<String>, act: Act) -> Self {
        Self::Session(Target::Name(name.into()), act)
    }

    /// `act` done to the session numbered `id`.
    pub fn numbered(id: SessionId, act: Act) -> Self {
        Self::Session(Target::Id(id), act)
    }
}

/// Which session a [`Request::Session`] is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    /// The session of this name now.
    Name(String),
    /// The session of this number ([`SessionInfo::id`]), which a rename leaves: a session
    /// renamed in between, and another given its old name, are not mixed up.
    Id(SessionId),
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(name) => name.fmt(f),
            Self::Id(id) => write!(f, "numbered {id}"),
        }
    }
}

/// What a [`Request::Session`] does to its session. Done, it is not answered unless it says
/// what with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Act {
    /// Bytes for its program without showing it, as tmux's send-keys; refused when the program
    /// has ended. Typed by a program that runs in session `from`, the windows that show this
    /// session are told so ([`Notice::Message`]).
    Send { bytes: Vec<u8>, from: Option<SessionId> },
    /// Ends its program, when it runs, and forgets the session. The windows showing one that
    /// ran are told it exited, with no code.
    Kill,
    /// Named `to`. When another session has that name it is refused, or with `numbered` named
    /// `to-1`, `to-2` and so on (a name it already has of those stays).
    Rename { to: String, numbered: bool },
    /// It runs `command` (a program and its arguments; none: the shell) in place of its
    /// program, which ends untold, in `cwd` when given, else in the session's folder. The
    /// session keeps its number, name, size, parent and folding, and its screen and history
    /// start empty.
    Respawn { command: Vec<String>, cwd: Option<PathBuf> },
    /// Text on the clipboard of the window the session takes its size from, as its program's
    /// OSC 52 would put it there.
    Clipboard(String),
    /// A look at it: `rows` lines ending `offset` lines above the bottom of what it shows (its
    /// blank rows under the cursor left out). Answered with [`Notice::Peek`], also when no
    /// session has the name asked for.
    Peek { offset: usize, rows: u16 },
    /// The commands typed at its prompts, their lines counted in rows: answered with
    /// [`Notice::History`].
    History,
    /// The output of the command whose prompt is row `below` up from the bottom, as
    /// [`Act::History`] counts it: answered with [`Notice::CommandOutput`], empty when that
    /// command wrote none.
    CommandOutput { below: usize },
    /// What its program says it is doing, or nothing to say again, and what it tells with it;
    /// the session forgets the status and the folder once another program comes in front.
    /// Refused when the program has ended.
    SetStatus(Told),
    /// The last lines of what its program has to show, as it says them itself (one whose
    /// screen does not end in them: an agent's answer above its input box), or none to leave
    /// them to its screen again; the session forgets them once another program comes in front.
    /// Refused when the program has ended.
    Say(Vec<String>),
    /// Moved in the list to just before session `before`, or to its end: the order every list
    /// and the keys that go by it follow.
    Move { before: Option<SessionId> },
    /// Shown in a pane beside session `of` in a window that shows `of` (at `place`, the pane of
    /// `of` split for it, when given, else where the window puts a new pane), taking the keys when
    /// `focus`: the daemon tells one window's pane ([`Notice::ShowBeside`]) and hands its
    /// answer on ([`Notice::Shown`]). The session's parent is `of` from now on
    /// ([`SessionInfo::parent`]), shown or not, unless that would make a cycle or `of` has
    /// ended. The client that asks need not show a session.
    ShowBeside { of: SessionId, focus: bool, place: Option<Place> },
    /// A program that runs in session `by` was handed something of this session by the command
    /// it called: its screen, its commands, a command's output, or that it came to what the
    /// command waited for. The windows that show `by` are told ([`Notice::Message`]). The daemon
    /// does not tell these from what it is asked alone: a command asks more than it hands on.
    Read { by: SessionId },
    /// Listed under session `parent` from now on, or at the top. Refused when `parent` is not
    /// in the list, has ended, or is this session or a descendant of it.
    SetParent(Option<SessionId>),
    /// Its descendants hidden in the lists (true) or drawn under it again.
    Fold(bool),
    /// The panes of the window that shows it, as [`Act::ShowBeside`] chooses that window: the
    /// daemon tells one window's pane ([`Notice::TellLayout`]) and hands its answer on
    /// ([`Notice::Layout`]). The client that asks need not show a session.
    Layout,
    /// What others type into it waits, for a few seconds at most, until this connection says
    /// [`Act::Release`] or ends: what this one types in between is not mixed with theirs. Not
    /// taken while another connection holds it, nor with `unless_draft` while text that the
    /// user typed, or that was pasted, is not sent. Answered with [`Notice::Held`]; refused when
    /// the program has ended.
    Hold { unless_draft: bool },
    /// The end of an [`Act::Hold`]: what waited goes to the program.
    Release,
    /// The panes of the window that shows it, chosen as [`Act::Layout`] chooses it, arranged by
    /// what their sessions are: the daemon tells one window's pane ([`Notice::Arrange`]) and hands
    /// its answer on ([`Notice::Layout`]).
    Arrange,
    /// Its terminal's modes put back to what a shell expects, for a full-screen program that
    /// ended without doing so: the main screen, no mouse or focus reports, the usual keys, the
    /// cursor shown, plain text. What it shows, its history and its colours stay.
    Reset,
    /// Its bells, notifications and states, and those of the sessions listed under it, are no
    /// longer told to the user (true) or are again. The list goes on showing them.
    Mute(bool),
    /// As [`Act::Send`], text put in its input and left there for the user to send: a draft from
    /// now on, as text the user types is ([`Act::Hold`]). Text between the brackets of a paste is
    /// one with [`Act::Send`] too; this is for a program that did not ask for them.
    Paste { bytes: Vec<u8>, from: Option<SessionId> },
}

/// Whether somebody is at a window ([`Request::Present`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Presence {
    /// It has the focus and got a key, the pointer or a touch a moment ago (`push.away_after`).
    Here,
    /// It has the focus and was not used for that long: the user is away.
    Unused,
    /// Something else has the focus: the user may be at that, with this window beside it.
    #[default]
    Elsewhere,
}

/// How [`Request::Find`] reads what it looks for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindBy {
    /// A regular expression, matched within each line, rather than the words as they are.
    pub regex: bool,
    /// The case as typed. Otherwise small letters alone match either case.
    pub case: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_send_carries_the_session_it_was_typed_from_and_a_read_the_one_that_read() {
        let typed = Request::named("w", Act::Send { bytes: b"hi".to_vec(), from: Some(SessionId(3)) });
        let bytes = [27, 0, 1, b'w', 0, 2, b'h', b'i', 1, 3];
        assert_eq!(postcard::to_stdvec(&typed).unwrap(), bytes);
        assert_eq!(postcard::from_bytes::<Request>(&bytes).unwrap(), typed);
        let outside = Request::named("w", Act::Send { bytes: b"hi".to_vec(), from: None });
        assert_eq!(postcard::to_stdvec(&outside).unwrap(), [27, 0, 1, b'w', 0, 2, b'h', b'i', 0]);
        let read = Request::numbered(SessionId(7), Act::Read { by: SessionId(3) });
        let bytes = [27, 1, 7, 12, 3];
        assert_eq!(postcard::to_stdvec(&read).unwrap(), bytes);
        assert_eq!(postcard::from_bytes::<Request>(&bytes).unwrap(), read);
    }

    #[test]
    fn a_hold_and_a_release_are_the_last_acts() {
        let hold = Request::numbered(SessionId(7), Act::Hold { unless_draft: true });
        let bytes = [27, 1, 7, 16, 1];
        assert_eq!(postcard::to_stdvec(&hold).unwrap(), bytes);
        assert_eq!(postcard::from_bytes::<Request>(&bytes).unwrap(), hold);
        assert_eq!(postcard::to_stdvec(&Request::numbered(SessionId(7), Act::Release)).unwrap(), [27, 1, 7, 17]);
    }

    #[test]
    fn a_parent_set_and_a_fold_come_before_them() {
        let parent = Request::numbered(SessionId(7), Act::SetParent(Some(SessionId(3))));
        let bytes = [27, 1, 7, 13, 1, 3];
        assert_eq!(postcard::to_stdvec(&parent).unwrap(), bytes);
        assert_eq!(postcard::from_bytes::<Request>(&bytes).unwrap(), parent);
        assert_eq!(postcard::to_stdvec(&Request::numbered(SessionId(7), Act::SetParent(None))).unwrap(), [27, 1, 7, 13, 0]);
        let fold = Request::numbered(SessionId(7), Act::Fold(true));
        let bytes = [27, 1, 7, 14, 1];
        assert_eq!(postcard::to_stdvec(&fold).unwrap(), bytes);
        assert_eq!(postcard::from_bytes::<Request>(&bytes).unwrap(), fold);
    }
}
