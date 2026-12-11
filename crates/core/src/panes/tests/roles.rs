//! The panes arranged by what each is for (`Layout::arrange_by_role`).

use super::{super::roles::without_gaps, *};

/// The room of an area of so many cells.
fn cells(cols: u16, rows: u16) -> Room {
    Room { area: Rect { x: 0.0, y: 0.0, w: f32::from(cols) * CELL.0, h: f32::from(rows) * CELL.1 }, ..ROOM }
}

const WIDE: (u16, u16) = (237, 55);

/// Panes 1 to `count` in auto, 1 the master and the others one above another.
fn auto(count: u32) -> Layout<u32> {
    let rest: Vec<u32> = (2..=count).collect();
    Layout::with_root(Mode::Auto, split(Dir::Row, vec![(0.5, pane(1)), (0.5, line(&rest, Dir::Column))]))
}

/// Panes 1 to `count` arranged in `room`, 1 the main one and those of `agents` agents; and
/// again, which changes nothing.
fn by_role(count: u32, agents: &[u32], room: Room) -> Layout<u32> {
    let mut l = auto(count);
    again(&mut l, 1, agents, room);
    l
}

/// Arranges `l`, and once more with its first pane the main one, which changes nothing.
fn again(l: &mut Layout<u32>, main: u32, agents: &[u32], room: Room) {
    l.arrange_by_role(main, |p| agents.contains(&p), room).unwrap();
    let root = l.root().clone();
    assert_eq!(l.panes()[0], main, "the main one first");
    l.arrange_by_role(main, |p| agents.contains(&p), room).unwrap();
    assert_eq!(l.root(), &root, "arranged again, as it was");
}

fn grid_of(l: &Layout<u32>, pane: u32, room: Room) -> (u16, u16) {
    let a = l.arrange(room);
    let t = a.tile(pane).unwrap();
    (t.cols, t.rows)
}

#[test]
fn the_main_one_is_tall_at_the_left_the_agents_in_a_grid_and_the_rest_in_a_low_strip() {
    let room = cells(WIDE.0, WIDE.1);
    let l = by_role(6, &[2, 3, 4, 5], room);
    assert_eq!(shape(l.root()), "row(385:1 615:column(800:row(500:column(500:2 500:3) 500:column(500:4 500:5)) 200:6))");
    assert_eq!(l.master(), Some(1));
    assert!(l.arrange(room).fits());
    assert_eq!(grid_of(&l, 1, room).1, 53, "the whole height, less its header and margins");
    // Two of the rest lie side by side.
    let l = by_role(7, &[2, 3, 4, 5], room);
    assert_eq!(shape(l.root()), "row(385:1 615:column(800:row(500:column(500:2 500:3) 500:column(500:4 500:5)) 200:row(500:6 500:7)))");
}

#[test]
fn the_panes_keep_their_order_among_the_agents_and_among_the_rest() {
    let room = cells(WIDE.0, WIDE.1);
    let l = by_role(6, &[3, 5], room);
    assert_eq!(l.panes(), [1, 3, 5, 2, 4, 6]);
    // Another main one: the one before it takes its place in the order.
    let mut l = by_role(6, &[2, 3, 4, 5], room);
    again(&mut l, 4, &[1, 2, 3, 5], room);
    assert_eq!(l.panes(), [4, 1, 2, 3, 5, 6]);
    assert_eq!(l.arrange_by_role(9, |_| true, room), Err(Refusal::NoPane));
}

#[test]
fn with_no_agent_but_the_main_one_the_rest_are_the_grid() {
    let room = cells(WIDE.0, WIDE.1);
    assert_eq!(shape(by_role(2, &[], room).root()), "row(556:1 444:2)");
    assert_eq!(shape(by_role(3, &[1], room).root()), "row(556:1 444:column(500:2 500:3))");
    assert_eq!(shape(by_role(2, &[2], room).root()), "row(556:1 444:2)", "an agent alone");
}

#[test]
fn uneven_columns_have_the_panes_over_at_the_end() {
    let room = cells(WIDE.0, WIDE.1);
    assert_eq!(shape(by_role(4, &[2, 3, 4], room).root()), "row(385:1 307:2 308:column(500:3 500:4))");
    assert_eq!(shape(by_role(6, &[2, 3, 4, 5, 6], room).root()), "row(341:1 220:2 219:column(500:3 500:4) 220:column(500:5 500:6))");
}

/// The grid of panes 2 to `agents` + 1, beside or under pane 1: how many are in each column, from
/// the left, and the cells of the main one and of the smallest of the grid.
fn grid(agents: u32, strip: bool, room: Room) -> (Vec<usize>, (u16, u16), (u16, u16)) {
    let names: Vec<u32> = (2..=agents + 1).collect();
    let l = by_role(agents + 1 + u32::from(strip), &names, room);
    let a = l.arrange(room);
    let mut columns: Vec<(f32, usize)> = Vec::new();
    for x in names.iter().map(|p| a.tile(*p).unwrap().rect.x) {
        match columns.iter_mut().find(|(at, _)| *at == x) {
            Some((_, count)) => *count += 1,
            None => columns.push((x, 1)),
        }
    }
    if strip {
        let low = a.tile(agents + 2).unwrap().rect;
        assert!((low.bottom() - room.area.bottom()).abs() < 1.0 && low.h < room.area.h * 0.25, "a strip: {low:?}");
    }
    let sizes = names.iter().map(|p| grid_of(&l, *p, room));
    let least = sizes.reduce(|a, b| (a.0.min(b.0), a.1.min(b.1))).unwrap();
    (columns.into_iter().map(|(_, count)| count).collect(), grid_of(&l, 1, room), least)
}

#[test]
fn four_agents_over_a_strip_are_two_by_two_with_the_main_one_at_its_share() {
    assert_eq!(grid(4, true, cells(237, 55)), (vec![2, 2], (90, 53), (72, 20)));
    assert_eq!(grid(4, true, cells(237, 50)), (vec![2, 2], (90, 48), (72, 18)), "the least rows that are enough");
    assert_eq!(grid(4, true, cells(237, 49)).0, [1, 1, 1, 1], "under them: side by side");
}

#[test]
fn eight_agents_are_two_rows_of_four_with_the_main_one_held_at_80_columns() {
    let room = cells(237, 55);
    assert_eq!(grid(8, false, room), (vec![2, 2, 2, 2], (80, 53), (38, 26)));
    assert_eq!(grid(8, true, room), (vec![2, 2, 2, 2], (80, 53), (38, 20)));
}

#[test]
fn the_main_one_grows_to_80_columns_only_as_far_as_the_grids_keep_36() {
    assert_eq!(grid(2, false, cells(120, 40)), (vec![2], (80, 38), (38, 18)), "more than its share");
    assert_eq!(grid(6, true, cells(160, 45)), (vec![2, 2, 2], (48, 43), (36, 16)), "what three columns of 36 leave");
}

#[test]
fn of_arrangements_enough_for_their_purpose_one_without_gaps_is_taken_then_the_roomier() {
    let room = cells(400, 100);
    assert_eq!(grid(4, true, room), (vec![2, 2], (153, 98), (122, 38)), "not one column of 177 by 18");
    assert_eq!(grid(5, false, room), (vec![2, 3], (153, 98), (122, 31)), "nor one of five, 177 by 18");
    // Three columns would be as good but for their being 2, 3 and 3.
    assert_eq!(grid(8, false, cells(280, 70)), (vec![2, 2, 2, 2], (80, 68), (49, 33)));
    // Two side by side would be roomier: one row is no grid.
    assert_eq!(grid(2, true, cells(237, 55)), (vec![2], (130, 53), (105, 20)));
}

#[test]
fn a_grid_without_gaps_is_every_column_as_long_and_neither_one_row_nor_one_column_of_three() {
    let without = |panes: usize| (1..=panes).filter(|c| without_gaps(panes, *c)).collect::<Vec<_>>();
    assert_eq!([1, 2, 3, 4, 8].map(without), [vec![1], vec![1], vec![], vec![2], vec![2, 4]]);
}

#[test]
fn a_small_window_has_as_many_columns_as_leave_each_pane_its_least() {
    let room = cells(80, 24);
    assert_eq!(grid(4, false, room), (vec![2, 2], (29, 22), (24, 10)));
    let mut l = auto(8);
    assert_eq!(l.arrange_by_role(1, |_| true, room), Err(Refusal::TooSmall));
}

#[test]
fn a_folded_pane_counts_as_the_header_it_is() {
    let room = cells(120, 40);
    assert_eq!(shape(by_role(5, &[2, 3, 4, 5], room).root()), "row(387:1 306:column(500:2 500:3) 307:column(500:4 500:5))", "all open: two columns");
    let mut l = auto(5);
    l.fold(&[2, 3, 4]);
    again(&mut l, 1, &[2, 3, 4, 5], room);
    assert_eq!(shape(l.root()), "row(673:1 327:column(250:2 250:3 250:4 250:5))", "one has the column but for the headers");
    assert_eq!(l.folded(), [2, 3, 4], "none opened");
    // Small only where it is folded.
    let small = cells(60, 20);
    assert_eq!(auto(8).arrange_by_role(1, |_| true, small), Err(Refusal::TooSmall));
    let mut l = auto(8);
    l.fold(&[2, 3, 4, 5, 6, 7]);
    again(&mut l, 1, &[2, 3, 4, 5, 6, 7, 8], small);
    assert_eq!(grid_of(&l, 8, small).1, 12, "what the six headers leave");
}

#[test]
fn in_an_area_taller_than_wide_the_main_one_is_at_the_top_and_the_strip_at_the_bottom() {
    let room = cells(100, 100);
    assert!(room.area.h > room.area.w, "in pixels");
    let l = by_role(4, &[2, 3], room);
    assert_eq!(shape(l.root()), "column(308:1 246:2 246:3 200:4)", "one column, its panes in the root's line");
    assert_eq!(l.master(), Some(1));
    let room = cells(200, 110);
    let l = by_role(6, &[2, 3, 4, 5], room);
    assert_eq!(shape(l.root()), "column(308:1 492:row(500:column(500:2 500:3) 500:column(500:4 500:5)) 200:6)");
    assert_eq!(l.master(), Some(1));
    // It grows to 24 rows while each row of the grid keeps 12.
    assert_eq!(grid(4, false, cells(75, 60)), (vec![2, 2], (74, 24), (36, 15)));
    assert_eq!(grid(5, false, cells(75, 60)), (vec![2, 3], (74, 18), (36, 12)));
}

#[test]
fn without_room_for_the_strip_the_rest_are_in_the_grid() {
    // A fifth of the height is less than the strip's panes take.
    let room = cells(120, 26);
    let l = by_role(3, &[2], room);
    assert_eq!(shape(l.root()), "row(673:1 327:column(500:2 500:3))");
    let l = by_role(4, &[4], room);
    assert_eq!(l.panes(), [1, 4, 2, 3], "after the agents");
}

#[test]
fn panes_that_do_not_fit_are_left_as_they_were() {
    let mut l = auto(4);
    let before = l.root().clone();
    assert_eq!(l.arrange_by_role(1, |_| true, cells(45, 12)), Err(Refusal::TooSmall));
    assert_eq!(l.root(), &before);
}

#[test]
fn one_pane_is_arranged_as_it_is() {
    let mut l = Layout::new(Mode::Auto, 1);
    assert_eq!(l.arrange_by_role(1, |_| true, cells(5, 2)), Ok(()));
    assert_eq!(shape(l.root()), "1");
}

#[test]
fn the_panes_are_arranged_in_any_mode_which_stays() {
    let room = cells(WIDE.0, WIDE.1);
    for mode in Mode::ALL {
        let mut l = Layout::with_root(mode, line(&[1, 2, 3], Dir::Column));
        l.arrange_by_role(1, |p| p == 2, room).unwrap();
        assert_eq!((l.mode(), shape(l.root()).as_str()), (mode, "row(556:1 444:column(800:2 200:3))"));
    }
}

/// Two columns beside the main one with no strip, which are children of the root, and the same
/// in an area taller than wide.
fn without_strip() -> [(Layout<u32>, Room); 2] {
    let (wide, tall) = (cells(WIDE.0, WIDE.1), cells(100, 100));
    let layouts = [(by_role(5, &[2, 3, 4, 5], wide), wide), (by_role(4, &[2, 3], tall), tall)];
    for (l, _) in &layouts {
        assert!(matches!(l.root(), Node::Split { children, .. } if children.len() > 2), "{}", shape(l.root()));
    }
    layouts
}

#[test]
fn the_main_one_is_the_master_also_of_a_root_of_more_than_two() {
    for (mut l, _) in without_strip() {
        assert_eq!(l.master(), Some(1));
        let dir = l.root().dir();
        let mut stacked = l.clone();
        stacked.mode = Mode::MasterStack;
        assert_eq!(stacked.master(), None, "not in master stack");
        l.promote(3).unwrap();
        assert_eq!(l.panes()[..3], [3, 2, 1], "the one promoted and the main one");
        l.promote(3).unwrap();
        assert_eq!(l.panes()[..3], [2, 3, 1], "the main one and the one after it");
        assert_eq!(l.root().dir(), dir);
    }
}

#[test]
fn the_main_one_closed_the_first_of_the_grid_takes_its_place_and_share() {
    let [(mut wide, room), (mut tall, high)] = without_strip();
    assert!(wide.close(1));
    assert_eq!(shape(wide.root()), "row(385:2 307:3 308:column(500:4 500:5))");
    again(&mut wide, 2, &[3, 4, 5], room);
    let share = |l: &Layout<u32>| match l.root() {
        Node::Split { children, .. } => children[0].0,
        Node::Pane(_) => 1.0,
    };
    let was = share(&tall);
    assert!(tall.close(1));
    assert_eq!(tall.panes(), [2, 3, 4]);
    assert!(share(&tall) > was, "with two of three left the shares grow in proportion: {}", shape(tall.root()));
    again(&mut tall, 2, &[3], high);
}

#[test]
fn made_even_the_main_one_has_the_masters_share_and_the_others_the_rest_in_proportion() {
    let [(mut wide, room), (mut tall, high)] = without_strip();
    wide.equalize(room, Tiling { share: 0.5, ..MASTER }).unwrap();
    assert_eq!(shape(wide.root()), "row(500:1 250:column(500:2 500:3) 250:column(500:4 500:5))");
    tall.equalize(high, Tiling { share: 0.4, ..MASTER }).unwrap();
    assert_eq!(shape(tall.root()), "column(400:1 200:2 200:3 200:4)");
    tall.equalize_node(&[], high, Tiling { share: 0.5, ..MASTER }).unwrap();
    assert_eq!(shape(tall.root()), "column(500:1 167:2 166:3 167:4)");
}
