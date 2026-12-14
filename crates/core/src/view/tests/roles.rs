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
    let mut stacked = rig.view.panes.tree.clone();
    let names: Vec<String> = stacked.panes().iter().map(|p| rig.view.panes.all[p].name.clone()).collect();
    assert_eq!(names, ["s", "log", "a", "b"], "at the end of the stack each");
    // Closed, where arranging would put the log in a strip.
    let b = rig.view.pane_showing("b").unwrap();
    rig.view.close_pane(b, None);
    stacked.close(b);
    assert_eq!(rig.view.panes.tree.root(), stacked.root(), "one closed");
    beside(&mut rig, "b");
    let stacked = rig.view.panes.tree.clone();
    listed(&mut rig, &[("log", 2, Some(1), CLAUDE), list[1], list[2]]);
    assert_eq!(rig.view.panes.tree.root(), stacked.root());
    rig.view.perform(bindings::Action::ArrangePanes);
    assert_eq!(places(&rig), "s | log a b");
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

#[test]
fn asked_the_main_one_has_the_most_others_under_it_at_any_depth() {
    let mut rig = asked_only();
    // Looked at a step up alone, the worker, which comes first, has as many under it.
    listed(&mut rig, &[("worker", 3, Some(2), CLAUDE), ("grand", 4, Some(3), CLAUDE), ("lead", 2, None, CLAUDE)]);
    for name in ["worker", "grand", "lead"] {
        beside(&mut rig, name);
    }
    rig.view.perform(bindings::Action::ArrangePanes);
    assert_eq!(rig.view.pane_showing("lead"), Some(rig.view.panes.tree.panes()[0]), "{}", places(&rig));
}

#[test]
fn arranged_again_in_master_stack_nothing_changes_whichever_pane_has_the_keys() {
    let mut rig = wide(Rig::with(Start::New(None), master_stack()));
    let list = ["a", "b", "c", "d"].map(|name| (name, name.as_bytes()[0].into(), None, CLAUDE));
    listed(&mut rig, &list);
    let panes = list.map(|(name, ..)| beside(&mut rig, name));
    rig.view.focus_pane(panes[2]);
    rig.view.perform(bindings::Action::ArrangePanes);
    assert_eq!(places(&rig), "s | a b c d");
    let root = rig.view.panes.tree.root().clone();
    assert!(matches!(&root, panes::Node::Split { children, .. } if children.len() > 2), "no master by master stack's shape");
    rig.view.perform(bindings::Action::ArrangePanes);
    assert_eq!(rig.view.panes.tree.root(), &root);
}

/// `s` with agents `a` and `b`, and `b`'s pane; `log` in the list too.
fn two_agents() -> (Rig, PaneId) {
    let mut rig = auto_rig();
    listed(&mut rig, &TWO);
    beside(&mut rig, "a");
    let b = beside(&mut rig, "b");
    (rig, b)
}

type Listed = (&'static str, u64, Option<u64>, Option<&'static str>);
const LOG: Listed = ("log", 9, Some(1), None);
const TWO: [Listed; 3] = [("a", 2, Some(1), CLAUDE), ("b", 3, Some(1), CLAUDE), LOG];

/// `notice` on pane `id`'s connection.
fn told(rig: &mut Rig, id: PaneId, notice: Notice) {
    let conn = rig.view.panes.all[&id].conn.id();
    rig.view.notice(conn, notice);
}

#[test]
fn an_agent_renamed_or_started_again_after_its_program_ended_stays_one() {
    for name in ["b2", "b"] {
        let (mut rig, b) = two_agents();
        listed(&mut rig, &[TWO[0], ("b", 3, Some(1), None), LOG]);
        told(&mut rig, b, Notice::Attached { name: name.into() });
        listed(&mut rig, &[TWO[0], (name, 3, Some(1), None), LOG]);
        beside(&mut rig, "log");
        assert_eq!(places(&rig), format!("s | a {name} / log"));
    }
}

#[test]
fn an_agent_renamed_stays_one_as_a_pane_opens_before_the_list_has_its_name() {
    let (mut rig, b) = two_agents();
    told(&mut rig, b, Notice::Attached { name: "b2".into() });
    beside(&mut rig, "log");
    assert_eq!(places(&rig), "s | a b2 / log");
    listed(&mut rig, &[TWO[0], ("b2", 3, Some(1), CLAUDE), LOG]);
    assert_eq!(places(&rig), "s | a b2 / log");
}

#[test]
fn a_pane_switched_is_what_its_new_session_is_whatever_the_list_says_of_its_old_one_meanwhile() {
    let web = ("web", 8, Some(1), None);
    let list = [TWO[0], TWO[1], LOG, web];
    let (mut rig, b) = two_agents();
    listed(&mut rig, &list);
    rig.view.focus_pane(b);
    rig.view.show_here("log".into());
    listed(&mut rig, &list);
    told(&mut rig, b, Notice::Attached { name: "log".into() });
    beside(&mut rig, "web");
    assert_eq!(places(&rig), "s | a / log web");

    // Refused: the agent it shows still.
    let (mut rig, b) = two_agents();
    listed(&mut rig, &list);
    told(&mut rig, b, Notice::Screen(screen(&["$ "], Modes::default())));
    rig.view.focus_pane(b);
    rig.view.show_here("gone".into());
    told(&mut rig, b, Notice::Error("no session gone".into()));
    beside(&mut rig, "web");
    assert_eq!(places(&rig), "s | a b / web");
    // And a shell still, in which an agent may start.
    let pane = rig.view.pane_showing("web").unwrap();
    told(&mut rig, pane, Notice::Screen(screen(&["$ "], Modes::default())));
    rig.view.focus_pane(pane);
    rig.view.show_here("gone".into());
    told(&mut rig, pane, Notice::Error("no session gone".into()));
    listed(&mut rig, &[TWO[0], TWO[1], LOG, ("web", 8, Some(1), CLAUDE)]);
    assert_eq!(places(&rig), "s | a b web");
}

#[test]
fn a_pane_split_off_above_the_main_one_does_not_become_the_main_one() {
    use proto::layout::{Place, Side};
    let mut rig = auto_rig();
    listed(&mut rig, &TWO);
    beside(&mut rig, "a");
    let first = rig.view.panes.focus;
    rig.view.show_beside(first, "log".into(), false, Ticket(1), Some(Place { side: Side::Above, size: None }));
    let log = rig.view.pane_showing("log").unwrap();
    assert_eq!(rig.view.panes.tree.panes()[0], log);
    rig.view.focus_pane(log);
    beside(&mut rig, "b");
    assert_eq!(places(&rig), "s | a b / log");
}

#[test]
fn a_list_with_several_changes_arranges_the_panes_once() {
    let list = [TWO[0], TWO[1], ("t", 4, Some(1), None), ("c", 5, Some(1), CLAUDE)];
    let mut rig = auto_rig();
    listed(&mut rig, &list);
    for (name, ..) in list {
        beside(&mut rig, name);
    }
    assert_eq!(places(&rig), "s | a b c / t");
    let a = 2;
    assert_eq!(attach_asked(&rig.requests_on(a)).as_deref(), Some("a"));
    rig.requests();
    // Two gone, and the shell has come to show an agent.
    listed(&mut rig, &[list[0], ("t", 4, Some(1), CLAUDE)]);
    assert_eq!(places(&rig), "s | a t");
    assert_eq!(sizes(&mut rig, a), [rig.view.grid_of(rig.view.pane_showing("a").unwrap())]);
}

#[test]
fn arranging_is_done_in_a_window_grown_narrow_when_the_panes_fit_it_arranged() {
    let mut rig = auto_rig();
    rig.view.set_size((2400, 300));
    listed(&mut rig, &TWO);
    beside(&mut rig, "a");
    beside(&mut rig, "b");
    let columns = |rig: &Rig| matches!(rig.view.panes.tree.root(), panes::Node::Split { children, .. } if children.len() == 3);
    assert!(columns(&rig), "two columns");
    // Room for one column of the least size and not for three, whatever the font's cells.
    let cell = rig.view.shared.fonts.cell_width as f64 / rig.view.shared.scale;
    let narrow = ((50.0 * cell).round() as u32, 400);
    for how in 0..3 {
        let before = rig.view.panes.tree.clone();
        rig.view.set_size(narrow);
        assert!(rig.view.narrow());
        rig.requests();
        match how {
            0 => drop(rig.view.perform(bindings::Action::ArrangePanes)),
            1 => drop(rig.view.perform(bindings::Action::RetilePanes)),
            _ => {
                let first = rig.view.panes.tree.panes()[0];
                told(&mut rig, first, Notice::Arrange { ticket: Ticket(5) });
                assert!(matches!(rig.requests_on(1).last(), Some(Request::Layout { ticket: Ticket(5), result: Ok(_) })));
            }
        }
        assert!(!columns(&rig) && !rig.view.narrow(), "one column: {how}");
        rig.view.panes.tree = before;
    }
    // Not where they do not fit whatever the columns.
    rig.view.set_size((120, 400));
    let before = rig.view.panes.tree.root().clone();
    rig.view.shared.told = None;
    rig.view.perform(bindings::Action::ArrangePanes);
    assert_eq!(rig.view.shared.told.as_ref().map(|t| t.words.as_str()), Some(lang::t().narrow));
    assert_eq!(rig.view.panes.tree.root(), &before);
}

#[test]
fn a_layout_in_auto_restored_to_be_laid_out_again_is_arranged() {
    let words = "restore auto row 3 333 pane log 333 pane s 334 pane a retile";
    let words: Vec<&str> = words.split(' ').collect();
    let mut rig = Rig::new(Start::from_words(&words).expect("read"));
    rig.view.set_size((2400, 1200));
    listed(&mut rig, &TWO);
    assert_eq!(places(&rig), "s | a / log");
}

/// `two_agents` with a third, `c`, and `web` in the list too.
const MORE: [Listed; 5] = [TWO[0], TWO[1], LOG, ("c", 7, Some(1), CLAUDE), ("web", 8, Some(1), None)];

#[test]
fn a_pane_switched_again_before_the_first_is_answered_is_what_the_last_session_is() {
    let refused = || Notice::Error("no session".into());
    let shown = |name: &str| Notice::Attached { name: name.into() };
    for first in [shown("c"), refused()] {
        let (mut rig, b) = two_agents();
        listed(&mut rig, &MORE);
        told(&mut rig, b, Notice::Screen(screen(&["$ "], Modes::default())));
        rig.view.focus_pane(b);
        rig.view.show_here("c".into());
        rig.view.show_here("log".into());
        told(&mut rig, b, first);
        listed(&mut rig, &MORE);
        told(&mut rig, b, shown("log"));
        beside(&mut rig, "web");
        assert_eq!(places(&rig), "s | a / log web");
    }
}

#[test]
fn a_switch_the_daemon_gone_did_not_answer_leaves_the_pane_to_what_the_list_says() {
    let (mut rig, _) = two_agents();
    listed(&mut rig, &MORE);
    let log = beside(&mut rig, "log");
    rig.view.focus_pane(log);
    rig.view.show_here("c".into());
    rig.view.show_here("web".into());
    rig.view.reconnect();
    told(&mut rig, log, Notice::Attached { name: "log".into() });
    listed(&mut rig, &MORE);
    assert_eq!(places(&rig), "s | a b / log");
    listed(&mut rig, &[MORE[0], MORE[1], ("log", 9, Some(1), CLAUDE), MORE[3], MORE[4]]);
    assert_eq!(places(&rig), "s | a b log");
}

#[test]
fn with_no_master_closing_a_pane_leaves_the_first_the_main_one_wherever_the_keys_are() {
    use proto::layout::{Place, Side};
    for keys in ["a", "s", "log"] {
        let mut rig = auto_rig();
        listed(&mut rig, &[("a", 2, None, CLAUDE), ("b", 3, None, CLAUDE), ("log", 9, None, None)]);
        beside(&mut rig, "a");
        let b = beside(&mut rig, "b");
        let first = rig.view.panes.tree.panes()[0];
        rig.view.show_beside(first, "log".into(), false, Ticket(1), Some(Place { side: Side::Above, size: None }));
        assert_eq!(rig.view.panes.tree.master(), None);
        rig.view.focus_pane(rig.view.pane_showing(keys).unwrap());
        rig.view.close_pane(b, None);
        assert_eq!(places(&rig), "log | a / s", "the keys in {keys}");
    }
}

#[test]
fn the_keys_pass_over_the_panes_that_close_together() {
    let (mut rig, b) = two_agents();
    listed(&mut rig, &MORE);
    let a = rig.view.pane_showing("a").unwrap();
    let c = beside(&mut rig, "c");
    for id in [a, b, c] {
        rig.view.focus_pane(id);
    }
    rig.view.focus(true);
    rig.requests();
    rig.view.close_panes(&[c, b], None);
    assert_eq!(rig.view.panes.focus, a);
    assert!(!rig.requests_on(3).contains(&Request::Focus(true)), "b, which closes too, is not given them");
}
