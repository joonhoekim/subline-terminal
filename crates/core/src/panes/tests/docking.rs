use super::*;

/// A point in pane `p`'s rectangle, `fx` and `fy` of its width and height in.
fn into(l: &Layout<u32>, p: u32, fx: f32, fy: f32) -> (f32, f32) {
    let r = l.arrange(ROOM).tile(p).unwrap().rect;
    (r.x + fx * r.w, r.y + fy * r.h)
}

const BAND: f32 = 12.0;

#[test]
fn a_pane_dropped_on_another_goes_to_the_side_of_the_triangle_under_it_or_swaps_in_the_middle() {
    let l = stacked(3);
    let zone = |fx, fy| l.drop_zone(3, into(&l, 1, fx, fy), BAND, ROOM).map(|z| z.dock);
    assert_eq!(zone(0.1, 0.5), Some(Dock::Beside(1, Side::Left)));
    assert_eq!(zone(0.3, 0.1), Some(Dock::Beside(1, Side::Top)), "nearer the top than the side, for its size");
    assert_eq!(zone(0.2, 0.9), Some(Dock::Beside(1, Side::Bottom)));
    assert_eq!(zone(0.8, 0.45), Some(Dock::Beside(1, Side::Right)));
    assert_eq!(zone(0.3, 0.3), Some(Dock::Swap(1)), "in the middle half across and down");
    assert_eq!(zone(0.7, 0.7), Some(Dock::Swap(1)));
    assert_eq!(zone(0.76, 0.5), Some(Dock::Beside(1, Side::Right)), "out of the middle half");
}

#[test]
fn a_swap_zone_shows_the_other_panes_rectangle() {
    let l = stacked(3);
    let one = l.arrange(ROOM).tile(1).unwrap().rect;
    let swap = l.drop_zone(3, into(&l, 1, 0.5, 0.5), BAND, ROOM).unwrap();
    assert_eq!(swap.place, Ok(one), "swapped, it takes the other's rectangle");
}

#[test]
fn a_side_zone_shows_the_half_of_the_panes_place() {
    let l = stacked(3);
    let one = l.arrange(ROOM).tile(1).unwrap().rect;
    let left = l.drop_zone(3, into(&l, 1, 0.1, 0.5), BAND, ROOM).unwrap();
    let Ok(place) = left.place else { panic!("{left:?}") };
    assert_eq!((place.x, place.y, place.h), (AREA.x, AREA.y, AREA.h), "the left half of the master's place");
    assert!((place.w - one.w / 2.0).abs() <= CELL.0, "{place:?} of {one:?}");
}

#[test]
fn a_pane_docked_beside_the_master_halves_its_place_and_joins_the_roots_row() {
    let mut docked = stacked(3);
    docked.dock(3, Dock::Beside(1, Side::Left), ROOM).unwrap();
    assert_eq!(shape(docked.root()), "row(333:3 334:1 333:2)", "the master's place halved, joining the root's row");
}

#[test]
fn the_areas_edge_takes_a_third_and_comes_before_the_pane_under_it() {
    let l = stacked(3);
    let (x, y) = into(&l, 1, 0.5, 0.5);
    let at_left = |dx: f32| l.drop_zone(2, (AREA.x + dx, y), BAND, ROOM).map(|z| z.dock);
    assert_eq!(at_left(BAND - 1.0), Some(Dock::Edge(Side::Left)), "the master's own side lies in the band");
    assert_eq!(at_left(BAND + 1.0), Some(Dock::Beside(1, Side::Left)));
    assert_eq!(l.drop_zone(2, (x, AREA.bottom() - 2.0), BAND, ROOM).map(|z| z.dock), Some(Dock::Edge(Side::Bottom)));
    assert_eq!(l.drop_zone(2, (AREA.x + 1.0, AREA.bottom() - 5.0), BAND, ROOM).map(|z| z.dock), Some(Dock::Edge(Side::Left)), "the nearer edge");
    assert_eq!(l.drop_zone(2, (x, AREA.y - 1.0), BAND, ROOM), None, "outside the area");
    let zone = l.drop_zone(3, (AREA.x + 1.0, y), BAND, ROOM).unwrap();
    let Ok(place) = zone.place else { panic!("{zone:?}") };
    assert_eq!((place.x, place.h), (AREA.x, AREA.h));
    assert!((place.w - AREA.w / 3.0).abs() <= CELL.0, "a third: {place:?}");
    let mut l = l;
    l.dock(3, Dock::Edge(Side::Left), ROOM).unwrap();
    assert_eq!(shape(l.root()), "row(333:3 445:1 222:2)", "the rest keep their shares of what is left");
}

#[test]
fn with_the_stack_below_a_pane_docks_by_the_rectangles_and_the_shape_follows_the_tree() {
    let l = stacked_as(BELOW, 3);
    assert_eq!(l.drop_zone(3, into(&l, 2, 0.9, 0.5), BAND, ROOM), None, "at the right of the pane it is right of");
    assert_eq!(l.drop_zone(2, (AREA.x + 100.0, AREA.y + 1.0), BAND, ROOM).map(|z| z.dock), Some(Dock::Edge(Side::Top)));
    let mut top = l.clone();
    top.dock(3, Dock::Edge(Side::Top), ROOM).unwrap();
    assert_eq!(shape(top.root()), "column(333:3 445:1 222:2)", "joining the root's column");
    assert_eq!(top.master(), None, "three in the root");
    let mut side = l.clone();
    side.dock(3, Dock::Edge(Side::Left), ROOM).unwrap();
    assert_eq!(shape(side.root()), "row(333:3 667:column(667:1 333:2))");
    assert_eq!(side.master(), Some(3), "a split of two whose first is a pane: the stack at its right now");
    let mut swapped = l;
    swapped.dock(3, Dock::Swap(1), ROOM).unwrap();
    assert_eq!((swapped.master(), swapped.panes()), (Some(3), vec![3, 2, 1]));
}

#[test]
fn nothing_is_dropped_on_the_pane_itself_or_where_the_shape_stays() {
    let l = stacked(3);
    assert_eq!(l.drop_zone(2, into(&l, 2, 0.5, 0.5), BAND, ROOM), None, "on itself");
    assert_eq!(l.drop_zone(2, into(&l, 2, 0.1, 0.5), BAND, ROOM), None, "at its own side");
    assert_eq!(l.drop_zone(3, into(&l, 2, 0.5, 0.9), BAND, ROOM), None, "under the pane it is under already");
    let two = stacked(2);
    assert_eq!(two.drop_zone(2, into(&two, 1, 0.9, 0.5), BAND, ROOM), None, "at the right of the pane it is right of");
    assert_eq!(two.drop_zone(2, (AREA.right() - 1.0, AREA.y + 100.0), BAND, ROOM), None, "the right edge it is at");
    assert_eq!(two.drop_zone(1, (AREA.right() - 1.0, AREA.y + 100.0), BAND, ROOM).map(|z| z.dock), Some(Dock::Edge(Side::Right)));
    assert_eq!(Layout::new(Mode::Bsp, 1).drop_zone(1, (AREA.x + 1.0, AREA.y + 100.0), BAND, ROOM), None, "one pane");
}

#[test]
fn a_drop_that_leaves_a_pane_too_small_is_refused_and_the_tree_kept() {
    let room = Room { area: Rect { x: 0.0, y: 0.0, w: 500.0, h: 600.0 }, ..ROOM };
    let mut l = Layout::with_root(Mode::Bsp, split(Dir::Row, vec![(0.5, pane(1)), (0.5, split(Dir::Column, vec![(0.5, pane(2)), (0.5, pane(3))]))]));
    let r = l.arrange(room).tile(1).unwrap().rect;
    let zone = l.drop_zone(3, (r.x + r.w * 0.9, r.y + r.h * 0.5), BAND, room).unwrap();
    assert_eq!(zone, Zone { dock: Dock::Beside(1, Side::Right), place: Err(Refusal::TooSmall) }, "12 columns each");
    let below = l.drop_zone(3, (r.x + r.w * 0.5, r.y + r.h * 0.9), BAND, room).unwrap();
    assert!(below.place.is_ok(), "below it there is room: {below:?}");
    let before = shape(l.root());
    assert_eq!(l.dock(3, zone.dock, room), Err(Refusal::TooSmall));
    assert_eq!(shape(l.root()), before);
}

#[test]
fn a_pane_dropped_in_from_outside_on_a_lone_pane_takes_its_place_in_the_middle_and_docks_beside_it() {
    let one = Layout::new(Mode::MasterStack, 1);
    let (x, y) = into(&one, 1, 0.5, 0.5);
    let zone = one.drop_in_zone(9, (x, y), BAND, ROOM).unwrap();
    assert_eq!(zone, Zone { dock: Dock::Swap(1), place: Ok(one.arrange(ROOM).tile(1).unwrap().rect) }, "a lone pane's middle: shown there");
    assert_eq!(one.drop_in_zone(9, into(&one, 1, 0.9, 0.5), BAND, ROOM).map(|z| z.dock), Some(Dock::Beside(1, Side::Right)), "beside a lone pane");
    assert_eq!(one.drop_in_zone(9, (AREA.x + 1.0, y), BAND, ROOM).map(|z| z.dock), Some(Dock::Edge(Side::Left)));
    assert_eq!(one.drop_in_zone(9, (x, AREA.y - 1.0), BAND, ROOM), None, "outside the area");
}

#[test]
fn a_pane_dropped_in_from_outside_beside_the_master_shows_the_left_half_of_its_place() {
    let l = stacked(3);
    let left = l.drop_in_zone(9, into(&l, 1, 0.1, 0.5), BAND, ROOM).unwrap();
    let Ok(place) = left.place else { panic!("{left:?}") };
    assert_eq!((left.dock, place.x, place.h), (Dock::Beside(1, Side::Left), AREA.x, AREA.h), "the left half of the master's place");
}

#[test]
fn a_pane_dropped_in_from_outside_beside_a_pane_docks_as_one_split_there() {
    let mut beside = stacked(3);
    beside.split(1, 9, Side::Left, ROOM).unwrap();
    assert_eq!(shape(beside.root()), "row(333:9 334:1 333:column(500:2 500:3))", "as a pane docked there");
}

#[test]
fn a_pane_dropped_in_from_outside_at_the_edge_docks_as_one_at_the_edge() {
    let mut edge = stacked(3);
    edge.edge(9, Side::Left, ROOM).unwrap();
    assert_eq!(shape(edge.root()), "row(333:9 445:1 222:column(500:2 500:3))", "a third along the side, as a pane docked there");
}

#[test]
fn a_pane_dropped_in_from_outside_where_the_panes_would_be_too_small_is_refused() {
    let small = Room { area: Rect { x: 0.0, y: 0.0, w: 500.0, h: 600.0 }, ..ROOM };
    let two = Layout::with_root(Mode::Bsp, split(Dir::Row, vec![(0.5, pane(1)), (0.5, pane(2))]));
    let r = two.arrange(small).tile(1).unwrap().rect;
    let zone = two.drop_in_zone(9, (r.x + r.w * 0.9, r.y + r.h * 0.5), BAND, small).unwrap();
    assert_eq!(zone.place, Err(Refusal::TooSmall), "12 columns each");
}

#[test]
fn a_lone_pane_docked_stays_as_it_is() {
    let mut l = Layout::new(Mode::Bsp, 1);
    assert_eq!(l.dock(1, Dock::Edge(Side::Left), ROOM), Ok(()));
    assert_eq!(l.root(), &pane(1), "not beside itself");
}
