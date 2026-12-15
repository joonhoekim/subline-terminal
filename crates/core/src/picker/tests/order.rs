use super::*;

#[test]
fn a_session_moves_a_place_among_the_running_ones_by_a_key() {
    let mut p = numbered();
    assert_eq!(p.move_by("build", -1), moved(2, None, Some(Some(1))), "before main");
    assert_eq!(p.running(), ["build", "main", "more"], "the list is so before the daemon tells it");
    assert_eq!(p.move_by("build", -1), None, "the first stays");
    assert_eq!(p.move_by("main", 1), moved(1, None, Some(None)), "over the ended one, to the end");
    assert_eq!(p.running(), ["build", "more", "main"]);
    assert_eq!(p.move_by("main", 1), None, "the last stays");
    assert_eq!(p.move_by("old", -1), None, "one ended does not move");
    key(&mut p, Keysym::Up, None, false, false);
    assert_eq!(p.chosen_name().as_deref(), Some("more"), "main was chosen, and stayed so as it moved");
    assert_eq!(p.move_by("more", 1), moved(4, None, Some(None)));
    assert_eq!(p.chosen_name().as_deref(), Some("more"), "the one chosen goes with it");
    typing(&mut p, "m");
    assert_eq!(p.move_by("more", -1), None, "not among what a search found");
}

#[test]
fn a_key_moves_a_session_among_its_siblings_and_not_out_of_its_group() {
    let mut p = grouped();
    assert_eq!(p.move_by("b", -1), moved(4, None, Some(Some(2))), "before a, in the group");
    assert_eq!(p.running(), ["lead", "b", "a", "x", "solo"]);
    assert_eq!(p.move_by("b", -1), None, "the group's first stays");
    assert_eq!(p.move_by("x", 1), None, "an only child stays");
    assert_eq!(p.move_by("lead", 1), moved(1, None, Some(None)), "a parent past solo, its own with it");
    assert_eq!(p.running(), ["solo", "lead", "b", "a", "x"]);
}

/// `build`, then `more` under it, then `main`, in the simple list; the row of the first.
fn more_under_build() -> (Picker, usize) {
    let mut p = numbered();
    p.simple = true;
    let (top, _) = find(&p, "main");
    assert!(p.move_by("build", -1).is_some());
    assert!(p.move_start("more"));
    p.move_over(top as f64 + 0.5);
    assert!(p.move_done().is_some());
    (p, top)
}

fn dragged(p: &mut Picker, name: &str, at: f64) -> Option<Moved> {
    assert!(p.move_start(name));
    p.move_over(at);
    p.move_done()
}

#[test]
fn a_session_dragged_over_the_top_quarter_of_one_goes_before_it() {
    let mut p = numbered();
    p.simple = true;
    let (top, _) = find(&p, "main");
    assert!(p.move_start("main"));
    p.move_over(top as f64 + 2.1);
    let lines = side(&p);
    assert!(lines[top].contains("main") && lines[top + 2].contains("more"), "the list stays still: {lines:#?}");
    assert_eq!(p.move_done(), moved(1, None, Some(Some(4))));
    assert_eq!(p.running(), ["build", "main", "more"]);
}

#[test]
fn a_session_dragged_over_the_middle_of_one_goes_under_it_as_its_last_child() {
    let mut p = numbered();
    p.simple = true;
    let (top, _) = find(&p, "main");
    assert!(p.move_by("build", -1).is_some());
    assert_eq!(dragged(&mut p, "more", top as f64 + 0.5), moved(4, Some((None, Some(2))), None));
    assert_eq!(p.running(), ["build", "more", "main"]);
}

#[test]
fn a_session_is_not_dragged_under_one_of_its_own() {
    let mut p = grouped();
    p.simple = true;
    let (top, _) = find(&p, "lead");
    assert_eq!(dragged(&mut p, "lead", top as f64 + 1.5), None);
}

#[test]
fn a_session_is_not_dragged_under_one_ended() {
    let mut p = numbered();
    p.simple = true;
    let (top, _) = find(&p, "main");
    assert_eq!(dragged(&mut p, "main", top as f64 + 3.5), None);
}

#[test]
fn a_session_ended_is_not_dragged() {
    let mut p = numbered();
    assert!(!p.move_start("old") && !p.moving());
}

#[test]
fn the_bottom_quarter_of_a_parent_shown_open_is_its_first_child_and_the_session_keeps_its_place() {
    let (mut p, top) = more_under_build();
    assert_eq!(dragged(&mut p, "main", top as f64 + 0.9), moved(1, Some((None, Some(2))), None), "before more in the list already");
    assert_eq!(p.running(), ["build", "main", "more"]);
}

#[test]
fn a_session_dragged_under_them_all_goes_to_the_top() {
    let (mut p, top) = more_under_build();
    let to = dragged(&mut p, "more", top as f64 + 9.5);
    assert_eq!(to.and_then(|m| m.parent), Some((Some(SessionId(2)), None)));
}

#[test]
fn a_drag_called_off_changes_nothing() {
    let mut p = numbered();
    p.simple = true;
    let (top, _) = find(&p, "main");
    assert!(p.move_start("main"));
    p.move_over(top as f64 + 1.5);
    p.move_cancel();
    assert_eq!(p.parent_name("main"), None);
}

#[test]
fn the_line_under_a_session_is_the_bottom_quarter_of_it_in_the_list_with_two_rows_each() {
    let (mut p, top) = more_under_build();
    p.simple = false;
    let each = p.item_rows() as f64;
    let moved = dragged(&mut p, "more", top as f64 + each * 3.0 - 0.2);
    assert_eq!(moved.and_then(|m| m.parent), Some((Some(SessionId(2)), None)), "after main, at the top");
    assert_eq!(p.running(), ["build", "main", "more"]);
}

#[test]
fn a_drag_ends_when_the_session_dragged_goes() {
    let mut p = numbered();
    assert!(p.move_start("build"));
    p.set_sessions(vec![SessionInfo { id: SessionId(1), ..session("main", 0, None) }]);
    assert!(!p.moving());
}

#[test]
fn where_a_session_dragged_would_go_is_marked() {
    let mut p = numbered();
    let (top, col) = find(&p, "main");
    let each = p.item_rows();
    assert!(p.move_start("more"));
    p.move_over(top as f64 + each as f64 * 1.5);
    let lit = p.side_screen(30, 20, true);
    let at = |row: usize, col: usize| &lit.cells[row * 30 + col];
    assert_eq!(at(top + each, col).bg, RAISED, "build, to be its parent, lit");
    p.move_over(top as f64 + each as f64 * 1.1);
    let lines = side(&p);
    assert!(lines[top + each - 1].contains("━━━"), "a line over build: {lines:#?}");
    p.simple = true;
    p.move_over(top as f64 + 1.05);
    let line = p.side_screen(30, 20, true);
    assert_eq!(line.cells[top * 30 + 5].underline, Some(ACCENT), "one row each: the row over it underlined");
}
