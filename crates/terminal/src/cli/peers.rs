//! `peers`: the other sessions at work in the same git work tree, and in the repository's
//! other trees.

use std::path::Path;

use serde_json::json;
use subline_terminal_core::{
    activity::{activity, at_work},
    worktree::{Tree, tree},
};
use subline_terminal_proto::{self as proto, Activity, SessionId, SessionInfo};

use super::list::{all, own_in, to_json, tree_of};
use super::{
    Result, now_ms,
    words::{Opt, options},
};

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

pub(super) fn ago(ms: u64, now: u64) -> String {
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
    let asked = options(words, &[Opt::flag(&["--changed"]), Opt::flag(&["--json"])]).filter(|o| o.rest.is_empty());
    let (changed, json) = asked.map(|o| (o.has("--changed"), o.has("--json"))).ok_or_else(|| super::Usage("peers [--changed | --json]".into()))?;
    let list = all()?;
    let here = std::env::current_dir()?;
    match (changed, json) {
        (false, false) => print!("{}", peers_told(&list, &here, false)),
        (true, false) => print!("{}", peers_told(&list, &here, true)),
        (false, true) => {
            let (same, other) = peers(&list, own_in(&list), &here);
            let value = json!({
                "tree": tree(&here).map(|t| t.root.to_string_lossy().into_owned()),
                "same_tree": same.into_iter().map(to_json).collect::<Vec<_>>(),
                "other_trees": other.into_iter().map(|(s, _)| to_json(s)).collect::<Vec<_>>(),
            });
            println!("{value}");
        }
        (true, true) => return super::usage("peers [--changed | --json]"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::fixtures::*;
    use proto::Exit;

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
}
