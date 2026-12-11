use super::{saved::permille, *};

mod roles;

const CELL: (f32, f32) = (10.0, 20.0);
const PAD: f32 = 4.0;
const AREA: Rect = Rect { x: 30.0, y: 40.0, w: 1003.0, h: 611.0 };
const ROOM: Room = Room { area: AREA, cell: CELL, pad: PAD };

fn split(dir: Dir, children: Vec<(f32, Node<u32>)>) -> Node<u32> {
    Node::Split { dir, children }
}

fn arranged(root: Node<u32>) -> Arranged<u32> {
    Layout::with_root(Mode::MasterStack, root).arrange(ROOM)
}

fn restore(shown: proto::SavedLayout, retile: bool) -> Restore {
    Restore { shown: shown.into(), left: Vec::new(), retile, follow: None }
}

fn rect(a: &Arranged<u32>, pane: u32) -> Rect {
    a.tile(pane).unwrap().rect
}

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
    let a = Layout::with_root(Mode::MasterStack, root).arrange(Room { area: Rect { x: 0.0, y: 0.0, w: 1040.0, h: 600.0 }, cell: (10.0, 20.0), pad });
    assert_eq!(a.tile(1).unwrap().cols, 50);
    let (two, three) = (a.tile(2).unwrap(), a.tile(3).unwrap());
    assert_eq!(two.rows, ((300.0 - 2.0 * pad - 20.0) / 20.0).floor() as u16);
    assert_eq!(two.cols, three.cols, "the column's width is counted once");
}

const MASTER: Tiling = Tiling { share: 0.667, stack: Stack::Right, line: Line::Auto };
/// The stack below the master.
const BELOW: Tiling = Tiling { stack: Stack::Below, ..MASTER };

fn pane(p: u32) -> Node<u32> {
    Node::Pane(p)
}

/// The tree written out, each share in permille: `row(667:1 333:2)`.
fn shape(node: &Node<u32>) -> String {
    match node {
        Node::Pane(p) => p.to_string(),
        Node::Split { dir, children } => {
            let shares = permille(children);
            let parts: Vec<String> = shares.iter().zip(children).map(|(p, (_, c))| format!("{p}:{}", shape(c))).collect();
            format!("{}({})", dir.name(), parts.join(" "))
        }
    }
}

fn stacked(count: u32) -> Layout<u32> {
    stacked_as(MASTER, count)
}

/// Panes 1 to `count` added one after another in master stack, as `master` has it.
fn stacked_as(master: Tiling, count: u32) -> Layout<u32> {
    let mut l = Layout::new(Mode::MasterStack, 1);
    for p in 2..=count {
        l.add(p, 1, ROOM, master).unwrap();
    }
    l
}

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
fn a_new_pane_goes_into_the_last_child_of_the_root_across_it() {
    let mut l = Layout::with_root(Mode::MasterStack, split(Dir::Column, vec![(0.5, pane(1)), (0.5, pane(2))]));
    l.add(3, 1, ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "column(500:1 500:row(500:2 500:3))", "a root column: beside its last");
    let mut l = Layout::with_root(Mode::MasterStack, split(Dir::Row, vec![(0.4, pane(1)), (0.3, pane(2)), (0.3, pane(3))]));
    l.add(4, 1, ROOM, BELOW).unwrap();
    assert_eq!(shape(l.root()), "row(400:1 300:2 300:column(500:3 500:4))", "a root row of three: under its last");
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

#[test]
fn equalize_gives_the_master_its_share_and_evens_the_rest() {
    let wide = Room { area: Rect { w: 3000.0, ..AREA }, ..ROOM };
    let stack = split(Dir::Column, vec![(0.7, pane(2)), (0.3, split(Dir::Row, vec![(0.6, pane(3)), (0.4, pane(4))]))]);
    let root = split(Dir::Row, vec![(0.5, pane(1)), (0.5, stack)]);
    let mut l = Layout::with_root(Mode::MasterStack, root.clone());
    l.equalize(wide, MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(667:1 333:column(500:2 500:row(500:3 500:4)))");
    let mut l = Layout::with_root(Mode::MasterStack, root.clone());
    l.equalize_node(&[1], wide, MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(500:1 500:column(500:2 500:row(600:3 400:4)))", "that split alone");
    let mut l = Layout::with_root(Mode::MasterStack, root.clone());
    l.equalize_node(&[], wide, MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(667:1 333:column(700:2 300:row(600:3 400:4)))", "the root's border: the master's share");
    let mut l = Layout::with_root(Mode::Bsp, root.clone());
    l.equalize_node(&[], wide, MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(500:1 500:column(700:2 300:row(600:3 400:4)))", "BSP has no master");
    let mut l = Layout::with_root(Mode::MasterStack, root.clone());
    assert_eq!(l.equalize(ROOM, MASTER), Err(Refusal::TooSmall), "15 columns each in the stack's row");
    assert_eq!(l.root(), &root);
    let stack = split(Dir::Row, vec![(0.7, pane(2)), (0.2, pane(3)), (0.1, pane(4))]);
    let below = split(Dir::Column, vec![(0.5, pane(1)), (0.5, stack)]);
    let mut l = Layout::with_root(Mode::MasterStack, below.clone());
    l.equalize(wide, MASTER).unwrap();
    assert_eq!(shape(l.root()), "column(667:1 333:row(333:2 334:3 333:4))", "below: the master's share of the height");
    let mut l = Layout::with_root(Mode::MasterStack, below);
    l.equalize_node(&[], wide, MASTER).unwrap();
    assert_eq!(shape(l.root()), "column(667:1 333:row(700:2 200:3 100:4))", "the root's border alone");
}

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
fn retiling_keeps_the_stack_where_the_root_has_it_and_a_change_to_master_stack_puts_it_where_set() {
    let mut l = stacked_as(BELOW, 3);
    l.dock(3, Dock::Beside(1, Side::Left), ROOM).unwrap();
    assert_eq!(shape(l.root()), "column(667:row(500:3 500:1) 333:2)");
    assert_eq!(l.master(), None);
    l.retile(ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "column(667:3 333:row(500:1 500:2))", "a root column: the stack below, whatever is set");
    let mut l = stacked(3);
    l.retile(ROOM, BELOW).unwrap();
    assert_eq!(shape(l.root()), "row(667:1 333:column(500:2 500:3))", "a root row: at the right");
    l.set_mode(Mode::MasterStack, ROOM, BELOW).unwrap();
    assert_eq!(shape(l.root()), "column(667:1 333:row(500:2 500:3))", "changed to master stack: as set");
    let mut l = Layout::with_root(Mode::Bsp, split(Dir::Column, vec![(0.5, pane(1)), (0.5, pane(2))]));
    l.set_mode(Mode::MasterStack, ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(667:1 333:2)", "from BSP: as set, not as the root was");
    let wide = Room { area: Rect { w: 2400.0, h: 380.0, ..AREA }, ..ROOM };
    let mut l = Layout::with_root(Mode::Bsp, split(Dir::Row, (1..=4).map(|p| (0.25, pane(p))).collect()));
    assert_eq!(l.set_mode(Mode::MasterStack, wide, Tiling { share: 0.5, ..MASTER }), Err(Refusal::TooSmall), "a stack of three in 380 pixels");
    assert_eq!(l.mode(), Mode::Bsp);
    l.set_mode(Mode::MasterStack, wide, Tiling { share: 0.5, ..BELOW }).unwrap();
    assert_eq!(shape(l.root()), "column(500:1 500:row(333:2 334:3 333:4))", "below there is room");
}

/// A terminal area taller than wide.
const TALL: Room = Room { area: Rect { x: 0.0, y: 0.0, w: 500.0, h: 900.0 }, ..ROOM };

#[test]
fn auto_lines_the_panes_up_along_the_longer_side_in_pixels() {
    assert_eq!(Line::Auto.dir(AREA), Dir::Row);
    assert_eq!(Line::Auto.dir(TALL.area), Dir::Column);
    assert_eq!(Line::Auto.dir(Rect { w: 600.0, h: 600.0, ..AREA }), Dir::Row, "a square: side by side");
    let cells_wide = Rect { w: 640.0, h: 700.0, ..AREA };
    assert!(cells_wide.w / CELL.0 > cells_wide.h / CELL.1, "more columns than rows");
    assert_eq!(Line::Auto.dir(cells_wide), Dir::Column, "yet taller than wide");
    assert_eq!((Line::Row.dir(TALL.area), Line::Column.dir(AREA)), (Dir::Row, Dir::Column), "as set, whatever the area");
}

#[test]
fn even_puts_each_new_pane_at_the_end_of_the_line_and_evens_it() {
    let mut l = Layout::new(Mode::Even, 1);
    l.add(2, 1, ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(500:1 500:2)", "a wide area: side by side");
    l.add(3, 1, ROOM, MASTER).unwrap();
    l.add(4, 2, ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(250:1 250:2 250:3 250:4)", "at the end whatever is focused, all even");
    assert_eq!((l.master(), l.panes()), (None, vec![1, 2, 3, 4]), "no master");
    assert_eq!(l.add(5, 1, ROOM, MASTER), Err(Refusal::TooSmall), "five in 1003 pixels have less than twenty columns each");
    assert_eq!(l.panes(), [1, 2, 3, 4], "left as it was");

    let mut l = Layout::new(Mode::Even, 1);
    l.add(2, 1, TALL, MASTER).unwrap();
    assert_eq!(shape(l.root()), "column(500:1 500:2)", "a tall area: one above another");
    l.add(3, 1, ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "column(333:1 334:2 333:3)", "a line begun keeps its direction in another area");
    let mut l = Layout::new(Mode::Even, 1);
    l.add(2, 1, ROOM, Tiling { line: Line::Column, ..MASTER }).unwrap();
    assert_eq!(shape(l.root()), "column(500:1 500:2)", "as set");
}

#[test]
fn out_of_its_line_even_still_adds_at_the_end_of_the_root() {
    let docked = split(Dir::Row, vec![(0.6, pane(1)), (0.4, split(Dir::Column, vec![(0.3, pane(2)), (0.7, pane(3))]))]);
    let mut l = Layout::with_root(Mode::Even, docked);
    l.add(4, 2, ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(333:1 334:column(300:2 700:3) 333:4)", "the inner split one share, its own kept");
}

#[test]
fn closing_in_even_evens_what_is_left() {
    let mut l = Layout::with_root(Mode::Even, split(Dir::Row, vec![(0.5, pane(1)), (0.3, pane(2)), (0.2, pane(3))]));
    assert!(l.close(1));
    assert_eq!(shape(l.root()), "row(500:2 500:3)", "not in proportion, and the first is no master");
    let mut l = Layout::with_root(Mode::Bsp, split(Dir::Row, vec![(0.5, pane(1)), (0.3, pane(2)), (0.2, pane(3))]));
    assert!(l.close(1));
    assert_eq!(shape(l.root()), "row(600:2 400:3)", "BSP: in proportion");
}

#[test]
fn retiling_in_even_lines_all_the_panes_up_along_the_longer_side_now() {
    let mut l = Layout::new(Mode::Even, 1);
    for p in 2..=3 {
        l.add(p, 1, ROOM, MASTER).unwrap();
    }
    l.transpose(ROOM).unwrap();
    assert_eq!(shape(l.root()), "column(333:1 334:2 333:3)");
    l.add(4, 1, ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "column(250:1 250:2 250:3 250:4)", "turned: the new pane at the end of the column");
    l.retile(ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "row(250:1 250:2 250:3 250:4)", "retiled: along the wide area again");
    l.split(2, 5, Side::Bottom, ROOM).unwrap();
    l.retile(TALL, MASTER).unwrap();
    assert_eq!(shape(l.root()), "column(200:1 200:2 200:5 200:3 200:4)", "the split pane's new one in front order, along the tall area");
    l.equalize(ROOM, MASTER).unwrap();
    assert_eq!(l.root().dir(), Some(Dir::Column), "making even keeps the direction");
    assert_eq!(l.retile(ROOM, Tiling { line: Line::Row, ..MASTER }), Err(Refusal::TooSmall), "five side by side do not fit");
    assert_eq!(l.root().dir(), Some(Dir::Column), "left as it was");
}

/// `ROOM` with an area `w` × `h`.
fn sized(w: f32, h: f32) -> Room {
    Room { area: Rect { w, h, ..AREA }, ..ROOM }
}

#[test]
fn an_auto_line_follows_the_area_past_the_margin_and_keeps_its_order_and_shares() {
    let mut l = Layout::with_root(Mode::Even, split(Dir::Row, vec![(0.5, pane(1)), (0.3, pane(2)), (0.2, pane(3))]));
    assert!(!l.follow(ROOM, MASTER), "wide: as it is");
    assert!(!l.follow(sized(700.0, 770.0), MASTER), "taller by 10%: inside the margin");
    assert!(!l.follow(sized(700.0, 600.0), MASTER));
    assert!(l.follow(sized(700.0, 771.0), MASTER), "taller by more than 10%");
    assert_eq!(shape(l.root()), "column(500:1 300:2 200:3)", "the order and shares kept");
    assert!(!l.follow(sized(1100.0, 1000.0), MASTER), "wider by 10%: inside the margin");
    assert!(!l.follow(TALL, MASTER), "tall: as it is");
    assert!(!l.follow(sized(771.0, 700.0), MASTER), "wider by more than 10%, but a fifth of 771 pixels is less than twenty columns");
    assert!(l.follow(sized(1100.0, 700.0), MASTER), "wider by more than 10%");
    assert_eq!(shape(l.root()), "row(500:1 300:2 200:3)");
}

#[test]
fn only_an_auto_line_that_fits_turned_follows_the_area() {
    let row = split(Dir::Row, vec![(0.5, pane(1)), (0.5, pane(2))]);
    for line in [Line::Row, Line::Column] {
        let mut l = Layout::with_root(Mode::Even, row.clone());
        assert!(!l.follow(TALL, Tiling { line, ..MASTER }), "{line:?} as set");
    }
    let mut l = Layout::with_root(Mode::Bsp, row.clone());
    assert!(!l.follow(TALL, MASTER), "BSP has no line");
    let nested = split(Dir::Row, vec![(0.5, pane(1)), (0.5, split(Dir::Column, vec![(0.5, pane(2)), (0.5, pane(3))]))]);
    let mut l = Layout::with_root(Mode::Even, nested.clone());
    assert!(!l.follow(TALL, MASTER), "a shape the user changed");
    assert_eq!(l.root(), &nested);
    let mut l = Layout::new(Mode::Even, 1);
    assert!(!l.follow(TALL, MASTER), "one pane: no line");
    // Ten one above another need ten rows of 5 and a header, 1200 pixels: more than 1100.
    let ten = split(Dir::Column, (1..=10).map(|p| (0.1, pane(p))).collect());
    let mut l = Layout::with_root(Mode::Even, ten.clone());
    assert!(!l.follow(sized(1100.0, 300.0), MASTER), "the turned line does not fit: as it is");
    assert_eq!(l.root(), &ten);
    // Side by side they need ten times 208 pixels.
    assert!(l.follow(sized(2100.0, 300.0), MASTER));
    assert_eq!(l.root().dir(), Some(Dir::Row));
}

#[test]
fn changing_to_even_lines_the_panes_up_as_set_unless_they_do_not_fit() {
    let mut l = stacked(3);
    l.set_mode(Mode::Even, ROOM, MASTER).unwrap();
    assert_eq!((l.mode(), shape(l.root())), (Mode::Even, "row(333:1 334:2 333:3)".to_owned()));
    let mut l = stacked(5);
    assert_eq!(l.set_mode(Mode::Even, ROOM, MASTER), Err(Refusal::TooSmall), "five side by side");
    assert_eq!(l.mode(), Mode::MasterStack);
    l.set_mode(Mode::Even, TALL, MASTER).unwrap();
    assert_eq!(shape(l.root()), "column(200:1 200:2 200:3 200:4 200:5)", "one above another in a tall area with room");
}

#[test]
fn a_new_window_of_sessions_in_even_is_written_to_be_laid_out_again() {
    let names: Vec<String> = ["a", "b", "c"].map(str::to_owned).to_vec();
    let saved = even_of(&names, Dir::Column);
    let mut args = write_args(&saved);
    assert_eq!(args.join(" "), "restore even column 3 333 pane a 334 pane b 333 pane c");
    assert_eq!(read_args(&args.iter().map(String::as_str).collect::<Vec<_>>()), Some(restore(saved.clone(), false)));
    args.push("retile".to_owned());
    assert_eq!(read_args(&args.iter().map(String::as_str).collect::<Vec<_>>()), Some(restore(saved, true)));
    assert_eq!(read_args(&["restore", "even", "pane", "a", "retile", "view", "bsp", "pane", "b"]), None, "retile after the views");
    assert_eq!(
        read_args(&["restore", "even", "pane", "retile"]).map(|r| r.shown.layout.names().join(",")),
        Some("retile".to_owned()),
        "a session named retile"
    );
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
    l.add(5, 1, ROOM, MASTER).unwrap();
    assert_eq!(l.panes(), [1, 2, 3, 4, 5]);
    assert_eq!(rect(&l.arrange(ROOM), 5).right(), AREA.right(), "a new pane at the end of the row");
    l.close(5);
    l.transpose(ROOM).unwrap();
    assert_eq!(shape(l.root()), before, "and back");

    let nested =
        split(Dir::Row, vec![(0.3, pane(1)), (0.7, split(Dir::Column, vec![(0.4, pane(2)), (0.6, split(Dir::Row, vec![(0.5, pane(3)), (0.5, pane(4))]))]))]);
    let mut l = Layout::with_root(Mode::Bsp, nested);
    l.transpose(ROOM).unwrap();
    assert_eq!((l.mode(), shape(l.root())), (Mode::Bsp, "column(300:1 700:row(400:2 600:column(500:3 500:4)))".to_owned()), "in BSP too");
    let mut one = Layout::new(Mode::MasterStack, 1);
    one.transpose(ROOM).unwrap();
    assert_eq!(one.root(), &pane(1));

    let low = Room { area: Rect { h: 300.0, ..AREA }, ..ROOM };
    let mut l = Layout::with_root(Mode::MasterStack, split(Dir::Row, (1..=3).map(|p| (1.0 / 3.0, pane(p))).collect()));
    assert_eq!(l.transpose(low), Err(Refusal::TooSmall), "three one above another in 300 pixels");
    assert_eq!(shape(l.root()), "row(333:1 334:2 333:3)");
}

#[test]
fn a_neighbour_is_across_the_edge_the_one_focused_last_first() {
    let l = stacked(5);
    let a = l.arrange(ROOM);
    assert_eq!(a.neighbour(1, Side::Right, &[4, 1, 2]), Some(4));
    assert_eq!(a.neighbour(1, Side::Right, &[]), Some(2), "none focused: the first in front order");
    assert_eq!(a.neighbour(3, Side::Left, &[]), Some(1));
    assert_eq!((a.neighbour(3, Side::Top, &[]), a.neighbour(3, Side::Bottom, &[])), (Some(2), Some(4)));
    assert_eq!((a.neighbour(2, Side::Top, &[]), a.neighbour(3, Side::Right, &[]), a.neighbour(1, Side::Left, &[])), (None, None, None));
    let a = stacked_as(BELOW, 4).arrange(ROOM);
    assert_eq!((a.neighbour(1, Side::Bottom, &[4, 1, 2]), a.neighbour(1, Side::Bottom, &[])), (Some(4), Some(2)), "below: under the master");
    assert_eq!((a.neighbour(3, Side::Top, &[]), a.neighbour(3, Side::Left, &[]), a.neighbour(3, Side::Right, &[])), (Some(1), Some(2), Some(4)));
    assert_eq!((a.neighbour(1, Side::Right, &[]), a.neighbour(4, Side::Right, &[]), a.neighbour(3, Side::Bottom, &[])), (None, None, None));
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

fn named(p: u32) -> String {
    format!("s{p}")
}

#[test]
fn handed_on_and_back_the_layout_is_the_same() {
    let mut l = stacked(4);
    l.split(1, 5, Side::Bottom, ROOM).unwrap();
    let saved = l.to_saved(3, true, named);
    assert_eq!((saved.mode, saved.focus, saved.zoom), (Mode::MasterStack, 3, true));
    let back = Layout::from_saved(&saved, |name| name[1..].parse().ok()).unwrap();
    assert_eq!(shape(back.layout.root()), shape(l.root()));
    assert_eq!((back.focus, back.zoom), (3, true));
    let below = stacked_as(BELOW, 4);
    let args = write_args(&below.to_saved(2, false, named));
    assert_eq!(args.join(" "), "restore master-stack column 2 667 pane s1 333 row 3 333 pane s2 334 pane s3 333 pane s4 focus 1");
    let read = read_args(&args.iter().map(String::as_str).collect::<Vec<_>>()).unwrap().shown.layout;
    let back = Layout::from_saved(&read, |name| name[1..].parse().ok()).unwrap();
    assert_eq!((shape(back.layout.root()), back.layout.master(), back.focus), (shape(below.root()), Some(1), 2), "the stack below as the tree has it");
}

#[test]
fn permille_that_do_not_add_up_are_taken_in_proportion() {
    use layout::SavedNode as Saved;
    let saved = |children: Vec<(u16, Saved)>| proto::SavedLayout { mode: Mode::Bsp, root: Saved::Split { dir: Dir::Row, children }, focus: 0, zoom: false };
    let back = Layout::<u32>::from_saved(&saved(vec![(500, Saved::Pane("1".into())), (250, Saved::Pane("2".into()))]), |n| n.parse().ok()).unwrap();
    let Node::Split { children, .. } = back.layout.root() else { panic!("a split") };
    assert!((children[0].0 - 2.0 / 3.0).abs() < 1e-6 && (children[1].0 - 1.0 / 3.0).abs() < 1e-6, "{children:?}");
    let back = Layout::<u32>::from_saved(&saved(vec![(0, Saved::Pane("1".into())), (0, Saved::Pane("2".into()))]), |n| n.parse().ok()).unwrap();
    assert_eq!(shape(back.layout.root()), "row(500:1 500:2)", "nothing: even");
    let thirds = Layout::with_root(Mode::Bsp, split(Dir::Row, (1..=3).map(|p| (1.0 / 3.0, pane(p))).collect()));
    let layout::SavedNode::Split { children, .. } = thirds.to_saved(1, false, named).root else { panic!("a split") };
    assert_eq!(children.iter().map(|(p, _)| *p).collect::<Vec<_>>(), [333, 334, 333]);
}

#[test]
fn panes_of_sessions_not_opened_are_closed_and_the_nearest_takes_the_focus() {
    let saved = stacked(4).to_saved(1, true, named);
    let without = |gone: &'static [&'static str]| move |name: &str| (!gone.contains(&name)).then(|| name[1..].parse::<u32>().unwrap());
    let back = Layout::from_saved(&saved, without(&["s1"])).unwrap();
    assert_eq!(shape(back.layout.root()), "row(667:2 333:column(501:3 499:4))", "the master gone: the stack's first promoted");
    assert_eq!((back.focus, back.zoom), (2, false), "the nearest in front order, not zoomed");
    let back = Layout::from_saved(&stacked(4).to_saved(3, true, named), without(&["s3"])).unwrap();
    assert_eq!((back.focus, back.zoom), (2, false), "of two as near, the one before");
    let back = Layout::from_saved(&saved, without(&["s3"])).unwrap();
    assert_eq!((back.focus, back.zoom), (1, true), "the focused one kept");
    assert!(Layout::from_saved(&saved, without(&["s1", "s2", "s3", "s4"])).is_none());
    let below = stacked_as(BELOW, 4).to_saved(0, false, named);
    let back = Layout::from_saved(&below, without(&["s1"])).unwrap();
    assert_eq!(shape(back.layout.root()), "column(667:2 333:row(501:3 499:4))", "below, the master gone: the stack's first promoted");
}

#[test]
fn a_layout_is_written_as_arguments_and_read_back_whatever_its_names() {
    let names = ["with space", "tab\there", "new\nline", "--name", "", "focus", "zoom", "pane", "row", "2"];
    let mut l = Layout::new(Mode::MasterStack, 0);
    for p in 1..names.len() as u32 {
        l.root.split(l.panes()[p as usize - 1], p, if p % 2 == 0 { Side::Right } else { Side::Bottom }, 0.5);
    }
    let saved = l.to_saved(4, true, |p| names[p as usize].to_owned());
    let args = write_args(&saved);
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    assert_eq!(read_args(&words).map(|r| r.shown.layout).as_ref(), Some(&saved));
    let unzoomed = proto::SavedLayout { focus: 0, zoom: false, ..saved };
    let plain = write_args(&unzoomed);
    assert_eq!(plain, args[..args.len() - 3], "focus 0 and no zoom left unwritten");
    assert_eq!(read_args(&plain.iter().map(String::as_str).collect::<Vec<_>>()).map(|r| r.shown.layout), Some(unzoomed));

    let example = "restore master-stack row 2 667 pane A 333 column 2 500 pane B 500 pane C focus 2 zoom";
    let read = read_args(&example.split(' ').collect::<Vec<_>>()).unwrap().shown.layout;
    assert_eq!((read.mode, read.focus, read.zoom), (Mode::MasterStack, 2, true));
    assert_eq!(write_args(&read).join(" "), example);
    let back = Layout::from_saved(&read, |n| Some(n.as_bytes()[0] as u32)).unwrap();
    assert_eq!(back.layout.panes(), [b'A' as u32, b'B' as u32, b'C' as u32]);
    for wrong in [
        "restore",
        "restore tabs pane A",
        "restore bsp pane",
        "restore bsp row 0",
        "restore bsp row 2 500 pane A",
        "restore bsp pane A extra",
        "restore bsp pane A zoom focus 1",
        "attach A",
    ] {
        assert_eq!(read_args(&wrong.split(' ').collect::<Vec<_>>()), None, "{wrong}");
    }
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

    let one = l.arrange(ROOM).tile(1).unwrap().rect;
    let swap = l.drop_zone(3, into(&l, 1, 0.5, 0.5), BAND, ROOM).unwrap();
    assert_eq!(swap.place, Ok(one), "swapped, it takes the other's rectangle");
    let left = l.drop_zone(3, into(&l, 1, 0.1, 0.5), BAND, ROOM).unwrap();
    let Ok(place) = left.place else { panic!("{left:?}") };
    assert_eq!((place.x, place.y, place.h), (AREA.x, AREA.y, AREA.h), "the left half of the master's place");
    assert!((place.w - one.w / 2.0).abs() <= CELL.0, "{place:?} of {one:?}");

    let mut docked = l.clone();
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
fn a_pane_dropped_in_from_outside_docks_as_one_dragged_and_in_a_middle_takes_that_panes_place() {
    let one = Layout::new(Mode::MasterStack, 1);
    let (x, y) = into(&one, 1, 0.5, 0.5);
    let zone = one.drop_in_zone(9, (x, y), BAND, ROOM).unwrap();
    assert_eq!(zone, Zone { dock: Dock::Swap(1), place: Ok(one.arrange(ROOM).tile(1).unwrap().rect) }, "a lone pane's middle: shown there");
    assert_eq!(one.drop_in_zone(9, into(&one, 1, 0.9, 0.5), BAND, ROOM).map(|z| z.dock), Some(Dock::Beside(1, Side::Right)), "beside a lone pane");
    assert_eq!(one.drop_in_zone(9, (AREA.x + 1.0, y), BAND, ROOM).map(|z| z.dock), Some(Dock::Edge(Side::Left)));
    assert_eq!(one.drop_in_zone(9, (x, AREA.y - 1.0), BAND, ROOM), None, "outside the area");

    let l = stacked(3);
    let left = l.drop_in_zone(9, into(&l, 1, 0.1, 0.5), BAND, ROOM).unwrap();
    let Ok(place) = left.place else { panic!("{left:?}") };
    assert_eq!((left.dock, place.x, place.h), (Dock::Beside(1, Side::Left), AREA.x, AREA.h), "the left half of the master's place");
    let mut beside = l.clone();
    beside.split(1, 9, Side::Left, ROOM).unwrap();
    assert_eq!(shape(beside.root()), "row(333:9 334:1 333:column(500:2 500:3))", "as a pane docked there");
    let mut edge = l.clone();
    edge.edge(9, Side::Left, ROOM).unwrap();
    assert_eq!(shape(edge.root()), "row(333:9 445:1 222:column(500:2 500:3))", "a third along the side, as a pane docked there");

    let small = Room { area: Rect { x: 0.0, y: 0.0, w: 500.0, h: 600.0 }, ..ROOM };
    let two = Layout::with_root(Mode::Bsp, split(Dir::Row, vec![(0.5, pane(1)), (0.5, pane(2))]));
    let r = two.arrange(small).tile(1).unwrap().rect;
    let zone = two.drop_in_zone(9, (r.x + r.w * 0.9, r.y + r.h * 0.5), BAND, small).unwrap();
    assert_eq!(zone.place, Err(Refusal::TooSmall), "12 columns each");
}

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
fn a_lone_pane_docked_stays_as_it_is() {
    let mut l = Layout::new(Mode::Bsp, 1);
    assert_eq!(l.dock(1, Dock::Edge(Side::Left), ROOM), Ok(()));
    assert_eq!(l.root(), &pane(1), "not beside itself");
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
fn restoring_shows_a_session_once_and_gives_a_share_of_none_some_room() {
    let saved =
        read_args(&["restore", "bsp", "row", "3", "0", "pane", "a", "500", "pane", "b", "500", "pane", "a", "focus", "2", "zoom"]).unwrap().shown.layout;
    let mut next = 0;
    let restored = Layout::from_saved(&saved, |_| {
        next += 1;
        Some(next)
    })
    .unwrap();
    assert_eq!(restored.layout.panes(), [1, 2], "the second pane of a left out");
    assert!(restored.layout.arrange(ROOM).tile(1).unwrap().cols > 0);
    assert_eq!((restored.focus, restored.zoom), (2, false), "the nearest kept; not the one zoomed");
}

#[test]
fn the_least_the_panes_take_adds_up_side_by_side_and_takes_the_most_across() {
    let pane_w = 20.0 * CELL.0 + 2.0 * PAD;
    let pane_h = 5.0 * CELL.1 + 2.0 * PAD;
    assert_eq!(Layout::new(Mode::MasterStack, 1).least(CELL, PAD), (pane_w, pane_h), "alone, no header");
    assert_eq!(stacked(3).least(CELL, PAD), (2.0 * pane_w, 2.0 * (pane_h + CELL.1)), "the master beside a stack of two, each with a header");
    let l = stacked(3);
    let (w, h) = l.least(CELL, PAD);
    assert!(l.fits(Room { area: Rect { w, h, ..AREA }, ..ROOM }));
    assert!(!l.fits(Room { area: Rect { w: w - 1.0, h, ..AREA }, ..ROOM }), "a pixel too narrow");
    assert!(!l.fits(Room { area: Rect { w, h: h - 1.0, ..AREA }, ..ROOM }), "a pixel too short");
    let small = Room { area: Rect { w: 100.0, h: 50.0, ..AREA }, ..ROOM };
    assert_eq!(l.least_room(small).area, Rect { w, h, ..AREA }, "grown to it");
    assert_eq!(l.least_room(ROOM), ROOM, "kept where it holds it");
    assert_eq!(stacked_as(BELOW, 4).least(CELL, PAD), (3.0 * pane_w, 2.0 * (pane_h + CELL.1)), "the master over a stack of three");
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

const SPUR: f32 = 30.0;
const INSET: f32 = 2.0;

fn route(a: &Arranged<u32>, from: u32, to: u32) -> Vec<(f32, f32)> {
    let way = a.route(from, to, SPUR, INSET).unwrap_or_else(|| panic!("no way from {from} to {to}"));
    keeps_to_the_lines(a, AREA, from, to, &way);
    way
}

/// `way` begins inside `from` and ends inside `to`, each of its stretches goes straight across
/// or down and turns where the next begins, and between the two spurs each is on the middle of
/// a border's line or on a side of `area`, [`INSET`] in.
fn keeps_to_the_lines(a: &Arranged<u32>, area: Rect, from: u32, to: u32, way: &[(f32, f32)]) {
    let inside = |pane: u32, (x, y): (f32, f32)| {
        let r = rect(a, pane);
        x > r.x && x < r.right() && y > r.y && y < r.bottom()
    };
    assert!(inside(from, way[0]) && inside(to, *way.last().unwrap()), "from inside the one into the other: {way:?}");
    let down = |s: &[(f32, f32)]| s[0].0 == s[1].0;
    for s in way.windows(2) {
        assert!((s[0].0 == s[1].0) != (s[0].1 == s[1].1), "straight across or down, and not a point: {way:?}");
    }
    for turn in way.windows(3) {
        assert!(down(&turn[..2]) != down(&turn[1..]), "a turn at each point: {way:?}");
    }
    // A line as where it is across, and from where to where along.
    let reach = INSET + 1.5;
    let line = |l: Rect| if l.h > l.w { (true, l.x + 0.5, l.y, l.bottom()) } else { (false, l.y + 0.5, l.x, l.right()) };
    let sides = [
        (true, area.x + INSET, area.y, area.bottom()),
        (true, area.right() - INSET, area.y, area.bottom()),
        (false, area.y + INSET, area.x, area.right()),
        (false, area.bottom() - INSET, area.x, area.right()),
    ];
    let lines: Vec<_> = a.borders.iter().map(|b| line(b.line)).chain(sides).collect();
    for s in way[1..way.len() - 1].windows(2) {
        let (across, one, other) = if down(s) { (s[0].0, s[0].1, s[1].1) } else { (s[0].1, s[0].0, s[1].0) };
        // Two borders in one line carry a stretch between them: each place along it is on one.
        for step in 0..=64 {
            let at = one + (other - one) * step as f32 / 64.0;
            let on = |l: &(bool, f32, f32, f32)| l.0 == down(s) && l.1 == across && at >= l.2 - reach && at <= l.3 + reach;
            assert!(lines.iter().any(on), "{s:?} of {way:?} is on no line at {at}");
        }
    }
}

/// The middle of a border's line across it: where a mark on it is.
fn line_x(a: &Arranged<u32>, i: usize) -> f32 {
    a.borders[i].line.x + 0.5
}

fn line_y(a: &Arranged<u32>, i: usize) -> f32 {
    a.borders[i].line.y + 0.5
}

fn middle(a: &Arranged<u32>, pane: u32) -> (f32, f32) {
    let r = rect(a, pane);
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

#[test]
fn the_way_between_a_master_and_a_pane_of_its_stack_is_along_the_border_they_share() {
    let a = stacked(4).arrange(ROOM);
    let x = line_x(&a, a.borders.iter().position(|b| b.line.h > b.line.w).unwrap());
    let (m, w) = (middle(&a, 1).1, middle(&a, 4).1);
    assert_eq!(route(&a, 1, 4), [(x - SPUR, m), (x, m), (x, w), (x + SPUR, w)], "out of the master, down the border, into the last of the stack");
    assert_eq!(route(&a, 4, 1), [(x + SPUR, w), (x, w), (x, m), (x - SPUR, m)], "and the same way back");
    let two = middle(&a, 2).1;
    assert_eq!(route(&a, 2, 4), [(x + SPUR, two), (x, two), (x, w), (x + SPUR, w)], "two of the stack apart: by the master's border, the shorter way");
    let (across, under) = (middle(&a, 2).0, rect(&a, 3).y.floor() + 0.5);
    assert_eq!(route(&a, 2, 3), [(across, under - SPUR), (across, under + SPUR)], "two of the stack that touch: across their border");
}

#[test]
fn two_panes_side_by_side_are_joined_across_their_border() {
    let a = arranged(split(Dir::Row, vec![(0.5, pane(1)), (0.5, pane(2))]));
    let (x, y) = (line_x(&a, 0), middle(&a, 1).1);
    assert_eq!(route(&a, 1, 2), [(x - SPUR, y), (x + SPUR, y)]);
    let a = arranged(split(Dir::Column, vec![(0.5, pane(1)), (0.5, pane(2))]));
    let (x, y) = (middle(&a, 1).0, line_y(&a, 0));
    assert_eq!(route(&a, 2, 1), [(x, y + SPUR), (x, y - SPUR)]);
}

#[test]
fn a_master_on_top_reaches_a_pane_of_the_row_below_along_the_border_under_it() {
    let below = split(Dir::Row, vec![(0.34, pane(2)), (0.33, pane(3)), (0.33, pane(4))]);
    let a = arranged(split(Dir::Column, vec![(0.6, pane(1)), (0.4, below)]));
    let y = line_y(&a, a.borders.iter().position(|b| b.line.w > b.line.h).unwrap());
    let (m, w) = (middle(&a, 1).0, middle(&a, 3).0);
    assert!((m - w).abs() < 1.0, "their middles are half a pixel apart");
    assert_eq!(route(&a, 1, 3), [((m + w) / 2.0, y - SPUR), ((m + w) / 2.0, y + SPUR)], "straight into the one under its middle, without a step aside");
    // The last of the row is nearer by the border at its left than by the middle of its top.
    let (left, down) = (rect(&a, 4).x.floor() + 0.5, middle(&a, 4).1);
    assert_eq!(route(&a, 1, 4), [(m, y - SPUR), (m, y), (left, y), (left, down), (left + SPUR, down)]);
}

#[test]
fn panes_whose_borders_do_not_meet_are_joined_round_a_side_of_the_area() {
    let a = arranged(split(Dir::Row, vec![(0.3, pane(1)), (0.4, pane(2)), (0.3, pane(3))]));
    let way = route(&a, 1, 3);
    let (first, second) = (line_x(&a, 0), line_x(&a, 1));
    let side = way[2].1;
    assert!(side == AREA.y + INSET || side == AREA.bottom() - INSET, "{way:?}");
    let (from, to) = (middle(&a, 1).1, middle(&a, 3).1);
    assert_eq!(way, [(first - SPUR, from), (first, from), (first, side), (second, side), (second, to), (second + SPUR, to)]);
}

#[test]
fn in_a_tree_of_halves_the_way_is_the_shortest_along_the_borders() {
    // One at the left; at its right two over a pair side by side.
    let lower = split(Dir::Row, vec![(0.5, pane(3)), (0.5, pane(4))]);
    let right = split(Dir::Column, vec![(0.5, pane(2)), (0.5, lower)]);
    let a = arranged(split(Dir::Row, vec![(0.5, pane(1)), (0.5, right)]));
    // Into pane 4 from above, along the border under pane 2: shorter than round by its left. That
    // border meets pane 1's side a little off its middle, and the way leaves pane 1 there.
    let (x, y) = (middle(&a, 4).0, rect(&a, 4).y.floor() + 0.5);
    assert!((y - middle(&a, 1).1).abs() < SPUR && y != middle(&a, 1).1);
    assert_eq!(route(&a, 1, 4), [(line_x(&a, 0) - SPUR, y), (x, y), (x, y + SPUR)]);
    for (from, to) in [(1, 2), (2, 3), (3, 4), (4, 2), (3, 1)] {
        let (there, mut back) = (route(&a, from, to), route(&a, to, from));
        back.reverse();
        assert_eq!(there, back, "{from} to {to} and back");
    }
}

#[test]
fn a_way_that_turns_near_the_middle_of_a_panes_side_goes_in_from_the_turn() {
    // One at the left, two halves at its right, in an area taller than wide: the border between
    // the halves meets the left one's side at a T, a few pixels from that side's middle.
    let area = Rect { x: 30.0, y: 40.0, w: 403.0, h: 911.0 };
    let tree = |upper: f32| split(Dir::Row, vec![(0.5, pane(1)), (0.5, split(Dir::Column, vec![(upper, pane(2)), (1.0 - upper, pane(3))]))]);
    let ways = |upper: f32| {
        let a = Layout::with_root(Mode::Bsp, tree(upper)).arrange(Room { area, ..ROOM });
        let way = |from, to| {
            let way = a.route(from, to, SPUR, INSET).unwrap();
            keeps_to_the_lines(&a, area, from, to, &way);
            way
        };
        (way(3, 1), way(1, 2), line_x(&a, 0), line_y(&a, 1), middle(&a, 1).1, middle(&a, 3).0)
    };
    let (up, down, x, y, m, across) = ways(0.5);
    assert!(y != m && (y - m).abs() < SPUR, "the T is a little off the middle");
    assert_eq!(up, [(across, y + SPUR), (across, y), (x - SPUR, y)], "no step along the side");
    assert_eq!(down, [(x - SPUR, y), (across, y), (across, y - SPUR)]);
    // A turn further than the spur from the middle is not where the way goes in.
    let (_, down, x, y, m, across) = ways(0.4);
    assert!(m - y > SPUR);
    assert_eq!(down, [(x - SPUR, m), (x, m), (x, y), (across, y), (across, y - SPUR)]);
}

/// A row of two columns of two, a spiral of halves, and a pane beside three whose borders stop
/// at T's.
fn halved() -> Vec<Node<u32>> {
    let column = |a, b| split(Dir::Column, vec![(0.5, pane(a)), (0.5, pane(b))]);
    let spiral = split(Dir::Column, vec![(0.5, pane(3)), (0.5, split(Dir::Row, vec![(0.5, pane(4)), (0.5, column(5, 6))]))]);
    vec![
        split(Dir::Row, vec![(0.5, column(1, 2)), (0.5, column(3, 4))]),
        split(Dir::Row, vec![(0.5, column(1, 2)), (0.5, spiral)]),
        split(Dir::Row, vec![(0.4, pane(1)), (0.6, split(Dir::Column, vec![(0.3, pane(2)), (0.3, pane(3)), (0.4, pane(4))]))]),
    ]
}

#[test]
fn every_way_keeps_to_the_lines_in_halves_and_with_a_stack_at_either_side() {
    // Whole pixels, and the cells and the area of a fractional scale.
    let rooms = [ROOM, Room { area: Rect { x: 210.0, y: 45.0, w: 1137.0, h: 1642.5 }, cell: (12.6, 25.5), pad: 12.0 }];
    for room in rooms {
        let stacks = [MASTER, BELOW].into_iter().flat_map(|master| (2..=5).map(move |count| stacked_as(master, count)));
        let layouts = halved().into_iter().map(|root| Layout::with_root(Mode::Bsp, root)).chain(stacks);
        for layout in layouts {
            let a = layout.arrange(room);
            let panes: Vec<u32> = a.tiles.iter().map(|(pane, _)| *pane).collect();
            for (&from, &to) in panes.iter().flat_map(|from| panes.iter().map(move |to| (from, to))).filter(|(from, to)| from != to) {
                let way = a.route(from, to, SPUR, INSET).unwrap_or_else(|| panic!("no way from {from} to {to}"));
                keeps_to_the_lines(&a, room.area, from, to, &way);
                let mut back = a.route(to, from, SPUR, INSET).unwrap();
                back.reverse();
                assert_eq!(way, back, "{from} to {to} and back");
                // No step of a few pixels along a border between the two spurs.
                for s in way[1..way.len() - 1].windows(2) {
                    let long = (s[1].0 - s[0].0).abs() + (s[1].1 - s[0].1).abs();
                    assert!(long >= SPUR, "{from} to {to}: a step of {long} in {way:?}");
                }
            }
        }
    }
}

#[test]
fn a_spur_is_no_longer_than_a_quarter_of_its_pane() {
    let a = arranged(split(Dir::Row, vec![(0.5, pane(1)), (0.5, pane(2))]));
    let way = a.route(1, 2, 400.0, INSET).unwrap();
    assert_eq!((way[1].0 - way[0].0, way.len()), (rect(&a, 1).w / 4.0 + rect(&a, 2).w / 4.0, 2));
}

#[test]
fn there_is_no_way_to_the_same_pane_one_not_shown_or_with_one_pane_alone() {
    let layout = stacked(3);
    let a = layout.arrange(ROOM);
    assert_eq!(a.route(2, 2, SPUR, INSET), None);
    assert_eq!(a.route(2, 9, SPUR, INSET), None);
    assert_eq!(layout.arrange_alone(2, ROOM).route(2, 3, SPUR, INSET), None, "the other is hidden");
    assert_eq!(Layout::new(Mode::MasterStack, 1).arrange(ROOM).route(1, 1, SPUR, INSET), None);
}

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

    // The whole stack, by the border beside the master.
    assert!(l.move_border(&[], 0, AREA.right() - 20.0, ROOM));
    assert_eq!(l.folded(), [2, 3]);
    assert!(l.move_border(&[], 0, AREA.right() - 400.0, ROOM));
    assert!(l.folded().is_empty());
    // The one with the focus; then none is left to fold the other.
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
