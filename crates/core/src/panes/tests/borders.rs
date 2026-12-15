use super::*;

#[test]
fn a_border_moves_its_two_childrens_shares_to_the_nearest_cell() {
    let mut l = Layout::with_root(Mode::Bsp, split(Dir::Row, (1..=3).map(|p| (1.0 / 3.0, pane(p))).collect()));
    let three = rect(&l.arrange(ROOM), 3);
    assert!(l.move_border(&[], 0, 434.0, ROOM));
    let a = l.arrange(ROOM);
    assert_eq!(a.borders[0].line.x, 438.0, "where its cells end nearest");
    assert_eq!((rect(&a, 1).w, a.tile(1).unwrap().cols), (408.0, 40));
    assert_eq!(rect(&a, 2).x, 438.0);
    assert_eq!(rect(&a, 3), three, "the third left exactly as it was");
    assert!(!l.move_border(&[], 0, 434.0, ROOM), "already there");
    assert!(!l.move_border(&[], 2, 434.0, ROOM), "no border after the last");
    assert!(!l.move_border(&[0], 0, 434.0, ROOM), "no split there");
}

#[test]
fn a_border_dragged_a_pixel_at_a_time_leaves_the_pane_beyond_it_be() {
    let mut l = Layout::with_root(Mode::Bsp, split(Dir::Row, (1..=3).map(|p| (1.0 / 3.0, pane(p))).collect()));
    let (three, start) = (rect(&l.arrange(ROOM), 3), l.arrange(ROOM).borders[0].line.x);
    let mut seen = Vec::new();
    for step in 0..=80 {
        l.move_border(&[], 0, start + step as f32, ROOM);
        let a = l.arrange(ROOM);
        assert_eq!(rect(&a, 3), three, "at {step} pixels");
        assert_eq!(a.borders[1].line.x, three.x, "the second border stays");
        seen.push(a.borders[0].line.x);
    }
    seen.dedup();
    assert_eq!(
        seen,
        [start, start + 10.0, start + 20.0, start + 30.0, start + 40.0, start + 50.0, start + 60.0, start + 70.0, start + 80.0],
        "a cell at a time"
    );
    for step in (0..=80).rev() {
        l.move_border(&[], 0, start + step as f32, ROOM);
        assert_eq!(rect(&l.arrange(ROOM), 3), three, "back at {step} pixels");
    }
    assert_eq!(l.arrange(ROOM).borders[0].line.x, start, "back where it was");
}

#[test]
fn a_border_dragged_too_far_stops_at_the_smallest_pane() {
    let mut l = stacked(3);
    assert!(l.move_border(&[], 0, AREA.x + f32::from(LEAST_COLS) * CELL.0, ROOM));
    assert_eq!(l.arrange(ROOM).tile(1).unwrap().cols, LEAST_COLS, "the master stops at what its header takes");
    let edge = AREA.right() - f32::from(LEAST_COLS) * CELL.0 - 2.0 * PAD;
    assert!(l.move_border(&[], 0, edge, ROOM));
    let a = l.arrange(ROOM);
    assert_eq!((a.tile(2).unwrap().cols, a.tile(3).unwrap().cols), (LEAST_COLS, LEAST_COLS), "the stack does too");
    let before = rect(&a, 1);
    let edge = AREA.y + 3.0 * CELL.1;
    assert!(l.move_border(&[1], 0, edge, ROOM), "the stack's own border");
    let a = l.arrange(ROOM);
    assert_eq!(a.tile(2).unwrap().rows, LEAST_ROWS);
    assert_eq!(rect(&a, 1), before, "the master's left alone");
    assert!(!l.move_border(&[1], 0, edge, ROOM), "no further");
    assert!(l.folded().is_empty());
}

#[test]
fn with_the_stack_below_borders_move_the_masters_height_and_the_stacks_widths() {
    let mut l = stacked_as(BELOW, 3);
    let a = l.arrange(ROOM);
    assert_eq!(a.borders.iter().map(|b| (b.node.clone(), b.line.w > b.line.h)).collect::<Vec<_>>(), [(vec![], true), (vec![1], false)]);
    let (master, left) = (rect(&a, 1), rect(&a, 2));
    assert_eq!(l.border_beside(1, Side::Bottom, ROOM), Some((vec![], 0, master.bottom())));
    assert_eq!(l.border_beside(3, Side::Top, ROOM), Some((vec![], 0, master.bottom())), "the root's, along the whole stack");
    assert_eq!(l.border_beside(2, Side::Right, ROOM), Some((vec![1], 0, left.right())));
    assert_eq!((l.border_beside(1, Side::Right, ROOM), l.border_beside(3, Side::Right, ROOM)), (None, None), "the area's edge");
    assert!(l.move_border(&[], 0, AREA.y + 3.0 * CELL.1, ROOM));
    assert_eq!(l.arrange(ROOM).tile(1).unwrap().rows, LEAST_ROWS, "the master stops at two rows");
    assert!(l.move_border(&[], 0, AREA.bottom() - 3.0 * CELL.1, ROOM));
    let a = l.arrange(ROOM);
    assert_eq!((a.tile(2).unwrap().rows, a.tile(3).unwrap().rows), (LEAST_ROWS, LEAST_ROWS), "the stack does too");
    let before = rect(&a, 1);
    assert!(l.move_border(&[1], 0, AREA.x + f32::from(LEAST_COLS) * CELL.0, ROOM), "the stack's own border");
    let a = l.arrange(ROOM);
    assert_eq!((a.tile(2).unwrap().cols, rect(&a, 1)), (LEAST_COLS, before), "the master's left alone");
}

#[test]
fn the_border_nearest_a_point_within_reach_is_found() {
    let a = stacked(3).arrange(ROOM);
    let (root, stack) = (a.borders[0].line, a.borders[1].line);
    assert_eq!(a.border_at((root.x + 3.0, AREA.y + 100.0), 4.0).map(|b| b.node.clone()), Some(vec![]));
    assert_eq!(a.border_at((root.x + 6.0, AREA.y + 100.0), 4.0), None, "out of reach");
    assert_eq!(a.border_at((root.x - 10.0, AREA.y + 100.0), 12.0).map(|b| b.after), Some(0), "a finger's reach");
    assert_eq!(a.border_at((stack.x + 50.0, stack.y - 2.0), 4.0).map(|b| b.node.clone()), Some(vec![1]));
    assert_eq!(a.border_at((root.x - 2.0, stack.y), 4.0).map(|b| b.node.clone()), Some(vec![]), "beside both: the nearer");
    assert_eq!(a.border_at((root.x - 50.0, stack.y), 4.0), None, "the stack's border does not reach into the master");
}

#[test]
fn the_border_beside_a_pane_is_the_one_at_the_level_where_they_meet() {
    let l = stacked(3);
    let a = l.arrange(ROOM);
    let (master, top) = (rect(&a, 1), rect(&a, 2));
    assert_eq!(l.border_beside(1, Side::Right, ROOM), Some((vec![], 0, master.right())));
    assert_eq!(l.border_beside(1, Side::Left, ROOM), None, "the area's edge");
    assert_eq!(l.border_beside(1, Side::Bottom, ROOM), None);
    assert_eq!(l.border_beside(3, Side::Left, ROOM), Some((vec![], 0, master.right())), "the root's, along the whole stack");
    assert_eq!(l.border_beside(2, Side::Bottom, ROOM), Some((vec![1], 0, top.bottom())));
    assert_eq!(l.border_beside(3, Side::Top, ROOM), Some((vec![1], 0, top.bottom())));
    assert_eq!(l.border_beside(2, Side::Top, ROOM), None);
}

#[test]
fn the_border_beside_a_pane_of_a_nested_tree_is_the_innermost_split_it_is_in() {
    let mut nested = Layout::with_root(
        Mode::Bsp,
        split(Dir::Row, vec![(0.5, pane(1)), (0.5, split(Dir::Column, vec![(0.5, pane(2)), (0.5, split(Dir::Row, vec![(0.5, pane(3)), (0.5, pane(4))]))]))]),
    );
    let three = rect(&nested.arrange(ROOM), 3);
    assert_eq!(nested.border_beside(3, Side::Right, ROOM), Some((vec![1, 1], 0, three.right())), "the innermost row's");
    assert_eq!(nested.border_beside(3, Side::Left, ROOM).map(|b| b.0), Some(vec![]), "the root's");
    let (node, after, at) = nested.border_beside(3, Side::Right, ROOM).unwrap();
    assert!(nested.move_border(&node, after, at + 4.0 * CELL.0, ROOM));
    assert_eq!(nested.arrange(ROOM).tile(3).unwrap().cols, nested.arrange(ROOM).tile(4).unwrap().cols + 8, "four cells from one to the other");
}
