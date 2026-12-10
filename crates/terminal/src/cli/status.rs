//! The sessions as programs read them, and what the programs in them say they do: `ls --json`,
//! `ls --watch`, `self`, `status`, `say`, `peers` and `wait`.

use std::{
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};

use serde_json::{Value, json};
use subline_terminal_core::{
    activity::{activity, activity_waited_for, at_work},
    worktree::{Tree, real, tree},
};
use subline_terminal_proto::{self as proto, Act, Activity, Exit, Notice, ProgressKind, Request, SessionId, SessionInfo};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// `real` for a file that may be gone (deleted since it was written): its folder's.
fn real_file(p: &Path) -> PathBuf {
    match (std::fs::canonicalize(p), p.parent(), p.file_name()) {
        (Ok(p), ..) => p,
        (Err(_), Some(dir), Some(name)) => real(dir).join(name),
        _ => p.to_owned(),
    }
}

pub(super) fn tree_of(s: &SessionInfo) -> Option<Tree> {
    s.cwd.as_deref().and_then(|c| tree(Path::new(c)))
}

fn progress_word(kind: ProgressKind) -> &'static str {
    match kind {
        ProgressKind::Normal => "normal",
        ProgressKind::Error => "error",
        ProgressKind::Indeterminate => "indeterminate",
        ProgressKind::Paused => "paused",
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
        "exit_code": s.ended.and_then(|exit| exit.code),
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
        "parent": s.parent,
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
pub(super) fn all() -> Result<Vec<SessionInfo>> {
    match super::connect() {
        Ok(mut daemon) => sessions(&mut daemon),
        Err(_) => Ok(Vec::new()),
    }
}

pub fn list_json() -> Result<()> {
    let listed = match super::connect_to_running()? {
        Some(mut daemon) => sessions(&mut daemon)?,
        None => Vec::new(),
    };
    let list: Vec<Value> = listed.iter().map(to_json).collect();
    println!("{}", Value::Array(list));
    Ok(())
}

/// The sessions as a line of JSON whenever they change, through the daemon's hot restarts, until
/// it is gone.
pub fn watch() -> Result<()> {
    let mut last = String::new();
    let mut out = std::io::stdout();
    loop {
        let mut daemon = (0..50).find_map(|_| super::connect().map_err(|_| std::thread::sleep(Duration::from_millis(100))).ok()).ok_or("no daemon")?;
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

/// The word for what a session does, or for that it ended.
fn word(activity: Option<(Activity, bool)>) -> &'static str {
    activity.map_or("ended", |(a, _)| a.word())
}

/// A session as `wait` and `status --of` print it: its name, its `state` and its note, tabs
/// between them. A tab or a newline in the note is a space, so that the line has three fields.
fn row(s: &SessionInfo, state: &str) -> String {
    let note = s.status.as_ref().map_or("", |told| told.note.as_str());
    let note: String = note.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    format!("{}\t{state}\t{note}", s.name)
}

/// When a wait ends: at one of `states`, and with `since` only at a state the session came to
/// at that time or later (the done of the work before is not the one waited for).
struct Waiter {
    states: Vec<String>,
    since: Option<u64>,
}

impl Waiter {
    /// The state the wait ends at for `s`, when it does. What the session does is taken as
    /// [`activity_waited_for`] has it. A state it said counts from when it said it, a guessed
    /// one from the output, the bell or the notification it is guessed from. That it ended
    /// always counts: nothing comes after.
    fn ends_at(&self, s: &SessionInfo, now: u64) -> Option<&'static str> {
        let came = match (&s.ended, &s.status) {
            (Some(_), _) => 0,
            (None, Some(told)) => told.since_ms,
            (None, None) => s.active_ms.max(s.notified_ms),
        };
        let fresh = s.ended.is_some() || self.since.is_none_or(|since| came >= since);
        let state = word(activity_waited_for(s, now));
        (fresh && self.states.iter().any(|asked| asked == state)).then_some(state)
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
    names: Vec<String>,
    waiter: Waiter,
    timeout: Option<Duration>,
}

fn wait_asked(words: &[&str], now: u64) -> Result<Wait> {
    const USAGE: &str = "wait NAME... --for STATE[,STATE...] [--next | --since MARK] [--timeout 20m] (states: busy, idle, waiting, done, error, ended)";
    let named = words.iter().take_while(|w| !w.starts_with("--")).count();
    let (names, rest) = words.split_at(named);
    let (mut states, mut since, mut timeout) = (Vec::new(), None, None);
    let mut rest = rest.iter();
    while let Some(word) = rest.next() {
        match *word {
            "--next" | "--since" if since.is_some() => return Err(USAGE.into()),
            "--next" => since = Some(now),
            "--since" => {
                let mark = rest.next().ok_or(USAGE)?;
                since = Some(mark.parse().map_err(|_| format!("not a mark: {mark} (what `send --mark` printed)"))?);
            }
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
    if states.is_empty() || names.is_empty() {
        return Err(USAGE.into());
    }
    Ok(Wait { names: names.iter().map(|n| n.to_string()).collect(), waiter: Waiter { states, since }, timeout })
}

/// Waits until one of the sessions named is in one of the states asked for, prints its line
/// ([`row`]) and gives 0; 2 when the time runs out first. Of several that are, the one named
/// first. A guess that only the clock changes is looked at again each second. A session gone
/// from the list has ended.
pub fn wait(words: &[&str]) -> Result<i32> {
    let Wait { names, waiter, timeout } = wait_asked(words, now_ms())?;
    let until = timeout.map(|t| std::time::Instant::now() + t);
    let (lists, heard) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        while let Some(mut daemon) = (0..50).find_map(|_| super::connect().map_err(|_| std::thread::sleep(Duration::from_millis(100))).ok()) {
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
    let mut known: Vec<Option<SessionInfo>> = vec![None; names.len()];
    loop {
        match heard.recv_timeout(Duration::from_secs(1)) {
            Ok(Some(list)) => {
                for (name, known) in names.iter().zip(&mut known) {
                    match (list.iter().find(|s| s.name == *name), known.take()) {
                        (Some(s), _) => *known = Some(s.clone()),
                        (None, None) => return Err(format!("no session {name}").into()),
                        (None, Some(s)) => *known = Some(SessionInfo { ended: s.ended.or(Some(Exit { code: None })), ..s }),
                    }
                }
            }
            Ok(None) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Err("no daemon".into()),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        }
        let now = now_ms();
        if let Some((s, state)) = known.iter().flatten().find_map(|s| Some((s, waiter.ends_at(s, now)?))) {
            println!("{}", row(s, state));
            if let Ok(mut daemon) = super::connect() {
                super::read(&mut daemon, proto::Target::Id(s.id));
            }
            return Ok(0);
        }
        if until.is_some_and(|until| std::time::Instant::now() >= until) {
            return Ok(2);
        }
    }
}

/// `status --of NAME...`: the line ([`row`]) of each session named, as it is now.
fn print_of(names: &[&str]) -> Result<()> {
    let mut daemon = super::connect().map_err(|_| "no daemon")?;
    let list = sessions(&mut daemon)?;
    let named = names.iter().map(|name| list.iter().find(|s| s.name == *name).ok_or_else(|| format!("no session {name}")));
    let named = named.collect::<std::result::Result<Vec<_>, _>>()?;
    let now = now_ms();
    for s in named {
        println!("{}", row(s, word(activity(s, now))));
        super::read(&mut daemon, proto::Target::Id(s.id));
    }
    Ok(())
}

/// The session this process runs in: by its number, else (a session made before there were
/// numbers in it) by the name it was made with.
pub(super) fn own_in(list: &[SessionInfo]) -> Option<SessionId> {
    proto::env::own_session().or_else(|| {
        let name = std::env::var("SUBLINE_TERMINAL_SESSION").ok()?;
        list.iter().find(|s| s.name == name).map(|s| s.id)
    })
}

fn own_id(list: &[SessionInfo]) -> Result<SessionId> {
    own_in(list).ok_or_else(|| format!("not in a subline-terminal session (no ${})", proto::env::ID_VAR).into())
}

pub fn own() -> Result<()> {
    let list = all()?;
    let id = own_id(&list)?;
    let s = list.iter().find(|s| s.id == id).ok_or_else(|| format!("no session {id}"))?;
    println!("{}", to_json(s));
    Ok(())
}

fn set_status(id: SessionId, status: Option<(Activity, String)>) -> Result<()> {
    let mut daemon = super::connect()?;
    proto::write(&mut daemon, &Request::numbered(id, Act::SetStatus(status)))?;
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
pub(super) fn set_own(list: &[SessionInfo], status: Option<(Activity, Note)>) -> Result<()> {
    let id = own_id(list)?;
    let old = list.iter().find(|s| s.id == id).and_then(|s| s.status.as_ref()).map(|s| s.note.as_str()).unwrap_or_default();
    set_status(id, status.map(|(state, note)| said(state, note, old)))
}

/// `status busy|idle|waiting [NOTE...] [--edited FILE]` or `status clear`: without a note the
/// one it had stays. `status --of NAME...` tells nothing, and prints what those sessions do.
pub fn status(words: &[&str]) -> Result<()> {
    const STATES: &str = "busy, idle, waiting, done, error or clear (or --of NAME... to read other sessions)";
    let status = match words {
        ["--of", names @ ..] if !names.is_empty() => return print_of(names),
        ["--of"] => return Err("status --of NAME...".into()),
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
pub(super) fn set_said(id: SessionId, text: &str) -> Result<()> {
    let mut daemon = super::connect()?;
    proto::write(&mut daemon, &Request::numbered(id, Act::Say(last_lines(text))))?;
    sessions(&mut daemon).map(drop)
}

/// `say [TEXT...]`: what this session last has to show, for a program whose screen does not
/// end in it; without text, the end of its screen again.
pub fn say(words: &[&str]) -> Result<()> {
    set_said(own_id(&all()?)?, &words.join(" "))
}

type Peers<'a> = (Vec<&'a SessionInfo>, Vec<(&'a SessionInfo, Tree)>);

/// The other sessions at work in `here`'s working tree, and in the repository's other trees.
pub fn peers<'a>(list: &'a [SessionInfo], me: Option<SessionId>, here: &Path) -> Peers<'a> {
    chosen(list, me, here, None)
}

/// With `only_active` (now), those not resting.
fn chosen<'a>(list: &'a [SessionInfo], me: Option<SessionId>, here: &Path, only_active: Option<u64>) -> Peers<'a> {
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
pub fn peers_text(list: &[SessionInfo], me: Option<SessionId>, here: &Path, now: u64) -> String {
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

pub(super) fn now_ms() -> u64 {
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
    let told = me.and_then(|id| proto::paths::socket_dir().ok().map(|d| d.join(format!("told-{id}"))));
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
    fn a_wait_is_asked_of_several_sessions_for_states_and_from_a_time() {
        let asked =
            |words: &[&str]| wait_asked(words, 7).map(|w| (w.names.join(" "), w.waiter.states.join(" "), w.waiter.since, w.timeout)).map_err(|e| e.to_string());
        assert_eq!(
            asked(&["s", "--for", "done,waiting", "--next", "--timeout", "20m"]),
            Ok(("s".into(), "done waiting".into(), Some(7), Some(Duration::from_secs(1200))))
        );
        assert_eq!(asked(&["a", "b c", "--since", "1234", "--for", "ended"]), Ok(("a b c".into(), "ended".into(), Some(1234), None)));
        assert_eq!(asked(&["s", "--timeout", "90", "--for", "ended"]).map(|a| a.3), Ok(Some(Duration::from_secs(90))));
        assert!(asked(&["s", "--for", "asleep"]).unwrap_err().contains("not a state: asleep"));
        assert!(asked(&["s", "--for", "done", "--timeout", "soon"]).unwrap_err().contains("not a time"));
        assert!(asked(&["s", "--for", "done", "--since", "soon"]).unwrap_err().contains("not a mark: soon"));
        assert!(asked(&["s", "--for", "done", "--next", "--since", "3"]).is_err(), "one time to count from");
        assert!(asked(&["s", "--for", "done", "later"]).is_err(), "the names come first");
        assert!(asked(&["s"]).is_err() && asked(&["--for", "done"]).is_err() && asked(&[]).is_err());
    }

    #[test]
    fn a_wait_ends_at_a_state_asked_for_and_from_a_time_only_at_one_come_to_since() {
        let dir = PathBuf::from("/r");
        let told = |state, since_ms| SessionInfo { status: Some(Status { state, note: String::new(), since_ms }), ..session(1, &dir, Some("agent"), None) };
        let wrote = |active_ms, notified_ms| SessionInfo { active_ms, notified_ms, ..session(1, &dir, Some("agent"), None) };
        let ended = SessionInfo { ended: Some(Exit { code: Some(0) }), ..told(Activity::Done, 10) };
        let waits = |states: &[&str], since| Waiter { states: states.iter().map(|s| s.to_string()).collect(), since };
        let now = 100_000;

        let plain = waits(&["done", "idle"], None);
        assert_eq!((plain.ends_at(&told(Activity::Busy, 10), now), plain.ends_at(&told(Activity::Done, 10), now)), (None, Some("done")));
        // A session started with a program has none in front of a shell.
        let alone = |active_ms| SessionInfo { program: None, ..wrote(active_ms, 0) };
        assert_eq!(plain.ends_at(&alone(99_000), now), None, "it has just written: not at rest, though nothing is in front of a shell");
        assert_eq!(plain.ends_at(&alone(90_000), now), Some("idle"), "quiet since");

        let since = waits(&["done", "idle", "waiting", "ended"], Some(50_000));
        assert_eq!(since.ends_at(&told(Activity::Done, 49_999), now), None, "the done of the work before");
        assert_eq!(since.ends_at(&told(Activity::Done, 50_000), now), Some("done"), "one told since, though no busy was seen between");
        assert_eq!(since.ends_at(&told(Activity::Busy, 60_000), now), None, "not a state asked for");
        assert_eq!(since.ends_at(&wrote(40_000, 0), now), None, "at rest since before: it has not taken the text yet");
        assert_eq!(since.ends_at(&alone(40_000), now), None);
        assert_eq!(since.ends_at(&wrote(99_000, 0), now), None, "it writes: busy by its output");
        assert_eq!(since.ends_at(&wrote(60_000, 0), now), Some("idle"), "it wrote since and went quiet");
        assert_eq!(since.ends_at(&alone(60_000), now), Some("idle"));
        assert_eq!(since.ends_at(&wrote(40_000, 60_000), now), Some("waiting"), "it rang since");
        assert_eq!(since.ends_at(&ended, now), Some("ended"), "one that ended does nothing more");
        assert_eq!(waits(&["done"], Some(50_000)).ends_at(&ended, now), None, "ended was not asked for");
    }

    #[test]
    fn a_session_is_printed_as_its_name_its_state_and_its_note() {
        let dir = PathBuf::from("/r");
        let told = SessionInfo {
            status: Some(Status { state: Activity::Done, note: "3 files\tand\nmore".into(), since_ms: 0 }),
            ..session(1, &dir, Some("agent"), None)
        };
        assert_eq!(row(&told, "done"), "s1\tdone\t3 files and more", "three fields, whatever the note has");
        assert_eq!(row(&session(2, &dir, Some("agent"), None), "idle"), "s2\tidle\t", "no note");
        assert_eq!(word(activity(&SessionInfo { ended: Some(Exit { code: None }), ..told }, 100_000)), "ended");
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
            id: SessionId(id),
            status: status.map(|state| Status { state, note: String::new(), since_ms: 0 }),
            notified_ms: 0,
            progress: None,
            parent: None,
            tail: Vec::new(),
            folded: false,
        }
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
            SessionInfo { ended: Some(Exit { code: Some(0) }), ..session(7, &dir.join("main"), None, None) },
        ];
        let (same, other) = peers(&list, Some(SessionId(1)), &dir.join("main/src"));
        assert_eq!(same.iter().map(|s| s.id.0).collect::<Vec<_>>(), [2, 3], "one that told, one known by name; not vim, not me, not an ended one");
        assert_eq!(other.iter().map(|(s, _)| s.id.0).collect::<Vec<_>>(), [5]);
        let text = peers_text(&list, Some(SessionId(1)), &dir.join("main"), 90_000);
        assert!(text.contains("s2 [id 2] node, idle for 1m"), "{text}");
        assert!(text.contains(&format!("s5 [id 5] claude, idle by its output, last 1m ago in {}", dir.join("wt").display())), "{text}");
        assert_eq!(peers_text(&list, Some(SessionId(1)), &dir, 0), "", "outside a tree, none");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_status_keeps_its_note_sets_it_or_adds_a_file_from_its_tree() {
        let dir = scratch("said");
        repo(&dir);
        let main = dir.join("main");
        assert_eq!(said(Activity::Busy, Note::Keep, "x"), (Activity::Busy, "x".into()));
        assert_eq!(said(Activity::Idle, Note::Set("y".into()), "x").1, "y");
        // A path in the note is as the platform writes it.
        let in_tree = Path::new("src").join("src").join("a.rs");
        let edited = said(Activity::Busy, Note::Edited("src/a.rs".into(), main.join("src")), "").1;
        assert_eq!(edited, format!("edited {}", in_tree.display()), "relative to where it was said");
        assert_eq!(said(Activity::Busy, Note::Edited(main.join("b.rs").to_string_lossy().into(), main.clone()), "edited a.rs").1, "edited b.rs, a.rs");
        let elsewhere = dir.join("elsewhere").join("c.rs");
        let edited = said(Activity::Busy, Note::Edited(elsewhere.to_string_lossy().into(), main.clone()), "").1;
        assert_eq!(edited, format!("edited {}", elsewhere.display()), "outside the tree, as it was given");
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
