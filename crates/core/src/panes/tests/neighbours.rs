use super::*;

#[test]
fn a_neighbour_in_a_stack_at_the_right_is_across_the_edge_the_one_focused_last_first() {
    let l = stacked(5);
    let a = l.arrange(ROOM);
    assert_eq!(a.neighbour(1, Side::Right, &[4, 1, 2]), Some(4));
    assert_eq!(a.neighbour(1, Side::Right, &[]), Some(2), "none focused: the first in front order");
    assert_eq!(a.neighbour(3, Side::Left, &[]), Some(1));
    assert_eq!((a.neighbour(3, Side::Top, &[]), a.neighbour(3, Side::Bottom, &[])), (Some(2), Some(4)));
    assert_eq!((a.neighbour(2, Side::Top, &[]), a.neighbour(3, Side::Right, &[]), a.neighbour(1, Side::Left, &[])), (None, None, None));
}

#[test]
fn a_neighbour_in_a_stack_below_is_across_the_edge_the_one_focused_last_first() {
    let a = stacked_as(BELOW, 4).arrange(ROOM);
    assert_eq!((a.neighbour(1, Side::Bottom, &[4, 1, 2]), a.neighbour(1, Side::Bottom, &[])), (Some(4), Some(2)), "below: under the master");
    assert_eq!((a.neighbour(3, Side::Top, &[]), a.neighbour(3, Side::Left, &[]), a.neighbour(3, Side::Right, &[])), (Some(1), Some(2), Some(4)));
    assert_eq!((a.neighbour(1, Side::Right, &[]), a.neighbour(4, Side::Right, &[]), a.neighbour(3, Side::Bottom, &[])), (None, None, None));
}

#[test]
fn a_neighbour_is_found_along_a_part_of_the_edge() {
    let l = Layout::with_root(Mode::Bsp, split(Dir::Column, vec![(0.5, split(Dir::Row, vec![(0.5, pane(1)), (0.5, pane(2))])), (0.5, pane(3))]));
    let a = l.arrange(ROOM);
    assert_eq!(a.neighbour(3, Side::Top, &[2]), Some(2));
    assert_eq!(a.neighbour(1, Side::Bottom, &[]), Some(3), "along a part of its edge");
}

#[test]
fn next_and_previous_go_round_in_front_order() {
    let l = stacked(3);
    assert_eq!([1, 2, 3].map(|p| l.next(p)), [2, 3, 1]);
    assert_eq!([1, 2, 3].map(|p| l.previous(p)), [3, 1, 2]);
    let one = Layout::new(Mode::MasterStack, 7);
    assert_eq!((one.next(7), one.previous(7)), (7, 7));
    let l = stacked_as(BELOW, 3);
    assert_eq!([1, 2, 3].map(|p| l.next(p)), [2, 3, 1], "below: the master, then the stack from the left");
}
