//! The sessions as programs read them, and what the programs in them say they do: `ls --json`,
//! `ls --watch`, `self`, `status`, `peers`, and `hook claude` for Claude Code.

use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use serde_json::{Value, json};
use subline_terminal_proto::{self as proto, Activity, Notice, Request, SessionInfo};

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

fn tree_of(s: &SessionInfo) -> Option<Tree> {
    s.cwd.as_deref().and_then(|c| tree(Path::new(c)))
}

/// It said what it does, or runs a program known to work on its own.
pub fn at_work(s: &SessionInfo) -> bool {
    s.ended.is_none() && (s.status.is_some() || s.program.as_deref().is_some_and(|p| AT_WORK.contains(&p)))
}

pub fn to_json(s: &SessionInfo) -> Value {
    let state = match (s.ended, s.attached) {
        (Some(_), _) => "ended",
        (None, 0) => "detached",
        (None, _) => "attached",
    };
    let tree = tree_of(s);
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
        "active_ms": s.active_ms,
        "used_ms": s.used_ms,
        "unseen": s.unseen,
        "bell": s.bell,
        "at_work": at_work(s),
        "status": s.status.as_ref().map(|a| json!({ "state": a.state.word(), "note": a.note, "since_ms": a.since_ms })),
    })
}

fn sessions(daemon: &mut proto::Stream) -> Result<Vec<SessionInfo>> {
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
        let mut daemon = (0..50)
            .find_map(|_| proto::connect().map_err(|_| std::thread::sleep(Duration::from_millis(100))).ok())
            .ok_or("no daemon")?;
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

/// `status busy|idle|waiting [NOTE...]` or `status clear`.
pub fn status(words: &[&str]) -> Result<()> {
    let status = match words {
        ["clear"] => None,
        [state, note @ ..] => {
            let state = Activity::from_word(state).ok_or_else(|| format!("not a state: {state} (busy, idle, waiting or clear)"))?;
            Some((state, note.join(" ")))
        }
        [] => return Err("a state: busy, idle, waiting or clear".into()),
    };
    set_status(own_id(&all()?)?, status)
}

type Peers<'a> = (Vec<&'a SessionInfo>, Vec<(&'a SessionInfo, Tree)>);

/// The other sessions at work in `here`'s working tree, and in the repository's other trees.
pub fn peers<'a>(list: &'a [SessionInfo], me: Option<u64>, here: &Path) -> Peers<'a> {
    chosen(list, me, here, false)
}

/// Not resting: it said nothing, or that it is busy or waits.
fn active(s: &SessionInfo) -> bool {
    s.status.as_ref().is_none_or(|st| st.state != Activity::Idle)
}

fn chosen<'a>(list: &'a [SessionInfo], me: Option<u64>, here: &Path, only_active: bool) -> Peers<'a> {
    let Some(mine) = tree(here) else { return Default::default() };
    let (mut same, mut other) = (Vec::new(), Vec::new());
    for s in list.iter().filter(|s| Some(s.id) != me && at_work(s) && (!only_active || active(s))) {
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
    match &s.status {
        Some(a) => out += &format!(", {} for {}", a.state.word(), ago(a.since_ms, now)),
        None => out += &format!(", last output {} ago", ago(s.active_ms, now)),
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

pub fn print_peers(json: bool) -> Result<()> {
    let list = all()?;
    let here = std::env::current_dir()?;
    let me = own_in(&list);
    if json {
        let (same, other) = peers(&list, me, &here);
        let value = json!({
            "tree": tree(&here).map(|t| t.root.to_string_lossy().into_owned()),
            "same_tree": same.into_iter().map(to_json).collect::<Vec<_>>(),
            "other_trees": other.into_iter().map(|(s, _)| to_json(s)).collect::<Vec<_>>(),
        });
        println!("{value}");
    } else {
        print!("{}", peers_text(&list, me, &here, now_ms()));
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub enum Tell {
    No,
    /// Every other session at work, idle ones too.
    All,
    /// Those not resting, when they changed since last told.
    Changed,
}

/// What a Claude Code hook event says of it.
#[derive(Debug, PartialEq, Eq)]
pub struct Hook {
    /// Its new status (`Some(None)` to say nothing again).
    pub status: Option<Option<Activity>>,
    pub tell: Tell,
    /// A file it just wrote.
    pub edited: Option<String>,
}

const WRITING: &[&str] = &["Edit", "MultiEdit", "Write", "NotebookEdit"];

pub fn hook_event(input: &Value) -> Hook {
    let (status, tell) = match input["hook_event_name"].as_str().unwrap_or_default() {
        "SessionStart" => (Some(Some(Activity::Idle)), Tell::All),
        "UserPromptSubmit" => (Some(Some(Activity::Busy)), Tell::Changed),
        "PostToolUse" => (Some(Some(Activity::Busy)), Tell::No),
        "Stop" => (Some(Some(Activity::Idle)), Tell::No),
        "Notification" => match input["notification_type"].as_str() {
            Some("idle_prompt") => (Some(Some(Activity::Idle)), Tell::No),
            Some("permission_prompt" | "elicitation_dialog") | None => (Some(Some(Activity::Waiting)), Tell::No),
            Some(_) => (None, Tell::No),
        },
        "SessionEnd" => (Some(None), Tell::No),
        _ => (None, Tell::No),
    };
    let writing = input["tool_name"].as_str().is_some_and(|t| WRITING.contains(&t));
    let tool = &input["tool_input"];
    let edited = writing.then(|| tool["file_path"].as_str().or(tool["notebook_path"].as_str())).flatten().map(str::to_owned);
    Hook { status, tell, edited }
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

/// What was told of the sessions, to tell again only when it changes: no times in it.
fn told_key((same, other): &Peers) -> String {
    same.iter()
        .chain(other.iter().map(|(s, _)| s))
        .map(|s| {
            let st = s.status.as_ref();
            format!("{} {} {}\n", s.id, st.map_or("-", |st| st.state.word()), st.map_or("", |st| st.note.as_str()))
        })
        .collect()
}

/// `hook claude`, for Claude Code's hooks: the event on stdin. Outside a session, or with no
/// daemon, nothing; it never fails, which would stop the agent.
pub fn claude_hook() {
    if proto::own_session().is_none() && std::env::var_os("SUBLINE_TERMINAL_SESSION").is_none() {
        return;
    }
    let Ok(list) = all() else { return };
    let Some(id) = own_in(&list) else { return };
    let mut text = String::new();
    let _ = std::io::stdin().read_to_string(&mut text);
    let input: Value = serde_json::from_str(&text).unwrap_or_default();
    let here = input["cwd"].as_str().map(PathBuf::from).or_else(|| std::env::current_dir().ok()).unwrap_or_default();
    let hook = hook_event(&input);
    if let Some(status) = hook.status {
        let old = list.iter().find(|s| s.id == id).and_then(|s| s.status.as_ref()).map(|s| s.note.clone()).unwrap_or_default();
        let note = match (&hook.edited, hook.tell == Tell::All) {
            (_, true) => String::new(),
            (Some(file), _) => {
                let root = tree(&here).map(|t| t.root);
                let path = Path::new(file);
                let shown = root.and_then(|r| path.strip_prefix(r).ok().map(Path::to_owned)).unwrap_or_else(|| path.to_owned());
                note_with(&old, &shown.to_string_lossy())
            }
            (None, _) => old,
        };
        let _ = set_status(id, status.map(|s| (s, note)));
    }
    if hook.tell == Tell::No {
        return;
    }
    let Ok(list) = all() else { return };
    let told = proto::socket_dir().map(|d| d.join(format!("told-{id}")));
    let key = told_key(&chosen(&list, Some(id), &here, true));
    let last = told.as_ref().ok().and_then(|f| std::fs::read_to_string(f).ok());
    if let Ok(f) = &told {
        let _ = std::fs::write(f, &key);
    }
    let text = match hook.tell {
        Tell::All => text_of(chosen(&list, Some(id), &here, false), &here, now_ms()),
        _ if last.as_deref() == Some(key.as_str()) => return,
        _ => text_of(chosen(&list, Some(id), &here, true), &here, now_ms()),
    };
    if !text.is_empty() {
        print!("subline-terminal: {text}");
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
        assert!(text.contains(&format!("s5 [id 5] claude, last output 1m ago in {}", dir.join("wt").display())), "{text}");
        assert_eq!(peers_text(&list, Some(1), &dir, 0), "", "outside a tree, none");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn claude_codes_hook_events_say_what_it_does() {
        let event = |v: Value| hook_event(&v);
        let hook = |status, tell| Hook { status, tell, edited: None };
        assert_eq!(event(json!({ "hook_event_name": "SessionStart" })), hook(Some(Some(Activity::Idle)), Tell::All));
        assert_eq!(event(json!({ "hook_event_name": "UserPromptSubmit", "prompt": "x" })), hook(Some(Some(Activity::Busy)), Tell::Changed));
        assert_eq!(event(json!({ "hook_event_name": "Stop" })), hook(Some(Some(Activity::Idle)), Tell::No));
        assert_eq!(event(json!({ "hook_event_name": "Notification", "notification_type": "permission_prompt" })).status, Some(Some(Activity::Waiting)));
        assert_eq!(event(json!({ "hook_event_name": "Notification", "notification_type": "idle_prompt" })).status, Some(Some(Activity::Idle)));
        assert_eq!(event(json!({ "hook_event_name": "Notification", "notification_type": "auth_success" })).status, None);
        assert_eq!(event(json!({ "hook_event_name": "SessionEnd" })).status, Some(None));
        assert_eq!(event(json!({})), hook(None, Tell::No));
        let edit = json!({ "hook_event_name": "PostToolUse", "tool_name": "Edit", "tool_input": { "file_path": "/r/a.rs" } });
        assert_eq!(event(edit).edited.as_deref(), Some("/r/a.rs"));
        let read = json!({ "hook_event_name": "PostToolUse", "tool_name": "Read", "tool_input": { "file_path": "/r/a.rs" } });
        assert_eq!(event(read).edited, None, "only what writes");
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
