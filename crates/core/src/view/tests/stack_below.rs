//! Master stack with the stack below the master (`panes.stack`), and a layout turned the other
//! way (`transpose-panes`).

use super::*;

/// A window whose settings put the stack below the master.
fn below_rig(hint: bool) -> Rig {
    let mut config = alone();
    config.tiling.stack = panes::Stack::Below;
    panes_in(Rig::with(Start::New(None), config), hint)
}

/// A window of a master and a stack of two below it, each on a connection of its own: the panes
/// in front order, and the places of their connections.
fn three_below() -> (Rig, [PaneId; 3], [usize; 3]) {
    let mut rig = below_rig(false);
    let first = rig.view.panes.focus;
    let two = split_by_key(&mut rig, "t");
    let second = rig.view.panes.focus;
    let three = split_by_key(&mut rig, "u");
    let third = rig.view.panes.focus;
    rig.requests();
    rig.view.effects();
    (rig, [first, second, third], [1, two, three])
}

fn root_dir(rig: &Rig) -> panes::Dir {
    let panes::Node::Split { dir, .. } = rig.view.panes.tree.root() else { panic!("a split") };
    *dir
}

fn master_share(rig: &Rig) -> f32 {
    let panes::Node::Split { children, .. } = rig.view.panes.tree.root() else { panic!("a split") };
    children[0].0
}

#[test]
fn set_below_a_split_puts_the_master_on_top_and_each_new_pane_at_the_end_of_the_row_under_it() {
    let mut rig = below_rig(true);
    let first = rig.view.panes.focus;
    split_by_key(&mut rig, "t");
    let second = rig.view.panes.focus;
    assert!(rig.view.shared.told.is_some(), "the first split's hint");
    split_by_key(&mut rig, "u");
    let third = rig.view.panes.focus;
    split_by_key(&mut rig, "v");
    let fourth = rig.view.panes.focus;
    assert_eq!((rig.view.panes.tree.master(), rig.view.panes.tree.panes()), (Some(first), vec![first, second, third, fourth]));
    let area = rig.view.area();
    let (master, stack) = (tile_of(&rig, first).rect, [second, third, fourth].map(|id| tile_of(&rig, id).rect));
    assert_eq!((master.x, master.y, master.w), (area.x, area.y, area.w), "the master across the whole width");
    assert!(stack.iter().all(|r| r.y == master.bottom() && r.bottom() == area.bottom()), "the stack in a row under it: {stack:?}");
    assert_eq!((stack[0].x, stack[1].x, stack[2].x, stack[2].right()), (area.x, stack[0].right(), stack[1].right(), area.right()));
    let cols = [second, third, fourth].map(|id| tile_of(&rig, id).cols);
    assert!(cols[0] == cols[1] && cols[2] >= cols[1], "the stack shares the width evenly: {cols:?}");
    assert!((master_share(&rig) - rig.view.shared.config.tiling.share).abs() < 1e-4, "the master's share of the height");
    let chrome = rig.view.chrome(&rig.view.arrangement());
    for id in [first, second, third, fourth] {
        let header = tile_of(&rig, id).header.unwrap();
        assert!(chrome.iter().any(|l| l.rect == header), "a header along the top of each");
    }
    let borders = rig.view.arranged().borders;
    assert_eq!(borders.iter().filter(|b| b.line.w > b.line.h).count(), 1, "one line under the master");
    assert_eq!(borders.iter().filter(|b| b.line.h > b.line.w).count(), 2, "one between each two of the stack");
}

#[test]
fn below_the_keys_go_from_the_master_down_and_along_the_stack() {
    let (mut rig, [first, second, third], _) = three_below();
    assert_eq!(rig.view.panes.focus, third);
    rig.hold(ctrl_shift());
    press_key(&mut rig, Keysym::Up);
    assert_eq!(rig.view.panes.focus, first, "the master is above the whole stack");
    press_key(&mut rig, Keysym::Down);
    assert_eq!(rig.view.panes.focus, third, "back to the one the keys came from");
    press_key(&mut rig, Keysym::Left);
    assert_eq!(rig.view.panes.focus, second);
    press_key(&mut rig, Keysym::Down);
    press_key(&mut rig, Keysym::Left);
    assert_eq!(rig.view.panes.focus, second, "nothing below or at the left of the stack's first");
    press_key(&mut rig, Keysym::bracketright);
    assert_eq!(rig.view.panes.focus, third, "front order: along the stack from the left");
    press_key(&mut rig, Keysym::bracketright);
    assert_eq!(rig.view.panes.focus, first, "round to the master");
    rig.hold(Modifiers::default());
    assert!(rig.inputs().is_empty(), "nothing typed");
}

#[test]
fn below_closing_the_master_promotes_the_stacks_first_and_promote_swaps_with_it() {
    let (mut rig, [first, second, third], _) = three_below();
    with(&mut rig, ctrl_shift(), Keysym::M);
    assert_eq!((rig.view.panes.tree.master(), rig.view.panes.tree.panes()), (Some(third), vec![third, second, first]), "the focused one with the master");
    with(&mut rig, ctrl_shift(), Keysym::M);
    assert_eq!(rig.view.panes.tree.panes(), [second, third, first], "the master with the stack's first");
    rig.view.perform(bindings::Action::MovePaneDown);
    assert_eq!(rig.view.panes.tree.panes(), [second, third, first], "nothing below the stack");
    rig.view.perform(bindings::Action::MovePaneUp);
    assert_eq!(rig.view.panes.tree.panes(), [third, second, first], "up: with the master");
    let share = master_share(&rig);
    rig.view.close_pane(third, None);
    assert_eq!((rig.view.panes.tree.master(), root_dir(&rig)), (Some(second), panes::Dir::Column), "the stack's first in the master's place");
    assert_eq!(master_share(&rig), share, "with its share");
    let (top, under) = (tile_of(&rig, second).rect, tile_of(&rig, first).rect);
    assert_eq!((top.w, under.y), (rig.view.area().w, top.bottom()));
}

#[test]
fn below_resizing_moves_the_masters_height_and_the_stacks_widths() {
    let (mut rig, [first, second, third], _) = three_below();
    rig.view.focus_pane(second);
    rig.requests();
    with(&mut rig, ctrl_shift(), Keysym::S);
    assert!(rig.view.resize.on);
    let cols = |rig: &Rig| [first, second, third].map(|id| tile_of(rig, id).cols);
    let rows = |rig: &Rig| [first, second, third].map(|id| tile_of(rig, id).rows);
    let (c, r) = (cols(&rig), rows(&rig));
    press_key(&mut rig, Keysym::Up);
    assert_eq!(rows(&rig), [r[0] - 2, r[1] + 2, r[2] + 2], "the stack has no bottom border: its top one moves");
    press_key(&mut rig, Keysym::Right);
    assert_eq!(cols(&rig), [c[0], c[1] + 4, c[2] - 4], "its right border, four cells");
    with(&mut rig, Modifiers { ctrl: true, ..Modifiers::default() }, Keysym::Right);
    assert_eq!(rig.view.panes.tree.panes(), [first, third, second], "Ctrl and an arrow move the pane along the stack");
    rig.key(&key('m'));
    assert_eq!(rig.view.panes.tree.panes(), [second, third, first], "m: with the master");
    rig.key(&key('='));
    assert!((master_share(&rig) - rig.view.shared.config.tiling.share).abs() < 1e-4, "=: the master's share of the height again");
    assert_eq!(rows(&rig)[1], r[0], "the master as tall as it was");
    press_key(&mut rig, Keysym::Escape);
    assert!(!rig.view.resize.on);
}

#[test]
fn below_the_border_under_the_master_is_dragged_from_above_the_stacks_headers_and_pressed_twice_gives_the_masters_share() {
    let (mut rig, [first, second, _], conns) = three_below();
    let s = rig.view.shared.scale;
    let line = rig.view.arranged().borders.iter().find(|b| b.node.is_empty()).expect("the root's border").line;
    assert!(line.w > line.h, "level");
    let (rows, under) = (tile_of(&rig, first).rows, tile_of(&rig, second).rows);
    // In the master's last pixels: under the line is a header.
    let at = (300.0, (line.y as f64) / s - 1.0);
    assert!(rig.view.header_at((at.0, at.1 + 4.0)).is_some());
    left_press(&mut rig, at);
    assert!(matches!(rig.view.pointer.grab, Some(Grab::Border { .. })));
    rig.pointer((at.0, at.1 - 60.0), Pointer::Motion);
    assert!(tile_of(&rig, first).rows < rows && tile_of(&rig, second).rows > under, "drawn at the new sizes");
    assert!(rig.requests().is_empty(), "not told while dragged");
    left_release(&mut rig, (at.0, at.1 - 60.0));
    assert!(resized(&mut rig, conns[0]) && resized(&mut rig, conns[1]) && resized(&mut rig, conns[2]), "the master and the whole stack");
    let line = rig.view.arranged().borders.iter().find(|b| b.node.is_empty()).unwrap().line;
    let at = (300.0, (line.y as f64) / s - 1.0);
    for _ in 0..2 {
        left_press(&mut rig, at);
        left_release(&mut rig, at);
    }
    assert!((master_share(&rig) - rig.view.shared.config.tiling.share).abs() < 1e-4, "the master's share again");
    assert_eq!(tile_of(&rig, first).rows, rows);
}

#[test]
fn transposing_turns_the_layout_the_other_way_and_back_and_every_pane_is_resized() {
    let (mut rig, [first, second, third], conns) = three_panes();
    assert_eq!(root_dir(&rig), panes::Dir::Row);
    with(&mut rig, ctrl_shift(), Keysym::Return);
    assert!(rig.view.panes.zoomed);
    rig.requests();
    rig.view.perform(bindings::Action::TransposePanes);
    assert_eq!(root_dir(&rig), panes::Dir::Column);
    assert!(!rig.view.panes.zoomed, "every pane shown again");
    assert_eq!((rig.view.panes.tree.master(), rig.view.panes.tree.panes()), (Some(first), vec![first, second, third]));
    let (master, left, right) = (tile_of(&rig, first).rect, tile_of(&rig, second).rect, tile_of(&rig, third).rect);
    assert_eq!((master.w, left.y, right.x), (rig.view.area().w, master.bottom(), left.right()), "the stack side by side under the master");
    for (i, id) in conns.into_iter().zip([first, second, third]) {
        assert_eq!(sizes(&mut rig, i).last(), Some(&rig.view.grid_of(id)), "each told its size");
    }
    split_by_key(&mut rig, "v");
    let fourth = rig.view.panes.focus;
    let (third_now, new) = (tile_of(&rig, third).rect, tile_of(&rig, fourth).rect);
    assert_eq!((new.x, new.right(), new.y), (third_now.right(), rig.view.area().right(), third_now.y), "a new pane at the end of the row, whatever is set");
    assert_eq!(rig.view.panes.tree.panes(), [first, second, third, fourth]);
    rig.view.close_pane(fourth, None);
    rig.view.perform(bindings::Action::TransposePanes);
    assert_eq!(root_dir(&rig), panes::Dir::Row, "and back");
    rig.view.perform(bindings::Action::RetilePanes);
    assert_eq!(root_dir(&rig), panes::Dir::Row);
}

#[test]
fn laying_out_again_keeps_the_way_a_window_was_turned_and_the_setting_decides_only_the_first_split() {
    let (mut rig, [first, second, third], _) = three_panes();
    rig.view.perform(bindings::Action::TransposePanes);
    rig.view.perform(bindings::Action::MovePaneLeft);
    rig.view.perform(bindings::Action::RetilePanes);
    assert_eq!((root_dir(&rig), rig.view.panes.tree.panes()), (panes::Dir::Column, vec![first, third, second]), "turned by hand: kept");
    rig.view.shared.config.tiling.stack = panes::Stack::Below;
    rig.view.perform(bindings::Action::TransposePanes);
    rig.view.perform(bindings::Action::RetilePanes);
    assert_eq!(root_dir(&rig), panes::Dir::Row, "the setting does not turn a split window");
    rig.view.close_pane(second, None);
    rig.view.close_pane(third, None);
    assert_eq!(rig.view.panes.tree.panes(), [first]);
    split_by_key(&mut rig, "w");
    assert_eq!(root_dir(&rig), panes::Dir::Column, "one pane again: its next split as set");
}

#[test]
fn transposing_is_a_key_of_split_windows_and_is_refused_where_a_pane_would_be_too_small() {
    assert!(bindings::Action::TransposePanes.of_panes());
    let (mut rig, ..) = three_below();
    split_by_key(&mut rig, "v");
    rig.view.shared.config.tiling.share = 0.5;
    rig.view.perform(bindings::Action::EqualizePanes);
    let before = rig.view.panes.tree.panes();
    let fonts = &rig.view.shared.fonts;
    let (_, h) = rig.view.panes.tree.least((fonts.cell_width, fonts.cell_height), rig.view.pad());
    // Less than three panes' height: enough for the master over the stack, not for a stack of
    // three one above another.
    rig.view.set_size((800, (1.5 * h as f64 / rig.view.shared.scale).round() as u32 - 4));
    assert!(!rig.view.alone() && rig.view.arranged().fits());
    rig.requests();
    rig.view.shared.told = None;
    rig.view.perform(bindings::Action::TransposePanes);
    assert_eq!(rig.view.shared.told.as_ref().map(|t| t.words.as_str()), Some(lang::t().too_small));
    assert_eq!((root_dir(&rig), rig.view.panes.tree.panes()), (panes::Dir::Column, before));
    assert!(rig.requests().is_empty(), "nothing resized");
}

#[test]
fn below_a_window_too_narrow_for_the_stacks_row_shows_the_focused_pane_alone() {
    let (mut rig, [_, _, third], _) = three_below();
    let fonts = &rig.view.shared.fonts;
    let (w, _) = rig.view.panes.tree.least((fonts.cell_width, fonts.cell_height), rig.view.pad());
    let s = rig.view.shared.scale;
    rig.view.set_size(((w as f64 / s).round() as u32 + 2, 400));
    assert!(!rig.view.alone());
    rig.view.set_size(((w as f64 / s).round() as u32 - 4, 400));
    assert!(rig.view.narrow() && rig.view.alone(), "too narrow for two side by side");
    assert_eq!(shown(&rig), [third]);
    rig.view.shared.told = None;
    rig.view.perform(bindings::Action::TransposePanes);
    assert_eq!(rig.view.shared.told.as_ref().map(|t| t.words.as_str()), Some(lang::t().narrow), "not turned while narrow");
    assert_eq!(root_dir(&rig), panes::Dir::Column);
}

#[test]
fn below_the_layout_handed_on_and_kept_comes_back_with_the_stack_below() {
    let mut rig = below_rig(false);
    rig.notice(Notice::Attached { name: "a".into() });
    split_by_key(&mut rig, "b");
    split_by_key(&mut rig, "c");
    let args = rig.view.reopen_args();
    assert_eq!(args[..4], ["restore", "master-stack", "column", "2"], "the tree says where the stack is");
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let sessions =
        |names: &[&str]| Notice::Sessions(names.iter().enumerate().map(|(i, n)| proto::SessionInfo { id: SessionId(i as u64), ..info(n) }).collect());
    // A window whose settings have the stack at the right restores it below all the same.
    let mut back = Rig::new(Start::from_words(&words).unwrap());
    back.view.set_size((800, 400));
    back.window(sessions(&["a", "b", "c"]));
    let order = back.view.panes.tree.panes();
    assert_eq!(order.iter().map(|p| back.view.panes.all[p].name.clone()).collect::<Vec<_>>(), ["a", "b", "c"]);
    assert_eq!((root_dir(&back), back.view.panes.tree.master()), (panes::Dir::Column, Some(order[0])));
    assert_eq!(back.view.reopen_args(), args);

    let mut gone = Rig::new(Start::from_words(&words).unwrap());
    gone.view.set_size((800, 400));
    gone.window(sessions(&["b", "c"]));
    let order = gone.view.panes.tree.panes();
    assert_eq!(order.iter().map(|p| gone.view.panes.all[p].name.clone()).collect::<Vec<_>>(), ["b", "c"]);
    assert_eq!((root_dir(&gone), gone.view.panes.tree.master()), (panes::Dir::Column, Some(order[0])), "the master's session gone: the stack's first on top");

    let handed_on = rig.view.handed_on();
    rig.requests();
    rig.view.close();
    assert_eq!(kept(&rig.requests_on(0)), std::slice::from_ref(&handed_on), "kept with the daemon as it is handed on");
    assert!(matches!(handed_on.root, proto::layout::SavedNode::Split { dir: panes::Dir::Column, .. }));
}
