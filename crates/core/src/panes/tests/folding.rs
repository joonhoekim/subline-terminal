use super::*;

/// The master, focused, and a stack of three panes, all folded.
fn folded_stack(stack: Stack) -> Layout<u32> {
    let mut l = stacked_as(Tiling { stack, ..MASTER }, 4);
    l.wake(1);
    l.fold(&[2, 3, 4]);
    l
}

#[test]
fn a_stack_folded_takes_its_headers_and_the_master_the_rest() {
    let l = folded_stack(Stack::Right);
    let a = l.arrange(ROOM);
    let w = f32::from(FOLDED_COLS) * CELL.0 + 2.0 * PAD;
    assert_eq!(rect(&a, 1).w, AREA.w - w, "the master takes the width but for a column of headers");
    for (i, p) in [2, 3, 4].into_iter().enumerate() {
        let t = a.tile(p).unwrap();
        assert_eq!(t.rect, Rect { x: AREA.right() - w, y: AREA.y + i as f32 * CELL.1, w, h: CELL.1 }, "pane {p}");
        assert_eq!((t.header, t.body.h, t.folded), (Some(t.rect), 0.0, true));
    }
    assert!(!a.tile(1).unwrap().folded);
    let a = folded_stack(Stack::Below).arrange(ROOM);
    assert_eq!(rect(&a, 1).h, AREA.h - CELL.1, "below: a row of headers");
    let widths: f32 = [2, 3, 4].iter().map(|p| rect(&a, *p).w).sum();
    assert_eq!(([2, 3, 4].map(|p| rect(&a, p).h), widths), ([CELL.1; 3], AREA.w), "side by side they share the width");
}

#[test]
fn a_folded_pane_shows_while_it_has_the_focus_and_unfolded_takes_the_share_it_had() {
    let mut l = folded_stack(Stack::Right);
    let open = stacked_as(MASTER, 4).arrange(ROOM);
    l.wake(3);
    let a = l.arrange(ROOM);
    assert_eq!(rect(&a, 1), rect(&open, 1), "the column as wide as it is open");
    assert_eq!([2, 3, 4].map(|p| rect(&a, p).h), [CELL.1, AREA.h - 2.0 * CELL.1, CELL.1]);
    assert_eq!(l.tile_awake(2, ROOM).map(|t| t.folded), Some(false));
    l.unfold(&[2, 3, 4]);
    assert_eq!(l.arrange(ROOM).tiles, open.tiles);
}

#[test]
fn folded_panes_take_little_and_stop_no_pane_from_being_added() {
    let mut l = folded_stack(Stack::Right);
    for p in 5..20 {
        l.add(p, 1, ROOM, MASTER).expect("room");
        l.fold(&[p]);
    }
    assert!(l.fits(ROOM));
    l.unfold(&l.panes());
    assert!(!l.fits(ROOM));
}

#[test]
fn closing_panes_takes_them_off_the_folded_and_one_alone_is_not_folded() {
    let mut l = folded_stack(Stack::Right);
    assert!(l.close(3));
    assert_eq!(l.folded(), [2, 4]);
    assert!(l.close(1) && l.close(2));
    assert_eq!((l.panes(), l.folded()), (vec![4], vec![]));
    assert!(!l.arrange(ROOM).tile(4).unwrap().folded);
}

#[test]
fn a_border_dragged_past_the_smallest_pane_folds_it_and_back_opens_it() {
    let mut l = stacked(3);
    l.wake(1);
    let start = l.arrange(ROOM);
    let border = |l: &Layout<u32>| l.arrange(ROOM).borders.iter().find(|b| b.node == [1]).unwrap().line.y;
    let at = AREA.bottom() - CELL.1;
    assert!(l.move_border(&[1], 0, at, ROOM));
    let a = l.arrange(ROOM);
    assert_eq!((l.folded(), rect(&a, 3).h), (vec![3], CELL.1), "the one dragged small");
    assert_eq!(rect(&a, 2).h, AREA.h - CELL.1);
    assert!(!l.move_border(&[1], 0, at + CELL.1, ROOM), "no smaller");
    let at = border(&l) - 8.0 * CELL.1;
    assert!(l.move_border(&[1], 0, at, ROOM));
    let a = l.arrange(ROOM);
    assert!(l.folded().is_empty());
    assert!((rect(&a, 3).y - at).abs() <= CELL.1, "as large as it was dragged: {} {at}", rect(&a, 3).y);
    assert_eq!(rect(&a, 1), rect(&start, 1));
}

#[test]
fn the_whole_stack_folds_by_the_border_beside_the_master_and_opens_back() {
    let mut l = stacked(3);
    l.wake(1);
    assert!(l.move_border(&[], 0, AREA.right() - 20.0, ROOM));
    assert_eq!(l.folded(), [2, 3]);
    assert!(l.move_border(&[], 0, AREA.right() - 400.0, ROOM));
    assert!(l.folded().is_empty());
}

#[test]
fn the_pane_with_the_focus_folds_by_its_border_and_one_stays_open() {
    let mut l = stacked(3);
    l.wake(1);
    assert!(l.move_border(&[], 0, AREA.x, ROOM));
    assert!(l.folded() == [1] && l.is_shut(1), "the focus is to go elsewhere");
    assert!(l.move_border(&[1], 0, AREA.y, ROOM));
    assert_eq!(l.folded(), [1, 2]);
    assert!(!l.move_border(&[1], 0, AREA.bottom(), ROOM) || l.folded().len() < 3, "one stays open");
}

#[test]
fn a_folded_panes_share_is_kept_from_a_border_dragged_elsewhere() {
    let mut l = Layout::with_root(Mode::Even, split(Dir::Column, (1..=4).map(|p| (0.25, pane(p))).collect()));
    l.wake(1);
    l.fold(&[2]);
    let before = l.arrange(ROOM);
    let at = before.borders[2].line.y;
    assert!(l.move_border(&[], 2, at + 3.0 * CELL.1, ROOM));
    let a = l.arrange(ROOM);
    assert_eq!(rect(&a, 3).h, rect(&before, 3).h + 3.0 * CELL.1);
    assert_eq!((rect(&a, 1), rect(&a, 2)), (rect(&before, 1), rect(&before, 2)));
}
