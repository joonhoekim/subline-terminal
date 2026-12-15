//! Dragging among the panes: headers, borders, docking, and scrolling the pane under the pointer.

use super::*;

#[test]
fn a_pane_dragged_by_its_header_onto_anothers_middle_swaps_and_only_the_two_are_resized() {
    let (mut rig, [first, second, third], conns) = three_panes();
    let (master, bottom) = (tile_of(&rig, first), tile_of(&rig, third));
    let from = on_header(&rig, first, 0.3);
    left_press(&mut rig, from);
    assert_eq!(rig.view.panes.focus, first, "the press gives it the keys");
    rig.pointer((from.0 + 2.0, from.1), Pointer::Motion);
    assert!(rig.view.dock_zone().is_none(), "not dragged before it moves 4 pixels");
    let over = middle(&rig, bottom.body);
    rig.pointer(over, Pointer::Motion);
    let zone = rig.view.dock_zone().expect("a place to dock");
    assert_eq!(zone, panes::Zone { dock: panes::Dock::Swap(third), place: Ok(bottom.rect) });
    let shown = rig.view.chrome(&rig.view.arrangement());
    let cursor = rig.view.shared.palette.cursor;
    let zone = |l: &&Label| l.bg == cursor && l.alpha < 1.0;
    let last = shown.last().unwrap();
    assert!(zone(&last) && last.rect == bottom.rect, "where it would go, over the panes");
    assert!(rig.requests().is_empty(), "nothing told while it is dragged");
    left_release(&mut rig, over);
    assert_eq!(rig.view.panes.tree.panes(), [third, second, first]);
    assert_eq!((tile_of(&rig, first).rect, tile_of(&rig, third).rect), (bottom.rect, master.rect));
    assert_eq!(rig.view.panes.focus, first, "the keys stay");
    assert!(resized(&mut rig, conns[0]) && resized(&mut rig, conns[2]));
    assert!(!resized(&mut rig, conns[1]), "the pane whose size stayed is not told");
    assert!(!rig.view.chrome(&rig.view.arrangement()).iter().any(|l| zone(&l)), "the place no longer shown");
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new());
}

#[test]
fn a_stack_pane_dropped_on_the_areas_left_edge_takes_a_third_of_it() {
    let (mut rig, [first, second, third], conns) = three_panes();
    // Wide enough that a third of the area and the stack's share of the rest keep 20 columns.
    rig.view.set_size((1400, 400));
    rig.requests();
    let grids = |rig: &Rig| [first, second, third].map(|id| rig.view.grid_of(id));
    let before = grids(&rig);
    let area = rig.view.area();
    let s = rig.view.shared.scale;
    let from = on_header(&rig, third, 0.3);
    left_press(&mut rig, from);
    let edge = ((area.x as f64) / s + 5.0, (area.y + area.h / 2.0) as f64 / s);
    rig.pointer(edge, Pointer::Motion);
    assert_eq!(rig.view.dock_zone().map(|z| z.dock), Some(panes::Dock::Edge(panes::Side::Left)), "the band comes before the master under it");
    assert!(rig.view.dock_zone().is_some_and(|z| z.place.is_ok()), "room for it there");
    left_release(&mut rig, edge);
    assert_eq!(rig.view.panes.tree.panes(), [third, first, second]);
    let Some(panes::Node::Split { dir: panes::Dir::Row, children }) = Some(rig.view.panes.tree.root()) else { panic!("{:?}", rig.view.panes.tree.root()) };
    assert_eq!(children.len(), 3);
    assert!((children[0].0 - 1.0 / 3.0).abs() < 1e-4, "{children:?}");
    let after = grids(&rig);
    for i in 0..3 {
        assert_eq!(resized(&mut rig, conns[i]), before[i] != after[i], "pane {i} told its size only when it changed");
    }
}

#[test]
fn escape_or_a_place_outside_the_panes_puts_the_dragged_pane_back() {
    let (mut rig, [first, _, third], _) = three_panes();
    let before = rig.view.panes.tree.panes();
    let from = on_header(&rig, third, 0.3);
    left_press(&mut rig, from);
    let over = middle(&rig, tile_of(&rig, first).body);
    rig.pointer(over, Pointer::Motion);
    assert!(rig.view.dock_zone().is_some());
    press_key(&mut rig, Keysym::Escape);
    assert!(rig.view.dock_zone().is_none());
    left_release(&mut rig, over);
    assert_eq!(rig.view.panes.tree.panes(), before);
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new(), "Esc is not typed");
    let from = on_header(&rig, third, 0.3);
    left_press(&mut rig, from);
    rig.pointer(over, Pointer::Motion);
    rig.pointer((over.0, -20.0), Pointer::Motion);
    assert!(rig.view.dock_zone().is_none(), "above the window");
    left_release(&mut rig, (over.0, -20.0));
    assert_eq!(rig.view.panes.tree.panes(), before);
}

#[test]
fn a_press_on_a_header_only_gives_the_keys_and_its_button_closes_the_pane() {
    let (mut rig, [first, second, third], conns) = three_panes();
    let mouse = || Notice::Screen(screen(&["$ "], Modes { mouse: true, sgr_mouse: true, ..Modes::default() }));
    for id in [first, third] {
        let conn = rig.view.panes.all[&id].conn.id();
        rig.view.notice(conn, mouse());
    }
    rig.requests();
    let on = on_header(&rig, third, 0.3);
    left_press(&mut rig, on);
    left_release(&mut rig, on);
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new(), "the focused pane's program hears nothing of a press on its header");
    rig.pointer(on_header(&rig, first, 0.3), Pointer::Press(Some(mouse::Button::Right)));
    assert_eq!(rig.view.panes.focus, first);
    assert!(rig.view.pointer.menu.is_none(), "no menu over a header");
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new());
    let close = drag::close_button(tile_of(&rig, second).header.unwrap());
    let at = middle(&rig, close);
    left_press(&mut rig, at);
    assert_eq!(rig.view.panes.tree.panes(), [first, third], "the pane closed, not just focused");
    assert_eq!(rig.requests_on(conns[1]), [Request::Detach]);
    assert_eq!(rig.view.panes.focus, first);
}

#[test]
fn a_border_dragged_resizes_its_two_panes_when_let_go_and_pressed_twice_evens_them() {
    let mut rig = stack_rig();
    let first = rig.view.panes.focus;
    let two = split_by_key(&mut rig, "t");
    let second = rig.view.panes.focus;
    rig.requests();
    let s = rig.view.shared.scale;
    let line = rig.view.arranged().borders[0].line;
    let (cols, others) = (tile_of(&rig, first).cols, tile_of(&rig, second).cols);
    let at = ((line.x as f64) / s + 3.0, 200.0);
    left_press(&mut rig, at);
    assert_eq!(rig.view.panes.focus, second, "a border gives no pane the keys");
    rig.pointer((at.0 - 100.0, at.1), Pointer::Motion);
    let narrower = tile_of(&rig, first).cols;
    assert!(narrower < cols && tile_of(&rig, second).cols > others, "drawn at the new sizes: {narrower} of {cols}");
    assert!(rig.requests().is_empty(), "not told while dragged");
    left_release(&mut rig, (at.0 - 100.0, at.1));
    assert!(rig.requests_on(1).contains(&Request::Resize(rig.view.grid_of(first))));
    assert!(rig.requests_on(two).contains(&Request::Resize(rig.view.grid_of(second))));
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new());
    let line = rig.view.arranged().borders[0].line;
    let at = ((line.x as f64) / s, 200.0);
    for _ in 0..2 {
        left_press(&mut rig, at);
        left_release(&mut rig, at);
    }
    let panes::Node::Split { children, .. } = rig.view.panes.tree.root() else { panic!("a split") };
    assert!((children[0].0 - rig.view.shared.config.tiling.share).abs() < 1e-4, "the master's share again: {children:?}");
    assert_eq!(tile_of(&rig, first).cols, cols);
}

fn shapes(rig: &mut Rig) -> Vec<PointerShape> {
    rig.view.effects().into_iter().filter_map(|e| if let Effect::Pointer(s) = e { Some(s) } else { None }).collect()
}

/// A window of three panes in master stack: the master's border and a border of the stack as
/// lines, and a point inside the first pane.
fn bordered() -> (Rig, Rect, Rect, (f64, f64)) {
    let mut rig = panes_rig(false);
    let first = rig.view.panes.focus;
    split_by_key(&mut rig, "t");
    split_by_key(&mut rig, "u");
    rig.view.effects();
    let s = rig.view.shared.scale;
    let borders = rig.view.arranged().borders;
    let upright = borders.iter().find(|b| b.line.w <= b.line.h).expect("the master's border").line;
    let level = borders.iter().find(|b| b.line.w > b.line.h).expect("a border in the stack").line;
    let tile = rig.view.arranged().tiles.iter().find(|(id, _)| *id == first).map(|(_, t)| t.text).expect("the first pane");
    let inside = ((tile.x + tile.w / 2.0) as f64 / s, (tile.y + tile.h / 2.0) as f64 / s);
    (rig, upright, level, inside)
}

/// A surface point a third of the way along `line`, not at its middle, where the upright border
/// meets a header of the stack.
fn on(rig: &Rig, line: Rect) -> (f64, f64) {
    let s = rig.view.shared.scale;
    ((line.x + line.w * 0.3) as f64 / s, (line.y + line.h * 0.3) as f64 / s)
}

#[test]
fn the_pointer_over_the_masters_border_shows_columns_once() {
    let (mut rig, upright, ..) = bordered();
    rig.pointer(on(&rig, upright), Pointer::Motion);
    assert_eq!(shapes(&mut rig), [PointerShape::Columns]);
    rig.pointer(on(&rig, upright), Pointer::Motion);
    assert_eq!(shapes(&mut rig), [], "told once");
}

#[test]
fn a_header_lies_right_under_a_border_of_the_stack_and_the_border_is_taken_from_above_it() {
    let (mut rig, _, level, _) = bordered();
    let s = rig.view.shared.scale;
    rig.pointer((on(&rig, level).0, (level.y - 2.0) as f64 / s), Pointer::Motion);
    assert_eq!(shapes(&mut rig), [PointerShape::Rows]);
}

#[test]
fn the_pointer_off_a_border_shows_the_usual_shape() {
    let (mut rig, upright, _, inside) = bordered();
    rig.pointer(on(&rig, upright), Pointer::Motion);
    shapes(&mut rig);
    rig.pointer(inside, Pointer::Motion);
    assert_eq!(shapes(&mut rig), [PointerShape::Usual]);
}

#[test]
fn a_border_held_keeps_its_shape_wherever_the_pointer_goes_until_let_go() {
    let (mut rig, upright, _, inside) = bordered();
    rig.pointer(inside, Pointer::Motion);
    shapes(&mut rig);
    let held = on(&rig, upright);
    left_press(&mut rig, held);
    rig.pointer(inside, Pointer::Motion);
    assert_eq!(shapes(&mut rig), [PointerShape::Columns]);
    left_release(&mut rig, inside);
    assert_eq!(shapes(&mut rig), [PointerShape::Usual]);
}

#[test]
fn the_pointer_over_the_lists_right_edge_shows_columns_and_off_the_window_the_usual_shape() {
    let mut rig = beside_sidebar(&[]);
    let s = rig.view.shared.scale;
    let cw = rig.view.shared.fonts.cell_width as f64;
    let edge = ((rig.view.pad() as f64 + (rig.view.side_cols() as f64 - 0.5) * cw) / s, 200.0);
    rig.view.effects();
    rig.pointer(edge, Pointer::Motion);
    assert_eq!(shapes(&mut rig), [PointerShape::Columns]);
    rig.pointer(edge, Pointer::Leave);
    assert_eq!(shapes(&mut rig), [PointerShape::Usual]);
}

#[test]
fn a_finger_takes_a_border_from_further_than_the_pointer() {
    let mut rig = panes_rig(false);
    split_by_key(&mut rig, "t");
    let s = rig.view.shared.scale;
    let line = rig.view.arranged().borders[0].line;
    let near = ((line.x as f64) / s - 9.0, 200.0);
    assert!(rig.view.border_at(near, By::Finger).is_some() && rig.view.border_at(near, By::Pointer).is_none());
    let before = tile_of(&rig, rig.view.panes.focus).cols;
    rig.view.touch_down(0, near);
    rig.view.touch_motion(0, 10, (near.0 + 60.0, near.1));
    rig.view.touch_up(0, 20);
    assert!(tile_of(&rig, rig.view.panes.focus).cols < before, "the right pane narrower");
}

#[test]
fn a_finger_held_on_a_header_drags_the_pane_to_dock() {
    let (mut rig, [first, second, third], _) = three_panes();
    let on = on_header(&rig, second, 0.3);
    rig.view.touch_down(0, on);
    let (id, hold) = hold_asked(&mut rig).unwrap();
    rig.view.touch_motion(0, 10, (on.0 + 3.0, on.1));
    assert!(rig.view.dock_zone().is_none(), "not before the hold");
    rig.view.hold_elapsed(id, hold);
    assert_eq!(rig.view.panes.focus, second);
    let area = rig.view.area();
    let bottom = (on.0, (area.bottom() as f64) / rig.view.shared.scale - 10.0);
    rig.view.touch_motion(0, 20, bottom);
    assert_eq!(rig.view.dock_zone().map(|z| z.dock), Some(panes::Dock::Edge(panes::Side::Bottom)), "24 pixels from the edge for a finger");
    rig.view.touch_up(0, 30);
    assert_eq!(rig.view.panes.tree.panes(), [first, third, second]);
    assert!(rig.view.panes.all.values().all(|p| p.selection.is_none()), "nothing selected by the hold");
    assert!(rig.view.pointer.menu.is_none());
}

#[test]
fn the_wheel_and_a_finger_scroll_the_pane_under_them_and_the_keys_stay() {
    let mut rig = panes_rig(false);
    let first = rig.view.panes.focus;
    let two = split_by_key(&mut rig, "t");
    let second = rig.view.panes.focus;
    rig.view.focus_pane(first);
    let full = Notice::Screen(screen(&["$ "], Modes { alt_screen: true, ..Modes::default() }));
    rig.view.notice(rig.view.panes.all[&second].conn.id(), full);
    rig.requests();
    let over = middle(&rig, tile_of(&rig, second).body);
    rig.pointer(over, Pointer::Motion);
    rig.pointer(over, Pointer::Axis { horizontal: 0.0, vertical: 0.0, discrete: 1 });
    let arrows = |r: Vec<Request>| r.into_iter().filter(|r| matches!(r, Request::Input(_))).count();
    assert_eq!((arrows(rig.requests_on(1)), arrows(rig.requests_on(two))), (0, 3), "three lines down, as arrows, to the pane under the pointer");
    assert_eq!(rig.view.panes.focus, first);
    rig.view.touch_down(0, over);
    rig.view.touch_motion(0, 10, (over.0, over.1 - 40.0));
    rig.view.touch_motion(0, 20, (over.0, over.1 - 80.0));
    rig.view.touch_up(0, 30);
    assert_eq!(arrows(rig.requests_on(1)), 0);
    assert!(arrows(rig.requests_on(two)) > 0, "the finger's pane scrolled");
    assert_eq!(rig.view.panes.focus, first, "scrolling does not move the keys");
}

#[test]
fn a_finger_on_the_close_button_of_a_pane_below_a_border_closes_it() {
    let (mut rig, [first, second, third], conns) = three_panes();
    let header = tile_of(&rig, third).header.unwrap();
    let border = rig.view.arranged().borders.iter().find(|b| b.node == [1]).unwrap().line;
    assert!((header.y - border.y).abs() < 2.0, "the border above lies on its header");
    let close = middle(&rig, drag::close_button(header));
    rig.view.touch_down(0, close);
    rig.view.touch_up(0, 10);
    assert_eq!(rig.view.panes.tree.panes(), [first, second], "closed, its border not taken");
    assert_eq!(rig.requests_on(conns[2]), [Request::Detach]);
    let on = on_header(&rig, first, 0.3);
    rig.view.effects();
    rig.view.touch_down(0, on);
    let (id, hold) = hold_asked(&mut rig).unwrap();
    rig.view.hold_elapsed(id, hold);
    assert!(
        matches!(rig.view.pointer.grab, Some(Grab::Dock { pane, .. }) if pane == first),
        "the master's header held drags it, the root border beside it notwithstanding"
    );
}

#[test]
fn another_press_while_a_pane_is_dragged_puts_it_back() {
    let (mut rig, [first, second, third], _) = three_panes();
    let before = rig.view.panes.tree.panes();
    let from = on_header(&rig, third, 0.3);
    left_press(&mut rig, from);
    let over = middle(&rig, tile_of(&rig, first).body);
    rig.pointer(over, Pointer::Motion);
    assert!(rig.view.dock_zone().is_some());
    let elsewhere = middle(&rig, tile_of(&rig, second).body);
    rig.pointer(elsewhere, Pointer::Press(Some(mouse::Button::Right)));
    assert_eq!(rig.view.panes.focus, second);
    assert!(rig.view.dock_zone().is_none(), "the drag ended");
    rig.pointer(elsewhere, Pointer::Release(Some(mouse::Button::Right)));
    left_release(&mut rig, over);
    assert_eq!(rig.view.panes.tree.panes(), before, "nothing docked");
}

#[test]
fn the_window_losing_focus_ends_a_drag_and_a_change_to_the_tree_lets_go_of_a_border() {
    let (mut rig, [first, _, third], conns) = three_panes();
    let before = rig.view.panes.tree.panes();
    let from = on_header(&rig, third, 0.3);
    left_press(&mut rig, from);
    let over = middle(&rig, tile_of(&rig, first).body);
    rig.pointer(over, Pointer::Motion);
    rig.view.focus(false);
    assert!(rig.view.pointer.grab.is_none());
    left_release(&mut rig, over);
    assert_eq!(rig.view.panes.tree.panes(), before, "nothing docked");

    let s = rig.view.shared.scale;
    let line = rig.view.arranged().borders[0].line;
    // Beside the upper of the stack, below its header.
    let at = ((line.x as f64) / s + 1.0, 100.0);
    left_press(&mut rig, at);
    rig.pointer((at.0 - 60.0, at.1), Pointer::Motion);
    rig.requests();
    rig.view.focus(false);
    assert!(rig.view.pointer.grab.is_none());
    assert!(resized(&mut rig, conns[0]), "the border left where it was dragged, the panes told");

    let line = rig.view.arranged().borders[0].line;
    let at = ((line.x as f64) / s + 1.0, 100.0);
    left_press(&mut rig, at);
    assert!(matches!(rig.view.pointer.grab, Some(Grab::Border { .. })));
    rig.view.perform(bindings::Action::RetilePanes);
    assert!(rig.view.pointer.grab.is_none(), "its place in the tree may be another's after");
}

#[test]
fn a_trackpads_two_fingers_scroll_a_pane_from_its_header() {
    let (mut rig, [first, second, _], conns) = three_panes();
    let full = Notice::Screen(screen(&["$ "], Modes { alt_screen: true, ..Modes::default() }));
    rig.view.notice(rig.view.panes.all[&second].conn.id(), full);
    rig.requests();
    let on = on_header(&rig, second, 0.3);
    rig.view.pan_begin(on);
    rig.view.pan_by((0.0, -40.0), 10);
    rig.view.pan_by((0.0, -40.0), 20);
    rig.view.pan_end(30);
    assert!(rig.requests_on(conns[1]).iter().any(|r| matches!(r, Request::Input(_))), "scrolled as the wheel does");
    assert_ne!(rig.view.panes.focus, first);
}

/// A session in the list pressed at `from`, dragged to `to` and let go there.
fn drag_in(rig: &mut Rig, from: (f64, f64), to: (f64, f64)) {
    left_press(rig, from);
    rig.pointer(to, Pointer::Motion);
    left_release(rig, to);
}

#[test]
fn a_session_dragged_from_the_list_onto_a_panes_side_opens_there_in_its_group_and_takes_the_keys() {
    let (mut rig, at) = three_beside();
    let first = rig.view.panes.focus;
    let body = tile_of(&rig, first).body;
    let right = ((body.x + body.w * 0.9) as f64 / 2.0, (body.y + body.h * 0.5) as f64 / 2.0);
    let c = at(&rig, "c");
    left_press(&mut rig, c);
    rig.pointer(right, Pointer::Motion);
    let zone = rig.view.dragged_in_zone().expect("a place on the panes");
    assert_eq!(zone.1.dock, panes::Dock::Beside(first, panes::Side::Right));
    let cursor = rig.view.shared.palette.cursor;
    let shown = rig.view.chrome(&rig.view.arrangement());
    assert!(shown.iter().any(|l| l.bg == cursor && l.alpha < 1.0 && Ok(l.rect) == zone.1.place), "where it would go, over the panes");
    assert!(rig.requests().is_empty(), "nothing asked while it is dragged");
    left_release(&mut rig, right);
    let asked = rig.requests();
    assert_eq!(rig.view.panes.all.len(), 2);
    let new = rig.view.panes.focus;
    assert_ne!(new, first, "the new pane takes the keys");
    assert_eq!(rig.view.panes.tree.panes(), [first, new], "at the right of the pane it was dropped on");
    assert_eq!(attach_asked(&asked).as_deref(), Some("c"));
    assert_eq!((parents(&asked), moves(&asked)), (vec![(3, Some(1))], vec![]), "under s, the pane's session");
    assert!(!rig.view.sidebar.list.moving(), "no place taken in the list");
}

#[test]
fn a_session_dropped_in_a_panes_middle_is_shown_there_and_one_shown_here_docks_its_pane() {
    let (mut rig, at) = three_beside();
    let first = rig.view.panes.focus;
    let area = rig.view.area();
    let edge = ((area.x as f64) / 2.0 + 10.0, (area.y + area.h / 2.0) as f64 / 2.0);
    let from = at(&rig, "c");
    drag_in(&mut rig, from, edge);
    let c = rig.view.panes.focus;
    assert_eq!(rig.view.panes.tree.panes(), [c, first], "along the left side");
    assert_eq!(parents(&rig.requests()), [(3, Some(1))], "from the focused pane, along a side");

    let over = middle(&rig, tile_of(&rig, first).body);
    let from = at(&rig, "b");
    drag_in(&mut rig, from, over);
    assert_eq!((rig.view.panes.focus, rig.view.panes.all.len()), (first, 2), "the pane it was dropped on shows it, with the keys");
    assert_eq!(attach_asked(&rig.requests_on(1)).as_deref(), Some("b"), "on that pane's connection");
    assert_eq!(parents(&rig.requests()), [(2, Some(1))], "under the group of the pane it went to");

    let body = tile_of(&rig, first).body;
    let right = ((body.x + body.w * 0.9) as f64 / 2.0, (body.y + body.h * 0.5) as f64 / 2.0);
    let from = at(&rig, "c");
    drag_in(&mut rig, from, right);
    let asked = rig.requests();
    assert_eq!(rig.view.panes.tree.panes(), [first, c], "c's pane docked at the right of b's");
    assert_eq!((attach_asked(&asked), parents(&asked)), (None, vec![]), "its session and parent as they were");
}

#[test]
fn a_finger_drags_a_session_from_the_list_onto_the_panes() {
    let (mut rig, at) = three_beside();
    let first = rig.view.panes.focus;
    let body = tile_of(&rig, first).body;
    let below = ((body.x + body.w * 0.5) as f64 / 2.0, (body.y + body.h * 0.9) as f64 / 2.0);
    rig.view.touch_down(1, at(&rig, "b"));
    let (id, hold) = hold_asked(&mut rig).expect("a hold asked for");
    rig.view.hold_elapsed(id, hold);
    rig.view.touch_motion(1, 300, below);
    assert_eq!(rig.view.dragged_in_zone().map(|z| z.1.dock), Some(panes::Dock::Beside(first, panes::Side::Bottom)));
    rig.view.touch_up(1, 600);
    assert_eq!(rig.view.panes.tree.panes(), [first, rig.view.panes.focus]);
    assert_eq!(rig.view.panes.all[&rig.view.panes.focus].name, "b");
}
