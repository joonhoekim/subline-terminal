//! The sessions as a tree: under each session those whose parent it is, in the order of the
//! daemon's list, running before ended. The sidebar draws it and `ls` prints it.

use subline_terminal_proto::SessionInfo;

/// A session's place in the tree: its index in the list, and how many parents are above it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub index: usize,
    pub depth: usize,
}

/// The index of session `i`'s parent in `sessions`: one in the list that runs and is not
/// itself. The daemon keeps it so; a list caught between two changes is read as it holds.
pub(crate) fn parent_of(sessions: &[SessionInfo], i: usize) -> Option<usize> {
    let parent = sessions[i].parent?;
    sessions.iter().position(|s| s.id == parent).filter(|&p| p != i && sessions[p].ended.is_none())
}

/// The rows of `sessions` in the tree's order: each session, then its children's rows. With
/// `folding`, a folded session's descendants are left out. A session the daemon put in a
/// cycle (it does not) comes at the end, at the top.
pub fn rows(sessions: &[SessionInfo], folding: bool) -> Vec<Row> {
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); sessions.len()];
    let mut roots = Vec::new();
    for i in 0..sessions.len() {
        match parent_of(sessions, i) {
            Some(p) => children[p].push(i),
            None => roots.push(i),
        }
    }
    let ended = |i: &usize| sessions[*i].ended.is_some();
    roots.sort_by_key(ended);
    for under in &mut children {
        under.sort_by_key(ended);
    }
    let mut seen = vec![false; sessions.len()];
    let mut rows = Vec::with_capacity(sessions.len());
    let mut stack: Vec<Row> = roots.iter().rev().map(|&index| Row { index, depth: 0 }).collect();
    while let Some(row) = stack.pop() {
        if std::mem::replace(&mut seen[row.index], true) {
            continue;
        }
        rows.push(row);
        stack.extend(children[row.index].iter().rev().map(|&index| Row { index, depth: row.depth + 1 }));
    }
    rows.extend((0..sessions.len()).filter(|&i| !seen[i]).map(|index| Row { index, depth: 0 }));
    if folding {
        // Below a folded row, the rows deeper than it are hidden.
        let mut folded: Option<usize> = None;
        rows.retain(|row| {
            if folded.is_some_and(|depth| row.depth > depth) {
                return false;
            }
            folded = sessions[row.index].folded.then_some(row.depth);
            true
        });
    }
    rows
}

/// The rows under `rows[at]`: its descendants drawn.
pub fn under(rows: &[Row], at: usize) -> &[Row] {
    let depth = rows[at].depth;
    let end = rows[at + 1..].iter().position(|r| r.depth <= depth).map_or(rows.len(), |n| at + 1 + n);
    &rows[at + 1..end]
}

#[cfg(test)]
pub(crate) mod tests {
    use subline_terminal_proto::{Exit, SessionId};

    use super::*;

    /// Sessions named as given, numbered from 1, each under the one named after `<`.
    pub(crate) fn listed(names: &[&str]) -> Vec<SessionInfo> {
        let named: Vec<(&str, Option<&str>)> = names.iter().map(|n| n.split_once('<').map_or((*n, None), |(n, p)| (n, Some(p)))).collect();
        let id = |name: &str| SessionId(named.iter().position(|(n, _)| *n == name).expect("named") as u64 + 1);
        named
            .iter()
            .map(|(name, parent)| SessionInfo {
                name: (*name).into(),
                title: String::new(),
                attached: 0,
                ended: None,
                active_ms: 0,
                used_ms: 0,
                unseen: false,
                bell: false,
                cwd: None,
                program: None,
                id: id(name),
                status: None,
                notified_ms: 0,
                progress: None,
                parent: parent.map(id),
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
            })
            .collect()
    }

    fn drawn(sessions: &[SessionInfo], folding: bool) -> Vec<String> {
        rows(sessions, folding).iter().map(|r| format!("{}{}", "  ".repeat(r.depth), sessions[r.index].name)).collect()
    }

    #[test]
    fn children_come_under_their_parent_in_the_lists_order_running_first() {
        let mut list = listed(&["s1", "s4", "s2<s1", "s5", "s3<s1", "s6<s2", "done<s1"]);
        list[6].ended = Some(Exit { code: Some(0) });
        list[1].ended = Some(Exit { code: None });
        assert_eq!(drawn(&list, false), ["s1", "  s2", "    s6", "  s3", "  done", "s5", "s4"]);
    }

    #[test]
    fn a_folded_group_shows_its_parent_alone_and_under_finds_its_rows() {
        let mut list = listed(&["s1", "s2<s1", "s3<s2", "s4"]);
        list[0].folded = true;
        assert_eq!(drawn(&list, true), ["s1", "s4"]);
        assert_eq!(drawn(&list, false), ["s1", "  s2", "    s3", "s4"]);
        let all = rows(&list, false);
        assert_eq!(under(&all, 0).iter().map(|r| r.index).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(under(&all, 1).len(), 1);
        assert!(under(&all, 3).is_empty());
    }

    #[test]
    fn a_parent_gone_or_ended_or_in_a_cycle_holds_no_one() {
        let mut list = listed(&["a<b", "b<a", "c<x", "x"]);
        list[3].ended = Some(Exit { code: None });
        list[2].parent = Some(SessionId(99));
        assert_eq!(drawn(&list, false), ["c", "x", "a", "b"]);
        assert_eq!(drawn(&listed(&["a<a"]), false), ["a"]);
    }
}
