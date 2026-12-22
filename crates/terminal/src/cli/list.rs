//! The sessions as programs read them: `ls --json`, `ls --reports`, `ls --watch` and `self`, and the session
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

fn state(s: &SessionInfo) -> &'static str {
    match (s.ended, s.attached) {
        (Some(_), _) => "ended",
        (None, 0) => "detached",
        (None, _) => "attached",
    }
}

fn status(s: &SessionInfo) -> Option<Value> {
    s.status.as_ref().map(|a| json!({ "state": a.state.word(), "note": a.note, "since_ms": a.since_ms }))
}

pub fn to_json(s: &SessionInfo) -> Value {
    let tree = tree_of(s);
    let activity = activity(s, now_ms());
    json!({
        "id": s.id,
        "name": s.name,
        "title": s.title,
        "state": state(s),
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
        "status": status(s),
        "parent": s.parent,
        "folded": s.folded,
        "tail": s.tail,
        "dir": s.dir,
        "said_ms": s.said_ms,
        "hook_ms": s.hook_ms,
        "agents": s.agents.iter().map(|a| json!({ "transcript": a.transcript, "resume": a.resume, "cwd": a.cwd, "at_ms": a.at_ms })).collect::<Vec<_>>(),
        "locks": super::lock::session_locks_json(&s.locks),
        "permissions": s.permissions,
        "taken_ms": s.taken_ms,
        "muted": s.muted,
        "background": s.background,
        "out_of_memory": s.out_of_memory,
    })
}

/// No daemon is no sessions.
pub(super) fn all() -> Result<Vec<SessionInfo>> {
    match super::connect() {
        Ok(mut daemon) => sessions(&mut daemon),
        Err(_) => Ok(Vec::new()),
    }
}

fn list_value(list: &[SessionInfo]) -> Value {
    let display = proto::activity::project(list, Some(now_ms()));
    let mut places = vec![(0, 0); list.len()];
    for (at, row) in subline_terminal_core::tree::rows(list, false).iter().enumerate() {
        places[row.index] = (at, row.depth);
    }
    Value::Array(
        list.iter()
            .zip(places)
            .map(|(s, (at, depth))| {
                let mut row = to_json(s);
                row["row"] = json!(at);
                row["depth"] = json!(depth);
                let shown = display.get(&s.id).filter(|d| d.state.is_some());
                row["display_state"] = json!(shown.and_then(|d| d.state).map(|state| state.word()));
                row["display_source"] = json!(shown.map(|d| d.source));
                row["display_inferred"] = json!(shown.is_some_and(|d| d.inferred));
                row
            })
            .collect(),
    )
}

pub fn list_json() -> Result<()> {
    let listed = match super::connect_to_running()? {
        Some(mut daemon) => sessions(&mut daemon)?,
        None => Vec::new(),
    };
    println!("{}", list_value(&listed));
    Ok(())
}

/// Only an explicit report has a timestamp. Otherwise the daemon's tail is screen text.
fn report(s: &SessionInfo, root: SessionId, now: u64) -> Value {
    let activity = activity(s, now);
    json!({
        "id": s.id,
        "parent": s.parent.filter(|_| s.id != root),
        "name": s.name,
        "state": state(s),
        "exit_code": s.ended.and_then(|exit| exit.code),
        "activity": activity.map(|(a, _)| a.word()),
        "activity_told": activity.is_some_and(|(_, told)| told),
        "status": status(s),
        "said_ms": s.said_ms,
        "tail": if s.said_ms.is_some() { s.tail.as_slice() } else { &[] },
    })
}

fn branch(list: &[SessionInfo], name: &str) -> Result<Value> {
    let root = super::find(list, name)?.id;
    let rows = subline_terminal_core::tree::rows(list, false);
    let at = rows.iter().position(|r| list[r.index].id == root).expect("every session has a row");
    let now = now_ms();
    let subtree = std::iter::once(&rows[at]).chain(subline_terminal_core::tree::under(&rows, at));
    Ok(Value::Array(subtree.map(|r| report(&list[r.index], root, now)).collect()))
}

pub fn reports(name: &str) -> Result<()> {
    let mut daemon = super::connect_to_running()?.ok_or_else(|| format!("no session {name}"))?;
    println!("{}", branch(&sessions(&mut daemon)?, name)?);
    Ok(())
}

/// The sessions as a line of JSON whenever they change, through the daemon's hot restarts, until
/// it is gone.
pub fn watch() -> Result<()> {
    let mut last = String::new();
    let mut out = std::io::stdout();
    let failed = subscribe(|list| {
        let line = list_value(&list).to_string();
        if line == last {
            return None;
        }
        let written = writeln!(out, "{line}").and_then(|()| out.flush());
        last = line;
        written.err()
    });
    Err(failed.map_or_else(|| "no daemon".into(), Into::into))
}

/// A connection, tried for up to 5 s: a daemon being hot restarted answers again soon.
pub(super) fn connect_again() -> Option<proto::Stream> {
    (0..50).find_map(|_| super::connect().map_err(|_| std::thread::sleep(Duration::from_millis(100))).ok())
}

/// Gives `each` every list of the sessions the daemon sends a subscriber, until it returns
/// something, which this returns. When the connection ends (a hot restart) it connects again,
/// trying for up to 5 s; `None` once no daemon answers.
pub(super) fn subscribe<T>(mut each: impl FnMut(Vec<SessionInfo>) -> Option<T>) -> Option<T> {
    while let Some(mut daemon) = connect_again() {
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
    fn an_ancestors_display_keeps_its_own_report() {
        let lead = session(1, Path::new("."), None, Some(Activity::Done));
        let child = SessionInfo { parent: Some(lead.id), ..session(2, Path::new("."), Some("make"), None) };
        let row = &list_value(&[lead, child])[0];
        assert_eq!(row["activity"], "done");
        assert_eq!(row["status"]["state"], "done");
        assert_eq!(row["display_state"], "monitoring");
        assert_eq!(row["display_source"], 2);
        assert_eq!(row["display_inferred"], true);
    }

    #[test]
    fn a_session_has_its_place_in_the_tree() {
        let make = |id, parent| SessionInfo { parent, ..session(id, Path::new("."), None, None) };
        let list = [make(1, None), make(2, None), make(3, Some(SessionId(1))), SessionInfo { folded: true, ..make(4, Some(SessionId(3))) }];
        let rows = list_value(&list);
        let places: Vec<_> = rows.as_array().unwrap().iter().map(|r| (r["id"].clone(), r["row"].clone(), r["depth"].clone(), r["folded"].clone())).collect();
        let place = |id, row, depth, folded| (json!(id), json!(row), json!(depth), json!(folded));
        assert_eq!(places, [place(1, 0, 0, false), place(2, 3, 0, false), place(3, 1, 1, false), place(4, 2, 2, true)]);
    }

    #[test]
    fn reports_include_only_the_branch_and_never_the_screen_tail() {
        let make = |id| session(id, Path::new("private"), None, None);
        let root = SessionInfo { parent: Some(SessionId(1)), folded: true, tail: vec!["private".into()], ..make(2) };
        let child = SessionInfo { parent: Some(root.id), ..make(3) };
        let leaf = SessionInfo { parent: Some(child.id), tail: vec!["hello".into()], said_ms: Some(7), ..make(4) };
        let sibling = SessionInfo { parent: root.parent, ..make(5) };
        let list = [make(1), root, sibling, leaf, child];
        let reports = branch(&list, "s2").unwrap();
        assert_eq!(reports, branch(&list, "#2").unwrap());
        assert_eq!(reports.as_array().unwrap().len(), 3);
        assert_eq!(
            reports[0],
            json!({
                "id": 2, "parent": null, "name": "s2", "state": "detached", "exit_code": null,
                "activity": "idle", "activity_told": false, "status": null, "said_ms": null, "tail": []
            })
        );
        assert_eq!(reports[1]["parent"], 2);
        assert_eq!(reports[2]["parent"], 3);
        assert_eq!(reports[2]["tail"], json!(["hello"]));
        assert_eq!(reports[2]["said_ms"], 7);
        assert!(branch(&list, "missing").is_err());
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
