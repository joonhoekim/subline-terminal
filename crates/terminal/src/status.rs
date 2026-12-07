//! The sessions as programs read them, and what the programs in them say they do: `ls --json`,
//! `ls --watch`, `self`, `status`, `peers`, and `hook claude` for Claude Code.

use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use serde_json::{Value, json};
use subline_terminal_proto::{self as proto, Activity, Notice, Progress, ProgressKind, Request, SessionInfo};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Programs taken as at work when they say nothing themselves (agents) \[잠정\]; not `node`,
/// which most things are.
const AT_WORK: &[&str] = &["claude", "codex", "gemini", "aider", "opencode"];

/// A git working tree: its top folder, its own git folder, and the repository's, which a
/// linked worktree shares with the main one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tree {
    pub root: PathBuf,
    pub git: PathBuf,
    pub repo: PathBuf,
}

impl Tree {
    /// The branch checked out, else the commit, short.
    pub fn branch(&self) -> Option<String> {
        let head = std::fs::read_to_string(self.git.join("HEAD")).ok()?;
        let head = head.trim();
        Some(match head.strip_prefix("ref: ") {
            Some(r) => r.strip_prefix("refs/heads/").unwrap_or(r).to_owned(),
            None => head.chars().take(7).collect(),
        })
    }
}

/// The working tree `dir` is in, by the `.git` found going up.
pub fn tree(dir: &Path) -> Option<Tree> {
    for at in dir.ancestors() {
        let git = at.join(".git");
        if git.is_dir() {
            return Some(Tree { root: real(at), git: real(&git), repo: real(&git) });
        }
        if git.is_file() {
            let text = std::fs::read_to_string(&git).ok()?;
            let gitdir = at.join(text.strip_prefix("gitdir:")?.trim());
            let common = std::fs::read_to_string(gitdir.join("commondir")).map_or_else(|_| gitdir.clone(), |c| gitdir.join(c.trim()));
            return Some(Tree { root: real(at), git: real(&gitdir), repo: real(&common) });
        }
    }
    None
}

fn real(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_owned())
}

/// `real` for a file that may be gone (deleted since it was written): its folder's.
fn real_file(p: &Path) -> PathBuf {
    match (std::fs::canonicalize(p), p.parent(), p.file_name()) {
        (Ok(p), ..) => p,
        (Err(_), Some(dir), Some(name)) => real(dir).join(name),
        _ => p.to_owned(),
    }
}

fn tree_of(s: &SessionInfo) -> Option<Tree> {
    s.cwd.as_deref().and_then(|c| tree(Path::new(c)))
}

/// It said what it does, or runs a program known to work on its own.
pub fn at_work(s: &SessionInfo) -> bool {
    s.ended.is_none() && (s.status.is_some() || s.program.as_deref().is_some_and(|p| AT_WORK.contains(&p)))
}

/// Output this recent is a program at work \[잠정\].
const BUSY_MS: u64 = 3000;
/// A bell or notification at most this long before the last output is still the last thing it
/// did: a program draws its question, then rings.
const RANG_MS: u64 = 1500;

/// What it does, as it said, else as its terminal shows: a program writing is busy, one that
/// rang or asked for a notification since it last wrote waits, any other idle (as is the shell
/// at its prompt). Whether it said; none once ended.
pub fn activity(s: &SessionInfo, now: u64) -> Option<(Activity, bool)> {
    if s.ended.is_some() {
        return None;
    }
    if let Some(st) = &s.status {
        return Some((st.state, true));
    }
    let guess = match s.program {
        None => Activity::Idle,
        Some(_) if s.notified_ms > 0 && s.notified_ms + RANG_MS >= s.active_ms => Activity::Waiting,
        Some(_) if now.saturating_sub(s.active_ms) < BUSY_MS => Activity::Busy,
        Some(_) => Activity::Idle,
    };
    Some((guess, false))
}

/// What a list of sessions shows of what one does: what its program said unless that is idle,
/// and of what is guessed only waiting, which no clock changes. With its mark, a cell wide.
pub fn shown(s: &SessionInfo) -> Option<(Activity, &'static str)> {
    let state = match &s.status {
        _ if s.ended.is_some() => return None,
        Some(said) => said.state,
        None if s.program.is_some() && s.notified_ms > 0 && s.notified_ms + RANG_MS >= s.active_ms => Activity::Waiting,
        None => return None,
    };
    let mark = match state {
        Activity::Idle => return None,
        Activity::Busy => "▸",
        Activity::Waiting => "?",
        Activity::Done => "✓",
        Activity::Error => "✕",
    };
    Some((state, mark))
}

fn progress_word(kind: ProgressKind) -> &'static str {
    match kind {
        ProgressKind::Normal => "normal",
        ProgressKind::Error => "error",
        ProgressKind::Indeterminate => "indeterminate",
        ProgressKind::Paused => "paused",
    }
}

/// How far a program says it has come, in a few cells: `40%`, `✕ 40%`, `‖ 40%`, `…`.
pub fn progress_text(p: Progress) -> String {
    match p.kind {
        ProgressKind::Normal => format!("{}%", p.percent),
        ProgressKind::Error if p.percent == 0 => "✕".into(),
        ProgressKind::Error => format!("✕ {}%", p.percent),
        ProgressKind::Indeterminate => "…".into(),
        ProgressKind::Paused => format!("‖ {}%", p.percent),
    }
}

pub fn to_json(s: &SessionInfo) -> Value {
    let state = match (s.ended, s.attached) {
        (Some(_), _) => "ended",
        (None, 0) => "detached",
        (None, _) => "attached",
    };
    let tree = tree_of(s);
    let activity = activity(s, now_ms());
    json!({
        "id": s.id,
        "name": s.name,
        "title": s.title,
        "state": state,
        "windows": s.attached,
        "exit_code": s.ended.flatten(),
        "cwd": s.cwd,
        "program": s.program,
        "tree": tree.as_ref().map(|t| t.root.to_string_lossy().into_owned()),
        "repo": tree.as_ref().map(|t| t.repo.to_string_lossy().into_owned()),
        "branch": tree.as_ref().and_then(Tree::branch),
        "active_ms": s.active_ms,
        "used_ms": s.used_ms,
        "notified_ms": s.notified_ms,
        "progress": s.progress.map(|p| json!({ "state": progress_word(p.kind), "percent": p.percent })),
        "unseen": s.unseen,
        "bell": s.bell,
        "at_work": at_work(s),
        "activity": activity.map(|(a, _)| a.word()),
        "activity_told": activity.is_some_and(|(_, told)| told),
        "status": s.status.as_ref().map(|a| json!({ "state": a.state.word(), "note": a.note, "since_ms": a.since_ms })),
        "beside": s.beside,
        "tail": s.tail,
    })
}

pub fn sessions(daemon: &mut proto::Stream) -> Result<Vec<SessionInfo>> {
    proto::write(daemon, &Request::List)?;
    while let Some(notice) = proto::read::<Notice>(daemon)? {
        match notice {
            Notice::Error(err) => return Err(err.into()),
            Notice::Sessions(list) => return Ok(list),
            _ => {}
        }
    }
    Err("the daemon hung up".into())
}

/// No daemon is no sessions.
fn all() -> Result<Vec<SessionInfo>> {
    match proto::connect() {
        Ok(mut daemon) => sessions(&mut daemon),
        Err(_) => Ok(Vec::new()),
    }
}

pub fn list_json() -> Result<()> {
    let list: Vec<Value> = all()?.iter().map(to_json).collect();
    println!("{}", Value::Array(list));
    Ok(())
}

/// The sessions as a line of JSON whenever they change, through the daemon's upgrades, until
/// it is gone.
pub fn watch() -> Result<()> {
    let mut last = String::new();
    let mut out = std::io::stdout();
    loop {
        let mut daemon = (0..50).find_map(|_| proto::connect().map_err(|_| std::thread::sleep(Duration::from_millis(100))).ok()).ok_or("no daemon")?;
        proto::write(&mut daemon, &Request::Subscribe)?;
        while let Ok(Some(notice)) = proto::read::<Notice>(&mut daemon) {
            if let Notice::Sessions(list) = notice {
                let line = Value::Array(list.iter().map(to_json).collect()).to_string();
                if line != last {
                    writeln!(out, "{line}")?;
                    out.flush()?;
                    last = line;
                }
            }
        }
    }
}

/// When a wait ends: at one of `states`, and with `next` only once the session has left the
/// state it was first seen in (a `done` left from its last turn is not the one waited for).
struct Waiter {
    states: Vec<String>,
    next: bool,
    first: Option<String>,
}

impl Waiter {
    fn ends_at(&mut self, state: &str) -> bool {
        if self.next {
            match &self.first {
                None => self.first = Some(state.to_owned()),
                Some(first) if first == state => {}
                Some(_) => self.next = false,
            }
        }
        !self.next && self.states.iter().any(|s| s == state)
    }
}

const WAITED_FOR: [&str; 6] = ["busy", "idle", "waiting", "done", "error", "ended"];

/// `20m`, `90s`, `2h`, or seconds alone.
pub fn duration(text: &str) -> Option<Duration> {
    if let Some(ms) = text.strip_suffix("ms") {
        return ms.parse().ok().map(Duration::from_millis);
    }
    let (number, unit) = match text.strip_suffix(['s', 'm', 'h']) {
        Some(number) => (number, text.chars().last()?),
        None => (text, 's'),
    };
    let seconds = number.parse::<u64>().ok()?.checked_mul(match unit {
        'm' => 60,
        'h' => 3600,
        _ => 1,
    })?;
    Some(Duration::from_secs(seconds))
}

struct Wait {
    name: String,
    waiter: Waiter,
    timeout: Option<Duration>,
}

fn wait_asked(words: &[&str]) -> Result<Wait> {
    const USAGE: &str = "wait NAME --for STATE[,STATE...] [--next] [--timeout 20m] (states: busy, idle, waiting, done, error, ended)";
    let [name, rest @ ..] = words else { return Err(USAGE.into()) };
    let (mut states, mut next, mut timeout) = (Vec::new(), false, None);
    let mut rest = rest.iter();
    while let Some(word) = rest.next() {
        match *word {
            "--next" => next = true,
            "--for" => {
                states = rest.next().ok_or(USAGE)?.split(',').map(str::to_owned).collect();
                if let Some(other) = states.iter().find(|s| !WAITED_FOR.contains(&s.as_str())) {
                    return Err(format!("not a state: {other} ({})", WAITED_FOR.join(", ")).into());
                }
            }
            "--timeout" => {
                let given = rest.next().ok_or(USAGE)?;
                timeout = Some(duration(given).ok_or_else(|| format!("not a time: {given} (20m, 90s, 2h)"))?);
            }
            _ => return Err(USAGE.into()),
        }
    }
    if states.is_empty() || name.starts_with("--") {
        return Err(USAGE.into());
    }
    Ok(Wait { name: name.to_string(), waiter: Waiter { states, next, first: None }, timeout })
}

/// Waits until session NAME is in one of the states asked for, prints it and gives 0; 2 when
/// the time runs out first. What a session does is taken as [`activity`] has it, so a guess that
/// only the clock changes is looked at again each second.
pub fn wait(words: &[&str]) -> Result<i32> {
    let Wait { name, mut waiter, timeout } = wait_asked(words)?;
    let until = timeout.map(|t| std::time::Instant::now() + t);
    let (lists, heard) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        while let Some(mut daemon) = (0..50).find_map(|_| proto::connect().map_err(|_| std::thread::sleep(Duration::from_millis(100))).ok()) {
            if proto::write(&mut daemon, &Request::Subscribe).is_err() {
                continue;
            }
            while let Ok(Some(notice)) = proto::read::<Notice>(&mut daemon) {
                if let Notice::Sessions(list) = notice
                    && lists.send(Some(list)).is_err()
                {
                    return;
                }
            }
        }
        let _ = lists.send(None);
    });
    let mut known: Option<SessionInfo> = None;
    loop {
        match heard.recv_timeout(Duration::from_secs(1)) {
            Ok(Some(list)) => match list.into_iter().find(|s| s.name == name) {
                Some(s) => known = Some(s),
                None if known.is_none() => return Err(format!("no session {name}").into()),
                None => known = known.map(|s| SessionInfo { ended: Some(None), ..s }),
            },
            Ok(None) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Err("no daemon".into()),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        }
        if let Some(s) = &known {
            let state = activity(s, now_ms()).map_or("ended", |(a, _)| a.word());
            if waiter.ends_at(state) {
                println!("{state}");
                return Ok(0);
            }
        }
        if until.is_some_and(|until| std::time::Instant::now() >= until) {
            return Ok(2);
        }
    }
}

/// The session this process runs in: by its number, else (a session made before there were
/// numbers in it) by the name it was made with.
fn own_in(list: &[SessionInfo]) -> Option<u64> {
    proto::own_session().or_else(|| {
        let name = std::env::var("SUBLINE_TERMINAL_SESSION").ok()?;
        list.iter().find(|s| s.name == name).map(|s| s.id)
    })
}

fn own_id(list: &[SessionInfo]) -> Result<u64> {
    own_in(list).ok_or_else(|| format!("not in a subline-terminal session (no ${})", proto::ID_VAR).into())
}

pub fn own() -> Result<()> {
    let list = all()?;
    let id = own_id(&list)?;
    let s = list.iter().find(|s| s.id == id).ok_or_else(|| format!("no session {id}"))?;
    println!("{}", to_json(s));
    Ok(())
}

fn set_status(id: u64, status: Option<(Activity, String)>) -> Result<()> {
    let mut daemon = proto::connect()?;
    proto::write(&mut daemon, &Request::SetStatus { id, status })?;
    sessions(&mut daemon).map(drop)
}

/// What `status` does to the note.
#[derive(Debug, PartialEq, Eq)]
pub enum Note {
    Keep,
    Set(String),
    /// A file written, as a path from `here`'s tree when it is in it.
    Edited(String, PathBuf),
}

/// The status said, with the note it had.
pub fn said(state: Activity, note: Note, old: &str) -> (Activity, String) {
    let note = match note {
        Note::Keep => old.to_owned(),
        Note::Set(n) => n,
        Note::Edited(file, here) => {
            let path = Path::new(&file);
            let path = if path.is_relative() { here.join(path) } else { path.to_owned() };
            let in_tree = |t: Tree| [path.clone(), real_file(&path)].into_iter().find_map(|p| p.strip_prefix(&t.root).ok().map(Path::to_owned));
            let shown = tree(&here).and_then(in_tree).unwrap_or(path);
            note_with(old, &shown.to_string_lossy())
        }
    };
    (state, note)
}

/// This session's status: `state` and its note changed so (none: said no more).
fn set_own(list: &[SessionInfo], status: Option<(Activity, Note)>) -> Result<()> {
    let id = own_id(list)?;
    let old = list.iter().find(|s| s.id == id).and_then(|s| s.status.as_ref()).map(|s| s.note.as_str()).unwrap_or_default();
    set_status(id, status.map(|(state, note)| said(state, note, old)))
}

/// `status busy|idle|waiting [NOTE...] [--edited FILE]` or `status clear`: without a note the
/// one it had stays.
pub fn status(words: &[&str]) -> Result<()> {
    const STATES: &str = "busy, idle, waiting, done, error or clear";
    let status = match words {
        ["clear"] => None,
        [state, rest @ ..] => {
            let state = Activity::from_word(state).ok_or_else(|| format!("not a state: {state} ({STATES})"))?;
            let note = match rest {
                [] => Note::Keep,
                ["--edited", file] => Note::Edited(file.to_string(), std::env::current_dir()?),
                ["--edited", ..] => return Err("--edited takes one file".into()),
                note => Note::Set(note.join(" ")),
            };
            Some((state, note))
        }
        [] => return Err(format!("a state: {STATES}").into()),
    };
    set_own(&all()?, status)
}

/// The last lines of `text` with anything on them, as a session's last lines.
pub fn last_lines(text: &str) -> Vec<String> {
    let said = text.lines().rev().map(str::trim).filter(|l| !l.is_empty());
    let mut last: Vec<String> = said.take(proto::TAIL_LINES).map(str::to_owned).collect();
    last.reverse();
    last
}

/// The last lines session `id` has to show are `text`'s; with none, its screen's again.
fn set_said(id: u64, text: &str) -> Result<()> {
    let mut daemon = proto::connect()?;
    proto::write(&mut daemon, &Request::Say { id, lines: last_lines(text) })?;
    sessions(&mut daemon).map(drop)
}

/// `say [TEXT...]`: what this session last has to show, for a program whose screen does not
/// end in it; without text, the end of its screen again.
pub fn say(words: &[&str]) -> Result<()> {
    set_said(own_id(&all()?)?, &words.join(" "))
}

type Peers<'a> = (Vec<&'a SessionInfo>, Vec<(&'a SessionInfo, Tree)>);

/// The other sessions at work in `here`'s working tree, and in the repository's other trees.
pub fn peers<'a>(list: &'a [SessionInfo], me: Option<u64>, here: &Path) -> Peers<'a> {
    chosen(list, me, here, None)
}

/// With `only_active` (now), those not resting.
fn chosen<'a>(list: &'a [SessionInfo], me: Option<u64>, here: &Path, only_active: Option<u64>) -> Peers<'a> {
    let Some(mine) = tree(here) else { return Default::default() };
    let active = |s: &SessionInfo| only_active.is_none_or(|now| activity(s, now).is_some_and(|(a, _)| a != Activity::Idle));
    let (mut same, mut other) = (Vec::new(), Vec::new());
    for s in list.iter().filter(|s| Some(s.id) != me && at_work(s) && active(s)) {
        match tree_of(s) {
            Some(t) if t.root == mine.root => same.push(s),
            Some(t) if t.repo == mine.repo => other.push((s, t)),
            _ => {}
        }
    }
    (same, other)
}

fn ago(ms: u64, now: u64) -> String {
    let s = now.saturating_sub(ms) / 1000;
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m", s / 60),
        _ => format!("{}h", s / 3600),
    }
}

fn line(s: &SessionInfo, now: u64) -> String {
    let mut out = format!("{} [id {}]", s.name, s.id);
    if let Some(p) = &s.program {
        out += &format!(" {p}");
    }
    match (&s.status, activity(s, now)) {
        (Some(st), _) => out += &format!(", {} for {}", st.state.word(), ago(st.since_ms, now)),
        (None, Some((a, _))) => out += &format!(", {} by its output, last {} ago", a.word(), ago(s.active_ms, now)),
        (None, None) => {}
    }
    if let Some(note) = s.status.as_ref().map(|a| &a.note).filter(|n| !n.is_empty()) {
        out += &format!(" ({note})");
    }
    if !s.title.is_empty() {
        out += &format!(": {}", s.title);
    }
    out
}

/// What `peers` prints: nothing when there are none.
#[cfg(test)]
pub fn peers_text(list: &[SessionInfo], me: Option<u64>, here: &Path, now: u64) -> String {
    text_of(peers(list, me, here), here, now)
}

fn text_of((same, other): Peers, here: &Path, now: u64) -> String {
    let mut out = String::new();
    if !same.is_empty() {
        let root = tree(here).map(|t| t.root.display().to_string()).unwrap_or_default();
        out += &format!("Other subline-terminal sessions work in this git working tree ({root}):\n");
        for s in same {
            out += &format!("  {}\n", line(s, now));
        }
    }
    if !other.is_empty() {
        out += "Other subline-terminal sessions work in other working trees of this repository:\n";
        for (s, t) in other {
            let branch = t.branch().map(|b| format!(" on {b}")).unwrap_or_default();
            out += &format!("  {} in {}{branch}\n", line(s, now), t.root.display());
        }
    }
    out
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// What was told of the sessions, to tell again only when it changes: no times in it.
fn told_key((same, other): &Peers, now: u64) -> String {
    same.iter()
        .chain(other.iter().map(|(s, _)| s))
        .map(|s| {
            let a = activity(s, now).map_or("-", |(a, _)| a.word());
            format!("{} {a} {}\n", s.id, s.status.as_ref().map_or("", |st| st.note.as_str()))
        })
        .collect()
}

/// The text `peers` prints in `here`; with `changed`, only of those not resting, and nothing
/// unless they changed since this session was last told. What it tells is remembered for
/// `changed` (beside the socket).
pub fn peers_told(list: &[SessionInfo], here: &Path, changed: bool) -> String {
    let now = now_ms();
    let me = own_in(list);
    let key = told_key(&chosen(list, me, here, Some(now)), now);
    let told = me.and_then(|id| proto::socket_dir().ok().map(|d| d.join(format!("told-{id}"))));
    let last = told.as_ref().and_then(|f| std::fs::read_to_string(f).ok());
    if let Some(f) = &told {
        let _ = std::fs::write(f, &key);
    }
    match changed {
        false => text_of(chosen(list, me, here, None), here, now),
        true if last.as_deref() == Some(key.as_str()) => String::new(),
        true => text_of(chosen(list, me, here, Some(now)), here, now),
    }
}

/// `peers [--changed] [--json]`.
pub fn print_peers(words: &[&str]) -> Result<()> {
    let list = all()?;
    let here = std::env::current_dir()?;
    match words {
        [] => print!("{}", peers_told(&list, &here, false)),
        ["--changed"] => print!("{}", peers_told(&list, &here, true)),
        ["--json"] => {
            let (same, other) = peers(&list, own_in(&list), &here);
            let value = json!({
                "tree": tree(&here).map(|t| t.root.to_string_lossy().into_owned()),
                "same_tree": same.into_iter().map(to_json).collect::<Vec<_>>(),
                "other_trees": other.into_iter().map(|(s, _)| to_json(s)).collect::<Vec<_>>(),
            });
            println!("{value}");
        }
        _ => return Err("peers [--changed | --json]".into()),
    }
    Ok(())
}

const EDITED: &str = "edited ";

/// The note with `file` the newest of the three last edited.
pub fn note_with(note: &str, file: &str) -> String {
    let mut files: Vec<&str> = note.strip_prefix(EDITED).map(|l| l.split(", ").collect()).unwrap_or_default();
    files.retain(|f| *f != file);
    files.insert(0, file);
    files.truncate(3);
    format!("{EDITED}{}", files.join(", "))
}

/// What a Claude Code hook event is, in the commands any program can use: `status` (`Some(None)`
/// for `status clear`), `peers` (`Some(true)` for `--changed`), and `say` (empty for none).
#[derive(Debug, PartialEq, Eq)]
pub struct Hook {
    pub status: Option<Option<(Activity, Note)>>,
    pub peers: Option<bool>,
    pub say: Option<String>,
}

const WRITING: &[&str] = &["Edit", "MultiEdit", "Write", "NotebookEdit"];
/// Tools that wait for the person's answer, asked for whatever the permissions say.
const ASKING: &[&str] = &["AskUserQuestion", "ExitPlanMode"];

/// Whether a Claude Code of this entrypoint (`CLAUDE_CODE_ENTRYPOINT`) is the one at the
/// session's terminal: not a `claude -p` run in it, nor an editor's Claude started from it.
pub fn claude_at_terminal(entrypoint: Option<&str>) -> bool {
    entrypoint.is_none_or(|e| e == "cli")
}

pub fn claude_event(input: &Value, here: &Path) -> Hook {
    let tool = &input["tool_input"];
    let written = input["tool_name"].as_str().filter(|t| WRITING.contains(t)).and(tool["file_path"].as_str().or(tool["notebook_path"].as_str()));
    let status = |state, note| Some(Some((state, note)));
    let (status, peers) = match input["hook_event_name"].as_str().unwrap_or_default() {
        "SessionStart" => (status(Activity::Idle, Note::Set(String::new())), Some(false)),
        "UserPromptSubmit" => (status(Activity::Busy, Note::Keep), Some(true)),
        "PreToolUse" if input["tool_name"].as_str().is_some_and(|t| ASKING.contains(&t)) => (status(Activity::Waiting, Note::Keep), None),
        // The question or the plan failed: it works on, unless the person stopped it (no Stop
        // comes then).
        "PostToolUseFailure" if input["is_interrupt"].as_bool() == Some(true) => (status(Activity::Idle, Note::Keep), None),
        "PostToolUseFailure" => (status(Activity::Busy, Note::Keep), None),
        "PostToolUse" => match written {
            Some(file) => (status(Activity::Busy, Note::Edited(file.to_owned(), here.to_owned())), None),
            None => (status(Activity::Busy, Note::Keep), None),
        },
        "Stop" => (status(Activity::Idle, Note::Keep), None),
        // The turn ended on an error (the API's).
        "StopFailure" => (status(Activity::Error, Note::Keep), None),
        "Notification" => match input["notification_type"].as_str() {
            Some("idle_prompt") => (status(Activity::Idle, Note::Keep), None),
            Some("permission_prompt" | "elicitation_dialog" | "elicitation_url_dialog" | "worker_permission_prompt") | None => {
                (status(Activity::Waiting, Note::Keep), None)
            }
            Some(_) => (None, None),
        },
        "SessionEnd" => (Some(None), None),
        _ => (None, None),
    };
    // Its screen ends in its input box: what was asked while it works, what it answered once
    // it stops, what it asks while it waits.
    let text = |key: &str| input[key].as_str().filter(|t| !t.trim().is_empty()).map(str::to_owned);
    let say = match input["hook_event_name"].as_str().unwrap_or_default() {
        "SessionStart" | "SessionEnd" => Some(String::new()),
        "UserPromptSubmit" => text("prompt").map(|asked| last_lines(&asked).iter().map(|line| format!("› {line}\n")).collect()),
        "Stop" => text("last_assistant_message"),
        "Notification" if matches!(status, Some(Some((Activity::Waiting, _)))) => text("message"),
        _ => None,
    };
    Hook { status, peers, say }
}

/// `hook claude`, for Claude Code's hooks: the event on stdin, done as `status` and `peers`
/// would. Outside a session, or with no daemon, nothing; it never fails, which would stop the
/// agent.
pub fn claude_hook() {
    if proto::own_session().is_none() && std::env::var_os("SUBLINE_TERMINAL_SESSION").is_none() {
        return;
    }
    if !claude_at_terminal(std::env::var("CLAUDE_CODE_ENTRYPOINT").ok().as_deref()) {
        return;
    }
    let Ok(list) = all() else { return };
    let mut text = String::new();
    let _ = std::io::stdin().read_to_string(&mut text);
    let input: Value = serde_json::from_str(&text).unwrap_or_default();
    let here = input["cwd"].as_str().map(PathBuf::from).or_else(|| std::env::current_dir().ok()).unwrap_or_default();
    let hook = claude_event(&input, &here);
    if let Some(status) = hook.status {
        let _ = set_own(&list, status);
    }
    if let (Some(said), Some(id)) = (&hook.say, own_in(&list)) {
        let _ = set_said(id, said);
    }
    if let (Some(changed), Ok(list)) = (hook.peers, all()) {
        print!("{}", peers_told(&list, &here, changed));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proto::Status;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("subline-terminal-status-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        real(&dir)
    }

    /// A repository at `dir/main` with a linked worktree at `dir/wt`, as git lays them out.
    fn repo(dir: &Path) {
        std::fs::create_dir_all(dir.join("main/.git/worktrees/wt")).unwrap();
        std::fs::create_dir_all(dir.join("main/src")).unwrap();
        std::fs::create_dir_all(dir.join("wt/src")).unwrap();
        std::fs::write(dir.join("wt/.git"), format!("gitdir: {}\n", dir.join("main/.git/worktrees/wt").display())).unwrap();
        std::fs::write(dir.join("main/.git/worktrees/wt/commondir"), "../..\n").unwrap();
    }

    #[test]
    fn a_list_shows_what_was_said_and_of_guesses_only_waiting() {
        let dir = PathBuf::from("/r");
        let said = |state| shown(&session(1, &dir, Some("claude"), Some(state))).map(|(_, mark)| mark);
        assert_eq!([said(Activity::Busy), said(Activity::Waiting), said(Activity::Done), said(Activity::Error)], [Some("▸"), Some("?"), Some("✓"), Some("✕")]);
        assert_eq!(said(Activity::Idle), None);
        let quiet = session(1, &dir, Some("codex"), None);
        assert_eq!(shown(&SessionInfo { active_ms: 5000, ..quiet.clone() }), None, "writing or quiet is not told apart without a clock");
        assert_eq!(shown(&SessionInfo { active_ms: 5000, notified_ms: 5200, ..quiet.clone() }).map(|(a, _)| a), Some(Activity::Waiting), "it rang last");
        assert_eq!(shown(&SessionInfo { active_ms: 5000, notified_ms: 5200, program: None, ..quiet.clone() }), None, "the shell rang");
        assert_eq!(shown(&SessionInfo { ended: Some(Some(0)), ..session(1, &dir, Some("claude"), Some(Activity::Busy)) }), None);
    }

    #[test]
    fn a_wait_ends_at_a_state_asked_for_and_with_next_only_after_leaving_the_first() {
        let asked = |words: &[&str]| wait_asked(words).map(|w| (w.name, w.waiter.states, w.waiter.next, w.timeout)).map_err(|e| e.to_string());
        assert_eq!(
            asked(&["s", "--for", "done,waiting", "--next", "--timeout", "20m"]),
            Ok(("s".into(), vec!["done".into(), "waiting".into()], true, Some(Duration::from_secs(1200))))
        );
        assert_eq!(asked(&["s", "--timeout", "90", "--for", "ended"]).map(|a| a.3), Ok(Some(Duration::from_secs(90))));
        assert!(asked(&["s", "--for", "asleep"]).unwrap_err().contains("not a state: asleep"));
        assert!(asked(&["s", "--for", "done", "--timeout", "soon"]).unwrap_err().contains("not a time"));
        assert!(asked(&["s"]).is_err() && asked(&["--for", "done"]).is_err() && asked(&[]).is_err());

        let mut plain = Waiter { states: vec!["done".into(), "waiting".into()], next: false, first: None };
        assert!(!plain.ends_at("busy") && plain.ends_at("done"));
        let mut next = Waiter { states: vec!["done".into()], next: true, first: None };
        assert!(!next.ends_at("done"), "the done of the turn before");
        assert!(!next.ends_at("done") && !next.ends_at("busy"));
        assert!(next.ends_at("done"), "the done after it worked again");
    }

    fn session(id: u64, cwd: &Path, program: Option<&str>, status: Option<Activity>) -> SessionInfo {
        SessionInfo {
            name: format!("s{id}"),
            title: String::new(),
            attached: 0,
            ended: None,
            active_ms: 0,
            used_ms: 0,
            unseen: false,
            bell: false,
            cwd: Some(cwd.to_string_lossy().into_owned()),
            program: program.map(str::to_owned),
            id,
            status: status.map(|state| Status { state, note: String::new(), since_ms: 0 }),
            notified_ms: 0,
            progress: None,
            beside: None,
            tail: Vec::new(),
        }
    }

    #[test]
    fn a_linked_worktree_is_its_own_tree_of_the_same_repository() {
        let dir = scratch("tree");
        repo(&dir);
        let main = tree(&dir.join("main/src")).unwrap();
        let wt = tree(&dir.join("wt/src")).unwrap();
        assert_eq!(main.root, dir.join("main"));
        assert_eq!(wt.root, dir.join("wt"));
        assert_eq!(main.repo, dir.join("main/.git"));
        assert_eq!(wt.repo, main.repo);
        assert_eq!(tree(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn peers_are_the_other_sessions_at_work_in_the_tree_and_in_the_repositorys_other_trees() {
        let dir = scratch("peers");
        repo(&dir);
        let list = vec![
            session(1, &dir.join("main"), Some("claude"), Some(Activity::Busy)),
            session(2, &dir.join("main/src"), Some("node"), Some(Activity::Idle)),
            session(3, &dir.join("main"), Some("codex"), None),
            session(4, &dir.join("main"), Some("vim"), None),
            session(5, &dir.join("wt"), Some("claude"), None),
            session(6, &dir, Some("claude"), None),
            SessionInfo { ended: Some(Some(0)), ..session(7, &dir.join("main"), None, None) },
        ];
        let (same, other) = peers(&list, Some(1), &dir.join("main/src"));
        assert_eq!(same.iter().map(|s| s.id).collect::<Vec<_>>(), [2, 3], "one that told, one known by name; not vim, not me, not an ended one");
        assert_eq!(other.iter().map(|(s, _)| s.id).collect::<Vec<_>>(), [5]);
        let text = peers_text(&list, Some(1), &dir.join("main"), 90_000);
        assert!(text.contains("s2 [id 2] node, idle for 1m"), "{text}");
        assert!(text.contains(&format!("s5 [id 5] claude, idle by its output, last 1m ago in {}", dir.join("wt").display())), "{text}");
        assert_eq!(peers_text(&list, Some(1), &dir, 0), "", "outside a tree, none");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn claude_codes_hook_events_are_the_commands_any_program_has() {
        let here = Path::new("/r");
        let event = |v: Value| claude_event(&v, here);
        let status = |state, note| Some(Some((state, note)));
        assert_eq!(
            event(json!({ "hook_event_name": "SessionStart" })),
            Hook { status: status(Activity::Idle, Note::Set(String::new())), peers: Some(false), say: Some(String::new()) }
        );
        assert_eq!(
            event(json!({ "hook_event_name": "UserPromptSubmit", "prompt": "x" })),
            Hook { status: status(Activity::Busy, Note::Keep), peers: Some(true), say: Some("› x\n".into()) }
        );
        assert_eq!(event(json!({ "hook_event_name": "Stop" })), Hook { status: status(Activity::Idle, Note::Keep), peers: None, say: None });
        let stopped = event(json!({ "hook_event_name": "Stop", "last_assistant_message": "Done.\n\n- a\n- b\n" }));
        assert_eq!(stopped.say.as_deref().map(last_lines), Some(vec!["Done.".to_owned(), "- a".into(), "- b".into()]), "what it answered");
        let asks = event(json!({ "hook_event_name": "Notification", "notification_type": "permission_prompt", "message": "Claude needs your permission" }));
        assert_eq!(asks.say.as_deref(), Some("Claude needs your permission"));
        assert_eq!(event(json!({ "hook_event_name": "Notification", "notification_type": "idle_prompt", "message": "waiting" })).say, None);
        assert_eq!(event(json!({ "hook_event_name": "Notification", "notification_type": "permission_prompt" })).status, status(Activity::Waiting, Note::Keep));
        assert_eq!(event(json!({ "hook_event_name": "Notification", "notification_type": "idle_prompt" })).status, status(Activity::Idle, Note::Keep));
        assert_eq!(event(json!({ "hook_event_name": "Notification", "notification_type": "auth_success" })).status, None);
        assert_eq!(event(json!({ "hook_event_name": "SessionEnd" })).status, Some(None));
        assert_eq!(event(json!({})), Hook { status: None, peers: None, say: None });
        let edit = json!({ "hook_event_name": "PostToolUse", "tool_name": "Edit", "tool_input": { "file_path": "/r/a.rs" } });
        assert_eq!(event(edit).status, status(Activity::Busy, Note::Edited("/r/a.rs".into(), here.into())));
        let read = json!({ "hook_event_name": "PostToolUse", "tool_name": "Read", "tool_input": { "file_path": "/r/a.rs" } });
        assert_eq!(event(read).status, status(Activity::Busy, Note::Keep), "only what writes");
        let tool = |name: &str, tool| event(json!({ "hook_event_name": name, "tool_name": tool })).status;
        assert_eq!(tool("PreToolUse", "AskUserQuestion"), status(Activity::Waiting, Note::Keep));
        assert_eq!(tool("PreToolUse", "ExitPlanMode"), status(Activity::Waiting, Note::Keep));
        assert_eq!(tool("PreToolUse", "Bash"), None);
        assert_eq!(tool("PostToolUseFailure", "ExitPlanMode"), status(Activity::Busy, Note::Keep));
        let stopped = json!({ "hook_event_name": "PostToolUseFailure", "tool_name": "AskUserQuestion", "is_interrupt": true });
        assert_eq!(event(stopped).status, status(Activity::Idle, Note::Keep));
        assert_eq!(event(json!({ "hook_event_name": "StopFailure", "error": "rate_limit" })).status, status(Activity::Error, Note::Keep));
        assert_eq!(
            event(json!({ "hook_event_name": "Notification", "notification_type": "worker_permission_prompt" })).status,
            status(Activity::Waiting, Note::Keep)
        );
    }

    #[test]
    fn only_the_claude_code_at_the_terminal_tells_the_sessions_status() {
        assert!(claude_at_terminal(Some("cli")));
        assert!(claude_at_terminal(None), "one too old to say");
        for other in ["sdk-cli", "sdk-ts", "claude-vscode", "mcp"] {
            assert!(!claude_at_terminal(Some(other)), "{other}");
        }
    }

    #[test]
    fn what_a_program_does_is_guessed_from_its_terminal_when_it_says_nothing() {
        let dir = scratch("guess");
        let at = |program: Option<&str>, active_ms, notified_ms| SessionInfo { active_ms, notified_ms, ..session(1, &dir, program, None) };
        let now = 100_000;
        assert_eq!(activity(&at(None, now, 0), now), Some((Activity::Idle, false)), "the shell at its prompt");
        assert_eq!(activity(&at(Some("codex"), now - 1000, 0), now), Some((Activity::Busy, false)), "writing");
        assert_eq!(activity(&at(Some("codex"), now - 10_000, 0), now), Some((Activity::Idle, false)), "quiet");
        assert_eq!(activity(&at(Some("codex"), now - 10_000, now - 10_500), now), Some((Activity::Waiting, false)), "rang after its question");
        assert_eq!(activity(&at(Some("codex"), now - 1000, now - 10_000), now), Some((Activity::Busy, false)), "wrote since it rang");
        let told = session(1, &dir, Some("codex"), Some(Activity::Idle));
        assert_eq!(activity(&SessionInfo { active_ms: now, ..told }, now), Some((Activity::Idle, true)), "what it said wins");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_status_keeps_its_note_sets_it_or_adds_a_file_from_its_tree() {
        let dir = scratch("said");
        repo(&dir);
        let main = dir.join("main");
        assert_eq!(said(Activity::Busy, Note::Keep, "x"), (Activity::Busy, "x".into()));
        assert_eq!(said(Activity::Idle, Note::Set("y".into()), "x").1, "y");
        assert_eq!(said(Activity::Busy, Note::Edited("src/a.rs".into(), main.join("src")), "").1, "edited src/src/a.rs", "relative to where it was said");
        assert_eq!(said(Activity::Busy, Note::Edited(main.join("b.rs").to_string_lossy().into(), main.clone()), "edited a.rs").1, "edited b.rs, a.rs");
        assert_eq!(said(Activity::Busy, Note::Edited("/elsewhere/c.rs".into(), main.clone()), "").1, "edited /elsewhere/c.rs");
        #[cfg(unix)]
        {
            // As macOS's /var is /private/var: the tree is found by its real path, the file named by the link's.
            std::os::unix::fs::symlink(&main, dir.join("link")).unwrap();
            let (link, written) = (dir.join("link"), dir.join("link/src/d.rs"));
            std::fs::write(&written, "").unwrap();
            assert_eq!(said(Activity::Busy, Note::Edited(written.to_string_lossy().into(), link.clone()), "").1, "edited src/d.rs");
            let gone = link.join("src/gone.rs").to_string_lossy().into_owned();
            assert_eq!(said(Activity::Busy, Note::Edited(gone, main), "").1, "edited src/gone.rs", "a file since deleted");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_note_keeps_the_three_files_last_edited() {
        let note = note_with("", "a.rs");
        assert_eq!(note, "edited a.rs");
        let note = ["b.rs", "c.rs", "a.rs", "d.rs"].iter().fold(note, |n, f| note_with(&n, f));
        assert_eq!(note, "edited d.rs, a.rs, c.rs");
        assert_eq!(note_with("migrating the db", "a.rs"), "edited a.rs", "a note of its own goes");
    }

    #[test]
    fn a_linked_worktree_tells_its_branch() {
        let dir = scratch("branch");
        repo(&dir);
        std::fs::write(dir.join("main/.git/HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(dir.join("main/.git/worktrees/wt/HEAD"), "0123456789abcdef\n").unwrap();
        assert_eq!(tree(&dir.join("main")).unwrap().branch().as_deref(), Some("main"));
        assert_eq!(tree(&dir.join("wt")).unwrap().branch().as_deref(), Some("0123456"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_json_has_the_tree_and_the_status() {
        let dir = scratch("json");
        repo(&dir);
        let v = to_json(&session(4, &dir.join("wt/src"), Some("claude"), Some(Activity::Waiting)));
        assert_eq!(v["id"], 4);
        assert_eq!(v["state"], "detached");
        assert_eq!(v["tree"], dir.join("wt").to_string_lossy().as_ref());
        assert_eq!(v["repo"], dir.join("main/.git").to_string_lossy().as_ref());
        assert_eq!(v["status"]["state"], "waiting");
        assert_eq!(v["at_work"], true);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
