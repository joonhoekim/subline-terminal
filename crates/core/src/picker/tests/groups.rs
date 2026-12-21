use super::*;

#[test]
fn children_are_drawn_under_their_parent_indented_with_guides_and_a_count() {
    let mut p = grouped();
    p.simple = true;
    let (top, _) = find(&p, "lead");
    let lines = side(&p);
    let rows: Vec<&str> = lines[top..top + 5].iter().map(|l| l.trim_end()).collect();
    assert!(rows[0].starts_with(" ○ lead") && rows[0].contains("▾3"), "{rows:#?}");
    assert!(rows[1].starts_with(" ├─○ a") && rows[1].contains("▾1"), "{rows:#?}");
    assert!(rows[2].starts_with(" │ └─○ x") && !rows[2].contains('▾'), "{rows:#?}");
    assert!(rows[3].starts_with(" └─○ b"), "{rows:#?}");
    assert!(rows[4].starts_with(" ○ solo"), "{rows:#?}");
    p.simple = false;
    let lines = side(&p);
    let each = p.item_rows();
    assert!(lines[top + each - 1].starts_with(" ├──"), "the line under lead from its children's guide line: {lines:#?}");
    assert!(lines[top + 4 * each - 1].starts_with("────"), "the group's last line from the left end: {lines:#?}");
}

#[test]
fn a_guide_line_runs_unbroken_from_under_the_parent_to_its_last_child() {
    let mut p = grouped();
    p.preview = 2;
    let (top, _) = find(&p, "lead");
    let each = p.item_rows();
    let (rest, line) = ("│".repeat(each - 2), "│".repeat(each - 1));
    // lead's rows under its dot and its divider, a's and its divider, x's and its divider, b's first row.
    let first = format!("{rest}├├{rest}│{line}├└");
    assert_eq!(column(&p, 1, top + 1..top + 3 * each + 1), first, "{:#?}", side(&p));
    assert_eq!(column(&p, 1, top + 3 * each + 1..top + 4 * each - 1).trim(), "", "nothing under the last child's branch");
    // a's rows under its dot and its divider, x's first row.
    assert_eq!(column(&p, 3, top + each + 1..top + 2 * each + 1), format!("{rest}├└"));
    assert_eq!(column(&p, 3, top + 2 * each + 1..top + 3 * each - 1).trim(), "");
    let lines = p.side_screen(30, 60, true).text();
    assert!(lines[top + each - 1].starts_with(" ├───"), "lead's divider from the guide: {lines:#?}");
    assert!(lines[top + 2 * each - 1].starts_with(" │ ├─"), "a's from its children's, lead's going through: {lines:#?}");
    assert!(lines[top + 3 * each - 1].starts_with(" ├───"), "x's back at lead's: {lines:#?}");
    assert!(lines[top + 4 * each - 1].starts_with("─────"), "the group's last from the left end: {lines:#?}");
    assert!(lines[top + 1].starts_with(" │ ") && lines[top + each + 1].starts_with(" │ │ "), "beside the second rows' words: {lines:#?}");

    p.simple = true;
    assert_eq!(column(&p, 1, top..top + 5), "○├│└○", "one row each: {:#?}", side(&p));

    // Folded, lead has nothing drawn under it.
    p.simple = false;
    p.sessions[0].folded = true;
    assert_eq!(column(&p, 1, top + 1..top + each - 1).trim(), "", "{:#?}", side(&p));
}

#[test]
fn sessions_deeper_than_the_indentation_share_the_second_levels_guide_line() {
    let mut p = Picker::default();
    p.set_sessions(crate::tree::tests::listed(&["lead", "a<lead", "x<a", "y<x", "z<a"]));
    let (top, _) = find(&p, "lead");
    let each = p.item_rows();
    let rest = "│".repeat(each - 2);
    // a's rows under its dot and its divider, x's rows and its divider, y's, z's first row.
    assert_eq!(column(&p, 3, top + each + 1..top + 4 * each + 1), format!("{rest}├├{rest}├├{rest}├└"), "{:#?}", side(&p));
    p.simple = true;
    let lines = side(&p);
    let rows: Vec<&str> = lines[top + 1..top + 5].iter().map(|l| l.trim_end()).collect();
    assert!(
        rows[0].starts_with(" └─○ a") && rows[1].starts_with("   ├─○ x") && rows[2].starts_with("   ├─○ y") && rows[3].starts_with("   └─○ z"),
        "{rows:#?}"
    );
}

/// `lead`, `a<lead`, `b<lead` and `solo`, `g` folded over `h<g`, and `far`; `lead`, `solo` and `h` are shown.
fn shown_groups() -> Picker {
    let mut p = Picker::over("a");
    let mut list = crate::tree::tests::listed(&["lead", "a<lead", "b<lead", "solo", "g", "h<g", "far"]);
    list[4].folded = true;
    p.set_sessions(list);
    p.shown = vec!["lead".into(), "solo".into(), "h".into()];
    p.preview = 1;
    p
}

fn bars(p: &Picker, rows: std::ops::Range<usize>) -> Vec<Option<Color>> {
    let screen = p.side_screen(30, 60, false);
    rows.map(|r| &screen.cells[r * 30]).map(|cell| (cell.c == '▌').then_some(cell.fg)).collect()
}

#[test]
fn the_bars_of_neighbouring_sessions_shown_join_through_the_line_between() {
    let p = shown_groups();
    let each = p.item_rows();
    let (top, _) = find(&p, "lead");
    let item = |colour: Option<Color>| vec![colour; each - 1];
    let expected = [
        // lead, shown, and the line to a.
        item(Some(DIM)),
        vec![Some(DIM)],
        // a, the focused pane's: the accent on its own rows alone. b is not shown.
        item(Some(ACCENT)),
        vec![None],
        item(None),
        vec![None],
        // solo, and g, folded over h: both shown.
        item(Some(DIM)),
        vec![Some(DIM)],
        item(Some(DIM)),
        vec![None],
        item(None),
    ]
    .concat();
    assert_eq!(bars(&p, top..top + 6 * each - 1), expected, "{:#?}", side(&p));
}

#[test]
fn the_lines_to_a_child_and_to_the_next_group_start_beside_the_bar() {
    let p = shown_groups();
    let each = p.item_rows();
    let (top, _) = find(&p, "lead");
    let lines = p.side_screen(30, 60, false).text();
    assert!(lines[top + each - 1].starts_with("▌├──"), "the line to a from its guide, beside the bar: {lines:#?}");
    assert!(lines[top + 4 * each - 1].starts_with("▌───"), "the line to g: {lines:#?}");
}

#[test]
fn the_bars_of_a_list_with_one_row_each_are_in_their_rows() {
    let mut p = shown_groups();
    p.simple = true;
    let (top, _) = find(&p, "lead");
    let one = |colour: Option<Color>| vec![colour];
    assert_eq!(bars(&p, top..top + 6), [one(Some(DIM)), one(Some(ACCENT)), one(None), one(Some(DIM)), one(Some(DIM)), one(None)].concat());
}

/// `lead` with `a` (waiting, with `x` done under it) and `b` (waiting, with a bell), then `solo`; `x`'s pane is shown.
fn waiting_group() -> Picker {
    let mut p = Picker::over("x");
    let mut list = crate::tree::tests::listed(&["lead", "a<lead", "x<a", "b<lead", "solo"]);
    let status = |state| Some(subline_terminal_proto::Status { state, note: String::new(), since_ms: 0 });
    (list[1].status, list[2].status, list[3].status) = (status(Activity::Waiting), status(Activity::Done), status(Activity::Waiting));
    list[3].bell = true;
    p.set_sessions(list);
    p
}

#[test]
fn a_finished_lead_shows_the_waiting_descendant_even_when_filtered_or_folded() {
    let mut p = Picker::default();
    let mut list = crate::tree::tests::listed(&["lead", "mid<lead", "child<mid", "other"]);
    list[0].status = Some(subline_terminal_proto::Status { state: Activity::Done, note: "finished".into(), since_ms: 0 });
    list[2].status = Some(subline_terminal_proto::Status { state: Activity::Waiting, note: "permission".into(), since_ms: 0 });
    p.set_sessions(list);
    p.fold("lead", true);
    let (row, _) = find(&p, "lead");
    let detail = &side(&p)[row + 1];
    assert!(detail.contains("? ← child") && detail.contains("?1") && !detail.contains("finished"), "{detail}");
    assert_eq!(p.own_activity(&p.sessions[0]), None);
    assert_eq!(p.waiting_after("other").as_deref(), Some("child"));
    typing(&mut p, "lead");
    let (row, _) = find(&p, "○ lead");
    assert!(side(&p)[row + 1].contains("? ← child"));
    p.simple = true;
    assert!(side(&p)[row].contains('?'));
}

#[test]
fn moving_a_monitored_program_moves_its_mark_before_the_next_list() {
    let mut p = Picker::default();
    let mut list = crate::tree::tests::listed(&["first", "job<first", "second"]);
    list[1].program = Some("make".into());
    p.set_sessions(list);
    let detail = |p: &Picker, name| side(p)[find(p, name).0 + 1].clone();
    assert!(detail(&p, "first").contains("◉ ← job"));
    assert!(p.reparent("job", Some("second")).is_some());
    assert!(!detail(&p, "first").contains('◉'));
    assert!(detail(&p, "second").contains("◉ ← job"));
}

#[test]
fn left_folds_the_group_chosen_and_what_is_drawn_counts_its_row_alone() {
    let mut p = waiting_group();
    key(&mut p, Keysym::Home, None, false, false);
    assert_eq!(key(&mut p, Keysym::Left, None, false, false), Some(Choice::Fold("lead".into(), true)));
    assert_eq!(p.running_drawn(), ["lead", "solo"], "the nth the eye counts");
    assert_eq!(p.running(), ["lead", "a", "x", "b", "solo"]);
    assert_eq!(p.waiting_after("solo").as_deref(), Some("a"), "into the group folded");
}

#[test]
fn a_group_folded_is_one_row_with_a_count_of_what_its_descendants_do() {
    let mut p = waiting_group();
    p.fold("lead", true);
    let lines = side(&p);
    let (top, _) = find(&p, "lead");
    assert!(lines[top].starts_with('▌') && lines[top].contains("▸3") && lines[top].contains('!'), "x's pane and b's bell on the row: {lines:#?}");
    assert!(lines[top + 1].trim_end_matches(['│', ' ']).ends_with("?2 ✓1"), "{lines:#?}");
    assert!(!lines.join("\n").contains(" x"), "{lines:#?}");
    p.simple = true;
    assert!(side(&p)[top].contains("?2 ✓1 ▸3"), "{:#?}", side(&p));
}

#[test]
fn right_unfolds_a_group_folded_and_then_goes_to_its_first_child() {
    let mut p = waiting_group();
    key(&mut p, Keysym::Home, None, false, false);
    p.fold("lead", true);
    assert_eq!(key(&mut p, Keysym::Left, None, false, false), None, "folded already, and no parent");
    assert_eq!(key(&mut p, Keysym::Right, None, false, false), Some(Choice::Fold("lead".into(), false)));
    assert_eq!(key(&mut p, Keysym::Right, None, false, false), None);
    assert_eq!(p.chosen_name().as_deref(), Some("a"), "unfolded, → goes to its first child");
}

#[test]
fn left_goes_from_a_child_to_its_parent() {
    let mut p = waiting_group();
    key(&mut p, Keysym::Home, None, false, false);
    key(&mut p, Keysym::Down, None, false, false);
    key(&mut p, Keysym::Down, None, false, false);
    assert_eq!(p.chosen_name().as_deref(), Some("x"));
    assert_eq!(key(&mut p, Keysym::Left, None, false, false), None);
    assert_eq!(p.chosen_name().as_deref(), Some("a"));
}

#[test]
fn a_press_on_the_count_folds_the_group_and_leaves_it_chosen_when_one_inside_was() {
    let mut p = waiting_group();
    key(&mut p, Keysym::Home, None, false, false);
    key(&mut p, Keysym::Down, None, false, false);
    let (row, col) = find(&p, "▾3");
    assert_eq!(p.side_tap(row, col, 30, 20, Press::Plain), Some(Choice::Fold("lead".into(), true)));
    assert_eq!(p.chosen_name().as_deref(), Some("lead"));
    assert_eq!(p.group("lead"), Some(true));
    assert_eq!(p.group("solo"), None);
}

#[test]
fn a_search_finds_into_folded_groups_and_draws_no_tree() {
    let mut p = grouped();
    p.fold("lead", true);
    typing(&mut p, "x");
    let lines = side(&p);
    assert!(lines.iter().any(|l| l.starts_with(" ○ x")), "{lines:#?}");
    assert!(!lines.iter().any(|l| l.contains('▾') || l.contains('▸')), "{lines:#?}");
    assert_eq!(key(&mut p, Keysym::Left, None, false, false), None);
    assert_eq!(p.query(), "x", "← and → do nothing then");
}
