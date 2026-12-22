//! The sessions beside the terminal: choosing, looking at, moving and ending them, the list's line.

use super::*;

#[test]
fn a_waiting_note_needs_a_timer_only_while_visible_and_animated() {
    let mut rig = beside_sidebar(&[]);
    rig.frame();
    assert_eq!(hold_asked(&mut rig), None, "idle");
    let status = Some(proto::Status { state: proto::Activity::Waiting, note: "Confirm changes".to_owned(), since_ms: 0 });
    rig.window(Notice::Sessions(vec![proto::SessionInfo { status, ..info("s") }]));
    rig.frame();
    let (ACTIVITY, hold) = hold_asked(&mut rig).expect("a visible waiting note") else { panic!("an activity timer") };

    rig.view.sidebar.expanded = false;
    rig.frame();
    rig.view.effects();
    rig.view.hold_elapsed(ACTIVITY, hold);
    assert!(rig.view.effects().is_empty(), "no redraw or replacement timer after hiding the list");

    rig.view.sidebar.expanded = true;
    rig.view.shared.config.ui_waiting_effect = proto::activity::TextEffect::Off;
    rig.frame();
    assert_eq!(hold_asked(&mut rig), None, "waiting disabled separately");
}

#[test]
fn the_list_takes_its_cells_and_a_press_on_a_session_shows_it_here() {
    let mut rig = Rig::sided(Start::New(None));
    rig.view.set_size((800, 400));
    let requests = rig.requests_on(1);
    let size = match requests.iter().find(|r| matches!(r, Request::New { .. })) {
        Some(Request::New { size, .. }) => *size,
        _ => panic!("{requests:?}"),
    };
    assert_eq!(size.cols, rig.view.grid_of(rig.view.panes.focus).cols);
    let room = rig.view.buffer_size().0 as f32 - rig.view.docked_width();
    assert_eq!(size.cols, (room / rig.view.shared.fonts.cell_width).floor() as u16, "all whole columns beside the list");
    rig.notice(Notice::Attached { name: "s".into() });
    rig.notice(Notice::Screen(screen(&["$ "], Modes::default())));
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info("s") }, info("other")]));
    rig.requests();
    let side = rig.view.sidebar.list.side_screen(28, rig.view.full_grid().rows, false).text();
    assert!(side.iter().any(|l| l.contains("● s")) && side.iter().any(|l| l.contains("○ other")), "{side:#?}");
    rig.key(&key('a'));
    assert_eq!(rig.inputs(), [b"a".to_vec()], "the keys go to the session");
    let (cw, ch) = (rig.view.shared.fonts.cell_width as f64 / 2.0, rig.view.shared.fonts.cell_height as f64 / 2.0);
    let (ox, oy) = rig.view.side_origin();
    let row = side.iter().position(|l| l.contains("other")).unwrap() as f64;
    let at = (ox as f64 / 2.0 + 4.5 * cw, oy as f64 / 2.0 + (row + 0.5) * ch);
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    assert_eq!(attach_asked(&rig.requests()), None, "not on the press");
    rig.pointer((at.0 + 1.0, at.1), Pointer::Release(Some(mouse::Button::Left)));
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("other"), "let go without a drag");
    assert!(!rig.view.sidebar.focused, "the keys back to the session");
}

#[test]
fn the_first_pixel_of_text_beside_the_list_belongs_to_the_terminal() {
    let rig = beside_sidebar(&[]);
    let place = rig.view.place();
    assert_eq!(place.text, place.body, "no padding by default");
    let scale = rig.view.shared.scale;
    let at = |x: f32| (x as f64 / scale, (place.text.y + 2.0) as f64 / scale);
    assert_eq!(rig.view.press_to(at(place.text.x - 1.0), By::Pointer, true), press::PressTo::Edge);
    assert_eq!(rig.view.press_to(at(place.text.x), By::Pointer, true), press::PressTo::Program);
}

#[test]
fn configured_padding_insets_all_four_sides() {
    let rig = Rig::with(Start::New(None), config::Config { padding: 8.0, topbar: false, ..Default::default() });
    let place = rig.view.place();
    assert_eq!(place.text, place.body.inset(8.0 * rig.view.shared.scale as f32));
}

#[test]
fn the_list_with_the_keys_finds_looks_at_what_it_chooses_and_takes_it_up() {
    let mut rig = beside_sidebar(&["build", "logs"]);
    rig.hold(ctrl_shift());
    rig.key(&key('L'));
    rig.hold(Modifiers::default());
    assert!(rig.view.sidebar.focused);
    press_key(&mut rig, Keysym::Down);
    let requests = rig.requests();
    assert!(requests.iter().any(|r| matches!(r, Request::Session(proto::Target::Name(name), Act::Peek { .. }) if name == "build")), "looked at: {requests:?}");
    assert_eq!(attach_asked(&requests), None, "not attached");
    rig.window(Notice::Peek { name: "build".into(), screen: Some(screen(&["building"], Modes::default())) });
    rig.key(&key('x'));
    assert!(rig.inputs().is_empty(), "no key to the session or the one looked at");
    press_key(&mut rig, Keysym::BackSpace);
    press_key(&mut rig, Keysym::Escape);
    assert!(!rig.view.sidebar.focused && rig.view.sidebar.browse.is_none(), "Esc: back to the session as it was");
    rig.hold(ctrl_shift());
    rig.key(&key('L'));
    rig.hold(Modifiers::default());
    rig.key(&key('l'));
    rig.view.paste("o".into());
    rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("logs"));
    assert!(rig.inputs().is_empty());
}

#[test]
fn a_session_dragged_in_the_sidebar_is_moved_where_it_is_let_go() {
    let (mut rig, at) = three_beside();
    let (from, c) = (at(&rig, "b"), at(&rig, "c"));
    // The line under c: the bottom quarter of its rows.
    let to = (c.0, c.1 + (rig.view.sidebar.list.item_rows() as f64 - 1.0) * row_height(&rig));
    rig.pointer(from, Pointer::Press(Some(mouse::Button::Left)));
    rig.pointer((from.0 + 1.0, from.1 + 1.0), Pointer::Motion);
    assert!(!rig.view.sidebar.list.moving(), "not for a hand that shook");
    rig.pointer(to, Pointer::Motion);
    assert!(rig.view.sidebar.list.moving());
    assert_eq!(at(&rig, "b"), from, "the list stays still while it is dragged");
    rig.pointer(to, Pointer::Release(Some(mouse::Button::Left)));
    let asked = rig.requests();
    assert_eq!((moves(&asked), parents(&asked)), (vec![(2, None)], vec![]));
    assert_eq!(attach_asked(&asked), None, "dragged, it is not shown");
    assert_eq!(rig.view.sidebar.list.running(), ["s", "c", "b"]);

    rig.pointer(at(&rig, "c"), Pointer::Press(Some(mouse::Button::Left)));
    rig.pointer(at(&rig, "s"), Pointer::Motion);
    press_key(&mut rig, Keysym::Escape);
    rig.pointer(at(&rig, "s"), Pointer::Release(Some(mouse::Button::Left)));
    assert_eq!(moves(&rig.requests()), [], "Esc calls it off");
    assert_eq!(rig.view.sidebar.list.running(), ["s", "c", "b"]);
}

#[test]
fn a_session_dragged_under_one_shown_here_opens_beside_it_and_dragged_out_closes() {
    let (mut rig, at) = three_beside();
    let (c, s, row, each) = (at(&rig, "c"), at(&rig, "s"), row_height(&rig), rig.view.sidebar.list.item_rows() as f64);
    let first = rig.view.panes.focus;
    let drag = |rig: &mut Rig, from: (f64, f64), to: (f64, f64)| {
        rig.pointer(from, Pointer::Press(Some(mouse::Button::Left)));
        rig.pointer(to, Pointer::Motion);
        rig.pointer(to, Pointer::Release(Some(mouse::Button::Left)));
    };
    drag(&mut rig, c, (s.0, s.1 + (each / 2.0 - 0.5) * row));
    let asked = rig.requests();
    assert_eq!(parents(&asked), [(3, Some(1))], "the middle of s: under it");
    assert_eq!(moves(&asked), [], "its place among s's children is its place in the list already");
    assert_eq!(rig.view.panes.all.len(), 2, "s is shown here: c opens beside it");
    assert_eq!(rig.view.panes.focus, first, "the keys stay");
    assert_eq!(rig.view.pane_showing("c").map(|p| rig.view.panes.all[&p].name.clone()).as_deref(), Some("c"));

    let c = at(&rig, "c");
    drag(&mut rig, c, (s.0, s.1 - 0.3 * row));
    let asked = rig.requests();
    assert_eq!(parents(&asked), [(3, None)], "the top quarter of s: before it, at the top");
    assert_eq!(moves(&asked), [(3, Some(1))]);
    assert_eq!(rig.view.panes.all.len(), 1, "out of the group shown here: its pane closes");
    assert_eq!(rig.view.sidebar.list.running(), ["c", "s", "b"]);
}

#[test]
fn a_finger_held_on_a_session_gets_its_menu_and_dragged_on_moves_it() {
    let (mut rig, at) = three_beside();
    let (from, to) = (at(&rig, "c"), at(&rig, "s"));
    rig.view.touch_down(1, from);
    let (id, hold) = hold_asked(&mut rig).expect("a hold asked for");
    rig.view.hold_elapsed(id, hold);
    assert!(rig.view.pointer.menu.is_some(), "its menu");
    rig.view.touch_motion(1, 300, to);
    assert!(rig.view.pointer.menu.is_none() && rig.view.sidebar.list.moving(), "dragged: the menu goes");
    rig.view.touch_up(1, 600);
    assert_eq!(moves(&rig.requests()), [(3, Some(1))]);
    assert_eq!(attach_asked(&rig.requests()), None, "not shown for that");

    rig.view.touch_down(1, from);
    let (id, hold) = hold_asked(&mut rig).expect("a hold asked for");
    rig.view.hold_elapsed(id, hold);
    rig.view.touch_up(1, 600);
    assert!(rig.view.pointer.menu.is_some() && !rig.view.sidebar.list.moving(), "let go without moving, the menu stays");
    assert_eq!(moves(&rig.requests()), []);
}

#[test]
fn the_keys_move_the_session_shown_or_chosen_and_go_to_the_sessions_and_back() {
    let (mut rig, _) = three_beside();
    rig.hold(ctrl_shift());
    press_key(&mut rig, Keysym::Page_Down);
    assert_eq!(moves(&rig.requests()), [(1, Some(3))], "the one shown, a place down");
    press_key(&mut rig, Keysym::Page_Up);
    assert_eq!(moves(&rig.requests()), [(1, Some(2))]);
    assert!(rig.inputs().is_empty(), "the program hears none of it");

    press_key(&mut rig, Keysym::Up);
    assert_eq!(rig.inputs().len(), 1, "with one pane there is nowhere up: the program's key");
    press_key(&mut rig, Keysym::Left);
    assert!(rig.view.sidebar.focused, "left of the only pane are the sessions");
    press_key(&mut rig, Keysym::Down);
    assert_eq!(rig.view.sidebar.list.chosen_name().as_deref(), Some("b"), "down the sessions");
    press_key(&mut rig, Keysym::Page_Down);
    assert_eq!(moves(&rig.requests()), [(2, None)], "the one chosen");
    assert_eq!(rig.view.sidebar.list.chosen_name().as_deref(), Some("b"));
    press_key(&mut rig, Keysym::Up);
    assert_eq!(rig.view.sidebar.list.chosen_name().as_deref(), Some("c"));
    press_key(&mut rig, Keysym::Right);
    assert!(!rig.view.sidebar.focused, "and back to the pane");
    assert!(rig.inputs().is_empty());

    rig.key(&key('B'));
    press_key(&mut rig, Keysym::Left);
    assert!(!rig.view.sidebar.focused, "collapsed, there is nothing at the left");
    assert_eq!(rig.inputs().len(), 1, "and the program gets the key");
}

fn menu_items(rig: &Rig) -> Vec<context_menu::Item> {
    rig.view.pointer.menu.as_ref().expect("the menu").items.iter().map(|(item, _)| item.clone()).collect()
}

fn left_click(rig: &mut Rig, at: (f64, f64)) {
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    rig.pointer(at, Pointer::Release(Some(mouse::Button::Left)));
}

/// What marks one more: Ctrl, on macOS Cmd.
fn one_more() -> Modifiers {
    if cfg!(target_os = "macos") { Modifiers { logo: true, ..Default::default() } } else { Modifiers { ctrl: true, ..Default::default() } }
}

/// `s` shown, `b` and `c` beside it, the range from `s` to `c` marked with Shift and `s` taken
/// off with one more press.
fn marked_b_and_c() -> (Rig, impl Fn(&Rig, &str) -> (f64, f64)) {
    let (mut rig, at) = three_beside();
    rig.hold(Modifiers { shift: true, ..Default::default() });
    let target = at(&rig, "c");
    left_click(&mut rig, target);
    rig.hold(one_more());
    let target = at(&rig, "s");
    left_click(&mut rig, target);
    rig.hold(Modifiers::default());
    (rig, at)
}

#[test]
fn a_session_opens_in_a_window_from_its_menu() {
    let (mut rig, at) = three_beside();
    rig.pointer(at(&rig, "c"), Pointer::Press(Some(mouse::Button::Right)));
    let items = menu_items(&rig);
    assert!(items.contains(&context_menu::Item::OpenWindow("c".into())), "{items:?}");
    rig.view.menu_do(Some(context_menu::Item::OpenWindow("c".into())));
    let effects = rig.view.effects();
    assert!(effects.iter().any(|e| matches!(e, Effect::NewWindow { args, .. } if args.iter().any(|a| a == "c"))), "{effects:?}");
}

#[test]
fn shift_marks_from_the_one_shown_to_the_one_pressed() {
    let (mut rig, at) = three_beside();
    rig.hold(Modifiers { shift: true, ..Default::default() });
    let target = at(&rig, "c");
    left_click(&mut rig, target);
    assert_eq!(rig.view.sidebar.list.marked(), ["s", "b", "c"]);
}

#[test]
fn one_more_press_marks_the_one_pressed_alone_and_drags_nothing() {
    let (mut rig, at) = three_beside();
    rig.hold(Modifiers { shift: true, ..Default::default() });
    let target = at(&rig, "c");
    left_click(&mut rig, target);
    rig.hold(one_more());
    let target = at(&rig, "s");
    left_click(&mut rig, target);
    rig.pointer(at(&rig, "b"), Pointer::Motion);
    assert!(!rig.view.sidebar.list.moving(), "a marking press drags nothing");
    assert_eq!(attach_asked(&rig.requests()), None, "marked, not shown");
    assert_eq!(rig.view.sidebar.list.marked(), ["b", "c"]);
}

#[cfg(target_os = "macos")]
#[test]
fn ctrl_and_a_press_on_the_marked_opens_the_menu_and_keeps_the_marks() {
    let (mut rig, at) = marked_b_and_c();
    rig.hold(Modifiers { ctrl: true, ..Default::default() });
    rig.pointer(at(&rig, "c"), Pointer::Press(Some(mouse::Button::Left)));
    assert!(rig.view.pointer.menu.take().is_some(), "Ctrl and a press there: the menu");
    assert_eq!(rig.view.sidebar.list.marked(), ["b", "c"]);
}

#[test]
fn the_sessions_marked_end_from_the_menu_of_one() {
    let (mut rig, at) = marked_b_and_c();
    rig.pointer(at(&rig, "c"), Pointer::Press(Some(mouse::Button::Right)));
    let items = menu_items(&rig);
    assert_eq!(items[0], context_menu::Item::EndSessions(vec!["b".into(), "c".into()]));
    rig.view.menu_do(items.into_iter().next());
    let killed: Vec<String> =
        rig.requests().into_iter().filter_map(|r| if let Request::Session(proto::Target::Name(name), Act::Kill) = r { Some(name) } else { None }).collect();
    assert_eq!(killed, ["b", "c"]);
    assert!(rig.view.sidebar.list.marked().is_empty());
}

#[test]
fn a_finger_and_a_trackpads_two_turn_the_sessions_under_them() {
    let mut rig = Rig::sided(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.window(Notice::Sessions((0..40).map(|n| info(&format!("n{n}"))).collect()));
    rig.view.effects();
    let row = rig.view.shared.fonts.cell_height as f64 / 2.0;
    let (ox, oy) = rig.view.side_origin();
    let at = (ox as f64 / 2.0 + 20.0, oy as f64 / 2.0 + 12.0 * row);
    let first = |rig: &Rig| {
        rig.view.sidebar.list.side_screen(rig.view.side_shown() as u16, rig.view.full_grid().rows, false);
        rig.view.sidebar.list.side_first.get()
    };
    assert_eq!(first(&rig), 0);
    rig.view.touch_down(1, at);
    rig.view.touch_motion(1, 10, (at.0, at.1 - 8.0 * row));
    rig.view.touch_up(1, 20);
    let after = first(&rig);
    assert!(after > 0, "a finger moved up shows those further down");
    assert_eq!(attach_asked(&rig.requests()), None, "and takes none up");
    rig.view.pan_begin(at);
    rig.view.pan_by((0.0, 40.0 * row), 30);
    rig.view.pan_end(40);
    assert_eq!(first(&rig), 0, "and back");
}

#[test]
fn collapsing_gives_the_session_the_whole_width_and_the_list_comes_over_it_for_a_while() {
    let mut rig = beside_sidebar(&["other"]);
    let full = rig.view.full_grid().cols;
    rig.hold(ctrl_shift());
    rig.key(&key('B'));
    assert!(rig.requests().iter().any(|r| matches!(r, Request::Resize(s) if s.cols == full)));
    rig.key(&key('L'));
    assert!(rig.view.sidebar.focused && rig.view.sidebar.drawer && rig.view.side_shown() > 0 && rig.view.side_cols() == 0);
    assert!(!rig.requests().iter().any(|r| matches!(r, Request::Resize(_))), "over the session, not beside it");
    rig.hold(Modifiers::default());
    press_key(&mut rig, Keysym::Escape);
    assert!(!rig.view.sidebar.drawer && rig.view.side_shown() == 0);
}

#[test]
fn a_first_press_on_the_session_while_the_list_has_the_keys_only_takes_them_back() {
    let mut rig = beside_sidebar(&[]);
    rig.notice(Notice::Screen(screen(&["$ "], Modes { mouse: true, ..Modes::default() })));
    rig.hold(ctrl_shift());
    rig.key(&key('L'));
    rig.hold(Modifiers::default());
    let l = rig.view.cell_grid();
    let at = (l.origin.0 as f64 / 2.0 + 10.0, l.origin.1 as f64 / 2.0 + 5.0);
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    assert!(!rig.view.sidebar.focused && rig.inputs().is_empty(), "taken back, not reported");
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    assert!(!rig.inputs().is_empty(), "the next press goes to the program");
}

#[test]
fn beside_the_list_long_lines_and_the_magnified_page_keep_to_the_pane() {
    let mut rig = beside_sidebar(&[]);
    let place = rig.view.place();
    let (left, width, body) = (place.text.x as f64, place.text.w as f64, place.body.x as f64);
    let (bw, _) = rig.view.buffer_size();
    let pad = (rig.view.shared.config.padding * rig.view.shared.scale as f32) as f64;
    let side = rig.view.side_end(rig.view.side_cols()) as f64;
    assert_eq!((left, body), (side + pad, side), "the cells a margin after the list's line");
    assert_eq!(width, bw as f64 - pad - left);
    rig.view.pane_mut().unwrap = true;
    let mut long = screen(&["$ "], Modes::default());
    long.cols = 300;
    long.cells = (0..300).map(|_| proto::Cell { c: 'x', ..Canvas::<()>::blank() }).collect();
    rig.notice(Notice::Screen(long));
    let cw = rig.view.shared.fonts.cell_width as f64;
    assert_eq!(rig.view.max_hscroll(), 300.0 * cw - width, "the last cells can be reached");
    rig.view.pane_mut().magnified = 2.0;
    assert_eq!(rig.view.pan_range()[0], bw as f64 - body, "the magnified page moves over the pane only");
    rig.view.pane_mut().pan = (-10_000.0, 0.0);
    rig.view.clamp_pan();
    assert_eq!(rig.view.pane().pan.0 as f64, -(bw as f64 - body));
}

#[test]
fn beside_the_list_the_wheel_turns_it_and_the_input_method_follows_the_keys() {
    let mut rig = beside_sidebar(&["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n"]);
    let (ox, oy) = rig.view.side_origin();
    let at = (ox as f64 / 2.0 + 5.0, oy as f64 / 2.0 + 60.0);
    rig.pointer(at, Pointer::Axis { horizontal: 0.0, vertical: 0.0, discrete: 3 });
    assert!(!rig.requests().iter().any(|r| matches!(r, Request::Scroll { .. })), "not the session");
    rig.view.sidebar.list.side_screen(28, rig.view.full_grid().rows, false);
    assert!(rig.view.sidebar.list.side_first.get() > 0, "turned down");

    let mut atlas = scene::Atlas::default();
    rig.view.frame(&mut atlas, &mut Nowhere);
    rig.view.effects();
    rig.hold(ctrl_shift());
    rig.key(&key('L'));
    rig.view.frame(&mut atlas, &mut Nowhere);
    let rect = rig.view.effects().into_iter().find_map(|e| if let Effect::ImeCursor(r) = e { Some(r) } else { None });
    let left = (rig.view.place().text.x / 2.0) as i32;
    assert!(rect.is_some_and(|r| r.0 < left), "on the list's search: {rect:?}");
}

#[test]
fn the_list_with_the_keys_says_them_along_the_bottom_where_a_new_name_is_typed() {
    let mut rig = beside_sidebar(&["other"]);
    let words = |rig: &Rig| rig.view.context().map(|c| c.words);
    assert_eq!(words(&rig), None);
    rig.hold(ctrl_shift());
    rig.key(&key('L'));
    rig.hold(Modifiers { ctrl: true, ..Modifiers::default() });
    assert_eq!(words(&rig).as_deref(), Some(rig.view.sidebar.list.side_keys().as_str()));
    rig.key(&Key { keysym: Keysym::r, utf8: Some("\u{12}".into()) });
    rig.hold(Modifiers::default());
    rig.key(&key('2'));
    rig.view.input_method("한".into(), None);
    assert_eq!(words(&rig), Some(format!("{}s2한▏", lang::t().new_name)));
    let caret = rig.view.context_caret(&rig.view.arrangement()).expect("typed on the line");
    let line = rig.view.context_line().unwrap()[0].rect;
    assert!(caret.1 as f32 >= line.y / 2.0 && caret.0 as f32 > line.x / 2.0, "{caret:?} on {line:?}");
    rig.frame();
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::ImeCursor(r) if *r == caret)), "the input method composes there");
    rig.view.input_method(String::new(), None);
    press_key(&mut rig, Keysym::Escape);
    rig.hold(Modifiers { ctrl: true, ..Modifiers::default() });
    rig.key(&Key { keysym: Keysym::x, utf8: Some("\u{18}".into()) });
    let c = rig.view.context().unwrap();
    assert!(c.tone == super::Tone::Alarm && c.words == lang::t().sure, "{:?}", c.words);
}

#[test]
fn the_pointer_over_a_session_of_the_list_lifts_both_its_rows() {
    let mut rig = beside_sidebar(&["other"]);
    let rows = rig.view.full_grid().rows;
    let side = rig.view.sidebar.list.side_screen(rig.view.side_shown() as u16, rows, false);
    let row = side.text().iter().position(|l| l.contains("other")).unwrap();
    let (cw, ch) = (rig.view.shared.fonts.cell_width as f64 / 2.0, rig.view.shared.fonts.cell_height as f64 / 2.0);
    let (ox, oy) = rig.view.side_origin();
    let at = |row: f64| (ox as f64 / 2.0 + 4.5 * cw, oy as f64 / 2.0 + (row + 0.5) * ch);
    rig.pointer(at(row as f64), Pointer::Motion);
    assert!(matches!(rig.view.pointer.hover, Some(Target::Side(_))), "{:?}", rig.view.pointer.hover);
    rig.view.effects();
    rig.pointer(at(row as f64 + 1.0), Pointer::Motion);
    assert_eq!(redraws(&mut rig), 0, "its second row is the same session");
    rig.frame();
    let cols = rig.view.side_shown();
    let side = rig.view.sidebar.list.side_screen(cols as u16, rows, false);
    let bg = |r: usize| (0..cols - 1).map(|c| side.cells[r * cols + c].bg).collect::<Vec<_>>();
    assert!(bg(row).iter().chain(&bg(row + 1)).all(|&c| c == tui::SURFACE || c == tui::RAISED), "{:?}", bg(row));
    assert_eq!((bg(row)[5], bg(row + 1)[5]), (tui::SURFACE, tui::SURFACE));
    assert!(bg(row - 2).iter().all(|&c| c != tui::SURFACE), "the session above is not lifted");

    rig.view.touch_down(1, at(row as f64));
    rig.frame();
    let side = rig.view.sidebar.list.side_screen(cols as u16, rows, false);
    assert_eq!(side.cells[row * cols + 5].bg, tui::RAISED, "held");
    rig.view.touch_motion(1, 10, at(row as f64 - 4.0));
    assert_eq!(rig.view.pointer.pressed, None, "the finger went off it");

    rig.pointer((0.0, 0.0), Pointer::Leave);
    rig.frame();
    assert_eq!(rig.view.sidebar.list.lit, None);
}

/// Logical point of the `text` in the sidebar, as drawn without the keys.
fn on_side(rig: &mut Rig, text: &str) -> (f64, f64) {
    let (side, row) = (side_text(rig), side_row(rig, text));
    let col = unicode_width::UnicodeWidthStr::width(&side[row][..side[row].find(text).unwrap()]) as f64;
    side_point(rig, row, col + 0.5)
}

fn menu_words(rig: &Rig) -> Vec<&'static str> {
    rig.view.pointer.menu.as_ref().map(|m| m.items.iter().map(|(i, _)| i.words()).collect()).unwrap_or_default()
}

#[test]
fn a_session_in_the_sidebar_has_a_menu_to_rename_or_end_it() {
    let mut rig = Rig::sided(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    let gone = proto::SessionInfo { ended: Some(Exit { code: Some(0) }), ..info("gone") };
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info("s") }, info("build"), gone]));
    rig.requests();
    rig.view.sidebar.list.simple = true;
    let t = lang::t();
    // The right button on a running one: rename or end it.
    let at = on_side(&mut rig, "build");
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Right)));
    assert_eq!(menu_words(&rig), [t.rename_session, t.end_session, t.open_window, t.open_beside, t.show_here, t.copy_name, t.copy_number, t.mute]);
    let end = rig.view.pointer.menu.as_ref().unwrap().items[1].1;
    rig.pointer(((end.x + 1.0) as f64 / 2.0, (end.y + 1.0) as f64 / 2.0), Pointer::Press(Some(mouse::Button::Left)));
    assert!(rig.requests().contains(&Request::named("build", Act::Kill)));
    assert!(rig.view.pointer.menu.is_none());
    assert!(rig.view.sidebar.list.by_name("gone").is_none());
    // A finger held on a session: the same menu, and letting go does nothing more.
    let mut rig = beside_sidebar(&["build"]);
    let at = on_side(&mut rig, "build");
    rig.view.touch_down(1, at);
    let (id, hold) = hold_asked(&mut rig).expect("a hold asked for on a session");
    rig.view.hold_elapsed(id, hold);
    rig.view.touch_up(1, 600);
    assert_eq!(menu_words(&rig), [t.rename_session, t.end_session, t.open_window, t.open_beside, t.show_here, t.copy_name, t.copy_number, t.mute]);
    assert_eq!(attach_asked(&rig.requests()), None, "not taken up");
}

#[test]
fn a_programs_progress_shows_in_the_list_and_along_the_topbar() {
    let mut rig = Rig::with(Start::New(None), config::Config { sidebar: false, ..Default::default() });
    rig.attached(&["$ "], Modes::default());
    let far = |kind, percent| Some(proto::Progress { kind, percent });
    let told = |rig: &mut Rig, progress| {
        rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, program: Some("cargo".into()), progress, ..info("s") }]));
        let bar = rig.view.topbar().unwrap();
        (bar.words[2].text.clone(), bar.words.iter().find(|l| l.text.is_empty() && l.rect.h < 8.0).map(|l| l.rect.w))
    };
    let (w, _) = rig.view.buffer_size();
    assert_eq!(told(&mut rig, None), (" · cargo".into(), None));
    assert_eq!(told(&mut rig, far(proto::ProgressKind::Normal, 40)), (" · cargo 40%".into(), Some((w as f32 * 0.4).round())));
    assert_eq!(told(&mut rig, far(proto::ProgressKind::Indeterminate, 0)), (" · cargo …".into(), Some(w as f32)), "how far not known: all along");
    assert_eq!(told(&mut rig, far(proto::ProgressKind::Error, 70)).0, " · cargo ✕ 70%");
    let side = rig.view.sidebar.list.side_screen(28, 10, false).text();
    assert!(side.iter().any(|l| l.contains("✕ 70%")), "{side:#?}");
}

#[test]
fn a_finger_on_the_list_chooses_there_even_when_the_program_asked_for_the_mouse() {
    let mut rig = Rig::sided(Start::New(None));
    rig.view.set_size((800, 400));
    rig.notice(Notice::Attached { name: "s".into() });
    rig.notice(Notice::Screen(screen(&["full screen"], Modes { mouse: true, sgr_mouse: true, ..Modes::default() })));
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info("s") }, info("other")]));
    rig.requests();
    let side = rig.view.sidebar.list.side_screen(28, rig.view.full_grid().rows, false).text();
    let (cw, ch) = (rig.view.shared.fonts.cell_width as f64 / 2.0, rig.view.shared.fonts.cell_height as f64 / 2.0);
    let (ox, oy) = rig.view.side_origin();
    let row = side.iter().position(|l| l.contains("other")).unwrap() as f64;
    rig.view.touch_down(1, (ox as f64 / 2.0 + 4.5 * cw, oy as f64 / 2.0 + (row + 0.5) * ch));
    rig.view.touch_up(1, 50);
    let asked = rig.requests();
    assert!(!asked.iter().any(|r| matches!(r, Request::Input(_))), "no click for the program: {asked:?}");
    assert_eq!(attach_asked(&asked).as_deref(), Some("other"));
}

#[test]
fn a_finger_on_a_session_in_the_list_shows_it_though_the_program_asks_for_the_mouse() {
    let mut rig = Rig::sided(Start::New(None));
    rig.view.set_size((800, 400));
    rig.notice(Notice::Attached { name: "s".into() });
    rig.notice(Notice::Screen(screen(&["full screen"], Modes { mouse: true, sgr_mouse: true, ..Modes::default() })));
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info("s") }, info("other")]));
    rig.requests();
    let side = rig.view.sidebar.list.side_screen(28, rig.view.full_grid().rows, false).text();
    let (cw, ch) = (rig.view.shared.fonts.cell_width as f64 / 2.0, rig.view.shared.fonts.cell_height as f64 / 2.0);
    let (ox, oy) = rig.view.side_origin();
    let row = side.iter().position(|l| l.contains("other")).unwrap() as f64;
    rig.view.touch_down(1, (ox as f64 / 2.0 + 4.5 * cw, oy as f64 / 2.0 + (row + 0.5) * ch));
    rig.view.touch_up(1, 50);
    let requests = rig.requests();
    assert_eq!(attach_asked(&requests).as_deref(), Some("other"), "{requests:?}");
    assert!(!requests.iter().any(|r| matches!(r, Request::Input(_))), "the program hears nothing of it: {requests:?}");
}

fn list_first(rig: &Rig) -> usize {
    side_text(rig);
    rig.view.sidebar.list.side_first.get()
}

/// A press on the session called `name` in the list, which attaches it.
fn pressed(rig: &mut Rig, name: &str) {
    let at = side_point(rig, side_row(rig, &format!(" {name} ")), 6.5);
    left_press(rig, at);
    left_release(rig, at);
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some(name));
    rig.notice(Notice::Attached { name: name.into() });
}

/// The wheel turned `n` notches over the list.
fn wheel_lines(rig: &mut Rig, n: i32) {
    let at = side_point(rig, 6, 6.5);
    rig.pointer(at, Pointer::Axis { horizontal: 0.0, vertical: 0.0, discrete: n });
}

/// A list of 40 sessions beside the window, the first pressed and the list turned down by the
/// wheel: how far it is turned.
fn turned_down() -> (Rig, usize) {
    let names: Vec<String> = (0..40).map(|n| format!("n{n:02}")).collect();
    let mut rig = beside_sidebar(&names.iter().map(String::as_str).collect::<Vec<_>>());
    pressed(&mut rig, "n00");
    assert_eq!(list_first(&rig), 0, "one further down than the first, with the list never turned");
    (0..3).for_each(|_| wheel_lines(&mut rig, 5));
    let turned = list_first(&rig);
    assert!(turned > 3, "turned down by the wheel");
    (rig, turned)
}

#[test]
fn a_session_pressed_leaves_the_list_turned_where_it_was() {
    let (mut rig, turned) = turned_down();
    // The names are one item down from their numbers, under the session shown at first.
    pressed(&mut rig, &format!("n{turned:02}"));
    assert_eq!(list_first(&rig), turned, "the one pressed shown, the list as it was");
    pressed(&mut rig, &format!("n{:02}", turned - 1));
    assert_eq!(list_first(&rig), turned, "so too the one at the top");
}

#[test]
fn shift_alone_turns_nothing_and_the_keys_turn_the_list_just_as_far_as_they_need() {
    let (mut rig, turned) = turned_down();
    pressed(&mut rig, &format!("n{turned:02}"));
    pressed(&mut rig, &format!("n{:02}", turned - 1));
    rig.view.side_focus();
    (0..4).for_each(|_| wheel_lines(&mut rig, 5));
    let further = list_first(&rig);
    assert!(further > turned + 1, "the one chosen out of sight");
    press_key(&mut rig, Keysym::Shift_L);
    assert_eq!(list_first(&rig), further, "Shift alone, as it is held to mark a range, turns nothing");
    press_key(&mut rig, Keysym::Down);
    assert_eq!(list_first(&rig), turned + 1, "the one the keys choose comes in sight, at the edge it was beyond");
}

fn styled(style: config::Style) -> Rig {
    let mut rig = Rig::with(Start::New(None), config::Config { style, sidebar: true, ..Default::default() });
    rig.view.set_size((1080, 690));
    rig.attached(&["$ "], Modes::default());
    rig.window(Notice::Sessions(vec![info("s"), info("Build한글")]));
    rig.drain();
    rig
}

fn panel_label(rig: &Rig, name: &str) -> (f64, f64) {
    let panel = rig.view.panel().unwrap();
    let rect = panel
        .paint
        .iter()
        .find_map(|part| match part {
            picker::panel::Paint::Text { rect, text, .. } if text == name => Some(rect),
            _ => None,
        })
        .unwrap();
    let scale = rig.view.shared.scale;
    ((rect.x + rect.w / 2.0) as f64 / scale, (rect.y + rect.h / 2.0) as f64 / scale)
}

#[test]
fn each_styled_sidebar_opens_the_session_under_its_title_at_fractional_scale() {
    for &style in &config::Style::ALL[1..] {
        let mut rig = styled(style);
        rig.view.set_scale(1.25);
        let at = panel_label(&rig, "Build한글");
        assert_eq!(rig.view.side_running_at(at).as_deref(), Some("Build한글"));
        left_press(&mut rig, at);
        left_release(&mut rig, at);
        assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("Build한글"));
    }
}

#[test]
fn resizing_the_terminal_font_leaves_the_logical_width_and_title_positions_alone() {
    let mut rig = styled(config::Style::Editorial);
    let at = panel_label(&rig, "Build한글");
    let before = rig.view.full_grid().cols;
    rig.view.act(crate::bindings::Action::FontBigger);
    assert_ne!(rig.view.full_grid().cols, before);
    assert_eq!(rig.view.docked_width(), 512.0);
    assert_eq!(at, panel_label(&rig, "Build한글"));
}

#[test]
fn a_styled_drawer_takes_keys_without_resizing_the_terminal() {
    let mut rig = styled(config::Style::Workstation);
    rig.view.set_size((370, 460));
    assert_eq!(rig.view.docked_width(), 0.0);
    let grid = rig.view.full_grid();
    rig.view.side_focus();
    assert!(rig.view.list_has_keys());
    assert_eq!(rig.view.full_grid(), grid);
    rig.view.ime.preedit = "긴 한글 검색어를 입력하고 있습니다".into();
    rig.frame();
    let caret = rig
        .view
        .effects()
        .into_iter()
        .find_map(|e| match e {
            Effect::ImeCursor(r) => Some(r),
            _ => None,
        })
        .unwrap();
    assert!((220..256).contains(&caret.0), "{caret:?}");
}

#[test]
fn dragging_a_styled_edge_writes_logical_pixels_not_terminal_columns() {
    let mut rig = styled(config::Style::Editorial);
    let at = (256.0, 170.0);
    left_press(&mut rig, at);
    rig.pointer((306.0, 170.0), Pointer::Motion);
    assert!(sizes(&mut rig, 1).is_empty());
    left_release(&mut rig, (306.0, 170.0));
    assert_eq!(rig.view.docked_width(), 612.0);
    let config = config::Config::load().0;
    assert_eq!(config.ui_sidebar_width, 306.0);
    assert_eq!(config.sidebar_width, 28.0);
}

#[test]
fn one_item_of_pixel_scroll_moves_one_session_on_either_styled_list() {
    for &style in &config::Style::ALL[1..] {
        let mut rig = styled(style);
        rig.window(Notice::Sessions((0..20).map(|i| info(&format!("s{i}"))).collect()));
        let at = panel_label(&rig, "s0");
        let height = panel_label(&rig, "s1").1 - at.1;
        for step in 1..=2 {
            rig.pointer(at, Pointer::Axis { horizontal: 0.0, vertical: height / 2.0, discrete: 0 });
            assert_eq!(rig.view.sidebar.list.side_first.get(), step / 2);
        }
        rig.view.touch_down(1, (at.0, at.1 + height));
        rig.view.touch_motion(1, 10, at);
        rig.view.touch_up(1, 20);
        assert_eq!(rig.view.sidebar.list.side_first.get(), 2);
    }
}

#[test]
fn the_styled_list_never_places_a_session_over_the_footer() {
    let mut rig = styled(config::Style::Editorial);
    rig.view.set_size((800, 135));
    let at = panel_label(&rig, lang::t().tab_help.trim());
    assert!(rig.view.session_at_side(at).is_none());
    left_press(&mut rig, at);
    assert!(rig.view.page.is_some());
}
