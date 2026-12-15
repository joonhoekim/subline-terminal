use super::*;

#[test]
fn master_stack_puts_each_new_pane_at_the_end_of_the_stack() {
    let mut l = Layout::new(Mode::MasterStack, 1);
    l.add(2, 1, ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(667:1 333:2)");
    l.add(3, 2, ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(667:1 333:column(500:2 500:3))");
    l.add(4, 1, ROOM, MASTER).unwrap();
    l.add(5, 1, ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(667:1 333:column(250:2 250:3 250:4 250:5))", "four added, the stack's heights even");
    assert_eq!((l.master(), l.panes()), (Some(1), vec![1, 2, 3, 4, 5]));
    assert_eq!(l.add(6, 1, ROOM, MASTER), Err(Refusal::TooSmall), "a stack of five has less than five rows each");
    assert_eq!(l.panes(), [1, 2, 3, 4, 5], "left as it was");
}

#[test]
fn with_the_stack_below_each_new_pane_goes_to_the_end_of_the_row_under_the_master() {
    let mut l = Layout::new(Mode::MasterStack, 1);
    l.add(2, 1, ROOM, BELOW).unwrap();
    assert_eq!(shape(l.root()), "column(667:1 333:2)");
    l.add(3, 2, ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "column(667:1 333:row(500:2 500:3))", "the root says where the stack is, not the settings");
    l.add(4, 1, ROOM, BELOW).unwrap();
    assert_eq!(shape(l.root()), "column(667:1 333:row(333:2 334:3 333:4))", "the stack's widths even");
    assert_eq!((l.master(), l.panes()), (Some(1), vec![1, 2, 3, 4]), "front order: the master, then the stack from the left");
    let a = l.arrange(ROOM);
    let (master, stack) = (rect(&a, 1), [2, 3, 4].map(|p| rect(&a, p)));
    assert_eq!((master.x, master.y, master.w), (AREA.x, AREA.y, AREA.w), "the master across the whole width at the top");
    assert!(stack.iter().all(|r| r.y == master.bottom() && r.bottom() == AREA.bottom()), "the stack in one row under it: {stack:?}");
    assert_eq!((stack[0].x, stack[1].x, stack[2].x, stack[2].right()), (AREA.x, stack[0].right(), stack[1].right(), AREA.right()));
    assert_eq!(l.add(5, 1, ROOM, BELOW), Ok(()));
    assert_eq!(l.add(6, 1, ROOM, BELOW), Err(Refusal::TooSmall), "a row of five has less than twenty columns each");
    assert_eq!(l.panes(), [1, 2, 3, 4, 5], "left as it was");
}

#[test]
fn a_new_pane_goes_beside_the_last_child_of_a_root_column() {
    let mut l = Layout::with_root(Mode::MasterStack, split(Dir::Column, vec![(0.5, pane(1)), (0.5, pane(2))]));
    l.add(3, 1, ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "column(500:1 500:row(500:2 500:3))");
}

#[test]
fn with_the_stack_below_a_new_pane_goes_under_the_last_child_of_a_root_row() {
    let mut l = Layout::with_root(Mode::MasterStack, split(Dir::Row, vec![(0.4, pane(1)), (0.3, pane(2)), (0.3, pane(3))]));
    l.add(4, 1, ROOM, BELOW).unwrap();
    assert_eq!(shape(l.root()), "row(400:1 300:2 300:column(500:3 500:4))");
}

#[test]
fn a_new_pane_goes_beside_the_last_child_of_a_root_column_whatever_its_first_child_is() {
    let top = split(Dir::Row, vec![(0.5, pane(1)), (0.5, pane(2))]);
    let mut l = Layout::with_root(Mode::MasterStack, split(Dir::Column, vec![(0.4, top), (0.3, pane(3)), (0.3, pane(4))]));
    l.add(5, 1, ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "column(400:row(500:1 500:2) 300:3 300:row(500:4 500:5))");
}

#[test]
fn closing_the_master_promotes_the_first_of_the_stack() {
    let mut l = stacked(5);
    assert!(l.close(1));
    assert_eq!(shape(l.root()), "row(667:2 333:column(333:3 334:4 333:5))");
    assert!(l.close(4), "one of the stack");
    assert_eq!(shape(l.root()), "row(667:2 333:column(500:3 500:5))");
    assert!(l.close(2));
    assert_eq!(shape(l.root()), "row(667:3 333:5)");
    assert!(l.close(3));
    assert_eq!(shape(l.root()), "5");
    assert!(!l.close(5), "the last pane stays");
    assert!(!l.close(9));
}

#[test]
fn a_master_whose_stack_begins_with_a_split_takes_the_splits_first_pane() {
    let stack = split(Dir::Column, vec![(0.5, split(Dir::Row, vec![(0.5, pane(2)), (0.5, pane(3))])), (0.5, pane(4))]);
    let mut l = Layout::with_root(Mode::MasterStack, split(Dir::Row, vec![(0.6, pane(1)), (0.4, stack)]));
    assert!(l.close(1));
    assert_eq!(shape(l.root()), "row(600:2 400:column(500:3 500:4))");
}

#[test]
fn with_the_stack_below_closing_the_master_promotes_the_stacks_leftmost() {
    let mut l = stacked_as(BELOW, 5);
    assert!(l.move_border(&[], 0, AREA.y + 0.5 * AREA.h, ROOM), "the master's share changed");
    let Node::Split { children, .. } = l.root().clone() else { panic!("a split") };
    assert!(l.close(1));
    let Node::Split { dir, children: after } = l.root() else { panic!("a split") };
    assert_eq!((*dir, after[0].0, &after[0].1), (Dir::Column, children[0].0, &pane(2)), "the master's place and share to the stack's first");
    assert_eq!((l.master(), l.panes()), (Some(2), vec![2, 3, 4, 5]));
    assert!(l.close(4), "one of the stack");
    assert_eq!(l.panes(), [2, 3, 5]);
    assert!(l.close(2));
    assert!(l.close(3));
    assert_eq!(shape(l.root()), "5");
    let stack = split(Dir::Row, vec![(0.5, split(Dir::Column, vec![(0.5, pane(2)), (0.5, pane(3))])), (0.5, pane(4))]);
    let mut l = Layout::with_root(Mode::MasterStack, split(Dir::Column, vec![(0.6, pane(1)), (0.4, stack)]));
    assert!(l.close(1));
    assert_eq!(shape(l.root()), "column(600:2 400:row(500:3 500:4))", "a stack that begins with a split gives that split's first");
}

#[test]
fn out_of_master_stack_shape_closing_shares_in_proportion_and_there_is_no_master() {
    let root = split(Dir::Column, vec![(0.7, split(Dir::Row, vec![(0.6, pane(1)), (0.4, pane(2))])), (0.3, pane(3))]);
    let mut l = Layout::with_root(Mode::MasterStack, root.clone());
    assert_eq!(l.master(), None, "the first of the two is not a pane");
    assert_eq!(l.promote(2), Err(Refusal::NotMasterStack));
    assert_eq!(l.root(), &root, "promote changed nothing");
    l.equalize(ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "column(500:row(500:1 500:2) 500:3)", "no master's share");
    let mut l = Layout::with_root(Mode::MasterStack, root);
    assert!(l.close(1));
    assert_eq!(shape(l.root()), "column(700:2 300:3)");
    let mut l = Layout::with_root(Mode::MasterStack, split(Dir::Row, vec![(0.5, pane(1)), (0.3, pane(2)), (0.2, pane(3))]));
    assert_eq!(l.promote(2), Err(Refusal::NotMasterStack), "a row of three");
    assert!(l.close(1), "not a master: no promotion");
    assert_eq!(shape(l.root()), "row(600:2 400:3)");
    let mut l = Layout::with_root(Mode::MasterStack, split(Dir::Column, vec![(0.5, pane(1)), (0.3, pane(2)), (0.2, pane(3))]));
    assert_eq!((l.master(), l.promote(2)), (None, Err(Refusal::NotMasterStack)), "a column of three");
}

#[test]
fn in_auto_the_first_pane_of_a_root_of_three_is_the_master() {
    let columns = vec![(0.4, pane(1)), (0.3, split(Dir::Column, vec![(0.5, pane(2)), (0.5, pane(3))])), (0.3, pane(4))];
    let mut l = Layout::with_root(Mode::Auto, split(Dir::Row, columns));
    assert_eq!(l.master(), Some(1));
    l.promote(3).unwrap();
    assert_eq!(l.master(), Some(3));
    let wide = Room { area: Rect { w: 3000.0, ..AREA }, ..ROOM };
    l.equalize(wide, Tiling { share: 0.6, ..MASTER }).unwrap();
    assert_eq!(shape(l.root()), "row(600:3 200:column(500:2 500:1) 200:4)", "the columns share what the master leaves");
    assert!(l.close(3));
    assert_eq!((l.master(), l.panes()), (Some(2), vec![2, 1, 4]));
}

#[test]
fn promote_swaps_with_the_master_and_the_master_with_the_stacks_first() {
    let mut l = stacked(4);
    l.promote(3).unwrap();
    assert_eq!(l.panes(), [3, 2, 1, 4]);
    l.promote(3).unwrap();
    assert_eq!(l.panes(), [2, 3, 1, 4]);
    assert_eq!(shape(l.root()), "row(667:2 333:column(333:3 334:1 333:4))", "the shares stay");
    let mut l = stacked_as(BELOW, 4);
    l.promote(3).unwrap();
    assert_eq!(l.panes(), [3, 2, 1, 4], "below too");
    l.promote(3).unwrap();
    assert_eq!(shape(l.root()), "column(667:2 333:row(333:3 334:1 333:4))", "the master with the stack's leftmost");
}

fn wide() -> Room {
    Room { area: Rect { w: 3000.0, ..AREA }, ..ROOM }
}

/// A master at the left of a stack of a pane over a row of two.
fn stack_right() -> Node<u32> {
    let stack = split(Dir::Column, vec![(0.7, pane(2)), (0.3, split(Dir::Row, vec![(0.6, pane(3)), (0.4, pane(4))]))]);
    split(Dir::Row, vec![(0.5, pane(1)), (0.5, stack)])
}

/// A master over a stack of three side by side.
fn stack_below() -> Node<u32> {
    let stack = split(Dir::Row, vec![(0.7, pane(2)), (0.2, pane(3)), (0.1, pane(4))]);
    split(Dir::Column, vec![(0.5, pane(1)), (0.5, stack)])
}

#[test]
fn equalize_gives_the_master_its_share_and_evens_the_rest() {
    let mut l = Layout::with_root(Mode::MasterStack, stack_right());
    l.equalize(wide(), MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(667:1 333:column(500:2 500:row(500:3 500:4)))");
}

#[test]
fn equalizing_one_split_leaves_the_others_as_they_were() {
    let mut l = Layout::with_root(Mode::MasterStack, stack_right());
    l.equalize_node(&[1], wide(), MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(500:1 500:column(500:2 500:row(600:3 400:4)))", "that split alone");
}

#[test]
fn equalizing_the_roots_border_gives_the_master_its_share_and_keeps_the_rest() {
    let mut l = Layout::with_root(Mode::MasterStack, stack_right());
    l.equalize_node(&[], wide(), MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(667:1 333:column(700:2 300:row(600:3 400:4)))", "the root's border: the master's share");
}

#[test]
fn equalizing_the_roots_border_in_bsp_gives_no_master_a_share() {
    let mut l = Layout::with_root(Mode::Bsp, stack_right());
    l.equalize_node(&[], wide(), MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(500:1 500:column(700:2 300:row(600:3 400:4)))", "BSP has no master");
}

#[test]
fn equalize_is_refused_and_changes_nothing_when_a_pane_would_be_too_small() {
    let mut l = Layout::with_root(Mode::MasterStack, stack_right());
    assert_eq!(l.equalize(ROOM, MASTER), Err(Refusal::TooSmall), "15 columns each in the stack's row");
    assert_eq!(l.root(), &stack_right());
}

#[test]
fn with_the_stack_below_equalize_gives_the_master_its_share_of_the_height() {
    let mut l = Layout::with_root(Mode::MasterStack, stack_below());
    l.equalize(wide(), MASTER).unwrap();
    assert_eq!(shape(l.root()), "column(667:1 333:row(333:2 334:3 333:4))", "below: the master's share of the height");
}

#[test]
fn with_the_stack_below_equalizing_the_roots_border_leaves_the_stack_alone() {
    let mut l = Layout::with_root(Mode::MasterStack, stack_below());
    l.equalize_node(&[], wide(), MASTER).unwrap();
    assert_eq!(shape(l.root()), "column(667:1 333:row(700:2 200:3 100:4))", "the root's border alone");
}

#[test]
fn bsp_has_no_master_whatever_the_trees_shape() {
    let mut l = Layout::with_root(Mode::Bsp, split(Dir::Row, vec![(0.5, pane(1)), (0.5, split(Dir::Column, vec![(0.5, pane(2)), (0.5, pane(3))]))]));
    assert_eq!(l.master(), None);
    assert_eq!(l.promote(2), Err(Refusal::NotMasterStack));
    l.equalize(ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(500:1 500:column(500:2 500:3))", "even, no master's share");
    assert!(l.close(1));
    assert_eq!(shape(l.root()), "column(500:2 500:3)", "its place shared, nothing promoted");
}
