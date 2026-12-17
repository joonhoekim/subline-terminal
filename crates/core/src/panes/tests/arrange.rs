use super::*;

#[test]
fn one_pane_takes_the_area_without_a_header() {
    let a = Layout::new(Mode::MasterStack, 7).arrange(ROOM);
    let t = a.tile(7).unwrap();
    assert_eq!((t.rect, t.body, t.header), (AREA, AREA, None));
    assert_eq!(t.text, Rect { x: 34.0, y: 44.0, w: 995.0, h: 603.0 });
    assert_eq!((t.cols, t.rows), (99, 30), "whole cells inside the margins");
    assert!(a.borders.is_empty());
}

#[test]
fn children_take_their_shares_rounded_down_to_whole_cells() {
    let a = arranged(split(Dir::Row, vec![(0.5, Node::Pane(1)), (0.25, Node::Pane(2)), (0.25, Node::Pane(3))]));
    // 501.5 and 250.75 of 1003, less the margins, down to whole cells: 49 and 24 cells.
    assert_eq!([1, 2, 3].map(|p| rect(&a, p).w), [498.0, 248.0, 257.0]);
    assert_eq!([1, 2, 3].map(|p| a.tile(p).unwrap().cols), [49, 24, 24]);
    for p in [1, 2] {
        let t = a.tile(p).unwrap();
        assert_eq!(t.text.w, t.cols as f32 * CELL.0, "no pixel to spare in pane {p}");
    }
    assert_eq!([1, 2, 3].map(|p| rect(&a, p).x), [30.0, 528.0, 776.0], "each right after the one before");
    assert!([1, 2, 3].iter().all(|&p| rect(&a, p).y == AREA.y && rect(&a, p).h == AREA.h), "the whole height");
}

#[test]
fn the_last_child_takes_the_pixels_left_over() {
    let a = arranged(split(Dir::Row, vec![(0.5, Node::Pane(1)), (0.5, Node::Pane(2))]));
    let (one, two) = (a.tile(1).unwrap(), a.tile(2).unwrap());
    assert_eq!(one.rect.w + two.rect.w, AREA.w);
    assert_eq!(two.rect.right(), AREA.right());
    assert_eq!((one.rect.w, two.rect.w), (498.0, 505.0));
    assert_eq!((one.cols, two.cols), (49, 49));
    assert_eq!(two.text.w - two.cols as f32 * CELL.0, 7.0, "beyond its whole cells");
}

#[test]
fn with_more_than_one_pane_each_has_a_header_a_row_high() {
    let a = arranged(split(Dir::Column, vec![(0.5, Node::Pane(1)), (0.5, Node::Pane(2))]));
    let (one, two) = (a.tile(1).unwrap(), a.tile(2).unwrap());
    assert_eq!(one.header, Some(Rect { h: CELL.1, ..one.rect }));
    assert_eq!(two.header, Some(Rect { h: CELL.1, ..two.rect }));
    assert_eq!((one.body.y, one.body.h), (one.rect.y + CELL.1, one.rect.h - CELL.1));
    assert_eq!(one.text.y, one.rect.y + CELL.1 + PAD, "the margin below the header");
    // 305.5 less the header and the margins: 13 rows, and the header kept out of them.
    assert_eq!((one.rect.h, one.rows), (288.0, 13));
    assert_eq!(one.text.h, 13.0 * CELL.1);
    assert_eq!((two.rect.y, two.rect.h, two.rows), (328.0, 323.0, 14));
}

#[test]
fn splits_nest_and_their_borders_are_where_children_meet() {
    // A master at the left, two stacked at its right, the lower split in two across.
    let stack = split(Dir::Column, vec![(0.5, Node::Pane(2)), (0.5, split(Dir::Row, vec![(0.5, Node::Pane(3)), (0.5, Node::Pane(4))]))]);
    let root = split(Dir::Row, vec![(0.6, Node::Pane(1)), (0.4, stack)]);
    assert_eq!(Layout::with_root(Mode::MasterStack, root.clone()).panes(), [1, 2, 3, 4], "front order");
    let a = arranged(root);
    assert_eq!(a.tiles.iter().map(|(p, _)| *p).collect::<Vec<_>>(), [1, 2, 3, 4], "tiles in front order");
    let (one, two, three, four) = (rect(&a, 1), rect(&a, 2), rect(&a, 3), rect(&a, 4));
    assert_eq!((one.w, one.h), (598.0, AREA.h));
    assert_eq!((two.x, two.w, two.y, two.h), (628.0, 405.0, 40.0, 288.0));
    assert_eq!((three.x, three.y, three.w), (628.0, 328.0, 198.0));
    assert_eq!((four.x, four.right(), four.bottom()), (826.0, AREA.right(), AREA.bottom()));
    assert_eq!(three.h, four.h);
    let borders: Vec<_> = a.borders.iter().map(|b| (b.node.clone(), b.after, b.line)).collect();
    assert_eq!(
        borders,
        [
            (vec![], 0, Rect { x: 628.0, y: 40.0, w: 1.0, h: AREA.h }),
            (vec![1], 0, Rect { x: 628.0, y: 328.0, w: 405.0, h: 1.0 }),
            (vec![1, 1], 0, Rect { x: 826.0, y: 328.0, w: 1.0, h: 323.0 }),
        ]
    );
}

#[test]
fn a_split_child_has_every_cell_it_was_given_with_a_margin_floats_do_not_hold() {
    let pad = 8.0 * 130.0 / 120.0;
    let root = split(Dir::Row, vec![(0.5, Node::Pane(1)), (0.5, split(Dir::Column, vec![(0.5, Node::Pane(2)), (0.5, Node::Pane(3))]))]);
    let a =
        Layout::with_root(Mode::MasterStack, root).arrange(Room { area: Rect { x: 0.0, y: 0.0, w: 1040.0, h: 600.0 }, cell: (10.0, 20.0), header: 20.0, pad });
    assert_eq!(a.tile(1).unwrap().cols, 50);
    let (two, three) = (a.tile(2).unwrap(), a.tile(3).unwrap());
    assert_eq!(two.rows, ((300.0 - 2.0 * pad - 20.0) / 20.0).floor() as u16);
    assert_eq!(two.cols, three.cols, "the column's width is counted once");
}

#[test]
fn the_least_the_panes_take_adds_up_side_by_side_and_takes_the_most_across() {
    let pane_w = 20.0 * CELL.0 + 2.0 * PAD;
    let pane_h = 5.0 * CELL.1 + 2.0 * PAD;
    assert_eq!(Layout::new(Mode::MasterStack, 1).least(CELL, PAD, CELL.1), (pane_w, pane_h), "alone, no header");
    assert_eq!(stacked(3).least(CELL, PAD, CELL.1), (2.0 * pane_w, 2.0 * (pane_h + CELL.1)), "the master beside a stack of two, each with a header");
    let l = stacked(3);
    let (w, h) = l.least(CELL, PAD, CELL.1);
    assert!(l.fits(Room { area: Rect { w, h, ..AREA }, ..ROOM }));
    assert!(!l.fits(Room { area: Rect { w: w - 1.0, h, ..AREA }, ..ROOM }), "a pixel too narrow");
    assert!(!l.fits(Room { area: Rect { w, h: h - 1.0, ..AREA }, ..ROOM }), "a pixel too short");
    let small = Room { area: Rect { w: 100.0, h: 50.0, ..AREA }, ..ROOM };
    assert_eq!(l.least_room(small).area, Rect { w, h, ..AREA }, "grown to it");
    assert_eq!(l.least_room(ROOM), ROOM, "kept where it holds it");
    assert_eq!(stacked_as(BELOW, 4).least(CELL, PAD, CELL.1), (3.0 * pane_w, 2.0 * (pane_h + CELL.1)), "the master over a stack of three");
}

#[test]
fn a_pane_alone_takes_the_whole_area_and_the_others_keep_their_tiles() {
    let l = stacked(3);
    let a = l.arrange_alone(2, ROOM);
    let one = Layout::new(Mode::MasterStack, 2).arrange(ROOM);
    assert_eq!(a.tiles, one.tiles, "as if it were the only one: no header");
    assert!(a.borders.is_empty());
    let tree = l.arrange(ROOM);
    assert_eq!(a.hidden, vec![(1, *tree.tile(1).unwrap()), (3, *tree.tile(3).unwrap())]);
    assert_eq!(a.tile(3), tree.tile(3), "a hidden pane's tile is found too");
    assert_eq!(a.neighbour(2, Side::Left, &[]), None, "no pane shown beside it");
    let small = Room { area: Rect { w: 100.0, h: 50.0, ..AREA }, ..ROOM };
    let hidden = l.arrange_alone(2, small).tile(1).copied().unwrap();
    assert!(hidden.cols >= MIN_COLS && hidden.rows >= MIN_ROWS, "hidden in a room too small, as big as the least: {hidden:?}");
}

#[test]
fn the_titles_over_a_pane_go_side_by_side_to_keep_to_a_quarter_of_the_height() {
    let l = Layout::with_root(Mode::Even, split(Dir::Row, (1..=12).map(|p| (1.0 / 12.0, pane(p))).collect()));
    let rows = |room: Room| {
        let a = l.arrange_titled(5, room)?;
        let tops: Vec<f32> = a.tiles.iter().map(|(_, t)| t.header.unwrap().y).collect();
        let open = a.tile(5).unwrap();
        assert_eq!(open.rect.y, tops.last().unwrap() + CELL.1, "under the last");
        assert!(open.rows >= MIN_ROWS && a.tiles.iter().all(|(p, t)| t.folded == (*p != 5)));
        let mut distinct = tops;
        distinct.dedup();
        Some(distinct.len())
    };
    let tall = |h: f32| Room { area: Rect { h, ..AREA }, ..ROOM };
    assert_eq!(rows(tall(48.0 * CELL.1)), Some(12), "a title a row");
    assert_eq!(rows(tall(24.0 * CELL.1)), Some(6));
    assert!(rows(tall(12.0 * CELL.1)).is_some_and(|r| r <= 3));
    assert_eq!(rows(tall(5.0 * CELL.1)), None, "no room under them");
}
