//! Even (`panes.layout = "even"`): every pane in one line at the same size, its direction
//! (`panes.even_direction`) looked at when the line begins, when it is laid out again and, `auto`,
//! as the terminal area's size changes, and a window opened on sessions to be lined up at its own
//! size.

use super::*;

/// A window in even whose settings line the panes up as `line` says.
fn even_rig(line: panes::Line) -> Rig {
    let mut config = alone();
    (config.layout, config.tiling.line) = (panes::Mode::Even, line);
    panes_in(Rig::with(Start::New(None), config), false)
}

fn root_dir(rig: &Rig) -> Option<panes::Dir> {
    match rig.view.panes.tree.root() {
        panes::Node::Split { dir, .. } => Some(*dir),
        panes::Node::Pane(_) => None,
    }
}

/// The root's shares, which are the line's in even.
fn shares(rig: &Rig) -> Vec<f32> {
    let panes::Node::Split { children, .. } = rig.view.panes.tree.root() else { panic!("a split") };
    children.iter().map(|(s, _)| *s).collect()
}

fn even(shares: &[f32]) -> bool {
    shares.iter().all(|s| (s - 1.0 / shares.len() as f32).abs() < 1e-4)
}

#[test]
fn new_panes_go_to_the_end_of_the_line_and_closing_evens_it() {
    let mut rig = three_in_a_row(panes::Line::Auto);
    let [first, second, third] = ids(&rig);
    assert_eq!(rig.view.panes.focus, third);
    assert!(even(&shares(&rig)), "{:?}", shares(&rig));
    assert_eq!(rig.view.panes.tree.master(), None);
    rig.view.close_said(second);
    assert_eq!((rig.view.panes.tree.panes(), shares(&rig)), (vec![first, third], vec![0.5, 0.5]), "closed: even again");
}

/// A window in even as `line` sets it, wide, with three panes side by side: the second opened
/// from the first, so the line's end is not beside the focused pane.
fn three_in_a_row(line: panes::Line) -> Rig {
    let mut rig = even_rig(line);
    let first = rig.view.panes.focus;
    split_by_key(&mut rig, "t");
    let second = rig.view.panes.focus;
    rig.view.focus_pane(first);
    split_by_key(&mut rig, "u");
    let third = rig.view.panes.focus;
    assert_eq!(rig.view.panes.tree.panes(), [first, second, third], "at the end, not beside the focused pane");
    assert_eq!(root_dir(&rig), Some(if line == panes::Line::Column { panes::Dir::Column } else { panes::Dir::Row }));
    rig.requests();
    rig
}

fn ids(rig: &Rig) -> [PaneId; 3] {
    rig.view.panes.tree.panes().try_into().expect("three panes")
}

#[test]
fn an_auto_line_turns_as_the_window_turns_tall_and_back_its_shares_kept() {
    let mut rig = three_in_a_row(panes::Line::Auto);
    let ids = ids(&rig);
    let room = rig.view.room();
    let at = room.area.x + 0.5 * room.area.w;
    assert!(rig.view.tree_mut().move_border(&[], 0, at, room), "the first border dragged to the middle");
    let dragged = shares(&rig);
    assert!(!even(&dragged), "{dragged:?}");

    rig.view.set_size((400, 900));
    assert_eq!(root_dir(&rig), Some(panes::Dir::Column), "tall: one above another");
    assert_eq!(rig.view.panes.tree.panes(), ids, "in front order");
    assert_eq!(shares(&rig), dragged, "the shares kept");
    assert!(!rig.view.narrow(), "every pane shown");
    let rects = ids.map(|id| tile_of(&rig, id).rect);
    assert!(rects.windows(2).all(|w| w[0].bottom() == w[1].y), "top to bottom: {rects:?}");
    let resized = (1..4).flat_map(|i| rig.requests_on(i)).filter(|r| matches!(r, Request::Resize(_))).count();
    assert_eq!(resized, 3, "every pane told its size in the column");

    rig.view.set_size((800, 400));
    assert_eq!((root_dir(&rig), shares(&rig)), (Some(panes::Dir::Row), dragged), "wide again: side by side");
}

#[test]
fn near_square_the_line_stays_which_way_it_was() {
    let mut rig = three_in_a_row(panes::Line::Auto);
    rig.view.set_size((700, 750));
    assert_eq!(root_dir(&rig), Some(panes::Dir::Row), "taller, by less than 10%");
    rig.view.set_size((700, 800));
    assert_eq!(root_dir(&rig), Some(panes::Dir::Column), "taller by more than 10%");
    rig.view.set_size((750, 700));
    assert_eq!(root_dir(&rig), Some(panes::Dir::Column), "wider, by less than 10%");
}

#[test]
fn a_tree_whose_shape_was_changed_and_a_line_set_by_hand_stay_as_the_window_turns_tall() {
    let mut rig = three_in_a_row(panes::Line::Auto);
    let [a, b, c] = ids(&rig);
    let column = panes::Node::Split { dir: panes::Dir::Column, children: vec![(0.5, panes::Node::Pane(b)), (0.5, panes::Node::Pane(c))] };
    let nested = panes::Node::Split { dir: panes::Dir::Row, children: vec![(0.5, panes::Node::Pane(a)), (0.5, column)] };
    *rig.view.tree_mut() = panes::Layout::with_root(panes::Mode::Even, nested.clone());
    rig.view.set_size((400, 900));
    assert_eq!(rig.view.panes.tree.root(), &nested, "a shape the user changed: as it was");
    rig.view.perform(bindings::Action::RetilePanes);
    assert_eq!(root_dir(&rig), Some(panes::Dir::Column), "retiled: one line, one above another");

    let mut rig = three_in_a_row(panes::Line::Row);
    rig.view.set_size((400, 900));
    assert_eq!(root_dir(&rig), Some(panes::Dir::Row), "row as set: as it was");
    assert!(rig.view.narrow(), "too narrow for three side by side: the focused pane alone");
}

#[test]
fn a_line_transposed_stays_until_the_area_is_resized() {
    let mut rig = three_in_a_row(panes::Line::Auto);
    rig.view.perform(bindings::Action::TransposePanes);
    assert_eq!(root_dir(&rig), Some(panes::Dir::Column), "transposed in a wide window");
    rig.view.focus_pane(ids(&rig)[0]);
    rig.view.set_size((800, 400));
    assert_eq!(root_dir(&rig), Some(panes::Dir::Column), "the same size again: as it was");
    rig.view.set_size((820, 400));
    assert_eq!(root_dir(&rig), Some(panes::Dir::Row), "resized: along the wide area");
}

#[test]
fn set_to_a_direction_the_line_begins_that_way_whatever_the_window() {
    let mut rig = even_rig(panes::Line::Column);
    split_by_key(&mut rig, "t");
    assert_eq!(root_dir(&rig), Some(panes::Dir::Column), "one above another in a wide window");
}

#[test]
fn the_palette_changes_a_window_to_even_and_lines_its_panes_up() {
    let mut config = alone();
    config.layout = panes::Mode::MasterStack;
    let mut rig = panes_in(Rig::with(Start::New(None), config), false);
    let panes: Vec<PaneId> = std::iter::once(rig.view.panes.focus)
        .chain(["t", "u"].into_iter().map(|name| {
            split_by_key(&mut rig, name);
            rig.view.panes.focus
        }))
        .collect();
    assert!(rig.view.panes.tree.master().is_some());
    rig.view.open_palette();
    rig.view.palette.as_mut().unwrap().typed(&(lang::t().layout_named)(lang::t().even));
    rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    assert_eq!((rig.view.panes.tree.mode(), root_dir(&rig)), (panes::Mode::Even, Some(panes::Dir::Row)));
    assert_eq!(rig.view.panes.tree.panes(), panes, "in front order");
    assert!(even(&shares(&rig)));
}

/// A window opened on sessions `a`, `b` and `c` in even side by side, `retile` after them or
/// not, at `size`.
fn opened_on_three(retile: bool, size: (u32, u32)) -> Rig {
    let names: Vec<String> = ["a", "b", "c"].map(str::to_owned).to_vec();
    let mut words = panes::write_args(&panes::even_of(&names, panes::Dir::Row));
    if retile {
        words.push(panes::RETILE.to_owned());
    }
    let start = Start::from_words(&words.iter().map(String::as_str).collect::<Vec<_>>()).expect("the words read");
    let mut rig = Rig::with(start, alone());
    rig.view.set_size(size);
    let sessions = ["a", "b", "c"].iter().zip(0..).map(|(name, id)| proto::SessionInfo { id: SessionId(id), ..info(name) }).collect();
    rig.window(Notice::Sessions(sessions));
    rig
}

#[test]
fn a_window_opened_to_be_laid_out_again_lines_its_panes_up_at_its_own_size() {
    let mut rig = opened_on_three(true, (400, 900));
    assert_eq!((rig.view.panes.tree.mode(), root_dir(&rig)), (panes::Mode::Even, Some(panes::Dir::Column)), "tall: one above another");
    let attached: Vec<(String, Size)> =
        (1..4).flat_map(|i| rig.requests_on(i)).filter_map(|r| if let Request::Attach { name, size } = r { Some((name, size)) } else { None }).collect();
    assert_eq!(attached.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
    for (id, (name, size)) in rig.view.panes.tree.panes().into_iter().zip(&attached) {
        let tile = tile_of(&rig, id);
        assert_eq!((size.cols, size.rows), (tile.cols, tile.rows), "{name} attached at the size of its place in the column");
    }

    let rig = opened_on_three(false, (400, 900));
    assert_eq!(root_dir(&rig), Some(panes::Dir::Column), "without retile, as written (a hot restart), the auto line follows the window");
    let rig = opened_on_three(false, (900, 400));
    assert_eq!(root_dir(&rig), Some(panes::Dir::Row), "wide: as written");
}
