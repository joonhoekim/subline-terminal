use super::*;

#[test]
fn a_range_marked_follows_the_rows_drawn() {
    let mut p = grouped();
    p.fold("a", true);
    let (row, col) = find(&p, "lead");
    p.side_tap(row, col, 30, 20, Press::Plain);
    let (row, col) = find(&p, "○ b");
    p.side_tap(row, col, 30, 20, Press::Range);
    assert_eq!(p.marked(), ["lead", "a", "b"], "x, folded under a, is not marked");
}

/// `main` shown in the simple list of `numbered()`, and the row of its first item.
fn marking() -> (Picker, usize) {
    let mut p = numbered();
    (p.simple, p.current) = (true, Some("main".into()));
    let (top, _) = find(&p, "main");
    (p, top)
}

fn press(p: &mut Picker, top: usize, item: usize, how: Press) -> Option<Choice> {
    p.side_tap(top + item, 3, 30, 20, how)
}

#[test]
fn shift_marks_the_range_from_the_one_shown_to_the_one_pressed_and_not_shows_it() {
    let (mut p, top) = marking();
    assert_eq!(press(&mut p, top, 2, Press::Range), None, "marked, not shown");
    assert_eq!(p.marked(), ["main", "build", "more"]);
    assert_eq!(press(&mut p, top, 1, Press::Range), None);
    assert_eq!(p.marked(), ["main", "build"], "from the same one again");
}

#[test]
fn ctrl_marks_one_more_or_one_less_and_the_marked_are_shaded() {
    let (mut p, top) = marking();
    press(&mut p, top, 1, Press::Range);
    press(&mut p, top, 3, Press::Toggle);
    press(&mut p, top, 0, Press::Toggle);
    assert_eq!(p.marked(), ["build", "old"], "one more, and one less");
    let (lines, canvas) = (side(&p), p.side(30, 20, false));
    assert!(lines[top + 1].contains("✓ build") && lines[top + 3].contains("✓ old") && !lines[top].contains('✓'), "{lines:#?}");
    let shade = |row: usize| canvas.cells[row * canvas.cols + 5].bg;
    assert_eq!((shade(top), shade(top + 1), shade(top + 3)), (Color::Background, tui::PRESSED, tui::PRESSED), "and shaded");
}

#[test]
fn a_press_alone_takes_the_marks_off_and_a_range_goes_from_the_one_pressed() {
    let (mut p, top) = marking();
    press(&mut p, top, 1, Press::Range);
    assert_eq!(press(&mut p, top, 1, Press::Plain), Some(Choice::Attach("build".into())));
    assert!(p.marked().is_empty(), "a press alone takes the marks off");
    press(&mut p, top, 3, Press::Range);
    assert_eq!(p.marked(), ["build", "more", "old"], "from the one pressed alone");
}

#[test]
fn the_sessions_marked_are_ended_together_after_asking_twice() {
    let (mut p, top) = marking();
    press(&mut p, top, 1, Press::Plain);
    press(&mut p, top, 3, Press::Range);
    assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None);
    assert!(matches!(p.say(), Say::Alarm(a) if a.contains("세션 3개")), "{:?}", p.say());
    assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), Some(Choice::KillAll(vec!["build".into(), "more".into(), "old".into()])));
    assert!(p.marked().is_empty());
}

/// The first of the list marked beside the one shown, then taken off by Esc.
fn marked_then_off() -> (Picker, usize) {
    let (mut p, top) = marking();
    p.choose_current();
    press(&mut p, top, 2, Press::Toggle);
    assert_eq!(p.marked(), ["main", "more"], "the first marked takes the one shown with it");
    assert_eq!(key(&mut p, Keysym::Escape, None, false, false), None, "Esc takes the marks off first");
    assert!(p.marked().is_empty());
    (p, top)
}

#[test]
fn shift_and_an_arrow_mark_from_the_one_chosen_and_stop_at_the_first() {
    let (mut p, _) = marked_then_off();
    key(&mut p, Keysym::Up, None, false, true);
    assert_eq!(p.marked(), ["build", "more"], "Shift and an arrow, from the one chosen");
    key(&mut p, Keysym::Up, None, false, true);
    assert_eq!(p.marked(), ["main", "build", "more"]);
    key(&mut p, Keysym::Up, None, false, true);
    assert_eq!(p.marked(), ["main", "build", "more"]);
    assert_eq!(p.chosen_name().as_deref(), Some("main"), "marking stops at the first");
}

#[test]
fn an_arrow_alone_takes_the_marks_off() {
    let (mut p, _) = marked_then_off();
    key(&mut p, Keysym::Up, None, false, true);
    key(&mut p, Keysym::Down, None, false, false);
    assert!(p.marked().is_empty());
}

#[test]
fn a_session_marked_that_went_is_not_marked() {
    let (mut p, top) = marking();
    press(&mut p, top, 1, Press::Toggle);
    p.set_sessions(vec![SessionInfo { id: SessionId(1), ..session("main", 0, None) }]);
    assert_eq!(p.marked(), ["main"], "one that went is not marked");
}

#[test]
fn what_is_marked_or_asked_does_not_outlast_a_search_or_another_mark() {
    let mut p = numbered();
    (p.simple, p.current) = (true, Some("main".into()));
    let (top, _) = find(&p, "main");
    p.side_tap(top + 2, 3, 30, 20, Press::Range);
    typing(&mut p, "ol");
    assert!(p.marked().is_empty(), "those marked are out of sight: not marked");
    assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None);
    assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), Some(Choice::Kill("old".into())), "the one found alone");
    key(&mut p, Keysym::Escape, None, false, false);

    key(&mut p, Keysym::Down, None, false, false);
    assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None, "build's end asked once");
    p.side_tap(top + 2, 3, 30, 20, Press::Toggle);
    assert!(matches!(p.say(), Say::Keys(_)), "a mark calls it off: {:?}", p.say());
    assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None, "and those marked are asked afresh");
    p.set_sessions(vec![SessionInfo { id: SessionId(3), ..session("old", 0, ENDED) }]);
    assert!(matches!(p.say(), Say::Keys(_)), "none marked left, nothing asked: {:?}", p.say());
}
