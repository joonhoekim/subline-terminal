//! What the daemon and its clients say to each other: messages, each a little-endian u32
//! length and then postcard, over a Unix socket that outlives the login session.

use std::{
    io::{self, Read, Write},
    path::PathBuf,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

#[cfg(unix)]
pub use std::os::unix::net::{UnixListener as Listener, UnixStream as Stream};
#[cfg(windows)]
pub use uds_windows::{UnixListener as Listener, UnixStream as Stream};

/// Bumped whenever a message changes; a client and a daemon of other versions do not talk.
pub const VERSION: u32 = 19;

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
    /// Stays the first request in every version, unchanged.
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
    /// clients come back.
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
    /// This client has the keys (true) or lost them: the session it shows takes its size, and
    /// its bells, notifications and clipboard go to it.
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
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Notice {
    /// Stays the first notice in every version, unchanged: the protocol, and the daemon's
    /// program as it was on disk when it started (see [`stamp`]).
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
        if (self.cols, self.rows, self.above) != (new.cols, new.rows, new.above) || self.links != new.links || self.cells.len() != new.cells.len() {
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
    pub focus_events: bool,
    /// The kitty keyboard protocol's flags the program turned on (`kitty::*`).
    pub kitty: u8,
    /// Motion with a button held is wanted (1002); `mouse_motion` is any motion (1003).
    pub mouse_drag: bool,
}

/// The kitty keyboard protocol's progressive enhancements.
pub mod kitty {
    pub const DISAMBIGUATE: u8 = 1;
    pub const EVENT_TYPES: u8 = 2;
    pub const ALTERNATE_KEYS: u8 = 4;
    pub const ALL_AS_ESCAPES: u8 = 8;
    pub const ASSOCIATED_TEXT: u8 = 16;
}

/// bash's integration, which the daemon gives every bash it starts after the user's ~/.bashrc
/// (and `subline-terminal shell-integration bash` prints): prompt marks (OSC 133) and the folder
/// (OSC 7) for jumping between commands and opening new windows there; the prompt itself from
/// `subline-terminal prompt` (the settings' prompt.theme), or as bash had it when that says
/// nothing ("shell"); the last command's status and time for it; a key ([`REDRAW`]) to draw
/// the prompt again; where a command starts and how it ended (133 C, D).
pub const BASH: &str = r#"if [ "$TERM_PROGRAM" = subline-terminal ] && [ "${__st_on:-0}" -lt 3 ]; then
    # Over an older integration: its hooks stay, the functions are redefined.
    if [ -z "${__st_on:-}" ]; then
        __st_own=$PS1
        PS0='${PS1:$((__st_t0=${EPOCHREALTIME/./}, 0)):0}'"${PS0:-}"
        PROMPT_COMMAND="__st_status${PROMPT_COMMAND:+;$PROMPT_COMMAND};__st_prompt"
    fi
    # A command starts: its mark, before what it writes.
    [[ ${PS0:-} == *'133;C'* ]] || PS0='\e]133;C\a'"${PS0:-}"
    __st_on=3
    __st_bin=${SUBLINE_TERMINAL_BIN:-subline-terminal}
    __st_status() {
        __st_s=$?
        __st_d=
        if [ -n "${__st_t0:-}" ]; then
            __st_d=$(( (${EPOCHREALTIME/./} - __st_t0) / 1000 ))
            __st_t0=
            printf '\e]133;D;%s\a' "$__st_s"
        fi
        printf '\e]7;file://%s%s\a' "${HOSTNAME:-}" "${PWD// /%20}"
        return $__st_s
    }
    __st_prompt() {
        local p
        # A prompt the shell's own setup made since (as starship's does each time) is its own.
        [ "$PS1" != "${__st_set:-}" ] && __st_own=$PS1
        # Drawn again (the terminal's key, below): the old prompt's rows go first.
        if [ -n "${__st_again:-}" ]; then
            local old=${__st_set@P}
            local rows=${old//[!$'\n']/}
            printf '\e[%dA\r\e[J' $(( ${#rows} + 1 ))
            __st_again=
        fi
        p=$("$__st_bin" prompt --status "$__st_s" --duration "${__st_d:-}" 2>/dev/null) || p=
        PS1='\[\e]133;A;redo\a\]'"${p:-$__st_own}"'\[\e]133;B\a\]'
        __st_set=$PS1
    }
    # The terminal's key to draw the prompt again: the line typed is put aside, an empty line
    # accepted (a new prompt), the line given back where the cursor was.
    __st_aside() { __st_line=$READLINE_LINE __st_point=$READLINE_POINT READLINE_LINE= READLINE_POINT=0 __st_again=1; }
    __st_back() { READLINE_LINE=$__st_line READLINE_POINT=$__st_point; }
    for __st_m in emacs vi-insert; do
        bind -m $__st_m -x '"\e[57401~": __st_aside' 2>/dev/null
        bind -m $__st_m '"\e[57402~": accept-line' 2>/dev/null
        bind -m $__st_m -x '"\e[57403~": __st_back' 2>/dev/null
        bind -m $__st_m '"\e[57400~": "\e[57401~\e[57402~\e[57403~"' 2>/dev/null
    done
fi
"#;

/// PowerShell's integration, which the daemon gives every PowerShell it starts after the user's
/// profile (and `subline-terminal shell-integration powershell` prints): the prompt's marks
/// (OSC 133, with the last command's status, and where a command starts when PSReadLine reads
/// it) and the folder (OSC 7) around the prompt the user has.
pub const POWERSHELL: &str = r#"if ($env:TERM_PROGRAM -eq 'subline-terminal' -and -not $global:__st_on) {
    $global:__st_on = $true
    $global:__st_own = $function:prompt
    function global:prompt {
        $status = if ($?) { 0 } elseif ($global:LASTEXITCODE) { $global:LASTEXITCODE } else { 1 }
        $code = $global:LASTEXITCODE
        $e = [char]27; $a = [char]7
        $out = if ($global:__st_ran) { "$e]133;D;$status$a" } else { '' }
        $global:__st_ran = $true
        $here = $ExecutionContext.SessionState.Path.CurrentLocation
        if ($here.Provider.Name -eq 'FileSystem' -and -not $here.ProviderPath.StartsWith('\\')) {
            $out += "$e]7;file://$env:COMPUTERNAME/" + ($here.ProviderPath -replace '\\', '/' -replace '%', '%25' -replace ' ', '%20') + $a
        }
        $own = & $global:__st_own
        $global:LASTEXITCODE = $code
        "$out$e]133;A$a$own$e]133;B$a"
    }
    if (Test-Path Function:\PSConsoleHostReadLine) {
        $global:__st_read = $function:PSConsoleHostReadLine
        function global:PSConsoleHostReadLine {
            $line = & $global:__st_read
            [Console]::Write("$([char]27)]133;C$([char]7)")
            $line
        }
    }
}
"#;

/// What the daemon types to a shell at its prompt to have the prompt drawn again.
/// What a terminal is put back to before a session is drawn on it as bytes and after: the main
/// screen, no mouse, paste, focus or kitty keyboard reports, normal cursor keys and keypad, the
/// cursor shown, plain text.
pub const RESET: &str = "\x1b[?1049l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?2004l\x1b[?1004l\x1b[=0;1u\x1b[?1l\x1b>\x1b[?25h\x1b[0 q\x1b[0m";

pub const REDRAW: &[u8] = b"\x1b[57400~";

/// `$SUBLINE_TERMINAL_SOCKET`, else `$XDG_STATE_HOME/subline-terminal/sock`: not under
/// `/run/user`, which goes when the last login session ends. On Windows under `%LOCALAPPDATA%`.
pub fn socket_path() -> PathBuf {
    if let Some(path) = std::env::var_os("SUBLINE_TERMINAL_SOCKET") {
        return path.into();
    }
    #[cfg(windows)]
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("subline-terminal").join("sock");
    }
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state"));
    state.join("subline-terminal/sock")
}

/// The socket's folder, made if missing, readable by its owner only.
pub fn socket_dir() -> io::Result<PathBuf> {
    let path = socket_path();
    let dir = path.parent().ok_or_else(|| io::Error::other("socket path has no folder"))?.to_owned();
    std::fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    std::fs::set_permissions(&dir, <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o700))?;
    Ok(dir)
}

pub fn write<T: Serialize>(out: &mut impl Write, message: &T) -> io::Result<()> {
    let body = postcard::to_stdvec(message).map_err(io::Error::other)?;
    let mut frame = Vec::with_capacity(4 + body.len());
    frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
    frame.extend_from_slice(&body);
    out.write_all(&frame)
}

/// The next message, or `None` when the other side has gone.
pub fn read<T: DeserializeOwned>(input: &mut impl Read) -> io::Result<Option<T>> {
    let mut len = [0u8; 4];
    match input.read_exact(&mut len) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_le_bytes(len) as usize;
    if len > 64 << 20 {
        return Err(io::Error::other("message too long"));
    }
    let mut body = vec![0; len];
    input.read_exact(&mut body)?;
    postcard::from_bytes(&body).map(Some).map_err(io::Error::other)
}

/// A connection to the daemon, which says hello in the same version.
pub fn connect() -> io::Result<Stream> {
    hello(Stream::connect(socket_path())?).map(|(stream, _)| stream).map_err(Into::into)
}

/// A connection to the daemon, started when none answers (`$SUBLINE_TERMINALD`, else
/// `subline-terminald` beside this program, else on PATH) and upgraded when its program on disk
/// is not the one running: it becomes the new one and keeps its sessions.
pub fn connect_or_start() -> io::Result<Stream> {
    let stream = match Stream::connect(socket_path()) {
        Ok(stream) => stream,
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused) => {
            start_daemon()?;
            wait_for_daemon()?
        }
        Err(e) => return Err(e),
    };
    let program = which(&daemon_program(), std::env::var_os("PATH").as_deref());
    let wanted = program.as_deref().map(stamp).unwrap_or_default();
    let greeted = hello(stream);
    #[cfg(windows)]
    let same_version = greeted.is_ok();
    match greeted {
        Ok((stream, build)) if wanted.is_empty() || build == wanted => Ok(stream),
        Err(Mismatch::Version(theirs, _)) if newer(theirs) => Err(io::Error::other(format!(
            "the daemon speaks version {theirs}, newer than this subline-terminal's {VERSION}: open a new window (the sessions go on)"
        ))),
        Ok((mut stream, _)) | Err(Mismatch::Version(_, mut stream)) => {
            let Some(program) = program else { return Err(io::Error::other("no subline-terminald to upgrade to")) };
            write(&mut stream, &Request::Upgrade { program })?;
            // The daemon closes every connection as it execs (on Windows, as it ends).
            stream.set_read_timeout(Some(Duration::from_secs(5)))?;
            while let Ok(Some(notice)) = read::<Notice>(&mut stream) {
                if let Notice::Error(err) = notice {
                    // A Windows daemon with sessions running stays: one of this version will do.
                    #[cfg(windows)]
                    if same_version {
                        stream.set_read_timeout(None)?;
                        return Ok(stream);
                    }
                    return Err(io::Error::other(err));
                }
            }
            #[cfg(windows)]
            start_daemon()?;
            hello(wait_for_daemon()?).map(|(stream, _)| stream).map_err(Into::into)
        }
        Err(e) => Err(e.into()),
    }
}

/// A daemon of protocol `theirs` is newer than this client: it is not taken back to this
/// client's daemon, which another install (as nix's, each in a folder of its own) left behind.
fn newer(theirs: u32) -> bool {
    theirs > VERSION
}

fn wait_for_daemon() -> io::Result<Stream> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match Stream::connect(socket_path()) {
            Ok(stream) => return Ok(stream),
            Err(e) if Instant::now() > deadline => return Err(e),
            Err(_) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

pub enum Mismatch {
    /// A daemon of another protocol that can still be asked to upgrade (3 and later).
    Version(u32, Stream),
    Other(io::Error),
}

impl From<Mismatch> for io::Error {
    fn from(m: Mismatch) -> Self {
        match m {
            Mismatch::Version(v, _) => io::Error::other(format!("the daemon speaks version {v}, this is {VERSION}")),
            Mismatch::Other(e) => e,
        }
    }
}

impl From<io::Error> for Mismatch {
    fn from(e: io::Error) -> Self {
        Mismatch::Other(e)
    }
}

/// Says hello; the daemon's build when it speaks this version.
pub fn hello(mut stream: Stream) -> Result<(Stream, String), Mismatch> {
    write(&mut stream, &Request::Hello { version: VERSION })?;
    match read::<Notice>(&mut stream) {
        Ok(Some(Notice::Hello { version, build })) if version == VERSION => {
            write(&mut stream, &Request::Environment(environment()))?;
            Ok((stream, build))
        }
        Ok(Some(Notice::Hello { version, .. })) if version >= 3 => Err(Mismatch::Version(version, stream)),
        Ok(other) => Err(Mismatch::Other(io::Error::other(format!(
            "the daemon is too old to upgrade itself ({other:?}): end its sessions (subline-terminal kill) or the daemon"
        )))),
        Err(_) => Err(Mismatch::Other(io::Error::other(
            "the daemon is too old to upgrade itself: end its sessions with the old subline-terminal, or stop subline-terminald",
        ))),
    }
}

/// The settings' `shell` in the environment a client sends, for the daemon to start sessions
/// with; never in a session's own.
pub const SHELL_VAR: &str = "SUBLINE_TERMINAL_SHELL";

static SHELL: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// The shell this process's connections ask for (empty: the daemon's own choice).
pub fn set_shell(command: &str) {
    *SHELL.lock().unwrap_or_else(|e| e.into_inner()) = command.trim().to_owned();
}

/// This process's environment as `Request::Environment` carries it, with the shell asked for.
pub fn environment() -> Vec<Vec<u8>> {
    with_shell(std::env::vars_os().map(|(k, v)| [os_bytes(&k), b"=".to_vec(), os_bytes(&v)].concat()).collect())
}

/// The variables a `Request::Environment` carries, as `environment` made them.
pub fn parse_environment(vars: &[Vec<u8>]) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    vars.iter()
        .filter_map(|v| {
            let at = v.iter().position(|&b| b == b'=')?;
            Some((os_string(&v[..at]), os_string(&v[at + 1..])))
        })
        .collect()
}

/// `env` with the shell this process asks for in place of any it had.
pub fn with_shell(mut env: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    let key = format!("{SHELL_VAR}=");
    env.retain(|v| !v.starts_with(key.as_bytes()));
    let shell = SHELL.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if !shell.is_empty() {
        env.push(format!("{key}{shell}").into_bytes());
    }
    env
}

/// A command line as its words: spaces part them, `"…"` and `'…'` keep them in one, `\"` is a
/// quote. Backslashes stay as they are, for Windows' paths.
pub fn words(line: &str) -> Vec<String> {
    let (mut out, mut word, mut started, mut quote) = (Vec::new(), String::new(), false, None);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (q, '\\') if q != Some('\'') && chars.peek() == Some(&'"') => {
                chars.next();
                word.push('"');
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if std::mem::take(&mut started) {
                    out.push(std::mem::take(&mut word));
                }
            }
            (None, '"' | '\'') => {
                quote = Some(c);
                started = true;
            }
            (Some(q), c) if c == q => quote = None,
            (_, c) => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        out.push(word);
    }
    out
}

/// A program and its arguments as the settings write them: a program's whole path, spaces and
/// all, or `words`.
pub fn command(line: &str) -> Vec<String> {
    let line = line.trim();
    if line.is_empty() {
        return Vec::new();
    }
    let whole = std::path::Path::new(line);
    if whole.is_absolute() && whole.is_file() { vec![line.to_owned()] } else { words(line) }
}

/// The bytes of an OS string as `Request::Environment` carries them: as they are on Unix, UTF-8
/// on Windows.
pub fn os_bytes(s: &std::ffi::OsStr) -> Vec<u8> {
    #[cfg(unix)]
    return std::os::unix::ffi::OsStrExt::as_bytes(s).to_owned();
    #[cfg(windows)]
    return s.to_string_lossy().into_owned().into_bytes();
}

pub fn os_string(bytes: &[u8]) -> std::ffi::OsString {
    #[cfg(unix)]
    return <std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(bytes).to_owned();
    #[cfg(windows)]
    return String::from_utf8_lossy(bytes).into_owned().into();
}

/// `program` as a file: itself when it has a folder, else found on `path`; on Windows, with
/// PATHEXT's endings when it has none.
pub fn which(program: &std::path::Path, path: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    let candidates = |p: PathBuf| {
        #[cfg(windows)]
        let more: Vec<PathBuf> = match p.extension() {
            Some(_) => Vec::new(),
            None => {
                let exts = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
                exts.split(';')
                    .filter(|e| !e.is_empty())
                    .map(|e| {
                        let mut name = p.clone().into_os_string();
                        name.push(e);
                        name.into()
                    })
                    .collect()
            }
        };
        #[cfg(unix)]
        let more: Vec<PathBuf> = Vec::new();
        std::iter::once(p).chain(more)
    };
    if program.components().count() > 1 {
        return candidates(program.to_owned()).find(|p| p.is_file());
    }
    std::env::split_paths(path?).flat_map(|d| candidates(d.join(program))).find(|p| p.is_file())
}

/// A program file's size and modification time: another install changes it.
pub fn stamp(path: &std::path::Path) -> String {
    let Ok(m) = std::fs::metadata(path) else { return String::new() };
    let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).unwrap_or_default();
    format!("{}-{}.{}", m.len(), t.as_secs(), t.subsec_nanos())
}

/// When the daemon went for a build other than this client's, the client that belongs to it:
/// `subline-terminal` on `path` (PATH), when the daemon beside it is the one running (or, of a newer
/// protocol, any other). An install that puts each build in a folder of its own (nix's) leaves
/// the old client's folder as it was, so the client cannot find the new one beside itself.
pub fn client_of_running_daemon(own: &std::path::Path, path: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    // An upgrade keeps the socket listening across the exec: one try, so a daemon that died
    // costs the window no wait before it starts another.
    let stream = Stream::connect(socket_path()).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let running = match hello(stream) {
        Ok((_, build)) => Some(build),
        Err(Mismatch::Version(theirs, _)) if newer(theirs) => None,
        Err(_) => return None,
    };
    let mine = which(&daemon_program(), path).map(|p| stamp(&p)).unwrap_or_default();
    if running.as_deref() == Some(mine.as_str()) {
        return None;
    }
    let client = which(std::path::Path::new(CLIENT), path)?.canonicalize().ok()?;
    if own.canonicalize().ok().as_deref() == Some(client.as_path()) {
        return None;
    }
    let beside = stamp(&client.parent()?.join(DAEMON));
    match running {
        Some(build) => (beside == build).then_some(client),
        None => (beside != mine).then_some(client),
    }
}

const CLIENT: &str = if cfg!(windows) { "subline-terminal.exe" } else { "subline-terminal" };

const DAEMON: &str = if cfg!(windows) { "subline-terminald.exe" } else { "subline-terminald" };

pub fn daemon_program() -> PathBuf {
    if let Some(program) = std::env::var_os("SUBLINE_TERMINALD") {
        return program.into();
    }
    std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join(DAEMON))).filter(|p| p.is_file()).unwrap_or_else(|| DAEMON.into())
}

/// Started in a session of its own with nothing open, so that the window or the shell that
/// asked can go without it.
#[cfg(all(unix, not(target_os = "macos")))]
fn start_daemon() -> io::Result<()> {
    use std::{
        os::unix::process::CommandExt,
        process::{Command, Stdio},
    };

    let mut command = Command::new(daemon_program());
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // Safety: setsid is async-signal-safe and only changes the child.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = command.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Without a console, out of the job of what started it (a terminal may end its job's
/// processes as it closes) where the job lets it go, and in the home folder: Windows keeps the
/// folder a process is in from being removed. It inherits no handle: std's spawn would hand it
/// every inheritable one, the pipe a shell reads the client's output through among them, and
/// that pipe would not close while the daemon lives.
#[cfg(windows)]
fn start_daemon() -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{
            CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DETACHED_PROCESS, PROCESS_INFORMATION,
            STARTUPINFOW,
        },
    };

    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain([0]).collect::<Vec<u16>>();
    let home = std::env::var_os("USERPROFILE").filter(|h| std::path::Path::new(h).is_dir()).map(|h| wide(&h));
    let mut line = std::ffi::OsString::from("\"");
    line.push(daemon_program());
    line.push("\"");
    let spawn = |flags| {
        let mut line = wide(&line);
        // Safety: the strings are NUL-terminated and outlive the call; the handles it gives are closed.
        unsafe {
            let mut startup: STARTUPINFOW = std::mem::zeroed();
            startup.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
            let mut info: PROCESS_INFORMATION = std::mem::zeroed();
            let made = CreateProcessW(
                std::ptr::null(),
                line.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                flags | CREATE_UNICODE_ENVIRONMENT,
                std::ptr::null(),
                home.as_ref().map_or(std::ptr::null(), |h| h.as_ptr()),
                &startup,
                &mut info,
            );
            if made == 0 {
                return Err(io::Error::last_os_error());
            }
            CloseHandle(info.hThread);
            CloseHandle(info.hProcess);
            Ok(())
        }
    };
    let flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
    spawn(flags | CREATE_BREAKAWAY_FROM_JOB).or_else(|_| spawn(flags))
}

/// As elsewhere, and responsible for itself: macOS asks that process about privacy (the local
/// network), and an app that started it and quit can no longer be asked.
#[cfg(target_os = "macos")]
fn start_daemon() -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};

    const POSIX_SPAWN_SETSID: libc::c_short = 0x0400;
    unsafe extern "C" {
        fn responsibility_spawnattrs_setdisclaim(attrs: *mut libc::posix_spawnattr_t, disclaim: libc::c_int) -> libc::c_int;
        static environ: *const *mut libc::c_char;
    }
    let check = |r: libc::c_int| if r == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(r)) };
    let program = CString::new(daemon_program().as_os_str().as_bytes())?;
    let null = c"/dev/null";
    let argv = [program.as_ptr() as *mut libc::c_char, std::ptr::null_mut()];
    // Safety: the attributes and file actions are initialised before use and destroyed after;
    // the strings outlive the call.
    let pid = unsafe {
        let mut attrs: libc::posix_spawnattr_t = std::ptr::null_mut();
        let mut actions: libc::posix_spawn_file_actions_t = std::ptr::null_mut();
        check(libc::posix_spawnattr_init(&mut attrs))?;
        check(libc::posix_spawn_file_actions_init(&mut actions))?;
        let spawned = (|| {
            check(libc::posix_spawnattr_setflags(&mut attrs, POSIX_SPAWN_SETSID | libc::POSIX_SPAWN_CLOEXEC_DEFAULT as libc::c_short))?;
            check(responsibility_spawnattrs_setdisclaim(&mut attrs, 1))?;
            for (fd, flags) in [(0, libc::O_RDONLY), (1, libc::O_WRONLY), (2, libc::O_WRONLY)] {
                check(libc::posix_spawn_file_actions_addopen(&mut actions, fd, null.as_ptr(), flags, 0))?;
            }
            let mut pid = 0;
            check(libc::posix_spawn(&mut pid, program.as_ptr(), &actions, &attrs, argv.as_ptr(), environ))?;
            Ok::<_, io::Error>(pid)
        })();
        libc::posix_spawn_file_actions_destroy(&mut actions);
        libc::posix_spawnattr_destroy(&mut attrs);
        spawned?
    };
    std::thread::spawn(move || {
        let mut status = 0;
        // Safety: waits for the child spawned above, reaping it.
        unsafe { libc::waitpid(pid, &mut status, 0) };
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_daemon_of_an_older_protocol_is_upgraded_to_this_ones() {
        assert!(newer(VERSION + 1));
        assert!(!newer(VERSION));
        assert!(!newer(VERSION - 1));
    }
    #[cfg(windows)]
    use std::path::Path;

    fn screen(text: &[&str]) -> Screen {
        let cols = text[0].chars().count() as u16;
        let cells = text
            .iter()
            .flat_map(|row| row.chars().map(|c| Cell { c, extra: None, fg: Color::Foreground, bg: Color::Background, flags: 0, underline: None, link: None }))
            .collect();
        let cursor = Cursor { col: 0, row: 0, shape: CursorShape::Block, visible: true, blinking: false };
        Screen { cols, rows: text.len() as u16, cells, cursor, modes: Modes::default(), offset: 0, history: 0, above: 0, links: vec![], scrolled: 0 }
    }

    #[test]
    fn a_command_line_parts_at_spaces_but_not_in_quotes_and_keeps_backslashes() {
        let w = |s: &str| words(s);
        assert_eq!(w("  zsh   -l "), ["zsh", "-l"]);
        assert_eq!(w(r#""C:\Program Files\Git\bin\bash.exe" --login"#), [r"C:\Program Files\Git\bin\bash.exe", "--login"]);
        assert_eq!(w(r"wsl.exe ~ \\server\share C:\x\y"), ["wsl.exe", "~", r"\\server\share", r"C:\x\y"]);
        assert_eq!(w("pwsh -Command 'Write-Host \"hi there\"'"), ["pwsh", "-Command", "Write-Host \"hi there\""]);
        assert_eq!(w(r#"say \"quoted\" "a\"b" ''"#), ["say", "\"quoted\"", "a\"b", ""]);
        assert_eq!(w(r#"open --args"one two"x "unclosed rest"#), ["open", "--argsone twox", "unclosed rest"]);
        assert!(w(" \t ").is_empty());
    }

    #[test]
    fn a_whole_path_with_spaces_is_one_program() {
        let dir = std::env::temp_dir().join(format!("subline-terminal-command {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("a program");
        std::fs::write(&program, "").unwrap();
        let line = program.display().to_string();
        assert_eq!(command(&format!(" {line} ")), [line.clone()]);
        assert_eq!(command(&format!("{line} -x")).len(), 4, "not a file: words");
        assert!(command("  ").is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_shell_asked_for_goes_with_the_environment_in_place_of_one_there() {
        let env = vec![b"A=1".to_vec(), format!("{SHELL_VAR}=old").into_bytes()];
        set_shell(" zsh -l ");
        assert_eq!(with_shell(env.clone()), [b"A=1".to_vec(), format!("{SHELL_VAR}=zsh -l").into_bytes()]);
        set_shell("");
        assert_eq!(with_shell(env), [b"A=1".to_vec()]);
    }

    #[test]
    fn the_environment_sent_reads_back_as_its_variables() {
        let vars = vec![b"A=1".to_vec(), b"B=x=y".to_vec(), b"EMPTY=".to_vec(), b"NOEQUALS".to_vec()];
        let pair = |k: &str, v: &str| (std::ffi::OsString::from(k), std::ffi::OsString::from(v));
        assert_eq!(parse_environment(&vars), [pair("A", "1"), pair("B", "x=y"), pair("EMPTY", "")]);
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

    #[cfg(windows)]
    #[test]
    fn programs_are_found_on_the_path_without_their_ending() {
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let found = which(Path::new("cmd"), Some(system.as_os_str())).unwrap();
        assert!(found.to_string_lossy().eq_ignore_ascii_case(&system.join("cmd.exe").to_string_lossy()), "{found:?}");
        assert!(which(Path::new("no-such-program"), Some(system.as_os_str())).is_none());
        assert!(which(&system.join("cmd"), None).is_some(), "a path, without PATH");
    }
}
