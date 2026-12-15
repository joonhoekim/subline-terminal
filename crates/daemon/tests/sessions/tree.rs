//! The sessions as a tree: a parent set by showing beside and by asking, cleared, refused where
//! it would make a cycle, let go when it ends; and a group folded.

use subline_terminal_proto::{Act, Notice, Request, SessionId, SessionInfo};

use super::helpers::*;

/// The parents and the folding of `list`, by name.
fn tree(list: &[SessionInfo]) -> Vec<(String, Option<String>, bool)> {
    let name = |id: SessionId| list.iter().find(|s| s.id == id).map(|s| s.name.clone());
    list.iter().map(|s| (s.name.clone(), s.parent.and_then(name), s.folded)).collect()
}

fn row(name: &str, parent: Option<&str>, folded: bool) -> (String, Option<String>, bool) {
    (name.into(), parent.map(Into::into), folded)
}

/// `c`'s request refused with words that have `what` in them.
fn refused(c: &mut Client, what: &str) {
    c.until("refused", |n| matches!(n, Notice::Error(e) if e.contains(what)).then_some(()));
}

#[test]
fn a_parent_is_set_and_cleared_and_one_that_would_make_a_cycle_is_refused() {
    let daemon = start("tree-parent");
    let mut c = daemon.client();
    made(&mut c, &["a", "b", "x"]);
    let list = c.sessions();
    let (a, b, x) = (info_of(&list, "a").id, info_of(&list, "b").id, info_of(&list, "x").id);
    c.send(Request::numbered(b, Act::SetParent(Some(a))));
    c.send(Request::numbered(x, Act::SetParent(Some(b))));
    c.send(Request::numbered(a, Act::Fold(true)));
    assert_eq!(tree(&c.sessions()), [row("a", None, true), row("b", Some("a"), false), row("x", Some("b"), false)]);

    c.send(Request::numbered(a, Act::SetParent(Some(x))));
    refused(&mut c, "is under it");
    c.send(Request::numbered(a, Act::SetParent(Some(a))));
    refused(&mut c, "is under it");
    c.send(Request::numbered(a, Act::SetParent(Some(SessionId(999)))));
    refused(&mut c, "no session 999");
    assert_eq!(info_of(&c.sessions(), "a").parent, None, "left as it was");

    // Its last child gone, a session is not folded: a child that comes later is not hidden.
    c.send(Request::numbered(b, Act::SetParent(None)));
    assert_eq!(tree(&c.sessions()), [row("a", None, false), row("b", None, false), row("x", Some("b"), false)]);
    c.send(Request::numbered(a, Act::Fold(true)));
    assert!(!info_of(&c.sessions(), "a").folded, "no children to fold");
}

#[test]
fn a_parent_that_ends_or_is_ended_lets_its_children_go_and_an_ended_child_stays() {
    let daemon = start("tree-end");
    let mut lead = attached_to_program(&daemon, "lead");
    let mut done = attached_to_program(&daemon, "done");
    let mut c = daemon.client();
    made(&mut c, &["kept", "freed"]);
    let list = c.sessions();
    let id = info_of(&list, "lead").id;
    for child in ["done", "freed"] {
        c.send(Request::named(child, Act::SetParent(Some(id))));
    }
    c.send(Request::named("lead", Act::Fold(true)));
    c.send(Request::named("kept", Act::SetParent(Some(info_of(&list, "freed").id))));
    assert_eq!(info_of(&c.sessions(), "kept").parent, Some(info_of(&list, "freed").id));

    // An ended child keeps its parent.
    done.send(Request::Input(line("exit 3", "exit 3")));
    done.until("ended", |n| matches!(n, Notice::Exited(_)).then_some(()));
    assert_eq!(info_of(&c.sessions(), "done").parent, Some(id));

    // The parent ends: its children are top-level, and it is no longer folded.
    lead.send(Request::Input(line("exit 3", "exit 3")));
    lead.until("ended", |n| matches!(n, Notice::Exited(_)).then_some(()));
    let list = c.sessions();
    assert!(info_of(&list, "lead").ended.is_some());
    assert_eq!(tree(&list)[..2], [row("lead", None, false), row("done", None, false)]);
    assert_eq!(info_of(&list, "freed").parent, None);
    c.send(Request::named("kept", Act::SetParent(Some(id))));
    refused(&mut c, "has ended");

    // Ended, removed: the same.
    c.send(Request::named("freed", Act::Kill));
    assert_eq!(info_of(&c.sessions(), "kept").parent, None);
}

#[test]
fn shown_beside_its_own_descendant_a_session_keeps_its_parent() {
    let daemon = start("tree-beside");
    let mut lead = attached(&daemon, "lead");
    let id = info_of(&lead.sessions(), "lead").id;
    let mut cli = run_beside(&daemon, id, "worker");
    told_to_show(&mut lead);
    let worker = info_of(&cli.sessions(), "worker").id;
    assert_eq!(info_of(&cli.sessions(), "worker").parent, Some(id));

    // The worker calls the lead beside it: the lead is shown, and not listed under it.
    cli.send(Request::numbered(id, Act::ShowBeside { of: worker, focus: false, place: None }));
    assert_eq!(shown(&mut cli).1, Err("no window shows worker".into()));
    let list = cli.sessions();
    assert_eq!((info_of(&list, "lead").parent, info_of(&list, "worker").parent), (None, Some(id)));

    // Called beside another, it moves there.
    let mut other = attached(&daemon, "other");
    let other_id = info_of(&other.sessions(), "other").id;
    cli.send(Request::numbered(worker, Act::ShowBeside { of: other_id, focus: false, place: None }));
    told_to_show(&mut other);
    assert_eq!(info_of(&cli.sessions(), "worker").parent, Some(other_id));
}
