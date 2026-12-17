use super::*;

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
    let rooms = [ROOM, Room { area: Rect { x: 210.0, y: 45.0, w: 1137.0, h: 1642.5 }, cell: (12.6, 25.5), pad: 12.0, header: 25.5 }];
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
