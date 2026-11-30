//! What the terminal's parser leaves alone, picked out of the output as it is read:
//! notifications (OSC 9 of iTerm2, 777 of urxvt's `notify`, 99 of kitty), the shell's folder
//! (OSC 7), and its prompts (OSC 133), which are written on into the stream (left too) as a
//! hyperlink of our own so the terminal keeps them on the prompt's cells, through scrolling and reflow; the
//! link carries how the command before ended (133 D) and how long it took (from 133 C).
//! And what the parser does not know and lets go by: the modes this terminal keeps itself
//! (2031, 2048, 1016), questions it answers (XTVERSION, the colour scheme, a cell's size,
//! XTGETTCAP, DECRQSS), and a program's progress (OSC 9;4).

use base64::Engine;
use subline_terminal_proto::{Activity, Progress, ProgressKind};

/// An OSC longer than this is not one of ours and is let through.
const LONGEST: usize = 4096;

/// The hyperlink a prompt's cells carry.
pub const PROMPT: &str = "subline-terminal:prompt";
const PROMPT_END: &[u8] = b"\x1b]8;;\x1b\\";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    Notify(String, String),
    Cwd(std::path::PathBuf),
    /// One of [`MODES`] set or reset.
    Mode(u16, bool),
    /// The terminal was reset (RIS, DECSTR): those modes are off.
    Reset,
    Ask(Ask),
    Progress(Option<Progress>),
    Told(Told),
    /// A command the shell ran ended (133 D) this many milliseconds after it started, and how.
    Ended(Option<i32>, u64),
}

/// What a program says it is doing (OSC 7501): no state takes what it said away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Told {
    pub state: Option<Activity>,
    pub note: String,
    pub progress: Option<u8>,
}

/// The private modes the daemon keeps, the parser not knowing them: the colour scheme's
/// changes told (2031), the size's changes told in band (2048), the mouse in pixels (1016).
pub const MODES: [u16; 3] = [2031, 2048, 1016];

/// A question the daemon answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// `CSI ? 996 n`: dark or light.
    Scheme,
    /// `CSI > q`: the terminal's name and version.
    Version,
    /// `CSI 16 t`: a cell in pixels.
    CellSize,
    /// `DCS + q NAMES ST`: terminfo capabilities, their names in hex.
    Caps(String),
    /// `DCS $ q SETTING ST`.
    Setting(String),
    /// `OSC 7501 ; ? ST`: whether what programs say they are doing is read.
    Status,
}

/// A control or device control string's parameters are kept this far.
const PARAMS: usize = 256;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum State {
    #[default]
    Ground,
    Esc,
    Osc,
    OscEsc,
    /// An OSC too long to hold, going on as it comes until it ends.
    OscLong,
    OscLongEsc,
    Csi,
    Dcs,
    DcsEsc,
}

#[derive(Default)]
pub struct Scan {
    state: State,
    /// The escape being read, held back until it is known whether it passes as it is.
    held: Vec<u8>,
    /// The control sequence or device control string going by, what of it is kept.
    params: Vec<u8>,
    /// kitty's title waiting for its body.
    title: Option<String>,
    /// A prompt's mark is open: the shell's next mark or line ends it.
    prompt: bool,
    /// A prompt began and its mark waits for the prompt's first character: a prompt that starts
    /// with a line break (starship's) would leave a mark on no cell.
    pending: Option<Mark>,
    /// Between a prompt's start and its end (133 A to B), and whether a line broke after its mark:
    /// then what is typed is on a row of its own and is marked too.
    in_prompt: bool,
    broke: bool,
    /// What is typed after a prompt of many lines is marked: the next line ends it.
    typing: bool,
    /// The column output has reached on its line, as far as it can be told from the bytes, and a
    /// character's bytes not all come yet: where a prompt ends (133 B) is kept in the typed mark.
    col: usize,
    partial: Vec<u8>,
    /// A command started (133 C), and when.
    ran: Option<std::time::Instant>,
    /// How the last command ended and how long it ran, for the next prompt's mark.
    ended: Option<(Option<i32>, Option<u64>)>,
    /// Prompts marked so far.
    prompts: u64,
}

/// What a prompt's mark says: whether its shell draws it again on the terminal's key, how the
/// command before it ended and how long it ran (milliseconds), and its number in the session.
/// `typed` marks what was typed after a prompt of many lines instead.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mark {
    pub redo: bool,
    pub typed: bool,
    /// The column the typed text starts at.
    pub at: Option<usize>,
    pub status: Option<i32>,
    pub ms: Option<u64>,
    pub n: Option<u64>,
}

impl Mark {
    pub fn uri(&self) -> String {
        let mut parts = Vec::new();
        if self.redo {
            parts.push("redo".to_owned());
        }
        if self.typed {
            parts.push("typed".to_owned());
        }
        parts.extend(self.at.map(|at| format!("at={at}")));
        parts.extend(self.status.map(|s| format!("status={s}")));
        parts.extend(self.ms.map(|ms| format!("ms={ms}")));
        parts.extend(self.n.map(|n| format!("n={n}")));
        if parts.is_empty() { PROMPT.to_owned() } else { format!("{PROMPT}?{}", parts.join("&")) }
    }
}

/// A link's mark when it is a prompt's.
pub fn mark(uri: &str) -> Option<Mark> {
    let rest = uri.strip_prefix(PROMPT)?;
    let query = match rest.strip_prefix('?') {
        Some(q) => q,
        None if rest.is_empty() => "",
        None => return None,
    };
    let mut mark = Mark::default();
    for part in query.split('&') {
        match part.split_once('=') {
            Some(("status", v)) => mark.status = v.parse().ok(),
            Some(("ms", v)) => mark.ms = v.parse().ok(),
            Some(("n", v)) => mark.n = v.parse().ok(),
            Some(("at", v)) => mark.at = v.parse().ok(),
            _ => {
                mark.redo |= part == "redo";
                mark.typed |= part == "typed";
            }
        }
    }
    Some(mark)
}

impl Scan {
    /// Between escapes and characters: nothing begun is waiting for the rest of it.
    fn quiet(&self) -> bool {
        self.state == State::Ground && self.held.is_empty() && self.partial.is_empty()
    }

    /// Reads output on into `out`, the stream the terminal is to see, telling what was found.
    pub fn feed(&mut self, bytes: &[u8], out: &mut Vec<u8>, found: &mut impl FnMut(Found)) {
        for &b in bytes {
            if self.state == State::Ground && b == b'\n' && self.in_prompt && self.pending.is_none() {
                self.broke = true;
            }
            if self.state == State::Ground {
                self.column(b);
            }
            if self.state == State::Ground
                && !matches!(b, b'\r' | b'\n')
                && let Some(mark) = self.pending.take()
            {
                out.extend_from_slice(format!("\x1b]8;id=prompt;{}\x1b\\", mark.uri()).as_bytes());
                self.prompt = true;
            }
            match (self.state, b) {
                (State::Ground, 0x1b) => {
                    self.held.push(b);
                    self.state = State::Esc;
                }
                (State::Ground, b'\r' | b'\n') if self.prompt => {
                    self.prompt = false;
                    out.extend_from_slice(PROMPT_END);
                    out.push(b);
                }
                (State::Ground, b'\n') if self.typing => {
                    self.typing = false;
                    out.extend_from_slice(PROMPT_END);
                    out.push(b);
                }
                (State::Ground, _) => out.push(b),
                (State::Esc, b']') => {
                    self.held.push(b);
                    self.state = State::Osc;
                }
                // Another escape begins: the first goes on alone.
                (State::Esc, 0x1b) => out.append(&mut std::mem::replace(&mut self.held, vec![b])),
                // An escape's intermediate bytes (\e(B, which `tput sgr0` gives) are part of it.
                (State::Esc, 0x20..=0x2f) => self.held.push(b),
                // A control sequence goes on as it is; its bytes are not text in the line.
                (State::Esc, b'[') => {
                    self.held.push(b);
                    out.append(&mut self.held);
                    self.params.clear();
                    self.state = State::Csi;
                }
                (State::Csi, _) => {
                    out.push(b);
                    if (0x40..=0x7e).contains(&b) {
                        self.state = State::Ground;
                        self.control(b, found);
                    } else if self.params.len() < PARAMS {
                        self.params.push(b);
                    }
                }
                (State::Esc, b'P') if self.held.len() == 1 => {
                    self.held.push(b);
                    out.append(&mut self.held);
                    self.params.clear();
                    self.state = State::Dcs;
                }
                (State::Dcs, 0x1b) => {
                    self.held.push(b);
                    self.state = State::DcsEsc;
                }
                (State::Dcs, _) => {
                    out.push(b);
                    if self.params.len() < PARAMS {
                        self.params.push(b);
                    }
                }
                (State::DcsEsc, b'\\') => {
                    self.held.push(b);
                    out.append(&mut self.held);
                    self.state = State::Ground;
                    self.device(found);
                }
                // Another escape cut the string short.
                (State::DcsEsc, _) => {
                    self.state = State::Esc;
                    self.feed(&[b], out, found);
                }
                (State::Esc, _) => {
                    if b == b'c' && self.held.len() == 1 {
                        found(Found::Reset);
                    }
                    self.held.push(b);
                    out.append(&mut self.held);
                    self.state = State::Ground;
                }
                (State::Osc, 0x07) => {
                    self.held.push(b);
                    self.end(self.held.len() - 1, out, found);
                }
                (State::Osc, 0x1b) => {
                    self.held.push(b);
                    self.state = State::OscEsc;
                }
                (State::Osc, _) if self.held.len() < LONGEST => self.held.push(b),
                (State::Osc, _) => {
                    self.held.push(b);
                    out.append(&mut self.held);
                    self.state = State::OscLong;
                }
                (State::OscLong, 0x1b) => self.state = State::OscLongEsc,
                (State::OscLong, _) => {
                    out.push(b);
                    if b == 0x07 {
                        self.state = State::Ground;
                    }
                }
                (State::OscLongEsc, b'\\') => {
                    out.extend_from_slice(b"\x1b\\");
                    self.state = State::Ground;
                }
                // Another escape cut the string short.
                (State::OscLongEsc, _) => {
                    self.state = State::Ground;
                    self.feed(&[0x1b, b], out, found);
                }
                (State::OscEsc, b'\\') => {
                    self.held.push(b);
                    self.end(self.held.len() - 2, out, found);
                }
                (State::OscEsc, _) => {
                    // Not a string terminator: the OSC was cut short by another escape.
                    self.held.push(b);
                    out.append(&mut self.held);
                    self.state = State::Ground;
                }
            }
        }
    }

    /// An OSC ended: the body is `held[2..body_end]`.
    fn end(&mut self, body_end: usize, out: &mut Vec<u8>, found: &mut impl FnMut(Found)) {
        self.state = State::Ground;
        let text = String::from_utf8_lossy(&self.held[2..body_end]).into_owned();
        let mut held = std::mem::take(&mut self.held);
        match text.split_once(';').map_or((text.as_str(), ""), |(c, r)| (c, r)) {
            ("133", rest) => {
                let open = rest.starts_with('A');
                if self.prompt || self.typing {
                    out.extend_from_slice(PROMPT_END);
                }
                // readline draws only a prompt's last line again (bind -x, a resize): B comes alone.
                let was_typing = std::mem::take(&mut self.typing);
                self.pending = None;
                // The terminal lets it go by; a client drawing the bytes in a terminal of its own
                // may know it.
                out.append(&mut held);
                if rest.starts_with('C') {
                    self.ran = Some(std::time::Instant::now());
                }
                if rest.starts_with('D') {
                    let status = rest.split(';').nth(1).and_then(|s| s.parse().ok());
                    let ms = self.ran.take().map(|t| t.elapsed().as_millis() as u64);
                    self.ended = Some((status, ms));
                    if let Some(ms) = ms {
                        found(Found::Ended(status, ms));
                    }
                }
                if open {
                    let (status, ms) = self.ended.take().unwrap_or_default();
                    self.prompts += 1;
                    self.pending = Some(Mark { redo: rest.split(';').any(|p| p == "redo"), status, ms, n: Some(self.prompts), ..Mark::default() });
                    self.ran = None;
                } else if rest.starts_with('B') && (self.in_prompt && self.broke || was_typing) {
                    let mark = Mark { typed: true, at: Some(self.col), ..Mark::default() };
                    out.extend_from_slice(format!("\x1b]8;id=prompt;{}\x1b\\", mark.uri()).as_bytes());
                    self.typing = true;
                }
                (self.in_prompt, self.broke) = (open, false);
                self.prompt = false;
            }
            ("7", rest) => {
                if let Some(path) = cwd(rest) {
                    found(Found::Cwd(path));
                }
                out.append(&mut held);
            }
            ("7501", "?") => {
                found(Found::Ask(Ask::Status));
                out.append(&mut held);
            }
            ("7501", rest) => {
                if let Some(told) = told(rest) {
                    found(Found::Told(told));
                }
                out.append(&mut held);
            }
            ("9", rest) if rest == "4" || rest.starts_with("4;") => {
                found(Found::Progress(progress(rest)));
                out.append(&mut held);
            }
            _ => {
                if let Some((title, body)) = self.notification(&text) {
                    found(Found::Notify(title, body));
                }
                out.append(&mut held);
            }
        }
    }

    /// A control sequence ended with `last`, its parameters in `params`.
    fn control(&mut self, last: u8, found: &mut impl FnMut(Found)) {
        let Ok(params) = std::str::from_utf8(&self.params) else { return };
        match (last, params) {
            (b'h' | b'l', p) if p.starts_with('?') => {
                for mode in p[1..].split(';').filter_map(|m| m.parse().ok()).filter(|m| MODES.contains(m)) {
                    found(Found::Mode(mode, last == b'h'));
                }
            }
            (b'n', "?996") => found(Found::Ask(Ask::Scheme)),
            (b'q', ">" | ">0") => found(Found::Ask(Ask::Version)),
            (b't', "16") => found(Found::Ask(Ask::CellSize)),
            (b'p', "!") => found(Found::Reset),
            _ => {}
        }
    }

    /// A device control string ended, what it held in `params`.
    fn device(&mut self, found: &mut impl FnMut(Found)) {
        let Ok(text) = std::str::from_utf8(&self.params) else { return };
        if let Some(names) = text.strip_prefix("+q") {
            found(Found::Ask(Ask::Caps(names.to_owned())));
        } else if let Some(setting) = text.strip_prefix("$q") {
            found(Found::Ask(Ask::Setting(setting.to_owned())));
        }
    }

    /// The column after byte `b` of plain output: tabs, backspaces and the widths of characters,
    /// not cursor movements, which no prompt's last line uses.
    fn column(&mut self, b: u8) {
        match b {
            b'\r' | b'\n' => (self.col, self.partial) = (0, Vec::new()),
            0x08 => self.col = self.col.saturating_sub(1),
            b'\t' => self.col = (self.col / 8 + 1) * 8,
            0x00..=0x1f | 0x7f => {}
            _ => {
                self.partial.push(b);
                match std::str::from_utf8(&self.partial) {
                    Ok(s) => {
                        self.col += s.chars().map(|c| unicode_width::UnicodeWidthChar::width(c).unwrap_or(0)).sum::<usize>();
                        self.partial.clear();
                    }
                    Err(e) if e.error_len().is_some() || self.partial.len() >= 4 => self.partial.clear(),
                    Err(_) => {}
                }
            }
        }
    }

    fn notification(&mut self, osc: &str) -> Option<(String, String)> {
        let (code, rest) = osc.split_once(';')?;
        match code {
            // ConEmu's OSC 9 has numbered commands (9;4 is progress); iTerm2's is the text.
            "9" if !rest.split(';').next().is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) => Some((String::new(), rest.to_owned())),
            "777" => {
                let mut parts = rest.splitn(3, ';');
                (parts.next()? == "notify").then(|| (parts.next().unwrap_or("").to_owned(), parts.next().unwrap_or("").to_owned()))
            }
            "99" => {
                let (meta, payload) = rest.split_once(';')?;
                let field = |key: &str| meta.split(':').find_map(|kv| kv.strip_prefix(key)?.strip_prefix('='));
                let more = field("d") == Some("0");
                match field("p").unwrap_or("title") {
                    "title" if more => {
                        self.title = Some(payload.to_owned());
                        None
                    }
                    "title" => Some((payload.to_owned(), String::new())),
                    "body" => Some((self.title.take().unwrap_or_default(), payload.to_owned())),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

/// ConEmu's `4;STATE;PERCENT` (OSC 9): none when it is taken away.
fn progress(rest: &str) -> Option<Progress> {
    let mut parts = rest.split(';').skip(1).map(|p| p.parse::<u8>().ok());
    let kind = match parts.next().flatten()? {
        1 => ProgressKind::Normal,
        2 => ProgressKind::Error,
        3 => ProgressKind::Indeterminate,
        4 => ProgressKind::Paused,
        _ => return None,
    };
    Some(Progress { kind, percent: parts.next().flatten().unwrap_or(0).min(100) })
}

/// OSC 7501's `KEY=VALUE:…`, the session's own record only: one with an `id` is a part of the
/// program's work (a subagent), which the session's one state does not show. A report that
/// breaks a limit goes whole.
fn told(body: &str) -> Option<Told> {
    let field = |key: &str| body.split(':').filter_map(|pair| pair.split_once('=')).filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim()).next_back();
    if field("id").is_some_and(|id| !id.is_empty()) {
        return None;
    }
    let state = match field("state")? {
        "working" => Some(Activity::Busy),
        "blocked" => Some(Activity::Waiting),
        "done" => Some(Activity::Done),
        "error" => Some(Activity::Error),
        "idle" => Some(Activity::Idle),
        "clear" => None,
        _ => return None,
    };
    let said = match field("msg").filter(|m| !m.is_empty()) {
        Some(msg) => Some(told_text(msg)?),
        None => None,
    };
    let kind = field("kind").filter(|k| state == Some(Activity::Waiting) && matches!(*k, "permission" | "question" | "auth"));
    let note = said.filter(|s| !s.is_empty()).or(kind.map(str::to_owned)).unwrap_or_default();
    let progress = field("progress").filter(|_| matches!(state, Some(Activity::Busy | Activity::Waiting))).and_then(|p| p.parse().ok()).filter(|p| *p <= 100);
    Some(Told { state, note, progress })
}

/// A message of OSC 7501: base64 with or without its padding, of text without control
/// characters; those that change how text reads once shown (bidi overrides, zero widths) go.
fn told_text(value: &str) -> Option<String> {
    const LONGEST_SAID: usize = 2048;
    let config = base64::engine::GeneralPurposeConfig::new().with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent);
    let bytes = base64::engine::GeneralPurpose::new(&base64::alphabet::STANDARD, config).decode(value).ok()?;
    let text = String::from_utf8(bytes).ok().filter(|t| t.len() <= LONGEST_SAID && !t.chars().any(char::is_control))?;
    Some(text.chars().filter(|c| !matches!(c, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')).collect())
}

/// Whether `host` of an OSC 7 is this machine: none, localhost, or its name (up to the first
/// dot, as some shells tell the short name and some the whole).
fn here(host: &str) -> bool {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let short = |name: &str| name.split('.').next().unwrap_or("").to_ascii_lowercase();
    let name = NAME.get_or_init(|| short(&host_name()));
    host.is_empty() || host.eq_ignore_ascii_case("localhost") || name.is_empty() || short(host) == *name
}

#[cfg(unix)]
fn host_name() -> String {
    let mut name = [0u8; 256];
    // Safety: gethostname writes at most the length given into the buffer.
    if unsafe { libc::gethostname(name.as_mut_ptr().cast(), name.len()) } != 0 {
        return String::new();
    }
    let end = name.iter().position(|b| *b == 0).unwrap_or(name.len());
    String::from_utf8_lossy(&name[..end]).into_owned()
}

#[cfg(windows)]
fn host_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_default()
}

/// OSC 7's `file://host/path`, its %-escapes undone, when the host is this machine.
fn cwd(url: &str) -> Option<std::path::PathBuf> {
    let rest = url.strip_prefix("file://")?;
    let (host, path) = rest.split_at(rest.find('/')?);
    // A shell at the far end of ssh tells its own machine's folder.
    if !here(host) {
        return None;
    }
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match (bytes[i], bytes.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok())) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    local(out)
}

#[cfg(unix)]
fn local(path: Vec<u8>) -> Option<std::path::PathBuf> {
    Some(<std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(path).into())
}

/// A drive's path, as PowerShell's integration tells it (`/C:/Users`) or MSYS's bash (`/c/Users`).
#[cfg(windows)]
fn local(path: Vec<u8>) -> Option<std::path::PathBuf> {
    let path = String::from_utf8(path).ok()?;
    let rest = path.strip_prefix('/')?;
    let (drive, rest) = match rest.as_bytes() {
        [d, b':', ..] => (*d, &rest[2..]),
        [d] | [d, b'/', ..] => (*d, &rest[1..]),
        _ => return None,
    };
    if !drive.is_ascii_alphabetic() || !(rest.is_empty() || rest.starts_with('/')) {
        return None;
    }
    let rest = if rest.is_empty() { "/" } else { rest };
    Some(format!("{}:{}", drive.to_ascii_uppercase() as char, rest.replace('/', "\\")).into())
}

/// The program's output as the terminal reads it from `source`, looked through by [`Scan`].
pub struct Output<R> {
    pub source: R,
    scan: Scan,
    found: Option<Box<dyn FnMut(Found) + Send>>,
    raw: Vec<u8>,
    /// Scanned and not yet read by the terminal.
    pending: Vec<u8>,
}

impl<R> Output<R> {
    pub fn new(source: R) -> Self {
        Self { source, scan: Scan::default(), found: None, raw: Vec::new(), pending: Vec::new() }
    }

    /// Where what the output tells beside the terminal (notifications, the folder) goes.
    pub fn found_to(&mut self, f: impl FnMut(Found) + Send + 'static) {
        self.found = Some(Box::new(f));
    }
}

/// A reader of output that can tell it stopped between escapes and characters.
pub trait Quiet {
    fn quiet(&self) -> bool;
}

impl<R> Quiet for Output<R> {
    fn quiet(&self) -> bool {
        self.pending.is_empty() && self.scan.quiet()
    }
}

impl<R: std::io::Read> Output<R> {
    /// What the source has, `len` bytes at most, scanned into what is pending; how much came.
    fn take(&mut self, len: usize) -> std::io::Result<usize> {
        self.raw.resize(len.max(1), 0);
        let n = self.source.read(&mut self.raw)?;
        let found = &mut self.found;
        self.scan.feed(&self.raw[..n], &mut self.pending, &mut |f| {
            if let Some(found) = found {
                found(f);
            }
        });
        Ok(n)
    }

    /// What the source has now, kept for the terminal's next read.
    #[cfg(windows)]
    pub fn take_in(&mut self) -> std::io::Result<usize> {
        self.take(4096)
    }
}

impl<R: std::io::Read> std::io::Read for Output<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        // An escape held back whole leaves nothing to give yet: read on.
        while self.pending.is_empty() {
            if self.take(buf.len())? == 0 {
                return Ok(0);
            }
        }
        let n = buf.len().min(self.pending.len());
        buf[..n].copy_from_slice(&self.pending[..n]);
        self.pending.drain(..n);
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(chunks: &[&[u8]]) -> (Vec<u8>, Vec<Found>) {
        let mut scan = Scan::default();
        let (mut out, mut found) = (Vec::new(), Vec::new());
        for c in chunks {
            scan.feed(c, &mut out, &mut |f| found.push(f));
        }
        (out, found)
    }

    fn notes(chunks: &[&[u8]]) -> Vec<(String, String)> {
        scan(chunks)
            .1
            .into_iter()
            .filter_map(|f| match f {
                Found::Notify(t, b) => Some((t, b)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn an_osc_too_long_to_hold_goes_on_whole_and_ends_where_it_ends() {
        let (mut scan, mut out) = (Scan::default(), Vec::new());
        let long = [b"\x1b]52;c;".as_slice(), &[b'A'; LONGEST + 10]].concat();
        scan.feed(&long, &mut out, &mut |_| {});
        assert!(!scan.quiet(), "still in the OSC");
        scan.feed(b"\x07x", &mut out, &mut |_| {});
        assert!(scan.quiet());
        assert_eq!(out, [long.as_slice(), b"\x07x"].concat());
        // Another escape ends it and is read as one.
        out.clear();
        scan.feed(&long, &mut out, &mut |_| {});
        scan.feed(b"\x1b[1", &mut out, &mut |_| {});
        assert!(!scan.quiet(), "in the control sequence");
        scan.feed(b"m", &mut out, &mut |_| {});
        assert!(scan.quiet());
        assert_eq!(out, [long.as_slice(), b"\x1b[1m"].concat());
    }

    #[test]
    fn each_kind_of_notification_even_split_across_reads() {
        let n = |t: &str, b: &str| (t.to_owned(), b.to_owned());
        assert_eq!(notes(&[b"x\x1b]9;done\x07y"]), [n("", "done")]);
        assert_eq!(notes(&[b"\x1b]777;notify;Claude;wa", b"iting\x1b\\"]), [n("Claude", "waiting")]);
        assert_eq!(notes(&[b"\x1b]99;i=1:d=0;Title\x1b\\\x1b]99;i=1:p=body;Body\x1b\\"]), [n("Title", "Body")]);
        assert_eq!(notes(&[b"\x1b]99;;Hello\x07"]), [n("Hello", "")]);
    }

    #[test]
    fn what_a_program_says_it_is_doing_is_found_and_asked_about() {
        let told = |body: &str| match scan(&[format!("\x1b]7501;{body}\x1b\\").as_bytes()]).1.as_slice() {
            [Found::Told(t)] => Some(t.clone()),
            [] => None,
            other => panic!("{other:?}"),
        };
        let says = |state, note: &str, progress| Some(Told { state, note: note.into(), progress });
        assert_eq!(told("state=working:app=cargo:progress=40"), says(Some(Activity::Busy), "", Some(40)));
        assert_eq!(told("state=blocked:kind=permission"), says(Some(Activity::Waiting), "permission", None));
        assert_eq!(
            told("state=blocked:kind=question:msg=d2hpY2ggb25lPw"),
            says(Some(Activity::Waiting), "which one?", None),
            "the message before the kind, unpadded"
        );
        assert_eq!(told("state=done:progress=100:kind=auth"), says(Some(Activity::Done), "", None), "progress and a kind are of work and waiting");
        assert_eq!(told("state=error:msg=7YWM7Iqk7Yq4IOyLpO2MqA=="), says(Some(Activity::Error), "테스트 실패", None));
        assert_eq!(told("state=idle"), says(Some(Activity::Idle), "", None));
        assert_eq!(told("state=clear"), says(None, "", None));
        assert_eq!(told("state=working:id=build/test"), None, "a part of the work is not the session");
        assert_eq!(told("state=sleeping"), None);
        assert_eq!(told("app=cargo"), None, "no state");
        assert_eq!(told("state=working:msg=!!!"), None, "not base64");
        assert_eq!(told("state=working:msg=YQdi"), None, "a control character in what it says");
        assert_eq!(scan(&[b"\x1b]7501;?\x07"]).1, [Found::Ask(Ask::Status)]);
        let passed = b"\x1b]7501;state=idle\x07";
        assert_eq!(scan(&[passed]).0, passed);
    }

    #[test]
    fn a_folder_told_from_another_machine_is_not_the_sessions() {
        let told = |url: &str| scan(&[format!("\x1b]7;{url}\x07").as_bytes()]).1.len();
        let name = host_name();
        assert_eq!(told("file://localhost/tmp"), 1);
        assert_eq!(told(&format!("file://{}/tmp", name.to_uppercase())), 1, "this machine by its name");
        assert_eq!(told(&format!("file://{}/tmp", name.split('.').next().unwrap())), 1, "by its short name");
        assert_eq!(told("file://some-other-machine.example/tmp"), 0, "a shell at the far end of ssh");
    }

    #[test]
    fn a_commands_end_is_found_with_how_long_it_ran() {
        let mut scan = Scan::default();
        let (mut out, mut found) = (Vec::new(), Vec::new());
        scan.feed(b"\x1b]133;C\x07", &mut out, &mut |f| found.push(f));
        std::thread::sleep(std::time::Duration::from_millis(5));
        scan.feed(b"\x1b]133;D;3\x07\x1b]133;D;0\x07", &mut out, &mut |f| found.push(f));
        assert!(matches!(found.as_slice(), [Found::Ended(Some(3), ms)] if *ms >= 5), "an end without a start is of no command: {found:?}");
    }

    #[test]
    fn other_oscs_and_progress_are_not_notifications() {
        assert!(notes(&[b"\x1b]9;4;1;50\x07\x1b]2;title\x07\x1b]777;other;x\x07\x1b[9;1H"]).is_empty());
    }

    #[test]
    fn modes_questions_and_progress_are_found_and_go_on_as_they_were() {
        let input: &[&[u8]] = &[b"a\x1b[?2031h\x1b[?25;2048h\x1b[?99", b"6n\x1b[>q\x1b[>0q\x1b[16t\x1b[?1016l\x1bP+q544e;524742\x1b", b"\\\x1bP$q q\x1b\\b"];
        let (out, found) = scan(input);
        assert_eq!(out, input.concat());
        let ask = |a| Found::Ask(a);
        assert_eq!(
            found,
            [
                Found::Mode(2031, true),
                Found::Mode(2048, true),
                ask(Ask::Scheme),
                ask(Ask::Version),
                ask(Ask::Version),
                ask(Ask::CellSize),
                Found::Mode(1016, false),
                ask(Ask::Caps("544e;524742".into())),
                ask(Ask::Setting(" q".into())),
            ]
        );
        let (out, found) = scan(&[b"\x1b]9;4;1;40\x07\x1b]9;4;3\x1b\\\x1b]9;4;2;250\x07\x1b]9;4;0\x07\x1b]9;4\x07"]);
        assert!(out.starts_with(b"\x1b]9;4;1;40\x07"));
        let p = |kind, percent| Found::Progress(Some(Progress { kind, percent }));
        assert_eq!(
            found,
            [p(ProgressKind::Normal, 40), p(ProgressKind::Indeterminate, 0), p(ProgressKind::Error, 100), Found::Progress(None), Found::Progress(None)]
        );
        assert_eq!(scan(&[b"\x1bc\x1b[!p\x1b[?2031$p\x1b[996n\x1b[1q"]).1, [Found::Reset, Found::Reset]);
        // A string another escape cuts short is none, and the escape is read as one.
        assert_eq!(scan(&[b"\x1bP+q54\x1b[?2031h"]).1, [Found::Mode(2031, true)]);
    }

    #[test]
    fn everything_else_passes_as_it_was() {
        let input: &[u8] = b"plain \x1b[1mbold\x1b[0m \x1b]2;title\x07 \x1b]8;;http://x\x1b\\x\x1b]8;;\x1b\\ \x1bc\x1b\x1b[A";
        for split in 0..input.len() {
            assert_eq!(scan(&[&input[..split], &input[split..]]).0, input, "split at {split}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_the_folder_is_a_drives() {
        let folder = |url: &[u8]| scan(&[b"\x1b]7;", url, b"\x07"]).1;
        assert_eq!(folder(b"file:///C:/Users/me/a%20b"), [Found::Cwd(r"C:\Users\me\a b".into())]);
        assert_eq!(folder(b"file:///c/Users"), [Found::Cwd(r"C:\Users".into())], "MSYS's bash");
        assert_eq!(folder(b"file:///d"), [Found::Cwd(r"D:\".into())]);
        assert_eq!(folder(b"file:///usr/bin"), [], "no drive");
    }

    #[test]
    fn prompts_become_a_mark_of_their_own_and_the_folder_is_told() {
        let (out, found) = scan(&[b"\x1b]7;file:///home/me/a%20b\x07\x1b]133;A\x07$ \x1b]133;B\x07ls\r\n"]);
        let text = String::from_utf8_lossy(&out);
        assert_eq!(
            text,
            "\x1b]7;file:///home/me/a%20b\x07\x1b]133;A\x07\x1b]8;id=prompt;subline-terminal:prompt?n=1\x1b\\$ \x1b]8;;\x1b\\\x1b]133;B\x07ls\r\n"
        );
        #[cfg(unix)]
        assert_eq!(found, [Found::Cwd("/home/me/a b".into())]);
        #[cfg(windows)]
        assert_eq!(found, [], "no drive");
        let (out, _) = scan(&[b"\x1b]133;A\x1b\\> \r\nnext"]);
        assert_eq!(
            String::from_utf8_lossy(&out),
            "\x1b]133;A\x1b\\\x1b]8;id=prompt;subline-terminal:prompt?n=1\x1b\\> \x1b]8;;\x1b\\\r\nnext",
            "a line ends the mark"
        );
    }

    #[test]
    fn a_prompt_of_many_lines_is_marked_from_its_first_character_and_what_is_typed_too() {
        let (out, _) = scan(&[b"\x1b]133;A;redo\x07\r\nrepo on main\r\n> \x1b]133;B\x07echo hi\r\nhi\r\n"]);
        let text = String::from_utf8_lossy(&out);
        let open = |uri: &str| format!("\x1b]8;id=prompt;subline-terminal:prompt?{uri}\x1b\\");
        let end = "\x1b]8;;\x1b\\";
        assert_eq!(
            text,
            format!("\x1b]133;A;redo\x07\r\n{}repo on main{end}\r\n> \x1b]133;B\x07{}echo hi\r{end}\nhi\r\n", open("redo&n=1"), open("typed&at=2")),
            "what is typed ends at the line feed: readline's \\r redraws stay in it"
        );
        let (out, _) = scan(&[b"\x1b]133;A\x07$ \x1b]133;B\x07ls\r\n"]);
        assert!(!String::from_utf8_lossy(&out).contains("typed"), "a prompt of one line has what is typed after its mark");
        let (out, _) = scan(&[b"\x1b]133;A\x07\r\nrepo\r\n> \x1b]133;B\x07ec", b"\r> \x1b]133;B\x07echo hi\r\n"]);
        let text = String::from_utf8_lossy(&out);
        assert!(text.ends_with(&format!("\x1b]133;B\x07{}echo hi\r{end}\n", open("typed&at=2"))), "the last line drawn again alone: {text:?}");
        let (out, _) = scan(&[b"\x1b]133;A\x07\r\n\x1b[1;32mrepo\x1b[0m\r\n\xed\x95\x9c\t> \x1b[K\x1b]133;B\x07"]);
        assert!(String::from_utf8_lossy(&out).contains("typed&at=10"), "colours are not text, a wide character is two and a tab goes to 8");
        let (out, _) = scan(&[b"\x1b]133;A\x07\r\nrepo\r\n\x1b[32m>\x1b(B\x1b[m \x1b]133;B\x07"]);
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains("typed&at=2") && text.contains("\x1b(B\x1b[m"), "tput sgr0's escape counted as nothing and sent as it was: {text:?}");
    }

    #[test]
    fn the_next_prompts_mark_tells_how_the_command_ended() {
        let (out, _) = scan(&[b"\x1b]133;A;redo\x07$ \x1b]133;B\x07false\r\n\x1b]133;C\x07", b"\x1b]133;D;1\x07\x1b]133;A;redo\x07$ \x1b]133;B\x07"]);
        let text = String::from_utf8_lossy(&out);
        let uris: Vec<&str> = text.split("\x1b]8;id=prompt;").skip(1).map(|t| t.split('\x1b').next().unwrap()).collect();
        assert_eq!(uris[0], "subline-terminal:prompt?redo&n=1");
        let second = mark(uris[1]).unwrap();
        assert!(second.redo && second.status == Some(1) && second.ms.is_some() && second.n == Some(2), "{}", uris[1]);
        assert_eq!(mark("subline-terminal:prompt"), Some(Mark::default()));
        assert_eq!(mark("subline-terminal:prompter"), None);
        let full = Mark { status: Some(0), ms: Some(5), n: Some(7), ..Mark::default() };
        assert_eq!(mark(&full.uri()), Some(full));
    }
}
