use super::*;

#[test]
fn retiling_and_master_stack_put_the_panes_in_its_shape_and_bsp_keeps_the_tree() {
    let grid = split(Dir::Row, vec![(0.5, split(Dir::Column, vec![(0.4, pane(1)), (0.6, pane(2))])), (0.5, pane(3))]);
    let mut l = Layout::with_root(Mode::Bsp, grid.clone());
    l.retile(ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(500:column(500:1 500:2) 500:3)", "BSP: even");
    l.set_mode(Mode::MasterStack, ROOM, MASTER).unwrap();
    assert_eq!((l.mode(), shape(l.root())), (Mode::MasterStack, "row(667:1 333:column(500:2 500:3))".to_owned()));
    l.swap(1, 3).unwrap();
    l.set_mode(Mode::Bsp, ROOM, MASTER).unwrap();
    assert_eq!((l.mode(), l.panes()), (Mode::Bsp, vec![3, 2, 1]), "the tree kept");
    let three = |p: u32| split(Dir::Column, (p..p + 3).map(|p| (1.0 / 3.0, pane(p))).collect());
    let mut l = Layout::with_root(Mode::Bsp, split(Dir::Row, vec![(0.5, three(1)), (0.5, three(4))]));
    assert!(l.arrange(ROOM).fits());
    assert_eq!(l.set_mode(Mode::MasterStack, ROOM, MASTER), Err(Refusal::TooSmall), "a stack of five");
    assert_eq!((l.mode(), l.panes()), (Mode::Bsp, vec![1, 2, 3, 4, 5, 6]));
}

#[test]
fn a_root_column_keeps_the_stack_below_whatever_is_set() {
    let mut l = stacked_as(BELOW, 3);
    l.dock(3, Dock::Beside(1, Side::Left), ROOM).unwrap();
    assert_eq!(shape(l.root()), "column(667:row(500:3 500:1) 333:2)");
    assert_eq!(l.master(), None);
    l.retile(ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "column(667:3 333:row(500:1 500:2))", "a root column: the stack below, whatever is set");
}

#[test]
fn a_root_row_keeps_the_stack_at_the_right_until_the_mode_is_changed_to_master_stack() {
    let mut l = stacked(3);
    l.retile(ROOM, BELOW).unwrap();
    assert_eq!(shape(l.root()), "row(667:1 333:column(500:2 500:3))", "a root row: at the right");
    l.set_mode(Mode::MasterStack, ROOM, BELOW).unwrap();
    assert_eq!(shape(l.root()), "column(667:1 333:row(500:2 500:3))", "changed to master stack: as set");
}

#[test]
fn changing_from_bsp_to_master_stack_puts_the_stack_where_set_not_where_the_root_was() {
    let mut l = Layout::with_root(Mode::Bsp, split(Dir::Column, vec![(0.5, pane(1)), (0.5, pane(2))]));
    l.set_mode(Mode::MasterStack, ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(667:1 333:2)", "from BSP: as set, not as the root was");
}

#[test]
fn a_stack_of_three_beside_the_master_does_not_fit_a_low_area_but_below_there_is_room() {
    let wide = Room { area: Rect { w: 2400.0, h: 380.0, ..AREA }, ..ROOM };
    let mut l = Layout::with_root(Mode::Bsp, split(Dir::Row, (1..=4).map(|p| (0.25, pane(p))).collect()));
    assert_eq!(l.set_mode(Mode::MasterStack, wide, Tiling { share: 0.5, ..MASTER }), Err(Refusal::TooSmall), "a stack of three in 380 pixels");
    assert_eq!(l.mode(), Mode::Bsp);
    l.set_mode(Mode::MasterStack, wide, Tiling { share: 0.5, ..BELOW }).unwrap();
    assert_eq!(shape(l.root()), "column(500:1 500:row(333:2 334:3 333:4))", "below there is room");
}

#[test]
fn transposing_turns_every_split_the_other_way_and_keeps_the_shares() {
    let mut l = stacked(4);
    assert!(l.move_border(&[], 0, AREA.x + 0.5 * AREA.w, ROOM));
    let before = shape(l.root());
    l.transpose(ROOM).unwrap();
    assert_eq!(shape(l.root()), before.replace("row", "ROW").replace("column", "row").replace("ROW", "column"));
    assert_eq!((l.master(), l.panes()), (Some(1), vec![1, 2, 3, 4]), "the master and front order as they were");
    let a = l.arrange(ROOM);
    assert_eq!((rect(&a, 1).w, rect(&a, 2).y), (AREA.w, rect(&a, 1).bottom()), "the stack under the master");
}

#[test]
fn after_transposing_a_new_pane_goes_at_the_end_of_the_row() {
    let mut l = stacked(4);
    l.transpose(ROOM).unwrap();
    l.add(5, 1, ROOM, MASTER).unwrap();
    assert_eq!(l.panes(), [1, 2, 3, 4, 5]);
    assert_eq!(rect(&l.arrange(ROOM), 5).right(), AREA.right(), "a new pane at the end of the row");
}

#[test]
fn transposing_twice_gives_the_tree_back() {
    let mut l = stacked(4);
    assert!(l.move_border(&[], 0, AREA.x + 0.5 * AREA.w, ROOM));
    let before = shape(l.root());
    l.transpose(ROOM).unwrap();
    l.transpose(ROOM).unwrap();
    assert_eq!(shape(l.root()), before, "and back");
}

#[test]
fn transposing_turns_a_tree_in_bsp_too() {
    let nested =
        split(Dir::Row, vec![(0.3, pane(1)), (0.7, split(Dir::Column, vec![(0.4, pane(2)), (0.6, split(Dir::Row, vec![(0.5, pane(3)), (0.5, pane(4))]))]))]);
    let mut l = Layout::with_root(Mode::Bsp, nested);
    l.transpose(ROOM).unwrap();
    assert_eq!((l.mode(), shape(l.root())), (Mode::Bsp, "column(300:1 700:row(400:2 600:column(500:3 500:4)))".to_owned()), "in BSP too");
}

#[test]
fn transposing_one_pane_changes_nothing() {
    let mut one = Layout::new(Mode::MasterStack, 1);
    one.transpose(ROOM).unwrap();
    assert_eq!(one.root(), &pane(1));
}

#[test]
fn transposing_is_refused_when_the_turned_panes_would_not_fit() {
    let low = Room { area: Rect { h: 300.0, ..AREA }, ..ROOM };
    let mut l = Layout::with_root(Mode::MasterStack, split(Dir::Row, (1..=3).map(|p| (1.0 / 3.0, pane(p))).collect()));
    assert_eq!(l.transpose(low), Err(Refusal::TooSmall), "three one above another in 300 pixels");
    assert_eq!(shape(l.root()), "row(333:1 334:2 333:3)");
}
