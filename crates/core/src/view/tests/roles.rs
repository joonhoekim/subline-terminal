//! The panes arranged by what their sessions are: by themselves in auto, when asked, and as a
//! client asks.

use super::*;

/// A wide window in auto on session `s`.
fn auto_rig() -> Rig {
    wide(Rig::new(Start::New(None)))
}

fn wide(rig: Rig) -> Rig {
    let mut rig = panes_in(rig, false);
    rig.view.set_size((2400, 1200));
    rig.drain();
    rig
}

/// Auto with the panes left as they are until asked.
fn asked_only() -> Rig {
    wide(Rig::with(Start::New(None), config::Config { auto_arrange: false, ..alone() }))
}

/// The list: `s` attached, and each of `others` with its id, its parent's and its program.
fn listed(rig: &mut Rig, others: &[(&str, u64, Option<u64>, Option<&str>)]) {
    let others = others.iter().map(|(name, id, parent, program)| proto::SessionInfo {
        id: SessionId(*id),
        parent: parent.map(SessionId),
        program: program.map(str::to_owned),
        ..info(name)
    });
    let s = proto::SessionInfo { id: SessionId(1), attached: 1, ..info("s") };
    rig.window(Notice::Sessions(std::iter::once(s).chain(others).collect()));
}

/// Session `name` shown beside the first pane, where the mode puts it.
fn beside(rig: &mut Rig, name: &str) -> PaneId {
    let first = rig.view.panes.tree.panes()[0];
    rig.view.show_beside(first, name.into(), false, Ticket(1), None);
    let id = rig.view.pane_showing(name).expect("a pane");
    let conn = rig.view.panes.all[&id].conn.id();
    rig.view.notice(conn, Notice::Attached { name: name.into() });
    id
}

/// The panes as their sessions' names: `s | a b / c` the main one, the grid's and, under them,
/// the strip's, by where they are.
fn places(rig: &Rig) -> String {
    let a = rig.view.arranged();
    let name = |id: &PaneId| rig.view.panes.all[id].name.clone();
    let bottom = rig.view.area().bottom();
    let mut out = [Vec::new(), Vec::new(), Vec::new()];
    for (id, t) in &a.tiles {
        let low = t.rect.h < rig.view.area().h * 0.25 && (t.rect.bottom() - bottom).abs() < 2.0;
        let part = if t.rect.x <= rig.view.area().x { 0 } else { 1 + usize::from(low) };
        out[part].push(name(id));
    }
    let [main, grid, strip] = [0, 1, 2].map(|i| out[i].join(" "));
    if strip.is_empty() { format!("{main} | {grid}") } else { format!("{main} | {grid} / {strip}") }
}

const CLAUDE: Option<&str> = Some("claude");

#[test]
fn panes_opened_in_auto_go_by_what_their_sessions_are_each_sized_once() {
    let mut rig = auto_rig();
    listed(&mut rig, &[("a", 2, Some(1), CLAUDE), ("log", 3, Some(1), Some("tail")), ("b", 4, Some(1), CLAUDE)]);
    let focus = rig.view.panes.focus;
    for (name, then) in [("a", "s | a"), ("log", "s | a / log"), ("b", "s | a b / log")] {
        rig.requests();
        let id = beside(&mut rig, name);
        assert_eq!(places(&rig), then);
        let conn = rig.daemon.borrow().len() - 1;
        let asked = rig.requests_on(conn);
        let size = rig.view.grid_of(id);
        assert!(asked.contains(&Request::Attach { name: name.into(), size }), "{asked:?}");
        assert!(!asked.iter().any(|r| matches!(r, Request::Resize(_))), "at its size from the first: {asked:?}");
        assert_eq!(rig.view.panes.focus, focus, "the keys stay");
    }
}

#[test]
fn a_shell_split_off_is_one_of_the_rest_until_an_agent_starts_in_it_and_stays_one_after() {
    let mut rig = auto_rig();
    listed(&mut rig, &[("a", 2, Some(1), CLAUDE)]);
    beside(&mut rig, "a");
    let conn = split_by_key(&mut rig, "t");
    assert_eq!(places(&rig), "s | a / t");
    listed(&mut rig, &[("a", 2, Some(1), CLAUDE), ("t", 3, None, None)]);
    assert_eq!(places(&rig), "s | a / t");
    let focus = rig.view.panes.focus;
    rig.requests();

    listed(&mut rig, &[("a", 2, Some(1), CLAUDE), ("t", 3, None, CLAUDE)]);
    assert_eq!(places(&rig), "s | a t");
    assert_eq!(rig.view.panes.focus, focus);
    assert_eq!(sizes(&mut rig, conn), [rig.view.grid_of(focus)]);

    // Its program ends: it stays where it is, whatever opens next.
    listed(&mut rig, &[("a", 2, Some(1), None), ("t", 3, None, None), ("log", 4, None, None)]);
    assert_eq!(places(&rig), "s | a t");
    assert!(sizes(&mut rig, conn).is_empty());
    beside(&mut rig, "log");
    assert_eq!(places(&rig), "s | a t / log");
}

#[test]
fn a_session_shown_beside_before_the_list_has_it_is_taken_as_an_agent_until_the_list_tells() {
    let mut rig = auto_rig();
    let at = |program| [("a", 2, Some(1), CLAUDE), ("log", 3, Some(1), None), ("new", 4, Some(1), program)];
    listed(&mut rig, &at(None)[..2]);
    beside(&mut rig, "a");
    beside(&mut rig, "log");
    let new = beside(&mut rig, "new");
    assert_eq!(places(&rig), "s | a new / log");
    let conn = rig.daemon.borrow().len() - 1;
    rig.drain();
    listed(&mut rig, &at(CLAUDE));
    assert_eq!(places(&rig), "s | a new / log");
    assert!(sizes(&mut rig, conn).is_empty(), "where it was: not sized again");

    rig.view.close_pane(new, None);
    listed(&mut rig, &at(None)[..2]);
    beside(&mut rig, "new");
    listed(&mut rig, &at(None));
    assert_eq!(places(&rig), "s | a / new log", "no agent's after all");
}

#[test]
fn a_pane_closed_in_auto_the_others_are_arranged() {
    let mut rig = auto_rig();
    listed(&mut rig, &[("a", 2, Some(1), CLAUDE), ("log", 3, Some(1), None), ("web", 4, Some(1), None)]);
    let a = beside(&mut rig, "a");
    beside(&mut rig, "log");
    let web = beside(&mut rig, "web");
    assert_eq!(places(&rig), "s | a / log web");
    rig.view.close_pane(web, None);
    assert_eq!(places(&rig), "s | a / log");
    rig.view.close_pane(a, None);
    assert_eq!(places(&rig), "s | log", "no agent: no strip");
}

#[test]
fn a_pane_opened_at_a_side_stays_there_until_the_next_opens() {
    use proto::layout::{Place, Side};
    let mut rig = auto_rig();
    listed(&mut rig, &[("a", 2, Some(1), CLAUDE), ("log", 3, Some(1), None)]);
    beside(&mut rig, "a");
    let first = rig.view.panes.focus;
    rig.view.show_beside(first, "new".into(), false, Ticket(1), Some(Place { side: Side::Below, size: None }));
    let new = rig.view.pane_showing("new").unwrap();
    let order = [first, new, rig.view.pane_showing("a").unwrap()];
    assert_eq!(rig.view.panes.tree.panes(), order);
    listed(&mut rig, &[("a", 2, Some(1), CLAUDE), ("log", 3, Some(1), None), ("new", 4, Some(1), None)]);
    assert_eq!(rig.view.panes.tree.panes(), order, "nor once the list has it");
    beside(&mut rig, "log");
    assert_eq!(places(&rig), "s | a / new log");
}

#[test]
fn the_first_pane_stays_the_main_one_as_the_panes_arrange_themselves() {
    let mut rig = auto_rig();
    listed(&mut rig, &[("a", 2, Some(1), CLAUDE), ("b", 3, Some(1), CLAUDE)]);
    let a = beside(&mut rig, "a");
    rig.view.focus_pane(a);
    rig.view.perform(bindings::Action::PromotePane);
    assert_eq!(places(&rig), "a | s");
    beside(&mut rig, "b");
    assert_eq!(places(&rig), "a | b / s", "the one promoted");
    // Asked: the one the others' sessions are under.
    rig.view.perform(bindings::Action::ArrangePanes);
    assert_eq!(places(&rig), "s | a b");
    assert_eq!(rig.view.panes.focus, a);
    rig.view.perform(bindings::Action::PromotePane);
    rig.view.perform(bindings::Action::RetilePanes);
    assert_eq!(places(&rig), "s | a b", "in auto retiling arranges");
}

#[test]
fn set_not_to_the_panes_are_arranged_only_when_asked() {
    let mut rig = asked_only();
    let list = [("log", 2, Some(1), None), ("a", 3, Some(1), CLAUDE), ("b", 4, Some(1), CLAUDE)];
    listed(&mut rig, &list);
    for (name, ..) in list {
        beside(&mut rig, name);
    }
    let stacked = rig.view.panes.tree.clone();
    let names: Vec<String> = stacked.panes().iter().map(|p| rig.view.panes.all[p].name.clone()).collect();
    assert_eq!(names, ["s", "log", "a", "b"], "at the end of the stack each");
    listed(&mut rig, &[("log", 2, Some(1), CLAUDE), list[1], list[2]]);
    assert_eq!(rig.view.panes.tree.root(), stacked.root());
    rig.view.perform(bindings::Action::ArrangePanes);
    assert_eq!(places(&rig), "s | log a b");
    let a = rig.view.pane_showing("a").unwrap();
    rig.view.close_pane(a, None);
    assert_eq!(rig.view.panes.tree.mode(), panes::Mode::Auto);
}

#[test]
fn arranging_in_another_mode_leaves_the_mode_and_choosing_auto_changes_it() {
    let mut rig = wide(Rig::with(Start::New(None), master_stack()));
    let list = [("log", 2, Some(1), None), ("a", 3, Some(1), CLAUDE)];
    listed(&mut rig, &list);
    for (name, ..) in list {
        beside(&mut rig, name);
    }
    assert_eq!(places(&rig), "s | log a");
    rig.view.perform(bindings::Action::ArrangePanes);
    assert_eq!((places(&rig).as_str(), rig.view.panes.tree.mode()), ("s | a / log", panes::Mode::MasterStack));
    rig.view.perform(bindings::Action::RetilePanes);
    assert_eq!(places(&rig), "s | a log", "its own shape again");
    rig.view.change_to_auto();
    assert_eq!((places(&rig).as_str(), rig.view.panes.tree.mode()), ("s | a / log", panes::Mode::Auto));

    // Where the panes do not fit arranged, neither changes.
    rig.view.rearrange(|tree, _, room, tiling| tree.set_mode(panes::Mode::MasterStack, room, tiling));
    for name in ["c", "d", "e"] {
        rig.view.show_beside(rig.view.panes.focus, name.into(), false, Ticket(1), None);
    }
    rig.view.set_size((800, 100));
    let before = rig.view.panes.tree.clone();
    rig.view.change_to_auto();
    assert_eq!((rig.view.panes.tree.mode(), rig.view.panes.tree.root()), (panes::Mode::MasterStack, before.root()));
}

#[test]
fn a_client_asking_for_the_panes_arranged_is_told_the_layout_or_why_not() {
    let mut rig = asked_only();
    let first = rig.view.panes.focus;
    let conn = rig.view.panes.all[&first].conn.id();
    rig.view.notice(conn, Notice::Arrange { ticket: Ticket(1) });
    let layout = rig.view.window_layout();
    assert_eq!(rig.requests_on(1), [Request::Layout { ticket: Ticket(1), result: Ok(layout) }], "one pane: as it is");

    let list = [("log", 2, Some(1), None), ("a", 3, Some(1), CLAUDE)];
    listed(&mut rig, &list);
    for (name, ..) in list {
        beside(&mut rig, name);
    }
    rig.requests();
    rig.view.notice(conn, Notice::Arrange { ticket: Ticket(2) });
    assert_eq!(places(&rig), "s | a / log");
    let layout = rig.view.window_layout();
    assert_eq!(rig.requests_on(1).last(), Some(&Request::Layout { ticket: Ticket(2), result: Ok(layout) }));

    rig.view.set_size((120, 400));
    rig.requests();
    rig.view.notice(conn, Notice::Arrange { ticket: Ticket(3) });
    assert_eq!(rig.requests_on(1), [Request::Layout { ticket: Ticket(3), result: Err(lang::t().narrow.to_owned()) }]);
}

#[test]
fn resizing_the_window_or_zooming_a_pane_arranges_nothing_and_a_pane_zoomed_stays_so() {
    let mut rig = auto_rig();
    let list = [("a", 2, Some(1), CLAUDE), ("b", 3, Some(1), CLAUDE), ("c", 4, Some(1), CLAUDE), ("d", 5, Some(1), None)];
    listed(&mut rig, &list);
    for (name, ..) in list {
        beside(&mut rig, name);
    }
    let root = rig.view.panes.tree.root().clone();
    rig.view.set_size((1500, 1200));
    assert_eq!(rig.view.panes.tree.root(), &root);
    rig.view.perform(bindings::Action::ZoomPane);
    listed(&mut rig, &[list[0], list[1], list[2], ("d", 5, Some(1), CLAUDE)]);
    assert!(rig.view.panes.zoomed);
    assert_ne!(rig.view.panes.tree.root(), &root, "arranged behind it");
}

#[test]
fn a_session_shown_in_place_of_a_panes_own_goes_where_it_belongs() {
    let mut rig = auto_rig();
    let list = [("a", 2, Some(1), CLAUDE), ("log", 3, Some(1), None), ("b", 4, None, CLAUDE)];
    listed(&mut rig, &list);
    beside(&mut rig, "a");
    let log = beside(&mut rig, "log");
    assert_eq!(places(&rig), "s | a / log");
    rig.view.focus_pane(log);
    rig.view.show_here("b".into());
    rig.notice(Notice::Attached { name: "b".into() });
    assert_eq!(places(&rig), "s | a b");
}

#[test]
fn a_layout_restored_is_as_it_was_and_its_agents_stay_agents() {
    let mut rig = auto_rig();
    let list = [("a", 2, Some(1), CLAUDE), ("log", 3, Some(1), None), ("b", 4, Some(1), None)];
    listed(&mut rig, &list);
    beside(&mut rig, "a");
    let log = beside(&mut rig, "log");
    rig.view.focus_pane(log);
    rig.view.perform(bindings::Action::MovePaneUp);
    let args = rig.view.reopen_args();
    assert!(args.ends_with(&["agents".into(), "1".into(), "a".into()]), "{args:?}");
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut back = Rig::new(Start::from_words(&words).expect("read"));
    back.view.set_size((2400, 1200));
    // Its program has ended since.
    let now = [("a", 2, Some(1), None), list[1], list[2]];
    listed(&mut back, &now);
    assert_eq!(back.view.reopen_args(), args, "as it was");
    listed(&mut back, &now);
    assert_eq!(back.view.reopen_args(), args);
    beside(&mut back, "b");
    assert_eq!(places(&back), "s | a / log b");
}

#[test]
fn folding_the_others_leaves_the_main_one_also_of_a_grid_with_no_strip() {
    let mut rig = auto_rig();
    let list = ["a", "b", "c", "d"].map(|name| (name, name.as_bytes()[0].into(), Some(1), CLAUDE));
    listed(&mut rig, &list);
    let panes = list.map(|(name, ..)| beside(&mut rig, name));
    let first = rig.view.panes.focus;
    let panes::Node::Split { children, .. } = rig.view.panes.tree.root() else { panic!("a split") };
    assert_eq!(children.len(), 3, "the main one and two columns");
    rig.view.focus_pane(panes[2]);
    rig.view.perform(bindings::Action::FoldPanes);
    assert_eq!((rig.view.panes.focus, rig.view.panes.tree.folded()), (first, panes.to_vec()));
    rig.view.perform(bindings::Action::ArrangePanes);
    assert_eq!(rig.view.panes.tree.folded().len(), 4, "arranging opens none");
}

#[test]
fn the_agents_handed_on_go_by_their_sessions_names() {
    let mut rig = auto_rig();
    listed(&mut rig, &[("a", 2, Some(1), CLAUDE), ("b", 3, Some(1), CLAUDE)]);
    beside(&mut rig, "a");
    beside(&mut rig, "b");
    let mut kept = rig.view.kept();
    assert_eq!(kept.agents, ["a", "b"]);
    kept.rename("a", "a2");
    assert_eq!(kept.agents, ["a2", "b"]);
    assert!(kept.retain(|name| name != "b"));
    assert_eq!(kept.agents, ["a2"]);
}
