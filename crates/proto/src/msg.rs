//! The messages, as they go over the socket: what changes here changes [`crate::VERSION`].

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
    /// A cell in pixels, for programs that ask (TIOCGWINSZ).
    pub cell_width: u16,
    pub cell_height: u16,
}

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
    KeepLayouts(Vec<crate::Layout>),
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Notice {
    /// Stays the first notice in every version, unchanged (see [`crate::compat`]): the
    /// protocol, and the daemon's program as it was on disk when it started (see [`stamp`]).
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
    Layouts(Vec<crate::Layout>),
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rows {
    pub rows: Vec<(u16, Vec<Cell>)>,
    pub cursor: Cursor,
    pub modes: Modes,
    pub offset: usize,
    pub history: usize,
    pub scrolled: usize,
}

impl Screen {
    /// What changed from `self` to `new`, when only rows did (the size, the rows above and the
    /// links the same); None when the whole screen must go.
    pub fn rows_to(&self, new: &Screen) -> Option<Rows> {
        if (self.cols, self.rows, self.above) != (new.cols, new.rows, new.above)
            || self.links != new.links
            || self.images != new.images
            || self.cells.len() != new.cells.len()
        {
            return None;
        }
        let cols = self.cols.max(1) as usize;
        let rows =
            self.cells.chunks(cols).zip(new.cells.chunks(cols)).enumerate().filter(|(_, (a, b))| a != b).map(|(i, (_, b))| (i as u16, b.to_vec())).collect();
        Some(Rows { rows, cursor: new.cursor, modes: new.modes, offset: new.offset, history: new.history, scrolled: new.scrolled })
    }

    /// The rows sent again, on this screen; false when they do not fit it.
    pub fn apply(&mut self, rows: Rows) -> bool {
        let cols = self.cols.max(1) as usize;
        if rows.rows.iter().any(|(i, cells)| cells.len() != cols || (*i as usize + 1) * cols > self.cells.len()) {
            return false;
        }
        for (i, cells) in rows.rows {
            let at = i as usize * cols;
            self.cells[at..at + cols].clone_from_slice(&cells);
        }
        (self.cursor, self.modes, self.offset, self.history, self.scrolled) = (rows.cursor, rows.modes, rows.offset, rows.history, rows.scrolled);
        true
    }
}

/// Text found: `line` up from the bottom of the screen (0 is its last row), `len` cells from
/// `col`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Match {
    pub line: usize,
    pub col: u16,
    pub len: u16,
}

/// sRGB, 0–255.
pub type Rgb = [u8; 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Colors {
    pub foreground: Rgb,
    pub background: Rgb,
    pub cursor: Rgb,
    pub selection: Rgb,
    /// The 16 named colours.
    pub named: [Rgb; 16],
}

const fn hex(v: u32) -> Rgb {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

impl Default for Colors {
    /// Catppuccin Mocha.
    fn default() -> Self {
        Self {
            foreground: hex(0xcdd6f4),
            background: hex(0x1e1e2e),
            cursor: hex(0xf5e0dc),
            selection: hex(0xb4befe),
            named: [
                hex(0x45475a),
                hex(0xf38ba8),
                hex(0xa6e3a1),
                hex(0xf9e2af),
                hex(0x89b4fa),
                hex(0xf5c2e7),
                hex(0x94e2d5),
                hex(0xbac2de),
                hex(0x585b70),
                hex(0xf38ba8),
                hex(0xa6e3a1),
                hex(0xf9e2af),
                hex(0x89b4fa),
                hex(0xf5c2e7),
                hex(0x94e2d5),
                hex(0xa6adc8),
            ],
        }
    }
}

impl Colors {
    /// Whether the background is a dark one, for programs that ask which scheme this is.
    pub fn dark(&self) -> bool {
        let [r, g, b] = self.background.map(|v| v as u32);
        r * 299 + g * 587 + b * 114 < 128 * 1000
    }

    /// Colour `i` of the 256: the named ones, the 6×6×6 cube and the greys.
    pub fn indexed(&self, i: u8) -> Rgb {
        match i {
            i if i < 16 => self.named[i as usize],
            i if i < 232 => {
                let i = i - 16;
                let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
                [level(i / 36), level(i / 6 % 6), level(i % 6)]
            }
            i => {
                let v = 8 + 10 * (i - 232);
                [v, v, v]
            }
        }
    }
}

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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Screen {
    pub cols: u16,
    pub rows: u16,
    /// Row by row from the top.
    pub cells: Vec<Cell>,
    pub cursor: Cursor,
    pub modes: Modes,
    /// Lines up from the bottom this screen shows, and how many there are to scroll through.
    pub offset: usize,
    pub history: usize,
    /// Rows at the top that lie above the view: `rows` counts them, the cursor's row too.
    pub above: u16,
    /// The hyperlinks' targets the cells point into.
    pub links: Vec<String>,
    /// Lines new output moved this view up by since the last screen, to keep it still while it
    /// looks back.
    pub scrolled: usize,
    /// The pictures its cells show ([`IMAGE_CELL`]).
    pub images: Vec<ImageRef>,
}

/// A cell of a picture (the kitty graphics protocol's Unicode placeholder): its `fg` is the
/// picture's id (`Indexed(n)` is n, `Rgb(r, g, b)` is r·65536 + g·256 + b), and its `extra` has
/// combining marks ([`crate::image`]): the first the row of the picture's grid this
/// cell shows, the second the column, a third the id's highest byte. A cell without them goes on
/// from the cell to its left, as kitty has it: the same row, the next column.
pub const IMAGE_CELL: char = '\u{10EEEE}';

/// A picture the session has: `version` goes up when the same id is given other pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageRef {
    pub id: u32,
    pub version: u32,
    /// Pixels.
    pub width: u32,
    pub height: u32,
    /// The cells it was last put over, which its cells' marks count in; 0 when it was not put
    /// by the terminal (a program wrote the cells itself): then the most the marks tell.
    pub cols: u16,
    pub rows: u16,
}

impl Screen {
    /// The text, row by row with trailing blanks cut.
    pub fn text(&self) -> Vec<String> {
        self.cells[self.above as usize * self.cols as usize..]
            .chunks(self.cols.max(1) as usize)
            .map(|row| {
                let mut s = String::new();
                for c in row.iter().filter(|c| c.flags & flags::WIDE_SPACER == 0) {
                    s.push(c.c);
                    s.extend(c.extra.as_deref());
                }
                s.trim_end().to_owned()
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    pub c: char,
    /// Combining marks after `c`.
    pub extra: Option<String>,
    pub fg: Color,
    pub bg: Color,
    pub flags: u16,
    /// The underline's own colour (SGR 58), else the text's.
    pub underline: Option<Color>,
    /// The hyperlink (OSC 8) it is part of, an index into the screen's `links`.
    pub link: Option<u16>,
}

pub mod flags {
    pub const BOLD: u16 = 1;
    pub const ITALIC: u16 = 1 << 1;
    pub const UNDERLINE: u16 = 1 << 2;
    pub const INVERSE: u16 = 1 << 3;
    pub const DIM: u16 = 1 << 4;
    pub const HIDDEN: u16 = 1 << 5;
    pub const STRIKEOUT: u16 = 1 << 6;
    /// The left half of a double-width character; the next cell is its spacer.
    pub const WIDE: u16 = 1 << 7;
    pub const WIDE_SPACER: u16 = 1 << 8;
    pub const DOUBLE_UNDERLINE: u16 = 1 << 9;
    pub const UNDERCURL: u16 = 1 << 10;
    /// The line goes on in the next row: it was wrapped, not ended.
    pub const WRAPPED: u16 = 1 << 11;
    pub const DOTTED_UNDERLINE: u16 = 1 << 12;
    pub const DASHED_UNDERLINE: u16 = 1 << 13;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Color {
    /// The default foreground or background.
    Foreground,
    Background,
    /// 0–255: the 16 named colours, the cube and the greys.
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cursor {
    pub col: u16,
    pub row: u16,
    pub shape: CursorShape,
    pub visible: bool,
    pub blinking: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CursorShape {
    Block,
    Underline,
    Beam,
}

/// What the program asked of the terminal that changes how keys are sent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Modes {
    pub app_cursor: bool,
    pub app_keypad: bool,
    pub bracketed_paste: bool,
    pub alt_screen: bool,
    /// The program wants clicks (and maybe motion) as escape sequences.
    pub mouse: bool,
    pub mouse_motion: bool,
    pub sgr_mouse: bool,
    /// The kitty keyboard protocol's flags the program turned on (`kitty::*`).
    pub kitty: u8,
    /// Motion with a button held is wanted (1002); `mouse_motion` is any motion (1003).
    pub mouse_drag: bool,
    /// The mouse's place is wanted in pixels (1016), in the SGR form.
    pub sgr_pixels: bool,
}

/// The kitty keyboard protocol's progressive enhancements.
pub mod kitty {
    pub const DISAMBIGUATE: u8 = 1;
    pub const EVENT_TYPES: u8 = 2;
    pub const ALTERNATE_KEYS: u8 = 4;
    pub const ALL_AS_ESCAPES: u8 = 8;
    pub const ASSOCIATED_TEXT: u8 = 16;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(text: &[&str]) -> Screen {
        let cols = text[0].chars().count() as u16;
        let cells = text
            .iter()
            .flat_map(|row| row.chars().map(|c| Cell { c, extra: None, fg: Color::Foreground, bg: Color::Background, flags: 0, underline: None, link: None }))
            .collect();
        let cursor = Cursor { col: 0, row: 0, shape: CursorShape::Block, visible: true, blinking: false };
        Screen {
            cols,
            rows: text.len() as u16,
            cells,
            cursor,
            modes: Modes::default(),
            offset: 0,
            history: 0,
            above: 0,
            links: vec![],
            scrolled: 0,
            images: vec![],
        }
    }

    #[test]
    fn only_the_rows_that_changed_go_and_make_the_same_screen() {
        let a = screen(&["abc", "def", "ghi"]);
        let mut b = screen(&["abc", "dXf", "ghi"]);
        b.cursor.col = 2;
        let rows = a.rows_to(&b).unwrap();
        assert_eq!(rows.rows.len(), 1);
        assert_eq!(rows.rows[0].0, 1);
        let mut c = a.clone();
        assert!(c.apply(rows));
        assert_eq!(c, b);
        assert!(a.rows_to(&screen(&["abcd", "efgh", "ijkl"])).is_none(), "another size goes whole");
    }
}
