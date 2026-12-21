//! Panes: splitting, the keys between them, closing, sessions shown beside, how each is drawn.

use super::*;

#[test]
fn each_pane_is_drawn_in_its_own_rectangle_through_its_own_zoom() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["left"], Modes::default());
    let other = rig.beside("t", &["right"]);
    rig.view.panes.all.get_mut(&other).unwrap().magnified = 2.0;
    let a = rig.view.arrangement();
    let (one, two) = (*a.tile(rig.view.panes.focus), *a.tile(other));
    let frame = rig.view.frame(&mut scene::Atlas::default(), &mut Nowhere);
    let ids: Vec<u32> = frame.panes.iter().map(|p| p.id).collect();
    assert_eq!(ids, [rig.view.panes.focus.0, other.0], "in front order");
    let clip = |r: Rect| (r.x.floor() as i32, r.y.floor() as i32, (r.right().ceil() - r.x.floor()) as i32, (r.bottom().ceil() - r.y.floor()) as i32);
    assert_eq!(frame.panes[0].clip, clip(one.text));
    assert_eq!(frame.panes[1].clip, clip(two.text));
    assert!(frame.panes[0].clip.0 + frame.panes[0].clip.2 <= frame.panes[1].clip.0, "side by side");
    assert_eq!((frame.panes[0].view, frame.panes[0].smooth), ((1.0, 0.0, 0.0), false));
    let body = two.body;
    assert_eq!((frame.panes[1].view, frame.panes[1].smooth), ((2.0, -body.x, -body.y), true), "zoomed about its own body's corner");
    rig.view.panes.all.get_mut(&other).unwrap().sharp = true;
    let frame = rig.view.frame(&mut scene::Atlas::default(), &mut Nowhere);
    assert_eq!((frame.panes[0].view, frame.panes[1].view, frame.panes[1].smooth), ((1.0, 0.0, 0.0), (1.0, 0.0, 0.0), false), "its cells drawn bigger");
}

/// A window of `left` and `build` (waiting, alerted), the first with the keys.
fn headed() -> (Rig, PaneId) {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["left"], Modes::default());
    let other = rig.beside("build", &["right"]);
    let mut list = crate::tree::tests::listed(&["s", "build"]);
    list[1].status = Some(proto::Status { state: proto::Activity::Waiting, note: "asks".into(), since_ms: 0 });
    rig.window(Notice::Sessions(list));
    rig.view.panes.all.get_mut(&other).unwrap().alerted = true;
    (rig, other)
}

#[test]
fn with_one_pane_there_is_no_header() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["left"], Modes::default());
    assert!(rig.view.chrome(&rig.view.arrangement()).is_empty(), "one pane: as it was");
}

#[test]
fn the_focused_header_identifies_the_session_it_monitors() {
    let (mut rig, _) = headed();
    let mut list = crate::tree::tests::listed(&["s", "build", "job<s"]);
    list[0].status = Some(proto::Status { state: proto::Activity::Done, note: "finished".into(), since_ms: 0 });
    list[2].program = Some("make".into());
    rig.window(Notice::Sessions(list));
    let chrome = rig.view.chrome(&rig.view.arrangement());
    let texts: Vec<_> = chrome.iter().map(|l| l.text.as_str()).filter(|s| !s.is_empty()).collect();
    assert!(texts.starts_with(&["◉", "s", "← job"]), "{texts:?}");
}

#[test]
fn with_two_panes_each_has_a_header_with_its_name_marks_and_close_button() {
    let (rig, other) = headed();
    let a = rig.view.arrangement();
    let two = *a.tile(other);
    let chrome = rig.view.chrome(&a);
    let texts: Vec<&str> = chrome.iter().map(|l| l.text.as_str()).filter(|t| !t.is_empty()).collect();
    assert_eq!(texts, ["s", crate::boxes::CLOSE.encode_utf8(&mut [0; 4]), "!", "?", "build", "asks", crate::boxes::CLOSE.encode_utf8(&mut [0; 4])]);
    let name = chrome.iter().find(|l| l.text == "build").unwrap();
    assert_eq!((name.rect.x, name.rect.y), (two.text.x + 2.0 * rig.view.shared.fonts.cell_width, two.rect.y), "after its mark, from where its cells begin");
    let close = chrome.iter().rfind(|l| l.text.starts_with(crate::boxes::CLOSE)).unwrap();
    assert_eq!(close.rect, Rect::new(two.rect.right() - two.header.unwrap().h, two.rect.y, two.header.unwrap().h, two.header.unwrap().h), "at its right end");
}

#[test]
fn the_header_of_the_pane_with_the_keys_is_the_strong_one() {
    let (rig, other) = headed();
    let a = rig.view.arrangement();
    let (one, two) = (*a.tile(rig.view.panes.focus), *a.tile(other));
    let chrome = rig.view.chrome(&a);
    let header = |tile: &panes::Tile| chrome.iter().find(|l| l.rect == tile.header.unwrap()).expect("its header's ground");
    let p = &rig.view.shared.palette;
    assert_eq!((header(&one).bg, header(&two).bg), (p.mix(0.16), p.mix(0.06)), "strong where the keys are");
}

#[test]
fn only_the_pane_without_the_keys_is_dimmed_below_its_header_and_not_the_border_on_it() {
    let (rig, other) = headed();
    let a = rig.view.arrangement();
    let two = *a.tile(other);
    let chrome = rig.view.chrome(&a);
    let p = &rig.view.shared.palette;
    let border = a.tiles.borders[0].line;
    assert!(chrome.iter().any(|l| l.rect == border && l.alpha == 1.0), "the border between them");
    let dim = rig.view.shared.config.dim;
    let dimmed: Vec<_> = chrome.iter().filter(|l| l.bg == p.background && l.alpha == dim).map(|l| l.rect).collect();
    assert_eq!(dimmed, [two.body], "only the pane without the keys, below its header");
    let at = |f: &dyn Fn(&Label) -> bool| chrome.iter().position(f).unwrap();
    assert!(at(&|l| l.rect == border) > at(&|l| l.alpha == dim), "the border is not dimmed with the pane it lies on");
}

#[test]
fn with_the_dim_at_zero_no_pane_is_dimmed() {
    let (mut rig, other) = headed();
    let a = rig.view.arrangement();
    let two = *a.tile(other);
    rig.view.shared.config.dim = 0.0;
    let chrome = rig.view.chrome(&a);
    assert!(!chrome.iter().any(|l| l.rect == two.body), "panes.dim = 0: none dimmed");
}

#[test]
fn a_pane_without_the_keys_draws_its_cursor_as_an_empty_box() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["a"], Modes::default());
    rig.view.focused = true;
    let other = rig.beside("t", &["a"]);
    let frame = rig.view.frame(&mut scene::Atlas::default(), &mut Nowhere);
    let cursor = rig.view.shared.palette.cursor;
    let filled = |vertices: &[f32]| vertices.chunks(6 * scene::FLOATS).filter(|q| q[4..7] == cursor).count();
    assert_eq!(filled(&frame.panes[0].vertices), 1, "a block where the keys go");
    assert_eq!(filled(&frame.panes[1].vertices), 4, "four sides of a box in pane {other:?}");
}

/// A window split by the key once, the folder answered: the first pane.
fn split_once() -> (Rig, PaneId) {
    let mut rig = panes_rig(true);
    let first = rig.view.panes.focus;
    rig.hold(ctrl_shift());
    rig.key(&key('D'));
    rig.notice(Notice::Cwd(Some(std::env::temp_dir())));
    (rig, first)
}

#[test]
fn a_split_asks_for_the_focused_ones_folder_and_opens_nothing_before_it_comes() {
    let mut rig = panes_rig(true);
    rig.hold(ctrl_shift());
    rig.key(&key('D'));
    assert_eq!(rig.requests_on(1), [Request::Cwd]);
    assert_eq!(rig.view.panes.all.len(), 1, "not before the folder comes");
}

#[test]
fn a_split_starts_a_new_session_in_that_folder_on_a_connection_of_its_own() {
    let (mut rig, first) = split_once();
    assert_eq!(rig.daemon.borrow().len(), 3, "a connection for the new pane");
    let new = rig.view.panes.focus;
    assert_ne!(new, first, "the new pane has the keys");
    assert_eq!(rig.view.panes.tree.panes(), [first, new]);
    let size = rig.view.grid_of(new);
    let asked = rig.requests_on(2);
    assert_eq!(asked.first(), Some(&Request::New { name: None, size, cwd: Some(std::env::temp_dir()), command: Vec::new() }), "{asked:?}");
}

#[test]
fn a_split_makes_room_in_the_first_pane() {
    let (mut rig, first) = split_once();
    assert!(rig.requests_on(1).contains(&Request::Resize(rig.view.grid_of(first))), "the first pane made room");
}

#[test]
fn the_first_split_says_which_keys_are_the_panes_now() {
    let (rig, _) = split_once();
    let told = rig.view.shared.told.as_ref().map(|t| t.words.clone()).expect("the hint");
    let left = rig.view.shared.config.keys.short_of(bindings::Action::FocusLeft).unwrap();
    assert!(told.contains(&left[..left.len() - "←".len()]), "{told:?}");
    for action in [bindings::Action::PromotePane, bindings::Action::NextPane, bindings::Action::ResizePanes, bindings::Action::ZoomPane] {
        let key = rig.view.shared.config.keys.short_of(action).unwrap();
        assert!(told.contains(key.chars().last().unwrap()), "{action:?} in {told:?}");
    }
}

#[test]
fn the_hint_of_the_panes_keys_is_said_once() {
    let (mut rig, _) = split_once();
    rig.view.shared.told = None;
    rig.notice(Notice::Attached { name: "t".into() });
    split_by_key(&mut rig, "u");
    assert_eq!(rig.view.panes.all.len(), 3);
    assert!(rig.view.shared.told.is_none(), "not again");
}

#[test]
fn the_hint_of_the_panes_keys_is_not_said_in_another_window() {
    let (rig, _) = split_once();
    let mut again = Rig::new(Start::New(None));
    again.view.state_file = rig.view.state_file.clone();
    again.attached(&["$ "], Modes::default());
    split_by_key(&mut again, "t");
    assert!(again.view.shared.told.is_none(), "nor in another window: the state file has it");
}

#[test]
fn split_left_and_split_up_put_the_new_pane_on_that_side_whatever_the_mode() {
    for mode in [panes::Mode::MasterStack, panes::Mode::Bsp] {
        let mut config = alone();
        config.layout = mode;
        let mut rig = panes_in(Rig::with(Start::New(None), config), false);
        rig.view.set_size((2000, 1200));
        let first = rig.view.panes.focus;
        let split = |rig: &mut Rig, action, name: &str| {
            rig.view.perform(action);
            rig.notice(Notice::Cwd(Some(std::env::temp_dir())));
            rig.notice(Notice::Attached { name: name.into() });
            rig.view.panes.focus
        };
        let left = split(&mut rig, bindings::Action::SplitLeft, "t");
        assert_eq!(rig.view.panes.tree.panes(), [left, first], "{mode:?}");
        let a = rig.view.arranged();
        let (l, f) = (a.tile(left).unwrap().rect, a.tile(first).unwrap().rect);
        assert!(l.x < f.x && l.y == f.y && (l.w - f.w).abs() <= rig.view.shared.fonts.cell_width * 2.0, "{mode:?}: halved, at the left: {l:?} {f:?}");
        let up = split(&mut rig, bindings::Action::SplitUp, "u");
        assert_eq!(rig.view.panes.tree.panes(), [up, left, first], "{mode:?}");
        let a = rig.view.arranged();
        let (u, l) = (a.tile(up).unwrap().rect, a.tile(left).unwrap().rect);
        assert!(u.y < l.y && u.x == l.x && u.w == l.w, "{mode:?}: above the pane split: {u:?} {l:?}");
    }
}

#[test]
fn a_split_without_room_says_so_and_opens_nothing() {
    let mut rig = panes_rig(false);
    rig.view.set_size((120, 400));
    rig.requests();
    rig.hold(ctrl_shift());
    rig.key(&key('D'));
    assert_eq!(rig.requests(), [], "no folder asked");
    assert_eq!(rig.view.panes.all.len(), 1);
    assert_eq!(rig.view.shared.told.as_ref().map(|t| t.words.as_str()), Some(lang::t().no_room));
    assert_eq!(rig.view.window_line(), Some(Line::Told));
}

#[test]
fn the_panes_keys_are_the_terminals_only_in_a_split_window() {
    let mut rig = panes_rig(false);
    assert!(!rig.view.takes_key(Keysym::Left, &ctrl_shift()), "one pane: the program's");
    rig.hold(ctrl_shift());
    press_key(&mut rig, Keysym::Left);
    assert!(!rig.inputs().is_empty(), "typed to the program");
    rig.hold(Modifiers::default());
    let first = rig.view.panes.focus;
    split_by_key(&mut rig, "t");
    let second = rig.view.panes.focus;
    rig.requests();
    assert!(rig.view.takes_key(Keysym::Left, &ctrl_shift()));
    rig.hold(ctrl_shift());
    press_key(&mut rig, Keysym::Left);
    assert_eq!(rig.view.panes.focus, first);
    press_key(&mut rig, Keysym::Right);
    assert_eq!(rig.view.panes.focus, second);
    press_key(&mut rig, Keysym::bracketright);
    assert_eq!(rig.view.panes.focus, first, "the next in front order, round");
    assert!(rig.inputs().is_empty(), "nothing typed");
}

#[test]
fn only_the_focused_panes_session_hears_the_window_has_the_keys() {
    let mut rig = panes_rig(false);
    let first = rig.view.panes.focus;
    let other = rig.beside("t", &["$ "]);
    rig.view.focus(true);
    assert_eq!(rig.requests_on(1), [Request::Focus(true)]);
    assert_eq!(rig.requests_on(2), []);
    rig.view.focus_pane(other);
    assert_eq!((rig.requests_on(1), rig.requests_on(2)), (vec![Request::Focus(false)], vec![Request::Focus(true)]));
    rig.view.focus(false);
    assert_eq!((rig.requests_on(1), rig.requests_on(2)), (vec![], vec![Request::Focus(false)]));
    rig.view.focus_pane(first);
    assert_eq!((rig.requests_on(1), rig.requests_on(2)), (vec![], vec![]), "the window does not have them");
}

#[test]
fn a_press_on_another_pane_gives_it_the_keys_and_its_program_hears_nothing() {
    let mut rig = panes_rig(false);
    let other = rig.beside("t", &["$ "]);
    let mouse = || Notice::Screen(screen(&["$ "], Modes { mouse: true, sgr_mouse: true, ..Modes::default() }));
    rig.notice(mouse());
    let conn = rig.view.panes.all[&other].conn.id();
    rig.view.notice(conn, mouse());
    rig.requests();
    let tile = *rig.view.arrangement().tile(other);
    let at = middle(&rig, tile.body);
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    assert_eq!(rig.view.panes.focus, other);
    rig.pointer((at.0 + 30.0, at.1), Pointer::Motion);
    rig.pointer((at.0 + 30.0, at.1), Pointer::Release(Some(mouse::Button::Left)));
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new(), "neither program hears the press, its drag or its release");
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    assert!(rig.requests_on(2).iter().any(|r| matches!(r, Request::Input(_))), "the next press is its program's");
}

#[test]
fn closing_a_pane_leaves_its_session_and_says_how_to_end_it() {
    let mut rig = panes_rig(false);
    let first = rig.view.panes.focus;
    let opened = split_by_key(&mut rig, "t");
    rig.requests();
    rig.hold(ctrl_shift());
    rig.key(&key('W'));
    assert_eq!(rig.requests_on(opened), [Request::Detach]);
    assert!(closed(&rig, opened), "its connection closed after");
    assert!(!rig.view.exited());
    assert_eq!((rig.view.panes.focus, rig.view.panes.tree.panes()), (first, vec![first]));
    assert!(rig.requests_on(1).contains(&Request::Resize(rig.view.grid_of(first))), "the room back");
    let told = rig.view.shared.told.as_ref().map(|t| t.words.clone()).unwrap();
    assert!(told.contains(&rig.view.shared.config.keys.short_of(bindings::Action::EndSession).unwrap()), "{told:?}");
    rig.key(&key('W'));
    assert!(rig.view.exited(), "the last pane closes the window");
}

#[test]
fn closing_the_master_promotes_the_first_of_the_stack() {
    let mut rig = stack_rig();
    let master = rig.view.panes.focus;
    split_by_key(&mut rig, "t");
    let second = rig.view.panes.focus;
    split_by_key(&mut rig, "u");
    let third = rig.view.panes.focus;
    assert_eq!(rig.view.panes.tree.master(), Some(master));
    rig.view.close_pane(master, None);
    assert_eq!(rig.view.panes.tree.master(), Some(second));
    assert_eq!(rig.view.panes.focus, third, "the focused one keeps the keys");
}

#[test]
fn choosing_a_session_another_pane_shows_only_moves_the_keys_there() {
    let mut rig = panes_rig(false);
    let other = rig.beside("t", &["$ "]);
    rig.window(Notice::Sessions(vec![
        proto::SessionInfo { attached: 1, ..info("s") },
        proto::SessionInfo { attached: 1, id: SessionId(1), ..info("t") },
        proto::SessionInfo { id: SessionId(2), ..info("u") },
    ]));
    rig.requests();
    assert_eq!(rig.view.sidebar.list.shown, ["t"]);
    rig.view.choose(picker::Choice::Attach("t".into()));
    assert_eq!(rig.view.panes.focus, other);
    assert_eq!(attach_asked(&rig.requests()), None);
    assert_eq!(rig.view.sidebar.list.shown, ["s"]);
    // The next session skips the ones shown.
    rig.view.step_session(1);
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("u"));
}

#[test]
fn a_session_opened_beside_gets_a_pane_of_its_own() {
    let mut rig = panes_rig(false);
    let first = rig.view.panes.focus;
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info("s") }, proto::SessionInfo { id: SessionId(1), ..info("t") }]));
    rig.requests();
    rig.view.choose(picker::Choice::Beside("t".into()));
    let new = rig.view.panes.focus;
    assert_ne!(new, first);
    assert_eq!(rig.requests_on(2).first(), Some(&Request::Attach { name: "t".into(), size: rig.view.grid_of(new) }));
    rig.view.choose(picker::Choice::Beside("s".into()));
    assert_eq!((rig.view.panes.focus, rig.view.panes.all.len()), (first, 2), "shown already: the keys go there");
}

#[test]
fn a_session_opened_beside_joins_the_group_shown_and_leaves_it_when_its_pane_closes() {
    let mut rig = panes_rig(false);
    rig.window(Notice::Sessions(vec![
        proto::SessionInfo { attached: 1, ..info("s") },
        proto::SessionInfo { id: SessionId(1), ..info("t") },
        proto::SessionInfo { id: SessionId(2), ..info("u") },
    ]));
    rig.requests();
    rig.view.choose(picker::Choice::Beside("t".into()));
    assert_eq!(parents(&rig.requests()), [(1, Some(0))], "under the focused pane's session");
    rig.view.choose(picker::Choice::Beside("u".into()));
    assert_eq!(parents(&rig.requests()), [(2, Some(0))], "from t's pane: under s, the top of the group shown here");
    assert_eq!(rig.view.sidebar.list.running(), ["s", "t", "u"]);
    rig.view.choose(picker::Choice::Beside("s".into()));
    assert_eq!(parents(&rig.requests()), [], "shown already: only the keys move");

    let (t, u) = (rig.view.pane_showing("t").unwrap(), rig.view.pane_showing("u").unwrap());
    rig.view.close_said(u);
    assert_eq!(parents(&rig.requests()), [(2, None)], "u's pane closed: out of s's group");
    rig.view.close_pane(t, None);
    assert_eq!(parents(&rig.requests()), [], "a pane closed by no doing of the user's leaves the list");
    assert_eq!(rig.view.sidebar.list.parent_name("t").as_deref(), Some("s"));
}

#[test]
fn a_session_in_a_split_window_is_taken_out_from_its_menu() {
    let mut rig = panes_rig(false);
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info("s") }, proto::SessionInfo { id: SessionId(1), ..info("t") }]));
    rig.view.choose(picker::Choice::Beside("t".into()));
    rig.requests();
    rig.view.menu_do(Some(context_menu::Item::TakeOut("t".into())));
    assert_eq!(parents(&rig.requests()), [(1, None)]);
    assert_eq!(rig.view.panes.all.len(), 1);
    rig.view.menu_do(Some(context_menu::Item::Fold("s".into(), true)));
    assert!(rig.requests().is_empty(), "no group to fold");
}

/// Session `name` asked for beside pane `from`'s session, on that pane's connection.
fn asked_beside(rig: &mut Rig, from: PaneId, name: &str, focus: bool, ticket: u64) {
    asked_at(rig, from, name, focus, ticket, None);
}

/// Session `name` asked for beside pane `from`'s session at `place`.
fn asked_at(rig: &mut Rig, from: PaneId, name: &str, focus: bool, ticket: u64, place: Option<proto::layout::Place>) {
    let ticket = Ticket(ticket);
    let conn = rig.view.panes.all[&from].conn.id();
    rig.view.notice(conn, Notice::ShowBeside { name: name.into(), focus, ticket, place });
}

#[test]
fn the_windows_panes_asked_for_are_told_on_the_pane_asked_through() {
    use proto::layout::{Dir, PaneNode, WindowLayout};
    let mut rig = stack_rig();
    let first = rig.view.panes.focus;
    let two = split_by_key(&mut rig, "t");
    let second = rig.view.panes.focus;
    rig.requests();
    let conn = rig.view.panes.all[&second].conn.id();
    rig.view.notice(conn, Notice::TellLayout { ticket: Ticket(3) });
    let pane = |id: PaneId, session: &str| {
        let size = rig.view.grid_of(id);
        PaneNode::Pane { session: session.into(), cols: size.cols, rows: size.rows, focused: id == second }
    };
    let root = PaneNode::Split { dir: Dir::Row, children: vec![(667, pane(first, "s")), (333, pane(second, "t"))] };
    let layout = WindowLayout { mode: panes::Mode::MasterStack, root };
    assert_eq!(rig.requests_on(two), [Request::Layout { ticket: Ticket(3), result: Ok(layout) }]);
    assert!(rig.requests_on(1).is_empty(), "answered on the pane asked through alone");
}

/// A window of two panes in `mode`, the first with the keys: the panes.
fn two_in(mode: panes::Mode) -> (Rig, PaneId, PaneId) {
    let mut config = alone();
    config.layout = mode;
    let mut rig = panes_in(Rig::with(Start::New(None), config), false);
    rig.view.set_size((2000, 1200));
    let first = rig.view.panes.focus;
    split_by_key(&mut rig, "t");
    let second = rig.view.panes.focus;
    rig.view.focus_pane(first);
    rig.requests();
    (rig, first, second)
}

fn place(side: proto::layout::Side, size: Option<proto::layout::Share>) -> Option<proto::layout::Place> {
    Some(proto::layout::Place { side, size })
}

#[test]
fn a_session_asked_for_at_the_masters_right_halves_the_master_as_asked_whatever_the_mode() {
    use proto::layout::{Share, Side};
    for mode in [panes::Mode::MasterStack, panes::Mode::Bsp] {
        let (mut rig, first, second) = two_in(mode);
        asked_at(&mut rig, first, "w", false, 1, place(Side::Right, Some(Share::Percent(30))));
        assert_eq!(rig.requests_on(1).last(), Some(&Request::Shown { ticket: Ticket(1), result: Ok(()) }), "{mode:?}");
        let w = rig.view.pane_showing("w").unwrap();
        assert_eq!(rig.view.panes.tree.panes(), [first, w, second], "{mode:?}");
        assert_eq!(rig.view.panes.focus, first, "{mode:?}: the keys stay");
        let a = rig.view.arranged();
        let (one, new) = (a.tile(first).unwrap().rect.w, a.tile(w).unwrap().rect.w);
        assert!((new / (one + new) - 0.3).abs() < 0.02, "{mode:?}: {new} of {}", one + new);
    }
}

#[test]
fn a_session_asked_for_above_has_so_many_rows_and_to_the_left_half_whatever_the_mode() {
    use proto::layout::{Share, Side};
    for mode in [panes::Mode::MasterStack, panes::Mode::Bsp] {
        let (mut rig, first, second) = two_in(mode);
        asked_at(&mut rig, first, "x", false, 2, place(Side::Above, Some(Share::Cells(6))));
        let x = rig.view.pane_showing("x").unwrap();
        assert_eq!(rig.view.grid_of(x).rows, 6, "{mode:?}");
        asked_at(&mut rig, second, "y", false, 3, place(Side::Left, None));
        let y = rig.view.pane_showing("y").unwrap();
        assert_eq!(rig.view.panes.tree.panes(), [x, first, y, second], "{mode:?}");
    }
}

#[test]
fn a_session_asked_for_at_a_side_with_no_room_is_not_opened_and_nowhere_else_either() {
    use proto::layout::{Share, Side};
    for mode in [panes::Mode::MasterStack, panes::Mode::Bsp] {
        let (mut rig, first, _) = two_in(mode);
        let panes = rig.view.panes.tree.panes();
        asked_at(&mut rig, first, "z", false, 4, place(Side::Below, Some(Share::Cells(500))));
        let refused = rig.requests_on(1);
        assert!(matches!(refused.last(), Some(Request::Shown { ticket: Ticket(4), result: Err(_) })), "{mode:?}: {refused:?}");
        assert_eq!(rig.view.panes.tree.panes(), panes, "{mode:?}");
    }
}

/// Two panes in master stack, the second with the keys and zoomed: the panes and the second's connection.
fn zoomed_two() -> (Rig, PaneId, PaneId, usize) {
    let mut rig = stack_rig();
    let first = rig.view.panes.focus;
    let two = split_by_key(&mut rig, "t");
    let second = rig.view.panes.focus;
    with(&mut rig, ctrl_shift(), Keysym::Return);
    assert!(rig.view.panes.zoomed);
    rig.drain();
    (rig, first, second, two)
}

#[test]
fn a_session_asked_for_beside_a_pane_goes_at_the_stacks_end_and_the_keys_stay() {
    let (mut rig, first, second, two) = zoomed_two();
    asked_beside(&mut rig, first, "w", false, 7);
    let new = *rig.view.panes.tree.panes().last().unwrap();
    assert_eq!(rig.view.panes.tree.panes(), [first, second, new], "at the stack's end");
    assert_eq!(rig.view.panes.focus, second, "the keys stay");
    assert!(!rig.view.panes.zoomed, "every pane shown");
    let opened = rig.daemon.borrow().len() - 1;
    assert_eq!(rig.requests_on(opened).first(), Some(&Request::Attach { name: "w".into(), size: rig.view.grid_of(new) }));
    assert!(!rig.requests_on(opened).iter().any(|r| matches!(r, Request::Focus(_))), "nor told it has them");
    assert_eq!(rig.requests_on(1), [Request::Shown { ticket: Ticket(7), result: Ok(()) }], "answered on the pane told");
    assert!(rig.requests_on(two).iter().all(|r| matches!(r, Request::Resize(_))), "{two}: only made room");
}

#[test]
fn a_session_shown_already_in_a_pane_the_zoomed_one_hides_shows_every_pane_again_and_leaves_the_keys() {
    let (mut rig, first, second, _) = zoomed_two();
    asked_beside(&mut rig, first, "w", false, 7);
    let new = *rig.view.panes.tree.panes().last().unwrap();
    rig.view.focus_pane(first);
    with(&mut rig, ctrl_shift(), Keysym::Return);
    assert!(rig.view.panes.zoomed);
    rig.requests();
    asked_beside(&mut rig, first, "t", false, 8);
    assert_eq!((rig.view.panes.focus, rig.view.panes.all.len(), rig.view.panes.zoomed), (first, 3, false));
    assert_eq!(shown(&rig), [first, second, new]);
    assert!(rig.requests_on(1).contains(&Request::Shown { ticket: Ticket(8), result: Ok(()) }));
}

#[test]
fn a_session_shown_already_asked_for_with_the_keys_takes_them_there() {
    let (mut rig, first, second, _) = zoomed_two();
    rig.view.focus_pane(first);
    asked_beside(&mut rig, first, "t", true, 9);
    assert_eq!((rig.view.panes.focus, rig.view.panes.all.len()), (second, 2), "shown already: the keys go there");
    assert!(rig.requests_on(1).contains(&Request::Shown { ticket: Ticket(9), result: Ok(()) }));
}

#[test]
fn a_session_asked_for_beside_in_a_window_with_no_room_is_refused_and_said_on_the_windows_line() {
    let (mut rig, first, ..) = zoomed_two();
    rig.view.set_size((120, 400));
    rig.requests();
    asked_beside(&mut rig, first, "x", false, 10);
    let refused = rig.requests_on(1);
    let [Request::Shown { ticket: Ticket(10), result: Err(why) }] = refused.as_slice() else { panic!("{refused:?}") };
    assert_eq!(rig.view.panes.all.len(), 2);
    assert_eq!(rig.view.shared.told.as_ref().map(|t| t.words.as_str()), Some(why.as_str()), "said on the window's line too");
}

#[test]
fn a_new_panes_session_refused_closes_that_pane_alone_and_says_why() {
    let mut rig = panes_rig(false);
    let first = rig.view.panes.focus;
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info("s") }]));
    rig.view.choose(picker::Choice::Beside("gone".into()));
    rig.notice(Notice::Error("no session gone".into()));
    assert!(!rig.view.exited());
    assert_eq!((rig.view.panes.focus, rig.view.panes.all.len()), (first, 1));
    assert_eq!(rig.view.shared.told.as_ref().map(|t| t.words.as_str()), Some("no session gone"));
}

#[test]
fn a_session_ended_elsewhere_closes_its_pane() {
    let mut rig = panes_rig(false);
    let first = rig.view.panes.focus;
    let other = rig.beside("t", &["$ "]);
    let all = vec![proto::SessionInfo { attached: 1, ..info("s") }, proto::SessionInfo { attached: 1, id: SessionId(1), ..info("t") }];
    rig.window(Notice::Sessions(all.clone()));
    rig.window(Notice::Sessions(all[..1].to_vec()));
    assert!(!rig.view.panes.all.contains_key(&other));
    assert_eq!(rig.view.panes.focus, first);
    // Renamed elsewhere: the same session, the pane stays.
    let other = rig.beside("t", &["$ "]);
    rig.window(Notice::Sessions(all.clone()));
    rig.window(Notice::Sessions(vec![all[0].clone(), proto::SessionInfo { name: "t2".into(), ..all[1].clone() }]));
    assert!(rig.view.panes.all.contains_key(&other));
}

/// Three sessions in panes in `mode`, one of them ended elsewhere, in each way it can come: that
/// pane alone goes and nothing is asked of the others.
fn ended_elsewhere(layout: &str, mode: panes::Mode, stack: panes::Stack) {
    for (gone, parented, told_first) in [(0, false, false), (1, false, true), (1, true, false), (2, true, true), (2, false, false)] {
        let mut config = alone();
        (config.layout, config.tiling.stack) = (mode, stack);
        let why = format!("{layout}, pane {gone} ended, under a parent: {parented}, told it ended first: {told_first}");
        let mut rig = panes_in(Rig::with(Start::New(None), config), false);
        let first = rig.view.panes.focus;
        let two = split_by_key(&mut rig, "t");
        let second = rig.view.panes.focus;
        let three = split_by_key(&mut rig, "u");
        let third = rig.view.panes.focus;
        let (panes, conns, names) = ([first, second, third], [1, two, three], ["s", "t", "u"]);
        rig.view.focus_pane(first);
        let parent = |i: usize| (parented && i > 0).then_some(SessionId(0));
        let all: Vec<proto::SessionInfo> =
            (0..3).map(|i| proto::SessionInfo { attached: 1, id: SessionId(i as u64), parent: parent(i), ..info(names[i]) }).collect();
        rig.window(Notice::Sessions(all.clone()));
        rig.drain();

        if told_first {
            let conn = rig.view.panes.all[&panes[gone]].conn.id();
            rig.view.notice(conn, Notice::Exited(proto::Exit { code: None }));
        }
        let left: Vec<proto::SessionInfo> =
            (all.iter().filter(|s| s.name != names[gone])).map(|s| proto::SessionInfo { parent: s.parent.filter(|_| gone != 0), ..s.clone() }).collect();
        rig.window(Notice::Sessions(left.clone()));
        rig.window(Notice::Sessions(left));

        let stay: Vec<usize> = (0..3).filter(|i| *i != gone).collect();
        assert_eq!(shown(&rig), [panes[stay[0]], panes[stay[1]]], "{why}");
        assert!(!rig.view.exited(), "{why}");
        assert_eq!(rig.requests_on(conns[gone]).last(), Some(&Request::Detach), "{why}");
        assert!(closed(&rig, conns[gone]), "{why}: its connection is closed");
        for i in stay {
            assert_eq!(rig.view.panes.all[&panes[i]].name, names[i], "{why}");
            assert!(
                rig.requests_on(conns[i]).iter().all(|r| matches!(r, Request::Resize(_) | Request::Focus(_))),
                "{why}: {} is only sized or given the keys",
                names[i]
            );
            assert!(!closed(&rig, conns[i]), "{why}: {} stays attached", names[i]);
        }
        assert!(!rig.requests_on(0).iter().any(|r| matches!(r, Request::Session(_, Act::SetParent(_) | Act::Kill))), "{why}: nothing is asked of the others");
    }
}

#[test]
fn a_session_ended_elsewhere_takes_its_pane_alone_with_the_stack_at_the_right() {
    ended_elsewhere("the stack at the right", panes::Mode::MasterStack, panes::Stack::Right);
}

#[test]
fn a_session_ended_elsewhere_takes_its_pane_alone_with_the_stack_below() {
    ended_elsewhere("the stack below", panes::Mode::MasterStack, panes::Stack::Below);
}

#[test]
fn a_session_ended_elsewhere_takes_its_pane_alone_in_bsp() {
    ended_elsewhere("bsp", panes::Mode::Bsp, panes::Stack::Right);
}

#[test]
fn a_session_ended_elsewhere_takes_its_pane_alone_in_even() {
    ended_elsewhere("even", panes::Mode::Even, panes::Stack::Right);
}

#[test]
fn a_session_ended_from_this_windows_list_takes_its_pane() {
    let mut rig = panes_rig(false);
    let first = rig.view.panes.focus;
    let other = rig.beside("t", &["$ "]);
    let s = proto::SessionInfo { attached: 1, ..info("s") };
    rig.window(Notice::Sessions(vec![s.clone(), proto::SessionInfo { attached: 1, id: SessionId(1), ..info("t") }]));
    rig.view.kill("t".into());
    assert!(rig.view.panes.all.contains_key(&other), "until the daemon has ended it");
    rig.window(Notice::Sessions(vec![s]));
    assert_eq!(shown(&rig), [first]);
}

#[test]
fn a_failed_program_in_a_split_window_closes_its_pane() {
    let mut rig = panes_rig(false);
    let other = rig.beside("t", &["$ "]);
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info("s") }, proto::SessionInfo { attached: 1, id: SessionId(1), ..info("t") }]));
    rig.view.focus_pane(other);
    rig.window(Notice::Sessions(vec![info("s"), proto::SessionInfo { ended: Some(Exit { code: Some(1) }), id: SessionId(1), ..info("t") }]));
    assert!(!rig.view.panes.all.contains_key(&other));
}

#[test]
fn a_notification_from_a_pane_without_the_keys_marks_it_while_the_window_is_looked_at() {
    let mut rig = panes_rig(false);
    let first = rig.view.panes.focus;
    let other = rig.beside("t", &["$ "]);
    rig.view.focus(true);
    let conn = rig.view.panes.all[&other].conn.id();
    rig.view.notice(conn, Notice::Bell);
    assert!(rig.view.panes.all[&other].alerted);
    assert!(!rig.view.effects().iter().any(|e| matches!(e, Effect::Notify { .. })), "no banner");
    assert_eq!(rig.view.sidebar.list.alerted, ["t"]);
    rig.view.focus_pane(other);
    assert!(!rig.view.panes.all[&other].alerted, "seen");
    rig.view.focus(false);
    let conn = rig.view.panes.all[&first].conn.id();
    rig.view.notice(conn, Notice::Bell);
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Notify { .. })), "a banner while the window is not looked at");
}
