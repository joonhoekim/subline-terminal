//! A pane shown alone, a window too narrow for its panes, and sizing the panes with the keys.

use super::*;

/// Three panes with the second focused, then zoomed with the key: the panes, their connections and the sizes before.
fn zoomed() -> (Rig, [PaneId; 3], [usize; 3], [Size; 3]) {
    let (mut rig, panes, conns) = three_panes();
    rig.view.focus_pane(panes[1]);
    rig.requests();
    let before = panes.map(|id| rig.view.grid_of(id));
    with(&mut rig, ctrl_shift(), Keysym::Return);
    (rig, panes, conns, before)
}

#[test]
fn a_pane_zoomed_is_the_only_one_shown_in_the_whole_area_without_headers_or_borders() {
    let (rig, [_, second, _], ..) = zoomed();
    assert!(rig.view.panes.zoomed && rig.view.alone());
    assert_eq!(shown(&rig), [second]);
    let whole = tile_of(&rig, second);
    assert_eq!((whole.rect, whole.header), (rig.view.area(), None), "the whole area, no header");
    assert!(rig.view.chrome(&rig.view.arrangement()).is_empty(), "no headers or borders");
}

#[test]
fn a_pane_zoomed_is_the_only_one_resized() {
    let (mut rig, [first, second, third], conns, before) = zoomed();
    assert_eq!(sizes(&mut rig, conns[1]), [rig.view.grid_of(second)]);
    assert_ne!(rig.view.grid_of(second), before[1]);
    assert_eq!((sizes(&mut rig, conns[0]), sizes(&mut rig, conns[2])), (vec![], vec![]), "the hidden keep their sizes");
    assert_eq!((rig.view.grid_of(first), rig.view.grid_of(third)), (before[0], before[2]));
}

#[test]
fn a_pane_zoomed_is_handed_on_and_probed() {
    let (rig, ..) = zoomed();
    assert_eq!(rig.view.reopen_args().last().map(String::as_str), Some("zoom"), "handed on");
    assert!(rig.view.probe_state().alone);
}

#[test]
fn unzoomed_the_sizes_come_back() {
    let (mut rig, [first, second, third], conns, before) = zoomed();
    rig.requests();
    with(&mut rig, ctrl_shift(), Keysym::Return);
    assert!(!rig.view.alone());
    assert_eq!(shown(&rig), [first, second, third]);
    assert_eq!(sizes(&mut rig, conns[1]), [before[1]], "back to its size");
    assert_eq!((sizes(&mut rig, conns[0]), sizes(&mut rig, conns[2])), (vec![], vec![]));
}

#[test]
fn a_header_pressed_twice_zooms_its_pane() {
    let (mut rig, [.., third], _) = three_panes();
    let on = on_header(&rig, third, 0.3);
    for _ in 0..2 {
        left_press(&mut rig, on);
        left_release(&mut rig, on);
    }
    assert!(rig.view.panes.zoomed);
    assert_eq!(shown(&rig), [third]);
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new());
}

#[test]
fn the_keys_moving_the_focus_show_every_pane_again_when_one_is_zoomed() {
    let (mut rig, [first, second, third], conns) = three_panes();
    let before = rig.view.grid_of(third);
    rig.view.focus_pane(third);
    with(&mut rig, ctrl_shift(), Keysym::Return);
    rig.requests();
    with(&mut rig, ctrl_shift(), Keysym::bracketright);
    assert_eq!(rig.view.panes.focus, first, "the next pane");
    assert!(!rig.view.panes.zoomed);
    assert_eq!(shown(&rig), [first, second, third]);
    assert_eq!(sizes(&mut rig, conns[2]), [before]);
}

/// A window with the sidebar and two panes, the second focused: the panes and the second's connection.
fn sided_two() -> (Rig, PaneId, PaneId, usize) {
    let mut rig = panes_in(Rig::with(Start::New(None), config::Config { sidebar: true, ..master_stack() }), false);
    let first = rig.view.panes.focus;
    let two = split_by_key(&mut rig, "t");
    let second = rig.view.panes.focus;
    rig.requests();
    assert!(rig.view.side_cols() > 0);
    (rig, first, second, two)
}

/// The logical widths of a window that fits the panes without half the sidebar, and one too narrow for them.
fn widths(rig: &Rig) -> (u32, u32) {
    let fonts = &rig.view.shared.fonts;
    let (cw, s) = (fonts.cell_width, rig.view.shared.scale);
    let (least, _) = rig.view.panes.tree.least((cw, fonts.cell_height), rig.view.pad(), fonts.cell_height);
    let side = rig.view.shared.config.sidebar_width * cw;
    let logical = |px: f32| (px as f64 / s).round() as u32;
    (logical(least + side / 2.0), logical(least) - 4)
}

#[test]
fn a_window_narrowing_collapses_the_sidebar_first() {
    let (mut rig, first, second, _) = sided_two();
    rig.view.set_size((widths(&rig).0, 400));
    assert_eq!(rig.view.side_cols(), 0);
    assert!(!rig.view.alone());
    assert_eq!(shown(&rig), [first, second]);
}

#[test]
fn a_window_too_narrow_for_its_panes_shows_the_focused_panes_screen_alone() {
    let (mut rig, _, second, two) = sided_two();
    rig.view.set_size((widths(&rig).1, 400));
    assert!(rig.view.narrow() && rig.view.alone());
    assert_eq!(shown(&rig), [second]);
    assert_eq!(tile_of(&rig, second).rect.w, rig.view.area().w);
    assert_eq!(sizes(&mut rig, two), [rig.view.grid_of(second)], "the focused one takes the area");
    assert_eq!(sizes(&mut rig, 1), [], "the hidden one keeps its size");
}

#[test]
fn the_keys_to_focus_change_the_pane_shown_in_a_narrow_window() {
    let (mut rig, first, second, _) = sided_two();
    rig.view.set_size((widths(&rig).1, 400));
    rig.requests();
    with(&mut rig, ctrl_shift(), Keysym::Left);
    assert_eq!(shown(&rig), [first]);
    assert_eq!(sizes(&mut rig, 1), [rig.view.grid_of(first)]);
    with(&mut rig, ctrl_shift(), Keysym::bracketright);
    assert_eq!(shown(&rig), [second]);
}

#[test]
fn what_needs_room_only_says_the_window_is_narrow() {
    use bindings::Action;
    let (mut rig, first, second, _) = sided_two();
    rig.view.set_size((widths(&rig).1, 400));
    rig.requests();
    for action in [
        Action::Split,
        Action::ZoomPane,
        Action::ResizePanes,
        Action::EqualizePanes,
        Action::RetilePanes,
        Action::TransposePanes,
        Action::MovePaneLeft,
        Action::PromotePane,
    ] {
        rig.view.shared.told = None;
        rig.view.perform(action);
        assert_eq!(rig.view.shared.told.as_ref().map(|t| t.words.as_str()), Some(lang::t().narrow), "{action:?}");
    }
    assert!(!rig.view.panes.zoomed && !rig.view.resize.on);
    assert_eq!(rig.view.panes.tree.panes(), [first, second]);
    assert!(rig.requests().is_empty(), "nothing asked, nothing resized");
}

#[test]
fn a_window_wide_again_shows_the_panes_as_they_were() {
    let (mut rig, first, second, two) = sided_two();
    rig.view.set_size((widths(&rig).1, 400));
    with(&mut rig, ctrl_shift(), Keysym::Left);
    with(&mut rig, ctrl_shift(), Keysym::bracketright);
    rig.requests();
    rig.view.set_size((800, 400));
    assert!(!rig.view.alone() && rig.view.side_cols() > 0);
    assert_eq!(shown(&rig), [first, second]);
    assert_eq!(sizes(&mut rig, 1), [rig.view.grid_of(first)]);
    assert_eq!(sizes(&mut rig, two), [rig.view.grid_of(second)]);
}

#[test]
fn move_pane_left_swaps_with_the_neighbour_and_does_nothing_without_one() {
    let (mut rig, [first, second, third], conns) = three_panes();
    rig.view.perform(bindings::Action::MovePaneLeft);
    assert_eq!(rig.view.panes.tree.panes(), [third, second, first], "the stack's lower with the master");
    assert_eq!(rig.view.panes.focus, third, "the keys go with it");
    assert!(resized(&mut rig, conns[0]) && resized(&mut rig, conns[2]));
    assert!(!resized(&mut rig, conns[1]), "the pane left where it was is not told");
    for action in [bindings::Action::MovePaneLeft, bindings::Action::MovePaneUp, bindings::Action::MovePaneDown] {
        rig.view.perform(action);
        assert_eq!(rig.view.panes.tree.panes(), [third, second, first], "none toward {action:?} of the master");
    }
    assert!(rig.requests().is_empty());
}

/// A window of three panes with the second focused, and resizing started: the panes and the connections.
fn resizing() -> (Rig, [PaneId; 3], [usize; 3]) {
    let (mut rig, panes, conns) = three_panes();
    rig.view.focus_pane(panes[1]);
    rig.requests();
    rig.hold(ctrl_shift());
    rig.key(&key('S'));
    rig.hold(Modifiers::default());
    assert!(rig.view.resize.on);
    rig.view.effects();
    (rig, panes, conns)
}

/// The id of the one timer that tells the sizes after the keys stop.
fn settle(rig: &mut Rig) -> u64 {
    let holds: Vec<(u64, Duration)> =
        rig.view.effects().into_iter().filter_map(|e| if let Effect::Hold { id: SETTLE, hold, after } = e { Some((hold, after)) } else { None }).collect();
    assert_eq!(holds.len(), 1, "{holds:?}");
    assert_eq!(holds[0].1, Duration::from_millis(100));
    holds[0].0
}

fn shares_even(rig: &Rig) -> bool {
    let panes::Node::Split { children, .. } = rig.view.panes.tree.root() else { panic!("a split") };
    (children[0].0 - rig.view.shared.config.tiling.share).abs() < 1e-4
}

#[test]
fn resize_panes_says_its_keys_on_the_focused_panes_line() {
    let (rig, ..) = resizing();
    assert_eq!(rig.view.context().map(|c| c.words), Some(lang::t().resize_bar.to_owned()));
}

#[test]
fn an_arrow_moves_the_border_the_pane_has_and_the_stack_moves_its_left_one() {
    let (mut rig, panes, _) = resizing();
    let cols = |rig: &Rig| panes.map(|id| tile_of(rig, id).cols);
    let rows = |rig: &Rig| panes.map(|id| tile_of(rig, id).rows);
    let (c, r) = (cols(&rig), rows(&rig));
    press_key(&mut rig, Keysym::Right);
    assert_eq!(cols(&rig), [c[0] + 4, c[1] - 4, c[2] - 4], "the stack has no right border: its left one moves");
    press_key(&mut rig, Keysym::Down);
    assert_eq!(rows(&rig), [r[0], r[1] + 2, r[2] - 2], "its bottom border, two rows");
}

#[test]
fn the_sizes_are_told_when_the_keys_have_stopped_for_a_moment() {
    let (mut rig, [_, second, _], conns) = resizing();
    press_key(&mut rig, Keysym::Right);
    let early = settle(&mut rig);
    press_key(&mut rig, Keysym::Down);
    let last = settle(&mut rig);
    assert!(rig.requests().is_empty(), "not told while the keys go on");
    rig.view.hold_elapsed(SETTLE, early);
    assert!(rig.requests().is_empty(), "a key came after");
    rig.view.hold_elapsed(SETTLE, last);
    assert_eq!(sizes(&mut rig, conns[1]), [rig.view.grid_of(second)]);
    assert!(resized(&mut rig, conns[0]) && resized(&mut rig, conns[2]));
}

#[test]
fn shift_makes_a_border_go_four_times_as_far() {
    let (mut rig, [first, ..], _) = resizing();
    let c = tile_of(&rig, first).cols;
    press_key(&mut rig, Keysym::Right);
    with(&mut rig, Modifiers { shift: true, ..Modifiers::default() }, Keysym::Left);
    assert_eq!(tile_of(&rig, first).cols, c + 4 - 16);
}

#[test]
fn ctrl_and_an_arrow_move_the_pane() {
    let (mut rig, [first, second, third], _) = resizing();
    with(&mut rig, Modifiers { ctrl: true, ..Modifiers::default() }, Keysym::Left);
    assert_eq!(rig.view.panes.tree.panes(), [second, first, third]);
    assert_eq!(rig.view.panes.focus, second);
}

#[test]
fn m_makes_the_master_the_stacks_first() {
    let (mut rig, [first, second, third], _) = resizing();
    with(&mut rig, Modifiers { ctrl: true, ..Modifiers::default() }, Keysym::Left);
    rig.key(&key('m'));
    assert_eq!(rig.view.panes.tree.panes(), [first, second, third]);
}

#[test]
fn equals_makes_the_shares_even_and_resizing_goes_on() {
    let (mut rig, ..) = resizing();
    press_key(&mut rig, Keysym::Right);
    assert!(!shares_even(&rig));
    rig.key(&key('='));
    assert!(shares_even(&rig) && rig.view.resize.on);
    assert!(rig.requests().iter().all(|r| !matches!(r, Request::Resize(_))), "still waiting");
}

#[test]
fn the_letter_that_started_resizing_makes_the_shares_even_too_with_shift_held_or_not() {
    let (mut rig, ..) = resizing();
    press_key(&mut rig, Keysym::Right);
    rig.key(&key('s'));
    assert!(shares_even(&rig) && rig.view.resize.on);
    press_key(&mut rig, Keysym::Right);
    with(&mut rig, Modifiers { shift: true, ..Modifiers::default() }, Keysym::S);
    assert!(shares_even(&rig) && rig.view.resize.on, "with Shift still held");
}

#[test]
fn another_key_ends_resizing_is_not_typed_and_tells_the_sizes() {
    let (mut rig, ..) = resizing();
    press_key(&mut rig, Keysym::Right);
    rig.key(&key('x'));
    assert!(!rig.view.resize.on);
    assert!(rig.view.context().is_none());
    let requests = rig.requests();
    assert!(!requests.iter().any(|r| matches!(r, Request::Input(_))), "not typed");
    assert!(requests.iter().any(|r| matches!(r, Request::Resize(_))), "the sizes told as it ends");
}

#[test]
fn esc_ends_resizing_and_is_not_typed() {
    let (mut rig, ..) = resizing();
    press_key(&mut rig, Keysym::Escape);
    assert!(!rig.view.resize.on);
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new());
}

#[test]
fn the_keys_inside_resize_panes_are_said_on_the_panes_line_with_their_words() {
    let (mut rig, [_, second, _], _) = three_panes();
    rig.view.focus_pane(second);
    let t = lang::t();
    start_resizing(&mut rig);
    let right = rig.view.context().unwrap().right;
    assert_eq!(
        right,
        format!(
            "←→↑↓ {} · ⇧ {} · ^←→↑↓ {} · M {} · S {} · Esc {}",
            t.resize_size, t.resize_faster, t.resize_move, t.resize_master, t.resize_even, t.resize_end
        )
    );
}

/// Three panes with the second focused, resize-left on `H`, move-left on `Ctrl+H`, equalise on `E`, promote off, and resizing started.
fn rekeyed() -> (Rig, [PaneId; 3]) {
    use bindings::{Combo, Local};
    let (mut rig, panes, _) = three_panes();
    rig.view.focus_pane(panes[1]);
    let keys = &mut rig.view.shared.config.keys;
    keys.set_local(Local::ResizeLeft, vec![Combo::parse("H").unwrap()]);
    keys.set_local(Local::ResizeMoveLeft, vec![Combo::parse("Ctrl+H").unwrap()]);
    keys.set_local(Local::ResizeEqualize, vec![Combo::parse("E").unwrap()]);
    keys.set_local(Local::ResizePromote, vec![]);
    start_resizing(&mut rig);
    (rig, panes)
}

#[test]
fn the_line_says_the_keys_set_and_leaves_out_one_turned_off() {
    let (rig, _) = rekeyed();
    let t = lang::t();
    let right = rig.view.context().unwrap().right;
    assert!(right.starts_with(&format!("H →↑↓ {}", t.resize_size)) && right.contains("^H →↑↓") && right.contains(&format!("E {}", t.resize_even)), "{right}");
    assert!(!right.contains(t.resize_master), "one turned off is left out: {right}");
}

#[test]
fn the_key_set_for_resize_left_moves_the_border_and_with_shift_four_times_as_far() {
    let (mut rig, [first, ..]) = rekeyed();
    let c = tile_of(&rig, first).cols;
    rig.key(&key('h'));
    assert_eq!(tile_of(&rig, first).cols, c - 4, "h moves the border");
    with(&mut rig, Modifiers { shift: true, ..Modifiers::default() }, Keysym::H);
    assert_eq!(tile_of(&rig, first).cols, c - 4 - 16, "with Shift four times as far");
}

#[test]
fn the_key_set_for_moving_left_moves_the_pane() {
    let (mut rig, [first, second, third]) = rekeyed();
    with(&mut rig, Modifiers { ctrl: true, ..Modifiers::default() }, Keysym::h);
    assert_eq!(rig.view.panes.tree.panes(), [second, first, third], "Ctrl+H moves the pane");
}

#[test]
fn the_key_set_for_equalising_makes_the_shares_even() {
    let (mut rig, _) = rekeyed();
    rig.key(&key('h'));
    rig.key(&key('e'));
    assert!(shares_even(&rig));
    assert!(rig.view.resize.on);
}

#[test]
fn a_key_turned_off_ends_resizing_as_any_other_key() {
    let (mut rig, [first, second, third]) = rekeyed();
    rig.key(&key('m'));
    assert!(!rig.view.resize.on);
    assert_eq!(rig.view.panes.tree.panes(), [first, second, third]);
}

#[test]
fn the_arrow_left_is_not_resize_lefts_when_another_key_is() {
    let (mut rig, _) = rekeyed();
    press_key(&mut rig, Keysym::Left);
    assert!(!rig.view.resize.on);
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new(), "and is not typed");
}

fn start_resizing(rig: &mut Rig) {
    rig.hold(ctrl_shift());
    rig.key(&key('S'));
    rig.hold(Modifiers::default());
    assert!(rig.view.resize.on);
}

fn discards(rig: &mut Rig) -> bool {
    rig.view.effects().iter().any(|e| matches!(e, Effect::DiscardComposing))
}

#[test]
fn text_from_the_input_method_ends_resizing_or_selecting_and_is_dropped() {
    let (mut rig, [first, ..], _) = three_panes();
    start_resizing(&mut rig);
    rig.view.effects();
    rig.view.input_method("ㅌ".into(), None);
    assert!(!rig.view.resize.on, "composing ends it");
    assert!(rig.view.ime.preedit.is_empty() && discards(&mut rig), "and the input method drops it");
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new(), "nothing reaches the shell");

    start_resizing(&mut rig);
    let panes = rig.view.panes.tree.panes();
    rig.view.input_method(String::new(), Some("ㅡ".into()));
    assert!(!rig.view.resize.on && discards(&mut rig));
    assert_eq!(rig.view.panes.tree.panes(), panes, "not taken for m");
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new());

    rig.view.input_method("가".into(), None);
    start_resizing(&mut rig);
    assert_eq!(rig.inputs(), ["가".as_bytes().to_vec()], "what was composed before goes to the pane first");
    assert!(rig.view.ime.preedit.is_empty() && discards(&mut rig));
    press_key(&mut rig, Keysym::Escape);

    rig.view.focus_pane(first);
    rig.view.toggle_select();
    assert!(rig.view.pane().select.is_some());
    rig.view.input_method("ㅗ".into(), None);
    assert!(rig.view.pane().select.is_none() && discards(&mut rig), "selecting with the keys too");
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new());
}

#[test]
fn closing_a_zoomed_pane_resizes_only_those_left_once() {
    let (mut rig, [first, second, third], conns) = three_panes();
    rig.view.focus_pane(first);
    rig.view.perform(bindings::Action::ZoomPane);
    rig.requests();
    rig.view.close_focused();
    assert!(!rig.view.panes.zoomed && !rig.view.alone(), "zoom ends");
    assert_eq!(rig.view.panes.tree.panes(), [second, third]);
    assert_eq!(rig.requests_on(conns[0]), [Request::Detach], "the pane closing is not resized");
    assert_eq!(sizes(&mut rig, conns[1]), [rig.view.grid_of(second)]);
    assert_eq!(sizes(&mut rig, conns[2]), [rig.view.grid_of(third)]);
}

#[test]
fn resizing_ends_and_tells_the_sizes_when_the_keys_go_elsewhere() {
    let (mut rig, [first, second, _], conns) = three_panes();
    let mut times = 0;
    let mut pending = |rig: &mut Rig| {
        start_resizing(rig);
        times += 1;
        press_key(rig, if times % 2 == 1 { Keysym::Right } else { Keysym::Left });
        assert!(rig.view.resize.settle.is_some());
        rig.requests();
    };
    pending(&mut rig);
    rig.view.focus(false);
    assert!(!rig.view.resize.on && rig.view.resize.settle.is_none(), "the window losing focus");
    assert!(resized(&mut rig, conns[0]), "the sizes told at once");
    rig.view.focus(true);

    pending(&mut rig);
    rig.view.focus_pane(second);
    assert!(!rig.view.resize.on);
    assert!(resized(&mut rig, conns[0]), "the keys moving to another pane tell them too");
    rig.view.focus_pane(first);

    for away in [View::side_focus as fn(&mut View), View::open_palette, View::open_settings] {
        pending(&mut rig);
        away(&mut rig.view);
        assert!(!rig.view.resize.on && resized(&mut rig, conns[0]));
        rig.view.palette = None;
        rig.view.page = None;
        rig.view.side_unfocus();
    }

    pending(&mut rig);
    let s = rig.view.shared.scale;
    let line = rig.view.arranged().borders[0].line;
    left_press(&mut rig, ((line.x as f64) / s, 200.0));
    assert!(!rig.view.resize.on, "a border dragged");
}

#[test]
fn a_key_let_go_while_resizing_or_the_one_that_ended_it_is_not_sent() {
    let (mut rig, ..) = three_panes();
    let kitty = Modes { kitty: proto::kitty::EVENT_TYPES | proto::kitty::ALL_AS_ESCAPES, ..Modes::default() };
    rig.notice(Notice::Screen(screen(&["$ "], kitty)));
    rig.requests();
    start_resizing(&mut rig);
    press_key(&mut rig, Keysym::Right);
    rig.key_release(&Key { keysym: Keysym::Right, utf8: None });
    rig.key(&key('x'));
    assert!(!rig.view.resize.on);
    rig.key_release(&key('x'));
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new(), "neither let go is sent");
    rig.key(&key('y'));
    rig.key_release(&key('y'));
    assert_eq!(rig.inputs().len(), 2, "after it, pressed and let go");
}

#[test]
fn a_window_too_short_for_the_stack_shows_the_focused_pane_alone() {
    let (mut rig, [_, _, third], _) = three_panes();
    let fonts = &rig.view.shared.fonts;
    let (w, h) = rig.view.panes.tree.least((fonts.cell_width, fonts.cell_height), rig.view.pad(), fonts.cell_height);
    let s = rig.view.shared.scale;
    assert!(w < 1600.0, "wide enough");
    rig.view.set_size((800, (h as f64 / s).round() as u32 + 2));
    assert!(!rig.view.alone());
    rig.view.set_size((800, (h as f64 / s).round() as u32 - 4));
    assert!(rig.view.narrow() && rig.view.alone(), "too short");
    assert_eq!(shown(&rig), [third]);
}

#[test]
fn the_panes_begin_at_the_sidebars_line_as_at_a_border() {
    let mut rig = panes_in(Rig::sided(Start::New(None)), false);
    split_by_key(&mut rig, "t");
    rig.requests();
    let cols = rig.view.side_cols();
    assert!(cols > 0);
    let fonts = &rig.view.shared.fonts;
    let last = (rig.view.pad() + (cols - 1) as f32 * fonts.cell_width, 0.0, fonts.cell_width, fonts.cell_height);
    let crate::boxes::Shape::Rect(x, _, w, ..) = crate::boxes::shapes('│', last).unwrap()[0] else { panic!("a line") };
    let a = rig.view.arrangement();
    let left = a.tiles.tiles.iter().map(|(_, t)| t).min_by(|p, q| p.rect.x.total_cmp(&q.rect.x)).unwrap();
    assert_eq!(left.rect.x, x, "the left pane begins at the sidebar's line, which lies on it");
    assert!(w <= rig.view.pad());
    let header = left.header.expect("a header");
    assert_eq!(header.x, left.rect.x, "its header is not cut");
    let right = a.tiles.tiles.iter().map(|(_, t)| t).max_by(|p, q| p.rect.x.total_cmp(&q.rect.x)).unwrap();
    let border = a.tiles.borders[0].line;
    assert_eq!((right.rect.x, right.text.x - border.x), (border.x, left.text.x - x), "as a pane begins at a border");
    assert!(rig.view.chrome(&a).iter().all(|l| l.rect.x >= x), "nothing over the sidebar");
}

#[test]
fn styled_headers_keep_their_height_as_the_terminal_zoom_changes() {
    let (mut rig, ids, _) = three_panes();
    rig.view.set_size((1600, 1000));
    rig.view.set_scale(1.5);
    for style in [config::Style::Editorial, config::Style::Workstation] {
        rig.view.shared.config.style = style;
        rig.view.set_font_size(12.0);
        let h = tile_of(&rig, ids[0]).header.unwrap().h;
        let top = rig.view.bar_height();
        let rows = rig.view.grid_of(ids[0]).rows;
        rig.view.set_font_size(20.0);
        assert!(rig.view.grid_of(ids[0]).rows < rows);
        assert_eq!(rig.view.bar_height(), top);
        let header = tile_of(&rig, ids[0]).header.unwrap();
        assert_eq!(header.h, h);
        let hit = rig.view.header_at(middle(&rig, drag::close_button(header))).unwrap();
        assert!(hit.close && hit.pane == ids[0]);
    }
}
