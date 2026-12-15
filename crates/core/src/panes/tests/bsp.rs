use super::*;

#[test]
fn bsp_halves_the_focused_pane_along_its_longer_side() {
    let mut l = Layout::new(Mode::Bsp, 1);
    l.add(2, 1, ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(500:1 500:2)", "99 columns are more than twice 30 rows");
    l.add(3, 2, ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(500:1 500:column(500:2 500:3))", "49 columns are not more than twice 29 rows");
    l.split(1, 4, Side::Right, ROOM).unwrap();
    assert_eq!(shape(l.root()), "row(250:1 250:4 500:column(500:2 500:3))", "the halves join the row they are in");
    l.split(2, 5, Side::Top, ROOM).unwrap();
    assert_eq!(shape(l.root()), "row(250:1 250:4 500:column(250:5 250:2 500:3))");
    assert_eq!(l.split(4, 6, Side::Left, ROOM), Err(Refusal::TooSmall), "12 columns each");
    l.split(3, 6, Side::Left, ROOM).unwrap();
    assert_eq!(shape(l.root()), "row(250:1 250:4 500:column(250:5 250:2 500:row(500:6 500:3)))");
}

#[test]
fn a_split_gives_the_new_pane_its_share_or_its_cells_on_any_side() {
    use layout::Share;
    let mut l = Layout::new(Mode::MasterStack, 1);
    l.split_by(1, 2, Side::Left, Some(Share::Percent(30)), ROOM).unwrap();
    assert_eq!(shape(l.root()), "row(300:2 700:1)");
    for (side, cells) in [(Side::Left, 23), (Side::Right, 31), (Side::Top, 7), (Side::Bottom, 9)] {
        let mut l = l.clone();
        l.split_by(1, 3, side, Some(Share::Cells(cells)), ROOM).unwrap();
        let t = *l.arrange(ROOM).tile(3).unwrap();
        let got = if matches!(side, Side::Left | Side::Right) { t.cols } else { t.rows };
        assert_eq!(got, cells, "{side:?}");
        let order = if matches!(side, Side::Left | Side::Top) { [2, 3, 1] } else { [2, 1, 3] };
        assert_eq!(l.panes(), order, "{side:?}");
    }
    assert_eq!(l.split_by(1, 3, Side::Right, Some(Share::Cells(80)), ROOM), Err(Refusal::TooSmall), "more than the pane has");
    assert_eq!(l.split_by(1, 3, Side::Right, Some(Share::Cells(60)), ROOM), Err(Refusal::TooSmall), "the pane left too small");
    assert_eq!(l.split_by(1, 3, Side::Bottom, Some(Share::Percent(5)), ROOM), Err(Refusal::TooSmall), "the new pane too small");
}

#[test]
fn nothing_is_split_below_the_smallest_pane() {
    let room = Room { area: Rect { x: 0.0, y: 0.0, w: 400.0, h: 300.0 }, ..ROOM };
    let mut l = Layout::new(Mode::Bsp, 1);
    assert_eq!(l.split(1, 2, Side::Right, room), Err(Refusal::TooSmall), "19 columns each");
    assert_eq!(l.root(), &pane(1));
    l.split(1, 2, Side::Bottom, room).unwrap();
    assert_eq!(l.split(2, 3, Side::Bottom, room), Err(Refusal::TooSmall));
    assert!(l.arrange(room).fits());
}

#[test]
fn the_tree_is_kept_in_normal_form() {
    let inner = split(Dir::Column, vec![(0.5, pane(3)), (0.5, split(Dir::Column, vec![(0.5, pane(4)), (0.5, pane(5))]))]);
    let mut node = split(Dir::Row, vec![(0.5, split(Dir::Column, vec![(1.0, pane(1))])), (0.5, split(Dir::Row, vec![(0.5, pane(2)), (0.5, inner)]))]);
    node.normalise();
    assert_eq!(shape(&node), "row(500:1 250:2 250:column(500:3 250:4 250:5))");
    let mut l = Layout::with_root(
        Mode::Bsp,
        split(Dir::Row, vec![(0.5, pane(1)), (0.5, split(Dir::Column, vec![(0.5, pane(2)), (0.5, split(Dir::Row, vec![(0.5, pane(3)), (0.5, pane(4))]))]))]),
    );
    assert!(l.close(2));
    assert_eq!(shape(l.root()), "row(500:1 250:3 250:4)", "a split left with one child gives its parent the children");
}

#[test]
fn a_pane_already_too_small_does_not_stop_changes_that_leave_it_be() {
    let mut l = Layout::with_root(Mode::Bsp, split(Dir::Row, vec![(0.8, pane(1)), (0.2, pane(2))]));
    assert!(l.arrange(ROOM).tile(2).unwrap().cols < MIN_COLS, "the window shrank it");
    assert_eq!(l.split(1, 3, Side::Bottom, ROOM), Ok(()));
    assert_eq!(l.split(2, 4, Side::Bottom, ROOM), Err(Refusal::TooSmall), "it would be smaller still");
}

#[test]
fn a_pane_not_in_the_layout_is_refused() {
    let mut l = stacked(3);
    let before = shape(l.root());
    assert_eq!(l.add(4, 9, ROOM, MASTER), Err(Refusal::NoPane));
    assert_eq!(l.split(9, 4, Side::Right, ROOM), Err(Refusal::NoPane));
    assert_eq!(l.promote(9), Err(Refusal::NoPane));
    assert_eq!(l.swap(1, 9), Err(Refusal::NoPane));
    assert_eq!(shape(l.root()), before);
}
