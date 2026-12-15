use super::*;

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
}

#[test]
fn in_a_tall_area_even_puts_the_panes_one_above_another_and_a_line_begun_keeps_its_direction() {
    let mut l = Layout::new(Mode::Even, 1);
    l.add(2, 1, TALL, MASTER).unwrap();
    assert_eq!(shape(l.root()), "column(500:1 500:2)", "a tall area: one above another");
    l.add(3, 1, ROOM, MASTER).unwrap();
    assert_eq!(shape(l.root()), "column(333:1 334:2 333:3)", "a line begun keeps its direction in another area");
}

#[test]
fn even_lines_the_panes_up_as_set_whatever_the_area() {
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
fn a_line_set_or_a_tree_without_a_line_does_not_follow_the_area() {
    let row = split(Dir::Row, vec![(0.5, pane(1)), (0.5, pane(2))]);
    for line in [Line::Row, Line::Column] {
        let mut l = Layout::with_root(Mode::Even, row.clone());
        assert!(!l.follow(TALL, Tiling { line, ..MASTER }), "{line:?} as set");
    }
    let mut l = Layout::with_root(Mode::Bsp, row.clone());
    assert!(!l.follow(TALL, MASTER), "BSP has no line");
    let mut l = Layout::new(Mode::Even, 1);
    assert!(!l.follow(TALL, MASTER), "one pane: no line");
}

#[test]
fn a_line_the_user_changed_does_not_follow_the_area() {
    let nested = split(Dir::Row, vec![(0.5, pane(1)), (0.5, split(Dir::Column, vec![(0.5, pane(2)), (0.5, pane(3))]))]);
    let mut l = Layout::with_root(Mode::Even, nested.clone());
    assert!(!l.follow(TALL, MASTER), "a shape the user changed");
    assert_eq!(l.root(), &nested);
}

#[test]
fn an_auto_line_follows_the_area_only_when_the_turned_line_fits() {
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
