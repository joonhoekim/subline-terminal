//! The commands on sessions that need no window: `ls`, `new -d`, `run -d`, `kill`, `rename`, `send`,
//! `capture`, `history` and `exec`.

use std::io::IsTerminal;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use subline_terminal_core::{config::Config, keys, tree};
use subline_terminal_proto::{self as proto, Act, Activity, Exit, Notice, Request, SessionInfo, Target};

use super::{
    Result, acted, ask, duration, is, now_ms, sessions, target, usage,
    words::{self, Opt, options},
};

pub fn list() -> Result<()> {
    let Some(mut daemon) = super::connect_to_running()? else {
        return Ok(());
    };
    let sessions = sessions(&mut daemon)?;
    // As a tree: a session under its parent, two spaces in for each parent above it.
    let rows: Vec<[String; 3]> = tree::rows(&sessions, false)
        .into_iter()
        .map(|tree::Row { index, depth }| {
            let s = &sessions[index];
            let state = match (s.ended, s.attached) {
                (Some(_), _) if s.out_of_memory => "ended (out of memory)".to_owned(),
                (Some(Exit { code: Some(code) }), _) => format!("ended ({code})"),
                (Some(Exit { code: None }), _) => "ended".to_owned(),
                (None, 0) => "detached".to_owned(),
                (None, n) => format!("attached ({n})"),
            };
            [format!("{}{}", "  ".repeat(depth), s.name), state, s.title.clone()]
        })
        .collect();
    for line in table(&rows, std::io::stdout().is_terminal()) {
        println!("{line}");
    }
    Ok(())
}

/// The lines of `ls`: the columns apart by a tab, or on a terminal (`aligned`) apart by spaces
/// up to the widest of each column, as a tab would not line up the names a tree indents.
fn table(rows: &[[String; 3]], aligned: bool) -> Vec<String> {
    use unicode_width::UnicodeWidthStr;
    if !aligned {
        return rows.iter().map(|r| r.join("\t")).collect();
    }
    let wide = |c: usize| rows.iter().map(|r| r[c].width()).max().unwrap_or(0);
    let (names, states) = (wide(0), wide(1));
    let pad = |s: &str, to: usize| format!("{s}{}", " ".repeat(to - s.width()));
    rows.iter().map(|[name, state, title]| format!("{}  {}  {title}", pad(name, names), pad(state, states)).trim_end().to_owned()).collect()
}

/// The folder a new session starts in: `asked`, else this process's, unless the daemon is
/// another machine's. There only a full path says a folder, and that machine is asked for it.
pub fn folder(asked: Option<&str>) -> Result<Option<PathBuf>> {
    let Some(asked) = asked else { return Ok(proto::remote::here()) };
    let folder = PathBuf::from(asked);
    if let Some(host) = proto::remote::host() {
        if !(asked.starts_with('/') || folder.is_absolute()) {
            return Err(format!("{asked} is no full path on {host}").into());
        }
        // The daemon would start the session in the home folder instead.
        return match proto::remote::files::folders(Some(&host), asked.to_owned()) {
            Ok(_) => Ok(Some(folder)),
            Err(proto::remote::files::Miss::Failed(why)) => Err(format!("{host}: {why}").into()),
            Err(_) => Err(format!("{asked} is not a folder on {host}").into()),
        };
    }
    let folder = std::path::absolute(folder)?;
    if folder.is_dir() { Ok(Some(folder)) } else { Err(format!("{asked} is not a folder").into()) }
}

/// A new session with no window on it, at 80 × 24 until one shows it, listed under session
/// `parent` if given, which must be running; its name is printed.
pub fn detached(name: Option<String>, command: Option<Vec<String>>, parent: Option<&str>, cwd: Option<PathBuf>) -> Result<()> {
    let mut daemon = proto::client::connect_or_start(&super::session_env())?;
    let parent = match parent {
        Some(parent) => {
            let list = sessions(&mut daemon)?;
            let session = super::find(&list, parent)?;
            if session.ended.is_some() {
                return Err(format!("{} has ended: an ended session is no parent", session.name).into());
            }
            Some(session.id)
        }
        None => None,
    };
    let name = super::new_session(&mut daemon, name, cwd, command.unwrap_or_default())?;
    println!("{name}");
    match parent {
        // Set after it is made, as the window's drag does; a refusal is the answer.
        Some(parent) => {
            acted(&mut daemon, &Request::named(&name, Act::SetParent(Some(parent)))).map_err(|e| format!("{name} is not under its parent: {e}").into())
        }
        None => Ok(()),
    }
}

pub fn kill(name: &str) -> Result<()> {
    act(name, Act::Kill)
}

/// Ends every session one of whose folders (its own, and the one its program said it works in)
/// is in the git work tree `path` is in, and prints the name of each. Sessions are named by number, so one renamed
/// meanwhile is still the one listed.
pub fn kill_tree(path: &str) -> Result<()> {
    let real = subline_terminal_core::worktree::real;
    let Some(root) = subline_terminal_core::worktree::tree(&real(std::path::Path::new(path))).map(|t| real(&t.root)) else {
        return Err(format!("{path} is in no git work tree").into());
    };
    let mut daemon = super::connect()?;
    let listed = sessions(&mut daemon)?;
    let ending: Vec<_> = listed.iter().filter(|s| super::list::trees_of(s).iter().any(|t| real(&t.root) == root)).collect();
    for s in &ending {
        proto::write(&mut daemon, &Request::numbered(s.id, Act::Kill))?;
    }
    // The list asked for after them is the answer that they were taken.
    sessions(&mut daemon)?;
    for s in ending {
        println!("{}", s.name);
    }
    Ok(())
}

/// Whether session `name` and those under it tell the user anything.
pub fn mute(name: &str, muted: bool) -> Result<()> {
    act(name, Act::Mute(muted))
}

/// Names session `name` `to`; a name another session has is refused, not numbered.
pub fn rename(name: &str, to: &str) -> Result<()> {
    act(name, Act::Rename { to: to.to_owned(), numbered: false })
}

/// Asks the daemon for `act` on session `name`, and ends with its refusal when there is one.
fn act(name: &str, act: Act) -> Result<()> {
    let target = target(name)?;
    acted(&mut super::connect()?, &Request::Session(target, act))
}

/// How long `send --enter` waits for the session to write what was typed before it types the
/// Enter all the same: a program that echoes nothing takes the Enter after this.
const ECHO_WITHIN: Duration = Duration::from_secs(1);

/// What `send` does besides typing the text.
#[derive(Debug, Default, PartialEq, Eq)]
struct Sending<'a> {
    /// The text is this file's, stdin's for `-`, in place of the word after NAME.
    file: Option<&'a str>,
    /// Enter is typed after the text, apart from it.
    enter: bool,
    /// The text goes in as a paste, where the program asked to be told of one, without Enter.
    paste: bool,
    /// Text the user typed and did not send is not heeded.
    now: bool,
    /// The time before the text is typed is printed, for `wait --since`.
    mark: bool,
    /// It waits until the session wrote and then wrote nothing for this long.
    quiet: Option<Duration>,
    /// How long it waits for that at most.
    timeout: Option<Duration>,
    /// What is in the way of the text is told at once, not waited out.
    no_wait: bool,
}

/// The words after `send NAME`: the text (none with `--file`) and what is done besides.
fn sending<'a>(words: &'a [&'a str]) -> std::result::Result<(Option<&'a str>, Sending<'a>), super::Usage> {
    const SPEC: &[Opt] = &[
        Opt::value(&["--file"]),
        Opt::flag(&["--enter"]),
        Opt::flag(&["--paste"]),
        Opt::flag(&["--now"]),
        Opt::flag(&["--mark"]),
        Opt::maybe_value(&["--wait"]),
        Opt::value(&["--timeout"]),
        Opt::flag(&["--no-wait"]),
    ];
    const NAMES: &[&str] = &["--file", "--enter", "--paste", "--now", "--mark", "--wait", "--timeout", "--no-wait"];
    let wrong = |reason: &str| super::Usage(reason.to_owned());
    // A first word that is one of the options is one; any other is the text, typed as it is.
    let (text, rest) = match words {
        [first, rest @ ..] if !NAMES.contains(first) => (Some(*first), rest),
        _ => (None, words),
    };
    let o = options(rest, SPEC).filter(|o| o.rest.is_empty()).ok_or_else(|| wrong(""))?;
    let timed = |name| o.value(name).map(|t| duration(t).ok_or_else(|| wrong(&format!("not a time: {t} (500ms, 90s, 9m30s, 2m)")))).transpose();
    let quiet = o.has("--wait").then(|| timed("--wait").map(|t| t.unwrap_or(Duration::from_millis(500)))).transpose()?;
    let asked = Sending {
        file: o.value("--file"),
        enter: o.has("--enter"),
        paste: o.has("--paste"),
        now: o.has("--now"),
        mark: o.has("--mark"),
        quiet,
        timeout: timed("--timeout")?,
        no_wait: o.has("--no-wait"),
    };
    match (text, asked.file) {
        (None, None) => return Err(wrong("the text, or --file PATH")),
        (Some(_), Some(_)) => return Err(wrong("the text or --file PATH, not both")),
        _ => {}
    }
    if asked.timeout.is_some() && asked.quiet.is_none() {
        return Err(wrong("--timeout goes with --wait"));
    }
    if asked.paste && asked.enter {
        return Err(wrong("--enter pastes the text already: --paste is for one without Enter"));
    }
    if asked.now && !asked.enter {
        return Err(wrong("--now goes with --enter"));
    }
    if asked.no_wait && !asked.enter && !asked.paste {
        return Err(wrong("--no-wait goes with --enter or --paste"));
    }
    Ok((text, asked))
}

/// The text of `--file PATH`, stdin's for `-`, without the line ends it ends with, as the
/// shell's `$(cat PATH)` has it: Enter is `--enter`'s.
fn file_text(path: &str) -> Result<String> {
    use std::io::Read;
    let mut text = String::new();
    match path {
        "-" => std::io::stdin().read_to_string(&mut text).map_err(|e| format!("stdin: {e}"))?,
        path => std::fs::File::open(path).and_then(|mut f| f.read_to_string(&mut text)).map_err(|e| format!("{path}: {e}"))?,
    };
    Ok(text.trim_end_matches(['\n', '\r']).to_owned())
}

/// What `send --enter` found when it typed, told on stderr.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Typed {
    /// The session was at rest.
    AtRest,
    /// It was busy: the text may wait in its input until it reads it.
    Busy,
    /// It waited until the user's text was sent or gone.
    AfterDraft,
}

impl Typed {
    fn word(self) -> &'static str {
        match self {
            Self::AtRest => "typed",
            Self::Busy => "typed-busy",
            Self::AfterDraft => "waited-draft",
        }
    }
}

/// `send NAME (TEXT | --file PATH) [--enter | --paste] [--mark] [--wait [500ms]] [--timeout 1m]`: TEXT
/// typed into the session as it is.
///
/// With `--enter`, Enter is typed after it in a write of its own, once the session wrote what
/// it got: a line editor that reads in raw mode takes a text and a CR that come in one read as
/// pasted text, and the CR as a newline of it. Where the program asked for bracketed paste the
/// text goes as a paste. What it found is told on stderr as `NAME<tab>WORD` ([`Typed`]), and
/// that the text was in the input already when the screen shows it. With `--paste` it is a paste
/// too and stays in the input, a draft as the user's own is; with `--no-wait` it is not typed
/// after one that is there. With `--mark`, the time
/// before the text is typed is printed. With `--wait`, it ends when the session wrote and then
/// wrote nothing for that long; 124 when the time ran out first.
///
/// From a session it types nothing into another that told it waits, when the settings leave the
/// answer to the user (`agents.answers`).
pub fn send(word: &str, words: &[&str]) -> Result<i32> {
    let (text, Sending { file, enter, paste, now: heedless, mark, quiet, timeout, no_wait }) = sending(words)?;
    let target = target(word)?;
    let text = match (text, file) {
        (Some(text), _) => text.to_owned(),
        (None, file) => file_text(file.unwrap_or("-"))?,
    };
    let timeout = timeout.unwrap_or(Duration::from_secs(60));
    let mut daemon = super::connect()?;
    let is_it = |s: &SessionInfo| is(s, &target);
    // The last output's time, None once the session ended.
    let written = |daemon: &mut proto::Stream| -> Result<Option<u64>> {
        let s = sessions(daemon)?.into_iter().find(is_it).ok_or_else(|| format!("no session {word} (renamed or ended)"))?;
        Ok(s.ended.is_none().then_some(s.active_ms))
    };
    let told_waiting = |s: &SessionInfo| s.ended.is_none() && s.status.as_ref().is_some_and(|told| told.state == Activity::Waiting);
    let there = sessions(&mut daemon)?;
    let session = there.iter().find(|s| is_it(s));
    // Named as it is now in what is said of it.
    let name = session.map_or(word, |s| s.name.as_str()).to_owned();
    let answers = session.is_some_and(told_waiting);
    let busy = session.is_some_and(|s| matches!(subline_terminal_core::activity::activity(s, now_ms()), Some((Activity::Busy, _))));
    if let Some(own) = proto::env::own_session() {
        let waits = answers && session.is_some_and(|s| s.id != own);
        if waits && Config::load().0.user_answers() {
            return Err(format!("{name} waits for an answer, which is the user's to give (agents.answers = \"user\")").into());
        }
    }
    let before = written(&mut daemon)?;
    let bytes = match (enter || paste) && before.is_some() && peek(&mut daemon, &target, &name, 1)?.modes.bracketed_paste {
        true => keys::bracketed(&keys::pasted(&text)),
        false => text.as_bytes().to_vec(),
    };
    // The text and its Enter go in with nothing of others between them.
    let held = enter && before.is_some();
    let mut typed = if busy { Typed::Busy } else { Typed::AtRest };
    let mut again = false;
    if held {
        // What a session waits for is an answer, which no draft is in the way of.
        let keeps = !heedless && !answers && Config::load().0.keeps_drafts();
        let parks = session.is_some_and(|s| s.program.as_deref() == Some(proto::PARKS_DRAFTS));
        let within = if no_wait { Duration::ZERO } else { DRAFT_WITHIN };
        let Some((draft, waited)) = hold(&mut daemon, &target, &name, keeps && !parks, within)? else { return Ok(IN_THE_WAY) };
        if waited {
            typed = Typed::AfterDraft;
        }
        // Asked meanwhile, it would take the Enter as the answer to what nobody read.
        if !answers && sessions(&mut daemon)?.iter().any(|s| is_it(s) && told_waiting(s)) {
            return Err(format!("{name} came to wait for an answer: nothing is typed").into());
        }
        again = screen_shows_typed(&peek(&mut daemon, &target, &name, LOOKED_AT)?, &text);
        if draft && keeps && parks {
            let seen = written(&mut daemon)?;
            proto::write(&mut daemon, &Request::Session(target.clone(), Act::Send { bytes: b"\x13".to_vec(), from: None }))?;
            let parked = Instant::now();
            // At least this long, as what a program at work draws is no sign that it read the key.
            std::thread::sleep(APART);
            while parked.elapsed() < ECHO_WITHIN / 2 && written(&mut daemon)? == seen {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
    if paste && no_wait && before.is_some() {
        let keeps = !answers && Config::load().0.keeps_drafts();
        if hold(&mut daemon, &target, &name, keeps, Duration::ZERO)?.is_none() {
            return Ok(IN_THE_WAY);
        }
    }
    let before = if held { written(&mut daemon)? } else { before };
    let since = now_ms();
    let from = proto::env::own_session();
    let typing = if paste { Act::Paste { bytes, from } } else { Act::Send { bytes, from } };
    proto::write(&mut daemon, &Request::Session(target.clone(), typing))?;
    if paste && no_wait {
        proto::write(&mut daemon, &Request::Session(target.clone(), Act::Release))?;
    }
    let mut now = written(&mut daemon)?;
    if enter {
        let typed = Instant::now();
        while now.is_some() && now == before && typed.elapsed() < ECHO_WITHIN {
            std::thread::sleep(Duration::from_millis(10));
            now = written(&mut daemon)?;
        }
        // No sender: the text was the message, and this is its end.
        proto::write(&mut daemon, &Request::Session(target.clone(), Act::Send { bytes: b"\r".to_vec(), from: None }))?;
        // What the user typed meanwhile is not read with the Enter, as pasted text.
        std::thread::sleep(APART);
        proto::write(&mut daemon, &Request::Session(target.clone(), Act::Release))?;
        now = written(&mut daemon)?;
    }
    if held {
        eprintln!("{name}\t{}", typed.word());
        if again {
            eprintln!("subline-terminal: {name} showed this text in its input already, typed and not sent");
        }
    }
    if mark && enter && text.starts_with('/') {
        eprintln!("subline-terminal: a slash command may run without telling the hook: wait --taken may not see that {name} took it");
    }
    if mark {
        println!("{since}");
    }
    let (Some(quiet), Some(mut seen)) = (quiet, before) else { return Ok(0) };
    // Output came when the time of the last one changed; it settled when it has not for `quiet`.
    let (until, mut came, mut changed) = (Instant::now() + timeout, false, Instant::now());
    loop {
        match now {
            None => return Ok(0),
            Some(t) if t != seen => (seen, came, changed) = (t, true, Instant::now()),
            Some(_) if came && changed.elapsed() >= quiet => {
                super::read(&mut daemon, target);
                return Ok(0);
            }
            Some(_) => {}
        }
        if Instant::now() >= until {
            return Ok(TIMED_OUT);
        }
        std::thread::sleep(Duration::from_millis(50));
        now = written(&mut daemon)?;
    }
}

/// What a command ends with when the time it waits at most ran out, as `timeout(1)` does.
const TIMED_OUT: i32 = 124;

/// The rows `send` looks at for its text in the input: enough for a screen, as the input may
/// be above the last rows written (a box drawn under it).
const LOOKED_AT: u16 = 100;

/// Whether `screen` shows the last line of `text` on the cursor's row and the rows it may have
/// wrapped onto above it, blanks left out: the text is in the input, typed and not sent. Text
/// a program shows in its place (a pasted text folded into one line) is not seen.
fn screen_shows_typed(screen: &proto::Screen, text: &str) -> bool {
    let cols = screen.cols.max(1) as usize;
    let rows: Vec<String> = screen.cells.chunks(cols).map(|row| row.iter().map(|c| c.c).collect()).collect();
    shows_typed(&rows, screen.cursor.row as usize, cols, text)
}

/// As [`screen_shows_typed`], of the screen's `rows`, `cols` wide, the cursor on row `at`.
fn shows_typed(rows: &[String], at: usize, cols: usize, text: &str) -> bool {
    let squeezed = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let Some(last) = text.lines().map(squeezed).rfind(|l| !l.is_empty()) else { return false };
    if at >= rows.len() {
        return false;
    }
    let from = at.saturating_sub(last.chars().count() / cols);
    squeezed(&rows[from..=at].concat()).contains(&last)
}

/// How long two keys are apart that a program is to read as two.
const APART: Duration = Duration::from_millis(50);

/// How long `send --enter` waits for the user to be done with a draft.
const DRAFT_WITHIN: Duration = Duration::from_secs(60);

/// Holds session `target` (`name` now) for this connection, waiting at most `within` for
/// another's hold to end and with `unless_draft` for the user's draft to be gone. Whether there
/// is a draft, and whether it waited for one; none, the reason told on stderr, when what is in
/// the way stayed.
fn hold(daemon: &mut proto::Stream, target: &Target, name: &str, unless_draft: bool, within: Duration) -> Result<Option<(bool, bool)>> {
    let asked = Instant::now();
    let mut waited = false;
    loop {
        let (taken, draft) = ask(daemon, &Request::Session(target.clone(), Act::Hold { unless_draft }), |n| match n {
            Notice::Held { taken, draft } => Some((taken, draft)),
            _ => None,
        })?;
        if taken {
            return Ok(Some((draft, waited)));
        }
        waited |= draft;
        if asked.elapsed() >= within {
            match draft {
                false => eprintln!("subline-terminal: {name} is being typed into: nothing is typed"),
                true => eprintln!("subline-terminal: {name} has text that was typed or pasted and not sent: nothing is typed (--now types it all the same)"),
            }
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// What `send --enter` ends with when the user's text, or another's, was in the way.
const IN_THE_WAY: i32 = 3;

/// `send NAME --key KEY`: a key typed into the session, as its program asked for keys.
pub fn send_key(word: &str, key: &str) -> Result<()> {
    let Some((sym, text, modifiers)) = named_key(key) else {
        return usage(format!("no key {key}: {}", KEYS.join(", ")));
    };
    let target = target(word)?;
    let mut daemon = super::connect()?;
    let modes = peek(&mut daemon, &target, word, 1)?.modes;
    let bytes = keys::encode_event(sym, text, &modifiers, &modes, keys::Kind::Press).unwrap_or_default();
    acted(&mut daemon, &Request::Session(target, Act::Send { bytes, from: proto::env::own_session() }))
}

const KEYS: &[&str] = &["enter", "esc", "tab", "shift-tab", "up", "down", "left", "right", "ctrl-c"];

/// The key called `name`: its symbol, the text it types and the modifiers held.
fn named_key(name: &str) -> Option<(keys::Keysym, Option<&'static str>, keys::Modifiers)> {
    use keys::{Keysym, Modifiers};
    let plain = Modifiers::default();
    Some(match name {
        "enter" => (Keysym::Return, Some("\r"), plain),
        "esc" => (Keysym::Escape, Some("\x1b"), plain),
        "tab" => (Keysym::Tab, Some("\t"), plain),
        "shift-tab" => (Keysym::ISO_Left_Tab, None, Modifiers { shift: true, ..plain }),
        "up" => (Keysym::Up, None, plain),
        "down" => (Keysym::Down, None, plain),
        "left" => (Keysym::Left, None, plain),
        "right" => (Keysym::Right, None, plain),
        "ctrl-c" => (Keysym::c, Some("\x03"), Modifiers { ctrl: true, ..plain }),
        _ => return None,
    })
}

fn peek(daemon: &mut proto::Stream, target: &Target, name: &str, rows: u16) -> Result<proto::Screen> {
    let request = Request::Session(target.clone(), Act::Peek { offset: 0, rows });
    ask(daemon, &request, |n| match n {
        Notice::Peek { screen, .. } => Some(screen),
        _ => None,
    })?
    .ok_or_else(|| format!("no session {name}").into())
}

/// `capture NAME [-n LINES] [--rows]`: the session's last LINES lines, its whole history
/// without. A line is what the program printed as one: the rows the terminal wrapped it into
/// are joined back. With `--rows` it is each row of the screen, as wide as the session.
///
/// One look asks for one row first to learn how many there are, as the rows past them would
/// come as blank cells. The last lines are looked for in more rows until there are more of them
/// than asked: the first of the rows read may begin in the middle of its line.
pub fn capture(name: &str, options: &[&str]) -> Result<()> {
    let Some(o) =
        words::options(options, &[Opt::value(&["-n"]), Opt::flag(&["--rows"]), Opt::flag(&["--json"]), Opt::flag(&["--watch"])]).filter(|o| o.rest.is_empty())
    else {
        return usage("");
    };
    let last = match o.value("-n").map(|n| n.parse::<usize>().map_err(|_| n)).transpose() {
        Ok(last) => last,
        Err(n) => return usage(format!("not a number of lines: {n}")),
    };
    if o.has("--watch") && !o.has("--json") {
        return usage("--watch goes with --json");
    }
    let target = target(name)?;
    if o.has("--json") {
        return if o.has("--watch") { super::screen::watch(name, &target, last) } else { super::screen::print(name, &target, last) };
    }
    let by_rows = o.has("--rows");
    if last == Some(0) {
        return Ok(());
    }
    let mut daemon = super::connect()?;
    let all = (peek(&mut daemon, &target, name, 1)?.history + 1).min(u16::MAX as usize);
    let mut rows = last.unwrap_or(all).clamp(1, all);
    let mut printed = loop {
        let screen = peek(&mut daemon, &target, name, rows as u16)?;
        if by_rows {
            break screen.text();
        }
        let lines = screen.lines();
        match last {
            Some(n) if lines.len() <= n && rows < all => rows = rows.saturating_mul(2).min(all),
            _ => break lines[lines.len().saturating_sub(last.unwrap_or(usize::MAX))..].to_vec(),
        }
    };
    while printed.last().is_some_and(String::is_empty) {
        printed.pop();
    }
    for line in printed {
        println!("{line}");
    }
    super::read(&mut daemon, target);
    Ok(())
}

fn commands(daemon: &mut proto::Stream, target: &Target) -> Result<Vec<proto::Command>> {
    ask(daemon, &Request::Session(target.clone(), Act::History), |n| match n {
        Notice::History(h) => Some(h),
        _ => None,
    })
}

/// The commands typed at the session's prompts, the oldest first: how each ended, how long it
/// ran, what it was.
pub fn history(name: &str) -> Result<()> {
    let target = target(name)?;
    let mut daemon = super::connect()?;
    for c in commands(&mut daemon, &target)?.iter().rev() {
        let status = match (c.done, c.status) {
            (false, _) => "…".to_owned(),
            (true, Some(s)) => s.to_string(),
            (true, None) => "-".to_owned(),
        };
        let ms = c.ms.map_or("-".to_owned(), |ms| format!("{ms}ms"));
        println!("{status}\t{ms}\t{}", c.text);
    }
    super::read(&mut daemon, target);
    Ok(())
}

/// `line` typed at the session's prompt; once its next prompt comes, its output printed and its
/// status returned. The prompts are the shell integration's (OSC 133), so a shell without it is
/// told apart by the line never showing as a command. Not typed into a full-screen program, nor
/// while the last command runs: the keys would go to it. A line the shell gave no status for (it
/// ran nothing, or the shell took its integration from an older version) is an error, not a
/// success.
pub fn exec(word: &str, line: &str) -> Result<i32> {
    if line.contains(['\n', '\r']) {
        return usage("exec takes one line");
    }
    let target = target(word)?;
    let mut daemon = super::connect()?;
    let session = super::find(&sessions(&mut daemon)?, word)?.clone();
    if session.ended.is_some() {
        return Err(format!("{} has ended", session.name).into());
    }
    let name = session.name.as_str();
    if peek(&mut daemon, &target, name, 1)?.modes.alt_screen {
        return Err(format!("{name} shows a full-screen program").into());
    }
    let before = commands(&mut daemon, &target)?;
    if before.first().is_some_and(|c| !c.done) {
        return Err(format!("{name} is still running {}", before[0].text).into());
    }
    // The number, not the count: once the history is full, old prompts go as new ones come.
    let last = before.first().map(|c| c.n);
    let enter = if cfg!(windows) { "\r" } else { "\n" };
    let request = Request::Session(target.clone(), Act::Send { bytes: format!("{line}{enter}").into_bytes(), from: proto::env::own_session() });
    proto::write(&mut daemon, &request)?;
    let (typed, mut seen) = (Instant::now(), false);
    let command = loop {
        match commands(&mut daemon, &target)?.into_iter().next() {
            Some(c) if Some(c.n) != last => {
                if c.done {
                    break c;
                }
                seen = true;
            }
            _ if seen => return Err(format!("{name}: the command's output outgrew the history, so how it ended is lost").into()),
            _ if typed.elapsed() > Duration::from_secs(5) => {
                return Err(
                    format!("{name} shows no prompts: exec needs the shell integration (bash, PowerShell), and output no longer than the history").into()
                );
            }
            _ => {}
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let output = ask(&mut daemon, &Request::Session(target.clone(), Act::CommandOutput { below: command.line }), |n| match n {
        Notice::CommandOutput(text) => Some(text),
        _ => None,
    })?;
    if !output.is_empty() {
        println!("{output}");
    }
    super::read(&mut daemon, target);
    command.status.ok_or_else(|| {
        format!("{name}'s shell did not tell how the line ended: it ran nothing, or the shell has an older integration (a new session has this one)").into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ls_parts_its_columns_by_a_tab_and_on_a_terminal_lines_them_up() {
        let row = |a: &str, b: &str, c: &str| [a.to_owned(), b.to_owned(), c.to_owned()];
        let rows = [row("lead", "attached (1)", "작업"), row("  worker", "detached", ""), row("한글", "ended", "x")];
        assert_eq!(table(&rows, false), ["lead\tattached (1)\t작업", "  worker\tdetached\t", "한글\tended\tx"]);
        assert_eq!(
            table(&rows, true),
            ["lead      attached (1)  작업", "  worker  detached", "한글      ended         x"],
            "a wide character takes two columns"
        );
    }

    #[test]
    fn send_reads_what_it_does_besides_typing() {
        fn read<'a>(words: &'a [&'a str]) -> std::result::Result<(Option<&'a str>, Sending<'a>), String> {
            sending(words).map_err(|e| e.0)
        }
        assert_eq!(read(&["text"]), Ok((Some("text"), Sending::default())));
        assert_eq!(
            read(&["text", "--enter", "--mark", "--wait", "--timeout", "5s"]),
            Ok((
                Some("text"),
                Sending { enter: true, mark: true, quiet: Some(Duration::from_millis(500)), timeout: Some(Duration::from_secs(5)), ..Sending::default() }
            ))
        );
        assert_eq!(read(&["text", "--wait", "2s", "--enter"]).map(|(_, s)| (s.quiet, s.enter)), Ok((Some(Duration::from_secs(2)), true)));
        assert_eq!(read(&["--file", "brief.md", "--enter"]), Ok((None, Sending { file: Some("brief.md"), enter: true, ..Sending::default() })));
        assert_eq!(read(&["-"]).map(|(text, s)| (text, s.file)), Ok((Some("-"), None)), "a dash alone is typed");
        assert_eq!(read(&["--file", "-"]).map(|(text, s)| (text, s.file)), Ok((None, Some("-"))), "--file - is stdin");
        assert!(read(&["text", "--file", "f"]).is_err(), "text or file");
        assert!(read(&["--file"]).is_err());
        assert_eq!(read(&["/tmp/a.png", "--paste"]), Ok((Some("/tmp/a.png"), Sending { paste: true, ..Sending::default() })));
        assert!(read(&["text", "--paste", "--no-wait"]).is_ok() && read(&["text", "--no-wait"]).is_err());
        assert!(read(&["text", "--paste", "--enter"]).is_err(), "a paste, or a text that is sent");
        assert!(read(&["text", "--timeout", "5s"]).is_err(), "a time to wait at most, and no wait");
        assert!(read(&["text", "--wait", "soon"]).unwrap_err().contains("not a time"));
        assert!(read(&["text", "--now"]).is_err(), "it goes with --enter");
        assert!(read(&["text", "--bad"]).is_err());
        let twice = read(&["text", "--wait", "2s", "--enter", "--wait", "--enter", "--wait", "3s"]);
        assert_eq!(twice.map(|(_, s)| (s.quiet, s.enter)), Ok((Some(Duration::from_secs(2)), true)), "the first of each kept");
        for flag in ["--enter", "--mark", "--wait", "--timeout"] {
            assert!(read(&[flag]).is_err(), "{flag} in the text's place would be typed");
        }
    }

    #[test]
    fn the_text_is_seen_in_the_input_on_the_cursors_row_and_those_it_wrapped_onto() {
        let rows = |rows: &[&str]| rows.iter().map(|r| format!("{r:<10}")).collect::<Vec<_>>();
        let box_ = rows(&["ran first", "> do it", "----------"]);
        assert!(shows_typed(&box_, 1, 10, "do it"));
        assert!(shows_typed(&box_, 1, 10, "line one\ndo it"), "its last line");
        assert!(!shows_typed(&box_, 1, 10, "first"), "not on the cursor's row");
        assert!(!shows_typed(&box_, 1, 10, ""));
        assert!(!shows_typed(&box_, 7, 10, "do it"), "a cursor off the rows");
        assert!(shows_typed(&rows(&["> a long t", "ext here"]), 1, 10, "a long text here"), "wrapped onto the row above");
    }
}
