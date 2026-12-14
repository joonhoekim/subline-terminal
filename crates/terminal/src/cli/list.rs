//! The sessions as programs read them: `ls --json`, `ls --watch` and `self`, and the session
//! this process runs in.

use std::{io::Write, path::Path, time::Duration};

use serde_json::{Value, json};
use subline_terminal_core::{
    activity::{activity, at_work},
    worktree::{Tree, tree},
};
use subline_terminal_proto::{self as proto, Notice, ProgressKind, Request, SessionId, SessionInfo};

use super::{Result, now_ms, sessions};

/// The git work tree of the folder its program said it works in, else of the session's.
pub(super) fn tree_of(s: &SessionInfo) -> Option<Tree> {
    s.dir.as_deref().or(s.cwd.as_deref()).and_then(|c| tree(Path::new(c)))
}

/// The git work trees of both its folders: the one its program said it works in and the
/// session's.
pub(super) fn trees_of(s: &SessionInfo) -> Vec<Tree> {
    [&s.dir, &s.cwd].into_iter().flatten().filter_map(|c| tree(Path::new(c))).collect()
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
        "dir": s.dir,
        "said_ms": s.said_ms,
        "hook_ms": s.hook_ms,
        "agents": s.agents.iter().map(|a| json!({ "transcript": a.transcript, "resume": a.resume, "cwd": a.cwd, "at_ms": a.at_ms })).collect::<Vec<_>>(),
        "locks": super::lock::session_locks_json(&s.locks),
    })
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
    let failed = subscribe(|list| {
        let line = Value::Array(list.iter().map(to_json).collect()).to_string();
        if line == last {
            return None;
        }
        let written = writeln!(out, "{line}").and_then(|()| out.flush());
        last = line;
        written.err()
    });
    Err(failed.map_or_else(|| "no daemon".into(), Into::into))
}

/// Gives `each` every list of the sessions the daemon sends a subscriber, until it returns
/// something, which this returns. When the connection ends (a hot restart) it connects again,
/// trying for up to 5 s; `None` once no daemon answers.
pub(super) fn subscribe<T>(mut each: impl FnMut(Vec<SessionInfo>) -> Option<T>) -> Option<T> {
    while let Some(mut daemon) = (0..50).find_map(|_| super::connect().map_err(|_| std::thread::sleep(Duration::from_millis(100))).ok()) {
        if proto::write(&mut daemon, &Request::Subscribe).is_err() {
            continue;
        }
        while let Ok(Some(notice)) = proto::read::<Notice>(&mut daemon) {
            if let Notice::Sessions(list) = notice
                && let Some(t) = each(list)
            {
                return Some(t);
            }
        }
    }
    None
}

/// The session this process runs in: by its number, else (a session made before there were
/// numbers in it) by the name it was made with.
pub(super) fn own_in(list: &[SessionInfo]) -> Option<SessionId> {
    proto::env::own_session().or_else(|| {
        let name = std::env::var(proto::env::NAME_VAR).ok()?;
        list.iter().find(|s| s.name == name).map(|s| s.id)
    })
}

pub(super) fn own_id(list: &[SessionInfo]) -> Result<SessionId> {
    own_in(list).ok_or_else(|| format!("not in a subline-terminal session (no ${})", proto::env::ID_VAR).into())
}

pub fn own() -> Result<()> {
    let list = all()?;
    let id = own_id(&list)?;
    let s = list.iter().find(|s| s.id == id).ok_or_else(|| format!("no session {id}"))?;
    println!("{}", to_json(s));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::fixtures::*;
    use proto::Activity;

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
        assert_eq!((&v["dir"], &v["said_ms"], &v["hook_ms"], &v["agents"]), (&Value::Null, &Value::Null, &Value::Null, &json!([])));
        let agent = proto::Agent { transcript: Some("/t.jsonl".into()), resume: Some("claude --resume a".into()), cwd: Some("/r".into()), at_ms: 9 };
        let moved = SessionInfo {
            dir: Some(dir.join("main").to_string_lossy().into()),
            hook_ms: Some(8),
            said_ms: Some(7),
            agents: vec![agent],
            ..session(4, &dir.join("wt/src"), Some("claude"), None)
        };
        let v = to_json(&moved);
        assert_eq!(v["cwd"], dir.join("wt/src").to_string_lossy().as_ref(), "the session's folder stays");
        assert_eq!(v["tree"], dir.join("main").to_string_lossy().as_ref(), "the tree of the folder it said");
        assert_eq!((&v["hook_ms"], &v["said_ms"]), (&json!(8), &json!(7)));
        assert_eq!(v["agents"], json!([{ "transcript": "/t.jsonl", "resume": "claude --resume a", "cwd": "/r", "at_ms": 9 }]));
        let trees: Vec<_> = trees_of(&moved).into_iter().map(|t| t.root).collect();
        assert_eq!(trees, [dir.join("main"), dir.join("wt")]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
