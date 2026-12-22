//! What this program does when it is run as `tmux` (the link `subline-terminal claude` puts
//! first on Claude Code's PATH): the tmux commands Claude Code's agent teams call, done with
//! this terminal's sessions. Pane `%N` is session N; window `@N` and the tmux session named N
//! are those of session N, the leader, whose panes are itself and the sessions shown beside it.

use std::{
    ffi::{OsStr, OsString},
    io::Read,
    path::{Path, PathBuf},
};

use subline_terminal_proto::{
    self as proto, Act, Request, SessionId, SessionInfo,
    layout::{Place, Share, Side},
};

use super::Result;

/// The file name this program answers to as tmux.
pub const NAME: &str = "tmux";

/// What `-V` prints.
const VERSION: &str = "tmux 3.4";

/// What `list-panes` prints of each pane without `-F`.
const LIST_FORMAT: &str = "#{pane_index}: [#{pane_title}] #{pane_id}";

/// What `split-window -P` prints without `-F`.
const SPLIT_FORMAT: &str = "#{session_name}:#{window_index}.#{pane_index}";

/// What tmux would say of the terminal outside it and of its own options, as Claude Code asks
/// at its start: passthrough is off, so it draws no pictures it could not show.
const TERMINAL: [(&str, &str); 8] = [
    ("client_termtype", "subline-terminal"),
    ("allow-passthrough", "off"),
    ("focus-events", "on"),
    ("pane_top", "0"),
    ("pane_left", "0"),
    ("status", "off"),
    ("status-position", "bottom"),
    ("window_bigger", "0"),
];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Target {
    Pane(SessionId),
    /// A window, or the tmux session of that name: its first pane.
    Window(SessionId),
    /// A window's pane by its place (`N:0.2`, as `split-window -P` prints it).
    Index {
        window: SessionId,
        index: usize,
    },
}

#[derive(Debug, PartialEq)]
enum Command {
    Version,
    /// `display-message -p`: the format filled for the pane.
    Display {
        target: Option<Target>,
        format: String,
    },
    Split {
        target: Option<Target>,
        focus: bool,
        cwd: Option<PathBuf>,
        /// `-e NAME=VALUE`s.
        env: Vec<String>,
        print: Option<String>,
        command: Vec<String>,
        /// Where `-h` or `-v` put it, with `-b`, `-l` and `-p`; none without either.
        place: Option<Place>,
    },
    Respawn {
        target: Option<Target>,
        cwd: Option<PathBuf>,
        env: Vec<String>,
        command: Vec<String>,
    },
    ListPanes {
        target: Option<Target>,
        format: String,
    },
    SendKeys {
        target: Option<Target>,
        literal: bool,
        keys: Vec<String>,
    },
    KillPane {
        target: Option<Target>,
    },
    /// `select-pane -T`: the session renamed. Without it a focus change, which is not made.
    Title {
        target: Option<Target>,
        title: Option<String>,
    },
    /// `show-options default-shell`, the value alone with `-v`.
    DefaultShell {
        value_only: bool,
    },
    /// `load-buffer`: the file's text, or stdin's (`-`), to the clipboard with `-w`. Without, it
    /// would only be tmux's buffer, which there is none of: it is read and dropped.
    LoadBuffer {
        file: String,
        clipboard: bool,
    },
    /// What changes only how tmux draws: nothing to do here.
    Nothing,
}

/// The options of a command's words, tmux's way: flags together after one `-`, a value in the
/// same word or the next, up to `--` or the first word that is no option.
struct Options<'a> {
    given: Vec<(char, Option<&'a str>)>,
    rest: &'a [String],
}

impl<'a> Options<'a> {
    fn read(words: &'a [String], flags: &str, valued: &str) -> std::result::Result<Self, String> {
        let mut given = Vec::new();
        let mut i = 0;
        while let Some(word) = words.get(i) {
            i += 1;
            if word == "--" {
                break;
            }
            let Some(chars) = word.strip_prefix('-').filter(|c| !c.is_empty()) else {
                i -= 1;
                break;
            };
            for (at, c) in chars.char_indices() {
                if flags.contains(c) {
                    given.push((c, None));
                } else if valued.contains(c) {
                    let attached = &chars[at + c.len_utf8()..];
                    let value = if attached.is_empty() {
                        i += 1;
                        words.get(i - 1).ok_or(format!("-{c} expects an argument"))?.as_str()
                    } else {
                        attached
                    };
                    given.push((c, Some(value)));
                    break;
                } else {
                    return Err(format!("unknown flag -{c}"));
                }
            }
        }
        Ok(Self { given, rest: &words[i..] })
    }

    fn has(&self, flag: char) -> bool {
        self.given.iter().any(|(c, _)| *c == flag)
    }

    fn value(&self, flag: char) -> Option<&'a str> {
        self.given.iter().rev().find(|(c, _)| *c == flag).and_then(|(_, v)| *v)
    }

    fn target(&self) -> std::result::Result<Option<Target>, String> {
        self.value('t').map(target).transpose()
    }

    /// The `-e NAME=VALUE`s, in order.
    fn env(&self) -> std::result::Result<Vec<String>, String> {
        let vars = self.given.iter().filter(|(c, _)| *c == 'e').filter_map(|(_, v)| *v);
        vars.map(|v| if v.split_once('=').is_some_and(|(k, _)| !k.is_empty()) { Ok(v.to_owned()) } else { Err(format!("-e expects NAME=VALUE: {v}")) })
            .collect()
    }

    /// The place `split-window`'s flags ask for: `-h` at the right and `-v` below (the last of
    /// the two given), at the left or above with `-b`; `-l N` columns or rows along it, `-l N%`
    /// or `-p N` percent. None without `-h` or `-v`: the layout mode places it.
    fn place(&self) -> std::result::Result<Option<Place>, String> {
        let across = self.given.iter().rev().find_map(|(c, _)| match c {
            'h' => Some(true),
            'v' => Some(false),
            _ => None,
        });
        let Some(across) = across else { return Ok(None) };
        let side = match (across, self.has('b')) {
            (true, false) => Side::Right,
            (true, true) => Side::Left,
            (false, false) => Side::Below,
            (false, true) => Side::Above,
        };
        let bad = |v: &str| format!("bad size: {v}");
        let percent = |v: &str| v.parse::<u8>().ok().filter(|p| (1..=99).contains(p)).map(Share::Percent).ok_or_else(|| bad(v));
        let size = match (self.value('l'), self.value('p')) {
            (Some(l), _) => Some(match l.strip_suffix('%') {
                Some(p) => percent(p)?,
                None => l.parse::<u16>().ok().filter(|n| *n > 0).map(Share::Cells).ok_or_else(|| bad(l))?,
            }),
            (None, Some(p)) => Some(percent(p)?),
            (None, None) => None,
        };
        Ok(Some(Place { side, size }))
    }

    fn none_left(&self) -> std::result::Result<(), String> {
        if self.rest.is_empty() { Ok(()) } else { Err(format!("too many arguments: {}", self.rest.join(" "))) }
    }
}

/// `%N`, `@N` or the session `N`, then `:0` (the one window) and `.P` (a pane's place) if wanted.
fn target(text: &str) -> std::result::Result<Target, String> {
    let missing = || format!("can't find pane: {text}");
    let number = |n: &str| n.parse::<SessionId>().map_err(|_| missing());
    if let Some(n) = text.strip_prefix('%') {
        return Ok(Target::Pane(number(n)?));
    }
    let (head, index) = match text.rsplit_once('.') {
        Some((head, index)) => (head, Some(index.parse::<usize>().map_err(|_| missing())?)),
        None => (text, None),
    };
    let window = match head.strip_prefix('@') {
        Some(n) => number(n)?,
        None => {
            let (session, window) = head.split_once(':').unwrap_or((head, ""));
            if !matches!(window, "" | "0") {
                return Err(format!("can't find window: {text}"));
            }
            number(session)?
        }
    };
    Ok(match index {
        Some(index) => Target::Index { window, index },
        None => Target::Window(window),
    })
}

/// tmux's short names for the commands taken.
fn full_name(name: &str) -> &str {
    match name {
        "display" => "display-message",
        "splitw" => "split-window",
        "respawnp" => "respawn-pane",
        "lsp" => "list-panes",
        "send" => "send-keys",
        "killp" => "kill-pane",
        "selectp" => "select-pane",
        "show" => "show-options",
        "loadb" => "load-buffer",
        "selectl" => "select-layout",
        "resizep" => "resize-pane",
        "set" => "set-option",
        "setw" => "set-window-option",
        name => name,
    }
}

/// The command a tmux command line asks for, after the global options (`-S PATH`, `-L NAME`,
/// taken and left: there is one server, the daemon). Flags that change only how tmux draws or
/// where it puts a pane are taken and left too.
fn parse(words: &[String]) -> std::result::Result<Command, String> {
    let global = Options::read(words, "V", "SL")?;
    if global.has('V') {
        return Ok(Command::Version);
    }
    let [name, words @ ..] = global.rest else { return Err("no command".into()) };
    Ok(match full_name(name) {
        "display-message" => {
            let o = Options::read(words, "p", "tF")?;
            if !o.has('p') {
                return Ok(Command::Nothing);
            }
            let format = match (o.value('F'), o.rest) {
                (Some(format), []) => format.to_owned(),
                (None, []) => String::new(),
                (None, [format]) => format.clone(),
                _ => return Err("too many arguments".into()),
            };
            Command::Display { target: o.target()?, format }
        }
        "split-window" => {
            let o = Options::read(words, "bdfhvIPZ", "tlpceF")?;
            let print = o.has('P').then(|| o.value('F').unwrap_or(SPLIT_FORMAT).to_owned());
            let cwd = o.value('c').map(PathBuf::from);
            Command::Split { target: o.target()?, focus: !o.has('d'), cwd, env: o.env()?, print, command: o.rest.to_vec(), place: o.place()? }
        }
        "respawn-pane" => {
            let o = Options::read(words, "k", "tce")?;
            Command::Respawn { target: o.target()?, cwd: o.value('c').map(PathBuf::from), env: o.env()?, command: o.rest.to_vec() }
        }
        "list-panes" => {
            let o = Options::read(words, "as", "tF")?;
            o.none_left()?;
            Command::ListPanes { target: o.target()?, format: o.value('F').unwrap_or(LIST_FORMAT).to_owned() }
        }
        "send-keys" => {
            let o = Options::read(words, "l", "t")?;
            Command::SendKeys { target: o.target()?, literal: o.has('l'), keys: o.rest.to_vec() }
        }
        "kill-pane" => {
            let o = Options::read(words, "", "t")?;
            o.none_left()?;
            Command::KillPane { target: o.target()? }
        }
        "select-pane" => {
            let o = Options::read(words, "", "tTP")?;
            o.none_left()?;
            Command::Title { target: o.target()?, title: o.value('T').map(str::to_owned) }
        }
        "show-options" => {
            let o = Options::read(words, "Agpqvw", "t")?;
            o.target()?;
            match o.rest {
                [option] if option == "default-shell" => Command::DefaultShell { value_only: o.has('v') },
                _ => return Err(format!("no option here but default-shell: {}", o.rest.join(" "))),
            }
        }
        "load-buffer" => {
            let o = Options::read(words, "w", "bt")?;
            match o.rest {
                [file] => Command::LoadBuffer { file: file.clone(), clipboard: o.has('w') },
                _ => return Err("load-buffer takes one file, or - for stdin".into()),
            }
        }
        "select-layout" | "resize-pane" | "set-option" | "set-window-option" => Command::Nothing,
        name => return Err(format!("unknown command: {name}")),
    })
}

/// A pane as formats see it: its session, its window (its first pane's id) and its place there.
struct Pane<'a> {
    session: &'a SessionInfo,
    window: SessionId,
    index: usize,
}

impl Pane<'_> {
    fn var(&self, name: &str) -> String {
        let s = self.session;
        match name {
            "pane_id" => format!("%{}", s.id),
            "pane_index" => self.index.to_string(),
            "pane_title" => s.name.clone(),
            "pane_dead" => u8::from(s.ended.is_some()).to_string(),
            "pane_current_command" => s.program.clone().unwrap_or_default(),
            "pane_current_path" => s.cwd.clone().unwrap_or_default(),
            "window_id" => format!("@{}", self.window),
            "window_index" => "0".into(),
            "session_name" => self.window.to_string(),
            _ => TERMINAL.iter().find(|(n, _)| *n == name).map(|(_, v)| v.to_string()).unwrap_or_default(),
        }
    }
}

/// `format` with each `#{name}` given by `var` (an empty one when it knows none) and `##` as `#`.
fn fill(format: &str, var: impl Fn(&str) -> String) -> String {
    let mut out = String::new();
    let mut rest = format;
    while let Some(at) = rest.find('#') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        if let Some(after) = after.strip_prefix('#') {
            out.push('#');
            rest = after;
        } else if let Some(inner) = after.strip_prefix('{')
            && let Some(end) = inner.find('}')
        {
            out.push_str(&var(&inner[..end]));
            rest = &inner[end + 1..];
        } else {
            out.push('#');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// The sessions as tmux's panes and windows, seen from the leader: the pane this runs in
/// (`$TMUX_PANE`, the session `subline-terminal claude` ran in).
struct Panes<'a> {
    list: &'a [SessionInfo],
    leader: Option<SessionId>,
}

impl<'a> Panes<'a> {
    /// The window session `s` is a pane of: the leader's own is the leader's, even when the
    /// leader is itself listed under another; any other's is the one it is listed under.
    fn window_of(&self, s: &SessionInfo) -> SessionId {
        if Some(s.id) == self.leader { s.id } else { s.parent.unwrap_or(s.id) }
    }

    /// The panes of window `window` in order: its first pane, then the sessions listed under it
    /// as they were made. Empty when there is no such session.
    fn of(&self, window: SessionId) -> Vec<Pane<'a>> {
        let mut sessions: Vec<&SessionInfo> = self.list.iter().filter(|s| s.parent == Some(window)).collect();
        sessions.sort_by_key(|s| s.id);
        let Some(first) = self.list.iter().find(|s| s.id == window) else { return Vec::new() };
        std::iter::once(first).chain(sessions).enumerate().map(|(index, session)| Pane { session, window, index }).collect()
    }

    /// The pane `target` names, the leader when none.
    fn pane(&self, target: Option<Target>) -> std::result::Result<Pane<'a>, String> {
        let target = match (target, self.leader) {
            (Some(t), _) => t,
            (None, Some(leader)) => Target::Pane(leader),
            (None, None) => return Err("no pane: $TMUX_PANE is not set".into()),
        };
        let (window, index) = match target {
            Target::Pane(id) => {
                let session = self.list.iter().find(|s| s.id == id).ok_or(format!("can't find pane: %{id}"))?;
                let window = self.window_of(session);
                let index = self.of(window).iter().position(|p| p.session.id == id).unwrap_or(0);
                return Ok(Pane { session, window, index });
            }
            Target::Window(window) => (window, 0),
            Target::Index { window, index } => (window, index),
        };
        let missing = || format!("can't find pane: {window}:0.{index}");
        self.of(window).into_iter().nth(index).ok_or_else(missing)
    }
}

/// The session `$TMUX_PANE` names.
fn leader() -> Option<SessionId> {
    std::env::var("TMUX_PANE").ok()?.strip_prefix('%')?.parse().ok()
}

/// `text` as `send-keys` sends it: a key's name as the key's bytes, anything else as it is.
fn key(text: &str) -> Vec<u8> {
    let named: &[u8] = match text {
        "Enter" | "C-m" => b"\r",
        "Escape" | "C-[" => b"\x1b",
        "Tab" | "C-i" => b"\t",
        "BTab" => b"\x1b[Z",
        "Space" => b" ",
        "BSpace" => b"\x7f",
        "Up" => b"\x1b[A",
        "Down" => b"\x1b[B",
        "Right" => b"\x1b[C",
        "Left" => b"\x1b[D",
        "Home" => b"\x1b[H",
        "End" => b"\x1b[F",
        "PageUp" | "PPage" => b"\x1b[5~",
        "PageDown" | "NPage" => b"\x1b[6~",
        "Delete" | "DC" => b"\x1b[3~",
        "Insert" | "IC" => b"\x1b[2~",
        _ if let Some(&[c]) = text.strip_prefix("C-").map(str::as_bytes)
            && c.is_ascii_alphabetic() =>
        {
            return vec![c.to_ascii_lowercase() - b'a' + 1];
        }
        _ if let Some(c) = text.strip_prefix("M-").filter(|c| c.chars().count() == 1) => return [b"\x1b", c.as_bytes()].concat(),
        _ => text.as_bytes(),
    };
    named.to_vec()
}

/// The shell tmux would run a command line in: this program's `$SHELL`, else sh.
fn default_shell() -> String {
    std::env::var("SHELL").ok().filter(|s| Path::new(s).is_absolute()).unwrap_or_else(|| "/bin/sh".into())
}

/// A command as tmux runs it: one word is a command line for the shell, more are a program and
/// its arguments, none is the shell. A word that is only the name of a program on `path` runs
/// as that program, so that the session is named after it; a builtin or an alias goes to the
/// shell.
fn program(command: Vec<String>, path: Option<&OsStr>) -> Option<Vec<String>> {
    match command.as_slice() {
        [] => None,
        [word] if word.chars().all(|c| c.is_ascii_alphanumeric() || "_-./".contains(c)) && proto::program::which(Path::new(word), path).is_some() => {
            Some(command)
        }
        [line] => Some(vec![default_shell(), "-c".into(), line.clone()]),
        _ => Some(command),
    }
}

/// The environment for a session this starts: this program's as any client's
/// ([`proto::env::process_vars`] leaves out what `subline-terminal claude` gave it), with `extra`
/// (`NAME=VALUE`s) in place of the variables of their names, and the settings' shell.
fn session_env(extra: &[String]) -> Vec<Vec<u8>> {
    let mut vars = proto::env::process_vars();
    for var in extra {
        let key = &var[..=var.find('=').expect("checked as read")];
        vars.retain(|v| !v.starts_with(key.as_bytes()));
        vars.push(var.as_bytes().to_vec());
    }
    proto::env::SessionEnv { given: Some(vars), ..super::session_env() }.vars()
}

fn connect() -> Result<(proto::Stream, Vec<SessionInfo>)> {
    let mut daemon = super::connect()?;
    let list = super::sessions(&mut daemon)?;
    Ok((daemon, list))
}

/// A connection, and the session of the pane `target` names (the leader's when none).
fn connect_to(target: Option<Target>, leader: Option<SessionId>) -> Result<(proto::Stream, SessionId)> {
    let (daemon, list) = connect()?;
    let id = Panes { list: &list, leader }.pane(target)?.session.id;
    Ok((daemon, id))
}

/// `act` done to session `id`, and the daemon's refusal if it refused.
fn act(daemon: &mut proto::Stream, id: SessionId, act: Act) -> Result<()> {
    super::acted(daemon, &Request::numbered(id, act))
}

fn run(command: Command) -> Result<()> {
    let leader = leader();
    match command {
        Command::Version => println!("{VERSION}"),
        Command::Nothing => {}
        Command::DefaultShell { value_only: true } => println!("{}", default_shell()),
        Command::DefaultShell { value_only: false } => println!("default-shell {}", default_shell()),
        Command::Display { target, format } => {
            let (_, list) = connect()?;
            let pane = Panes { list: &list, leader }.pane(target)?;
            println!("{}", fill(&format, |v| pane.var(v)));
        }
        Command::ListPanes { target, format } => {
            let (_, list) = connect()?;
            let panes = Panes { list: &list, leader };
            for pane in panes.of(panes.pane(target)?.window) {
                println!("{}", fill(&format, |v| pane.var(v)));
            }
        }
        Command::Split { target, focus, cwd, env, print, command, place } => {
            let (mut daemon, list) = connect()?;
            // From the pane named, under the window's first pane: one level of panes.
            let pane = Panes { list: &list, leader }.pane(target)?;
            let (at, window) = (pane.session.id, pane.window);
            let cwd = cwd.or_else(|| std::env::current_dir().ok());
            let command = program(command, std::env::var_os("PATH").as_deref());
            proto::write(&mut daemon, &Request::Environment(session_env(&env)))?;
            let name = super::beside::start(&mut daemon, None, cwd, command)?;
            let list = super::sessions(&mut daemon)?;
            let session = list.iter().find(|s| s.name == name).ok_or_else(|| format!("{name} was gone at once"))?;
            let made = Pane { session, window, index: Panes { list: &list, leader }.of(window).len() };
            // Made, the teammate runs: not shown, it is in the list for a person to open.
            match super::beside::show(&mut daemon, Some(at), &name, focus, place) {
                Ok(Ok(())) => {}
                Ok(Err(why)) => eprintln!("subline-terminal: {name} is not shown beside session {at}: {why}"),
                Err(err) => eprintln!("subline-terminal: {name} is not shown beside session {at}: {err}"),
            }
            // Shown beside a teammate, it was listed under that one.
            if at != window
                && let Err(err) = act(&mut daemon, session.id, Act::SetParent(Some(window)))
            {
                eprintln!("subline-terminal: {name} is not listed under session {window}: {err}");
            }
            if let Some(format) = print {
                println!("{}", fill(&format, |v| made.var(v)));
            }
        }
        Command::Respawn { target, cwd, env, command } => {
            let (mut daemon, id) = connect_to(target, leader)?;
            proto::write(&mut daemon, &Request::Environment(session_env(&env)))?;
            let command = program(command, std::env::var_os("PATH").as_deref()).unwrap_or_default();
            act(&mut daemon, id, Act::Respawn { command, cwd })?;
        }
        Command::SendKeys { target, literal, keys } => {
            let (mut daemon, id) = connect_to(target, leader)?;
            let bytes = keys.iter().flat_map(|k| if literal { k.as_bytes().to_vec() } else { key(k) }).collect();
            act(&mut daemon, id, Act::Send { bytes, from: proto::env::own_session() })?;
        }
        Command::KillPane { target } => {
            let (mut daemon, id) = connect_to(target, leader)?;
            act(&mut daemon, id, Act::Kill)?;
        }
        Command::Title { target, title } => {
            let (mut daemon, id) = connect_to(target, leader)?;
            if let Some(to) = title.filter(|t| !t.trim().is_empty()) {
                act(&mut daemon, id, Act::Rename { to, numbered: true })?;
            }
        }
        Command::LoadBuffer { file, clipboard } => {
            let mut bytes = Vec::new();
            match file.as_str() {
                "-" => drop(std::io::stdin().read_to_end(&mut bytes)?),
                file => bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?,
            }
            if clipboard {
                let (mut daemon, id) = connect_to(None, leader)?;
                act(&mut daemon, id, Act::Clipboard(String::from_utf8_lossy(&bytes).into_owned()))?;
            }
        }
    }
    Ok(())
}

/// Runs the command line `args` (after the program's name) as tmux would; the exit code.
pub fn main(args: &[String]) -> i32 {
    let command = match parse(args) {
        Ok(command) => command,
        Err(why) => {
            eprintln!("subline-terminal as tmux: {why}: tmux {}", quoted(args));
            // Logged, to learn what a newer Claude Code calls: not its words, which may be a
            // prompt.
            proto::log::start(proto::paths::window_log());
            proto::log::note(&format!("not known as tmux: tmux {}", outline(args)));
            return 1;
        }
    };
    match run(command) {
        Ok(()) => 0,
        Err(err) => {
            eprintln!("subline-terminal as tmux: {err}");
            1
        }
    }
}

/// The command and its options, with `…` for every other word.
fn outline(args: &[String]) -> String {
    let mut command = false;
    let word = |w: &String| match w.strip_prefix('-') {
        Some(long) if long.starts_with('-') => w.split('=').next().unwrap_or_default().to_owned(),
        // A value may be joined to its letter.
        Some(short) => format!("-{}", short.chars().next().unwrap_or_default()),
        None if !command && w.chars().all(|c| c.is_ascii_lowercase() || c == '-') => {
            command = true;
            w.clone()
        }
        None => "…".into(),
    };
    args.iter().map(word).collect::<Vec<_>>().join(" ")
}

fn quoted(args: &[String]) -> String {
    let word =
        |w: &String| if !w.is_empty() && w.chars().all(|c| c.is_ascii_alphanumeric() || "%@#_-./:=,".contains(c)) { w.clone() } else { format!("{w:?}") };
    args.iter().map(word).collect::<Vec<_>>().join(" ")
}

/// Whether this program was run by the name `tmux`.
pub fn called_as_tmux(argv0: Option<&OsStr>) -> bool {
    argv0.and_then(|a| Path::new(a).file_name()) == Some(OsStr::new(NAME))
}

/// `subline-terminal claude [ARGS...]`: Claude Code in this session with its teammates in panes
/// beside it. Its process alone is told it runs in tmux, with the link to this program first on
/// its PATH as `tmux`; the session's other programs are not.
pub fn claude(args: &[&str]) -> Result<()> {
    use std::os::unix::process::CommandExt;

    let id = proto::env::own_session().ok_or_else(|| format!("subline-terminal claude runs in a subline-terminal session (no ${})", proto::env::ID_VAR))?;
    let daemon = proto::client::connect_or_start(&proto::env::SessionEnv::default())?;
    let pid = proto::client::peer_pid(&daemon).unwrap_or(0);
    drop(daemon);
    let shim = shim()?;
    let path = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(std::iter::once(shim.clone()).chain(std::env::split_paths(&path).filter(|p| *p != shim)))?;
    let mut tmux = OsString::from(proto::paths::socket_path());
    tmux.push(format!(",{pid},0"));
    let err = std::process::Command::new("claude")
        .args(["--teammate-mode", "tmux"])
        .args(args)
        .env("TMUX", tmux)
        .env("TMUX_PANE", format!("%{id}"))
        .env("PATH", path)
        .exec();
    Err(format!("claude: {err}").into())
}

/// The shim's folder, with `tmux` in it a link to this program (made again when it points
/// elsewhere, as after an install to another place).
fn shim() -> Result<PathBuf> {
    proto::paths::socket_dir()?;
    let dir = proto::env::shim_dir().ok_or("the socket has no folder")?;
    std::fs::create_dir_all(&dir)?;
    let link = dir.join(NAME);
    let exe = std::env::current_exe()?;
    if std::fs::read_link(&link).ok() != Some(exe.clone()) {
        let new = dir.join(format!("{NAME}.{}", std::process::id()));
        let _ = std::fs::remove_file(&new);
        std::os::unix::fs::symlink(&exe, &new)?;
        std::fs::rename(&new, &link)?;
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        proto::program::words(line)
    }

    fn parsed(line: &str) -> Command {
        parse(&words(line)).unwrap_or_else(|e| panic!("{line}: {e}"))
    }

    fn split(target: Option<Target>, command: &[&str], side: Side, size: Option<Share>) -> Command {
        let command = command.iter().map(|w| w.to_string()).collect();
        let place = Some(Place { side, size });
        Command::Split { target, focus: false, cwd: None, env: vec![], print: Some("#{pane_id}".into()), command, place }
    }

    fn respawn(target: Target, command: &[&str]) -> Command {
        Command::Respawn { target: Some(target), cwd: None, env: vec![], command: command.iter().map(|w| w.to_string()).collect() }
    }

    /// The command lines Claude Code 2.1.335 calls, in the order it calls them for a teammate.
    #[test]
    fn the_display_message_of_the_startup_is_read_with_its_format() {
        let startup = "#{client_termtype}\t#{allow-passthrough}\t#{focus-events}\t#{pane_top}\t#{pane_left}\t#{status}\t#{status-position}\t#{window_bigger}";
        let line = ["display-message", "-p", "-t", "%3", startup].map(String::from);
        assert_eq!(parse(&line), Ok(Command::Display { target: Some(Target::Pane(SessionId(3))), format: startup.into() }));
    }

    #[test]
    fn display_message_asks_a_format_of_no_target_a_pane_or_a_window() {
        assert_eq!(
            parsed("-S /x/sock display-message -p '#{client_control_mode}'"),
            Command::Display { target: None, format: "#{client_control_mode}".into() }
        );
        assert_eq!(parsed("-S /x/sock display-message -p '#{pane_id}'"), Command::Display { target: None, format: "#{pane_id}".into() });
        assert_eq!(
            parsed("-S X display-message -t %3 -p '#{window_id}'"),
            Command::Display { target: Some(Target::Pane(SessionId(3))), format: "#{window_id}".into() }
        );
    }

    #[test]
    fn the_version_is_asked_with_a_capital_v() {
        assert_eq!(parsed("-V"), Command::Version);
    }

    #[test]
    fn list_panes_asks_the_panes_of_a_window() {
        assert_eq!(
            parsed("-S X list-panes -t @3 -F '#{pane_id}'"),
            Command::ListPanes { target: Some(Target::Window(SessionId(3))), format: "#{pane_id}".into() }
        );
    }

    #[test]
    fn split_window_of_a_teammate_goes_to_the_right_with_a_share_or_below() {
        let first = split(Some(Target::Pane(SessionId(3))), &["cat"], Side::Right, Some(Share::Percent(70)));
        assert_eq!(parsed("-S X split-window -d -t %3 -h -l 70% -P -F '#{pane_id}' -- cat"), first);
        let second = split(Some(Target::Pane(SessionId(5))), &["cat"], Side::Below, None);
        assert_eq!(parsed("-S X split-window -d -t %5 -v -P -F '#{pane_id}' -- cat"), second);
    }

    #[test]
    fn the_options_and_layouts_of_a_teammates_pane_are_not_acted_on() {
        for set in [
            "-S X set-option -p -t %5 window-style bg=default,fg=blue",
            "-S X set-option -p -t %5 pane-border-style fg=blue",
            "-S X set-option -p -t %5 pane-active-border-style fg=blue",
            "-S X set-option -p -t %5 pane-border-format '#[fg=blue,bold] #{pane_title} #[default]'",
            "-S X set-option -p -t %5 remain-on-exit failed",
            "-S X set-option -w -t @3 pane-border-status top",
            "-S X select-layout -t @3 main-vertical",
            "-S X resize-pane -t %3 -x 30%",
        ] {
            assert_eq!(parsed(set), Command::Nothing, "{set}");
        }
    }

    #[test]
    fn select_pane_with_a_title_names_the_pane() {
        assert_eq!(
            parsed("-S X select-pane -t %5 -T researcher"),
            Command::Title { target: Some(Target::Pane(SessionId(5))), title: Some("researcher".into()) }
        );
    }

    #[test]
    fn show_options_asks_the_default_shell_for_its_value_alone() {
        assert_eq!(parsed("-S X show-options -Av -t %5 default-shell"), Command::DefaultShell { value_only: true });
    }

    #[test]
    fn respawn_pane_runs_the_teammates_command_with_or_without_a_shell() {
        let teammate = "cd /w && env CLAUDECODE=1 claude --agent-id a@t";
        let line = ["-S", "X", "respawn-pane", "-k", "-t", "%5", "--", "/bin/zsh", "-c", teammate].map(String::from);
        assert_eq!(parse(&line), Ok(respawn(Target::Pane(SessionId(5)), &["/bin/zsh", "-c", teammate])));
        let line = ["-S", "X", "respawn-pane", "-k", "-t", "%5", "--", teammate].map(String::from);
        assert_eq!(parse(&line), Ok(respawn(Target::Pane(SessionId(5)), &[teammate])));
    }

    #[test]
    fn kill_pane_ends_a_pane() {
        assert_eq!(parsed("-S X kill-pane -t %5"), Command::KillPane { target: Some(Target::Pane(SessionId(5))) });
    }

    #[test]
    fn load_buffer_goes_to_the_clipboard_only_with_a_w() {
        assert_eq!(parsed("load-buffer -w -"), Command::LoadBuffer { file: "-".into(), clipboard: true });
        assert_eq!(parsed("-L claude-swarm-9 load-buffer -"), Command::LoadBuffer { file: "-".into(), clipboard: false });
    }

    #[test]
    fn split_windows_direction_and_size_are_a_side_and_a_share() {
        let place = |line: &str| match parse(&words(line)) {
            Ok(Command::Split { place, .. }) => Ok(place),
            Ok(other) => panic!("{other:?}"),
            Err(e) => Err(e),
        };
        let at = |side, size| Ok(Some(Place { side, size }));
        assert_eq!(place("split-window -bh"), at(Side::Left, None));
        assert_eq!(place("split-window -b -v -p 25"), at(Side::Above, Some(Share::Percent(25))));
        assert_eq!(place("split-window -h -l 40"), at(Side::Right, Some(Share::Cells(40))));
        assert_eq!(place("split-window -v -l 12"), at(Side::Below, Some(Share::Cells(12))));
        assert_eq!(place("split-window -v -l 30% -p 10"), at(Side::Below, Some(Share::Percent(30))), "-l before -p");
        assert_eq!(place("split-window -h -v"), at(Side::Below, None), "the last of the two");
        assert_eq!(place("split-window -b -l 30 -p 5"), Ok(None), "no direction: the layout mode's");
        for bad in ["-h -l 0", "-h -l x", "-v -p 100", "-v -l 0%", "-h -l -3"] {
            assert!(place(&format!("split-window {bad}")).is_err(), "{bad}");
        }
    }

    #[test]
    fn split_window_reads_flags_together_values_attached_and_short_names() {
        let made = Command::Split {
            target: Some(Target::Window(SessionId(3))),
            focus: false,
            cwd: Some("/w".into()),
            env: vec!["A=1".into(), "B=x=y".into()],
            print: Some(SPLIT_FORMAT.into()),
            command: vec!["vim".into(), "a".into()],
            place: None,
        };
        assert_eq!(parsed("-SX splitw -bdfIZP -c/w -eA=1 -e B=x=y -t3: vim a"), made);
    }

    #[test]
    fn split_window_alone_keeps_the_focus_and_prints_nothing() {
        let right = Some(Place { side: Side::Right, size: None });
        assert_eq!(parsed("split-window -h"), Command::Split { target: None, focus: true, cwd: None, env: vec![], print: None, command: vec![], place: right });
    }

    #[test]
    fn respawn_pane_reads_its_folder_and_environment() {
        let again = Command::Respawn { target: Some(Target::Pane(SessionId(4))), cwd: Some("/w".into()), env: vec!["A=1".into()], command: vec![] };
        assert_eq!(parsed("respawnp -k -c /w -e A=1 -t %4"), again);
    }

    #[test]
    fn send_keys_are_names_or_literal_text() {
        let keys = |literal, keys: &[&str]| Command::SendKeys {
            target: Some(Target::Pane(SessionId(4))),
            literal,
            keys: keys.iter().map(|k| k.to_string()).collect(),
        };
        assert_eq!(parsed("send-keys -t %4 'echo hi' Enter"), keys(false, &["echo hi", "Enter"]));
        assert_eq!(parsed("send -l -t %4 Enter"), keys(true, &["Enter"]));
    }

    #[test]
    fn select_pane_alone_moves_no_focus() {
        assert_eq!(parsed("select-pane -t %4"), Command::Title { target: Some(Target::Pane(SessionId(4))), title: None });
    }

    #[test]
    fn display_message_with_a_text_is_for_the_status_line_and_does_nothing() {
        assert_eq!(parsed("display-message hello"), Command::Nothing);
    }

    #[test]
    fn display_reads_a_target_of_a_window_and_a_pane_index() {
        assert_eq!(
            parsed("display -p -F '#{pane_id}' -t 3:0.1"),
            Command::Display { target: Some(Target::Index { window: SessionId(3), index: 1 }), format: "#{pane_id}".into() }
        );
    }

    #[test]
    fn list_panes_with_its_flags_lists_every_pane_in_the_default_format() {
        assert_eq!(parsed("lsp -as -t 3"), Command::ListPanes { target: Some(Target::Window(SessionId(3))), format: LIST_FORMAT.into() });
    }

    #[test]
    fn show_options_with_global_and_window_flags_asks_the_default_shell() {
        assert_eq!(parsed("show-options -gw default-shell"), Command::DefaultShell { value_only: false });
    }

    #[test]
    fn set_does_nothing() {
        assert_eq!(parsed("set -g mouse on"), Command::Nothing);
    }

    #[test]
    fn what_tmux_refuses_is_refused_with_its_words() {
        for (line, why) in [
            ("new-session -d -s claude-swarm", "unknown command: new-session"),
            ("has-session -t claude-swarm", "unknown command: has-session"),
            ("split-window -X", "unknown flag -X"),
            ("split-window -e NOVALUE", "-e expects NAME=VALUE: NOVALUE"),
            ("kill-pane -t", "-t expects an argument"),
            ("kill-pane -t main", "can't find pane: main"),
            ("kill-pane -t 3:1", "can't find window: 3:1"),
            ("show-options -v status", "no option here but default-shell: status"),
            ("load-buffer", "load-buffer takes one file, or - for stdin"),
            ("-S X", "no command"),
        ] {
            assert_eq!(parse(&words(line)), Err(why.into()), "{line}");
        }
    }

    #[test]
    fn targets_are_panes_windows_and_places_as_split_window_prints_them() {
        assert_eq!(target("%7"), Ok(Target::Pane(SessionId(7))));
        assert_eq!(target("@3"), Ok(Target::Window(SessionId(3))));
        for window in ["3", "3:", "3:0"] {
            assert_eq!(target(window), Ok(Target::Window(SessionId(3))), "{window}");
        }
        for place in ["3:0.2", "3:.2", "@3.2", "3.2"] {
            assert_eq!(target(place), Ok(Target::Index { window: SessionId(3), index: 2 }), "{place}");
        }
        assert!(target("%x").is_err() && target("3:0.x").is_err());
    }

    fn session(id: u64, name: &str, parent: Option<u64>) -> SessionInfo {
        let (id, parent) = (SessionId(id), parent.map(SessionId));
        SessionInfo {
            name: name.into(),
            title: String::new(),
            attached: 0,
            ended: None,
            active_ms: 0,
            used_ms: 0,
            unseen: false,
            bell: false,
            cwd: Some("/w".into()),
            program: Some("cat".into()),
            id,
            status: None,
            notified_ms: 0,
            progress: None,
            parent,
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
            background: None,
            muted: false,
            out_of_memory: false,
        }
    }

    /// Leader 3 was itself shown beside 1; 5 and 9 are its teammates.
    fn list() -> Vec<SessionInfo> {
        vec![
            session(9, "b", Some(3)),
            session(1, "first", None),
            session(3, "lead", Some(1)),
            session(5, "a", Some(3)),
            session(7, "other", None),
            session(8, "x", Some(7)),
        ]
    }

    #[test]
    fn a_windows_panes_are_its_first_then_the_sessions_beside_it_as_they_were_made() {
        let list = list();
        let panes = Panes { list: &list, leader: Some(SessionId(3)) };
        let ids = |window| panes.of(SessionId(window)).iter().map(|p| (p.session.id.0, p.index)).collect::<Vec<_>>();
        assert_eq!(ids(3), [(3, 0), (5, 1), (9, 2)]);
        assert_eq!(ids(7), [(7, 0), (8, 1)]);
        assert_eq!(ids(4), []);
        let pane = |t| panes.pane(t).map(|p| (p.session.id.0, p.window.0, p.index));
        assert_eq!(pane(None), Ok((3, 3, 0)), "the leader's window is its own, not the one it is beside");
        assert_eq!(pane(Some(Target::Pane(SessionId(9)))), Ok((9, 3, 2)));
        assert_eq!(pane(Some(Target::Window(SessionId(3)))), Ok((3, 3, 0)), "a window's first pane");
        assert_eq!(pane(Some(Target::Index { window: SessionId(3), index: 2 })), Ok((9, 3, 2)));
        assert_eq!(pane(Some(Target::Pane(SessionId(4)))), Err("can't find pane: %4".into()));
        assert_eq!(pane(Some(Target::Window(SessionId(4)))), Err("can't find pane: 4:0.0".into()));
        assert_eq!(pane(Some(Target::Index { window: SessionId(3), index: 3 })), Err("can't find pane: 3:0.3".into()));
        let elsewhere = Panes { list: &list, leader: None };
        assert_eq!(elsewhere.pane(Some(Target::Pane(SessionId(3)))).map(|p| p.window.0), Ok(1), "seen from no leader, beside 1");
        assert_eq!(elsewhere.pane(None).err(), Some("no pane: $TMUX_PANE is not set".into()));
    }

    #[test]
    fn formats_are_filled_from_the_pane_and_what_tmux_would_say_of_the_terminal() {
        let list = list();
        let pane = Panes { list: &list, leader: Some(SessionId(3)) }.pane(Some(Target::Pane(SessionId(9)))).unwrap();
        let filled = |format: &str| fill(format, |v| pane.var(v));
        assert_eq!(filled("#{pane_id} #{window_id} #{session_name}:#{window_index}.#{pane_index}"), "%9 @3 3:0.2");
        assert_eq!(target(&filled(SPLIT_FORMAT)), Ok(Target::Index { window: SessionId(3), index: 2 }), "what -P prints names the pane back");
        assert_eq!(filled("#{pane_title}|#{pane_dead}|#{pane_current_command}|#{pane_current_path}"), "b|0|cat|/w");
        let startup = "#{client_termtype}\t#{allow-passthrough}\t#{focus-events}\t#{pane_top}\t#{pane_left}\t#{status}\t#{status-position}\t#{window_bigger}";
        assert_eq!(filled(startup), "subline-terminal\toff\ton\t0\t0\toff\tbottom\t0");
        assert_eq!(filled("#{client_control_mode}|## #x #{"), "|# #x #{", "unknown: empty; ## is #; the rest as it is");
    }

    #[test]
    fn keys_go_as_their_bytes_and_other_words_as_they_are() {
        assert_eq!(key("Enter"), b"\r");
        assert_eq!(key("C-c"), [3]);
        assert_eq!(key("C-C"), [3]);
        assert_eq!(key("M-x"), b"\x1bx");
        assert_eq!(key("Up"), b"\x1b[A");
        assert_eq!(key("echo hi"), b"echo hi");
        assert_eq!(key("C-"), b"C-");
        assert_eq!(key("M-xy"), b"M-xy");
    }

    #[test]
    fn a_line_alone_runs_in_the_shell_unless_it_is_a_programs_name_on_path() {
        let exe = std::env::current_exe().unwrap();
        let path = Some(exe.parent().unwrap().as_os_str());
        let name = exe.file_name().unwrap().to_str().unwrap().to_owned();
        assert_eq!(program(vec![], path), None);
        assert_eq!(program(vec![name.clone()], path), Some(vec![name]));
        let shell = |line: &str| Some(vec![default_shell(), "-c".into(), line.into()]);
        assert_eq!(program(vec!["no-such-program-here".into()], path), shell("no-such-program-here"), "a builtin or an alias");
        assert_eq!(program(vec!["cd /w && claude".into()], path), shell("cd /w && claude"));
        assert_eq!(program(vec!["vim".into(), "a b".into()], path), Some(vec!["vim".into(), "a b".into()]));
    }

    #[test]
    fn the_program_answers_as_tmux_by_its_file_name() {
        assert!(called_as_tmux(Some(OsStr::new("/s/tmux-shim/tmux"))));
        assert!(called_as_tmux(Some(OsStr::new("tmux"))));
        assert!(!called_as_tmux(Some(OsStr::new("/bin/subline-terminal"))));
        assert!(!called_as_tmux(None));
    }
}
