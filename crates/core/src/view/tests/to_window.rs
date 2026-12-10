//! Sessions sent to a new window: those marked in the sidebar opened or moved there, and the
//! focused pane's with `pane-to-window`.

use super::*;

/// Session `s` (id 1) beside the list, `b` (2) and `c` (3) under it, and `x` (4) alone; `ended`
/// those of them whose program ended.
fn tree_list(ended: &[&str]) -> Vec<proto::SessionInfo> {
    let s = |name: &str, id: u64, parent: Option<u64>| proto::SessionInfo {
        id: SessionId(id),
        parent: parent.map(SessionId),
        attached: u32::from(name == "s"),
        ended: ended.contains(&name).then_some(Exit { code: Some(0) }),
        ..info(name)
    };
    vec![s("s", 1, None), s("b", 2, Some(1)), s("c", 3, Some(1)), s("x", 4, None)]
}

/// The first split's hint taken as shown.
fn tree() -> Rig {
    let mut rig = panes_in(Rig::sided(Start::New(None)), false);
    rig.window(Notice::Sessions(tree_list(&[])));
    rig.requests();
    rig.view.effects();
    rig
}

/// Session `name`, of `s`'s tree, opened beside the panes, as going to it does.
fn opened(rig: &mut Rig, name: &str) -> PaneId {
    rig.view.choose(picker::Choice::Attach(name.into()));
    rig.notice(Notice::Attached { name: name.into() });
    rig.requests();
    rig.view.effects();
    rig.view.pane_showing(name).expect("a pane")
}

/// The surface point of the middle of a session's first row in the list.
fn row_of(rig: &Rig, name: &str) -> (f64, f64) {
    let side = rig.view.sidebar.list.side_screen(rig.view.side_shown() as u16, rig.view.full_grid().rows, false).text();
    let row = side.iter().position(|l| l.contains(&format!(" {name} "))).unwrap_or_else(|| panic!("{name} in {side:#?}")) as f64;
    let (cw, ch) = (rig.view.shared.fonts.cell_width as f64 / 2.0, rig.view.shared.fonts.cell_height as f64 / 2.0);
    let (ox, oy) = rig.view.side_origin();
    (ox as f64 / 2.0 + 6.5 * cw, oy as f64 / 2.0 + (row + 0.5) * ch)
}

/// Session `name` marked beside those marked, as Ctrl (on macOS Cmd) and a press mark it.
fn mark(rig: &mut Rig, name: &str) {
    let at = row_of(rig, name);
    rig.hold(if cfg!(target_os = "macos") { Modifiers { logo: true, ..Default::default() } } else { Modifiers { ctrl: true, ..Default::default() } });
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    rig.pointer(at, Pointer::Release(Some(mouse::Button::Left)));
    rig.hold(Modifiers::default());
}

fn menu_on(rig: &mut Rig, name: &str) -> Vec<context_menu::Item> {
    rig.pointer(row_of(rig, name), Pointer::Press(Some(mouse::Button::Right)));
    rig.view.pointer.menu.as_ref().expect("the menu").items.iter().map(|(item, _)| item.clone()).collect()
}

fn windows_opened(rig: &mut Rig) -> Vec<Vec<String>> {
    rig.view.effects().into_iter().filter_map(|e| if let Effect::NewWindow { args, .. } = e { Some(args) } else { None }).collect()
}

fn words(line: &str) -> Vec<String> {
    line.split(' ').map(str::to_owned).collect()
}

#[test]
fn the_marked_open_in_one_new_window_in_even_in_the_lists_order() {
    let mut rig = tree();
    mark(&mut rig, "c");
    mark(&mut rig, "b");
    assert_eq!(rig.view.sidebar.list.marked(), ["s", "c", "b"], "s shown, then as pressed");
    let in_order = vec!["s".to_owned(), "b".into(), "c".into()];
    let items = menu_on(&mut rig, "b");
    assert_eq!(
        items,
        [
            context_menu::Item::EndSessions(vec!["s".into(), "c".into(), "b".into()]),
            context_menu::Item::OpenMarked(in_order.clone()),
            context_menu::Item::MoveMarked(in_order.clone()),
        ]
    );
    rig.view.menu_do(Some(context_menu::Item::OpenMarked(in_order)));
    let line = words("restore even row 3 333 pane s 334 pane b 333 pane c retile");
    assert_eq!(windows_opened(&mut rig), [line], "s first and focused, side by side in this wide window, laid out again there");
    assert!(rig.view.sidebar.list.marked().is_empty(), "unmarked");
    assert_eq!(rig.view.panes.all.len(), 1, "this window as it was");
    let asked = rig.requests();
    assert!(!asked.iter().any(|r| matches!(r, Request::Detach | Request::Session(_, Act::SetParent(_)))), "nothing detached, no parent changed: {asked:?}");

    mark(&mut rig, "c");
    rig.hold(ctrl_shift());
    rig.key(&key('L'));
    rig.hold(Modifiers { shift: true, ..Default::default() });
    press_key(&mut rig, Keysym::Return);
    rig.hold(Modifiers::default());
    assert_eq!(
        windows_opened(&mut rig),
        [words("restore even row 2 500 pane b 500 pane c retile")],
        "list-open-window: the marked (b the anchor now), in one window"
    );
    assert!(rig.view.sidebar.list.marked().is_empty());
}

#[test]
fn the_marked_that_ended_are_left_out_and_with_none_running_there_is_no_window_to_open() {
    let mut rig = tree();
    mark(&mut rig, "b");
    mark(&mut rig, "c");
    mark(&mut rig, "s");
    assert_eq!(rig.view.sidebar.list.marked(), ["b", "c"]);
    rig.window(Notice::Sessions(tree_list(&["c"])));
    let items = menu_on(&mut rig, "b");
    assert_eq!(&items[1..], [context_menu::Item::OpenMarked(vec!["b".into()]), context_menu::Item::MoveMarked(vec!["b".into()])]);
    rig.view.menu_do(Some(items[1].clone()));
    assert_eq!(windows_opened(&mut rig), [words("attach b")], "one left: as its own menu opens it");

    rig.window(Notice::Sessions(tree_list(&[])));
    mark(&mut rig, "b");
    mark(&mut rig, "c");
    mark(&mut rig, "s");
    rig.window(Notice::Sessions(tree_list(&["b", "c"])));
    assert_eq!(menu_on(&mut rig, "b"), [context_menu::Item::EndSessions(vec!["b".into(), "c".into()])]);
}

#[test]
fn moving_closes_their_panes_here_and_keeps_their_parents() {
    let mut rig = tree();
    let b = opened(&mut rig, "b");
    let c = opened(&mut rig, "c");
    let c_conn = rig.daemon.borrow().len() - 1;
    rig.view.menu_do(Some(context_menu::Item::MoveMarked(vec!["c".into(), "x".into()])));
    assert_eq!(windows_opened(&mut rig), [words("restore even row 2 500 pane c 500 pane x retile")]);
    assert!(!rig.view.panes.all.contains_key(&c) && rig.view.panes.all.contains_key(&b), "c's pane closed, b's kept");
    assert!(rig.requests_on(c_conn).contains(&Request::Detach));
    assert_eq!(parents(&rig.requests()), [], "c stays under s");
    assert!(rig.view.shared.told.is_none(), "no hint how to end it");
    assert!(!rig.view.exited());

    rig.view.menu_do(Some(context_menu::Item::MoveMarked(vec!["s".into(), "b".into()])));
    assert_eq!(windows_opened(&mut rig), [words("restore even row 2 500 pane s 500 pane b retile")]);
    assert!(rig.view.exited(), "all its panes moved: the window goes");
    let asked = rig.requests();
    assert_eq!(parents(&asked), []);
    assert!(kept(&asked).is_empty(), "no layout handed to the daemon");
}

#[test]
fn pane_to_window_keeps_the_sessions_parent() {
    let mut rig = tree();
    opened(&mut rig, "b");
    rig.view.perform(bindings::Action::PaneToWindow);
    assert_eq!(windows_opened(&mut rig), [words("attach b")]);
    assert_eq!(rig.view.panes.all.len(), 1);
    assert_eq!(parents(&rig.requests()), [], "b stays under s");
    assert_eq!(rig.view.sidebar.list.parent_name("b").as_deref(), Some("s"));
}
