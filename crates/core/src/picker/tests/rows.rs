use super::*;

/// `main`, `build` with two lines said, `3` in a folder and `4` without a title.
fn tailed() -> Picker {
    let mut p = picker();
    let build = SessionInfo { tail: vec!["a".into(), "Compiling x".into(), "Finished dev".into()], ..session("build", 0, None) };
    let three = SessionInfo { cwd: Some("/srv/www".into()), ..session("3", 0, None) };
    let bare = SessionInfo { title: String::new(), ..session("4", 0, None) };
    p.set_sessions(vec![session("main", 1, None), build, three, bare]);
    p
}

fn tall(p: &Picker) -> Vec<String> {
    p.side_screen(30, 40, true).text()
}

fn row(p: &Picker, text: &str) -> usize {
    tall(p).iter().position(|l| l.contains(text)).unwrap_or_else(|| panic!("no {text:?} in {:#?}", tall(p)))
}

#[test]
fn a_session_shows_two_rows_and_a_line_under_them_when_no_lines_are_asked_for() {
    let p = tailed();
    let at = row(&p, "○ build");
    assert!(tall(&p)[at + 2].starts_with("────") && tall(&p)[at + 3].contains("○ 3"), "{:#?}", tall(&p));
}

#[test]
fn a_session_shows_its_last_lines_asked_for_under_it() {
    let mut p = tailed();
    p.preview = 2;
    let lines = tall(&p);
    let at = row(&p, "○ build");
    assert!(lines[at + 2].contains("▏Compiling x") && lines[at + 3].contains("▏Finished dev"), "the last two: {lines:#?}");
}

#[test]
fn old_picture_rows_take_one_preview_line_in_the_sidebar() {
    let mut p = picker();
    p.preview = 2;
    let cells = "\u{10eeee}\u{30d}\u{305}\u{10eeee}\u{30d}";
    let tail = vec!["Dock layout".into(), cells.into(), cells.into(), cells.into()];
    p.set_sessions(vec![SessionInfo { tail, ..session("dock-preview", 0, None) }]);
    let lines = tall(&p);
    let at = row(&p, "dock-preview");
    assert!(lines[at + 2].contains("▏Dock layout"));
    assert!(lines[at + 3].contains("▏[IMAGE]"));
    assert_eq!(lines.join("").matches("[IMAGE]").count(), 1);
    assert!(!lines.join("").contains(subline_terminal_proto::IMAGE_CELL));
}

#[test]
fn a_line_wider_than_the_list_is_cut_not_wrapped() {
    let long = SessionInfo { tail: vec!["result: api: 2 files, 0 folders, 0 links".into()], ..session("long", 0, None) };
    let mut p = picker();
    p.preview = 2;
    p.set_sessions(vec![session("main", 1, None), long]);
    let cut = tall(&p).into_iter().find(|l| l.contains("▏result")).expect("its last line");
    assert!(cut.contains('…') && !tall(&p).iter().any(|l| l.contains("links")), "{cut:?}");
}

#[test]
fn the_rows_of_a_session_with_lines_are_its_own() {
    let mut p = tailed();
    p.preview = 2;
    let at = row(&p, "○ build");
    assert_eq!(p.side_session_at(at + 3, 3, 30, 40).map(|s| s.name.as_str()), Some("build"));
    assert_eq!(p.side_tap(at + 4, 3, 30, 40, Press::Plain), None, "the line between two sessions is neither's");
    assert_eq!(p.side_tap(at + 3, 3, 30, 40, Press::Plain), Some(Choice::Attach("build".into())));
}

#[test]
fn a_session_named_by_a_number_shows_its_title_and_folder_or_the_number_without_a_title() {
    let mut p = tailed();
    p.preview = 2;
    let lines = tall(&p);
    let at = row(&p, "3's title");
    assert!(lines[at].contains("○ 3's title") && lines[at + 1].contains("/srv/www"), "the title, and the folder under it: {lines:#?}");
    assert!(lines[at + 5].contains("○ 4"), "no title to show: the number: {lines:#?}");
}

#[test]
fn a_session_named_by_a_number_is_found_by_the_number() {
    let mut p = tailed();
    typing(&mut p, "3");
    assert_eq!(p.chosen_name().as_deref(), Some("3"));
}

#[test]
fn lines_said_before_the_status_changed_are_faint_and_the_folder_said_shows() {
    use subline_terminal_proto::{Activity, Status, Teller, Telling, flags};
    let told = |changed_ms| Some(Telling { by: Teller::Command, group: 1, changed_ms });
    let said = |name: &str, changed_ms| SessionInfo {
        id: SessionId(changed_ms),
        title: String::new(),
        tail: vec![format!("{name} passed")],
        said_ms: Some(100),
        status: Some(Status { state: Activity::Busy, note: String::new(), since_ms: 300 }),
        told: told(changed_ms),
        dir: Some("/r/wt".into()),
        cwd: Some("/r".into()),
        ..session(name, 0, None)
    };
    let mut p = picker();
    p.preview = 1;
    p.set_sessions(vec![session("main", 1, None), said("e0", 200), said("e1", 100)]);
    let screen = p.side_screen(30, 40, true);
    let lines = screen.text();
    let faint = |text: &str| {
        let row = lines.iter().position(|l| l.contains(text)).unwrap_or_else(|| panic!("no {text:?} in {lines:#?}"));
        let col = lines[row].chars().position(|c| c == text.chars().next().unwrap()).unwrap();
        screen.cells[row * screen.cols as usize + col].flags & flags::DIM != 0
    };
    assert!(faint("e0 passed"), "said, then busy: of the work before");
    assert!(!faint("e1 passed"), "said as it came to busy");
    assert!(lines.iter().filter(|l| l.contains("/r/wt")).count() == 2, "the folder it said, under no title: {lines:#?}");
}

#[test]
fn simple_shows_each_session_in_a_row_and_its_button_switches_it() {
    let mut p = picker();
    p.preview = 2;
    let (top, col) = find(&p, "간단히");
    assert_eq!(top, 0);
    let (row, _) = find(&p, "● main");
    assert!(side(&p)[row + 4].starts_with("────"), "a line under each: {:#?}", side(&p));
    assert_eq!(p.side_tap(0, col, 30, 20, Press::Plain), None);
    assert!(p.simple);
    let lines = side(&p);
    assert!(lines[row].contains("● main") && lines[row + 1].contains("○ build") && lines[row + 2].contains("✕ old"), "a row each: {lines:#?}");
    assert!(!lines.join("\n").contains("main's title"));
    assert_eq!(p.side_tap(row + 1, 3, 30, 20, Press::Plain), Some(Choice::Attach("build".into())));
    p.side_tap(0, col, 30, 20, Press::Plain);
    assert!(!p.simple);
}

#[test]
fn a_list_longer_than_its_room_shows_where_it_is_down_its_edge() {
    let mut p = Picker { simple: true, ..Default::default() };
    p.set_sessions((0..40).map(|n| session(&format!("s{n}"), 0, None)).collect());
    let thumb = |p: &Picker| side(p).iter().enumerate().filter(|(_, l)| l.ends_with('▐')).map(|(row, _)| row).collect::<Vec<_>>();
    let top = thumb(&p);
    assert!(!top.is_empty() && top[0] == find(&p, "s0").0, "at the top: {top:?}");
    p.scroll_side(500.0);
    let bottom = thumb(&p);
    assert!(bottom[0] > top[0] && side(&p).iter().any(|l| l.contains("s39")), "at the end: {bottom:?}");
    p.scroll_side(-1.0);
    assert!(!side(&p).iter().any(|l| l.contains("s39")), "a notch back from the end goes back");
    p.set_sessions(vec![session("one", 0, None)]);
    assert!(thumb(&p).is_empty(), "none when all are shown");
}

#[test]
fn the_time_is_short_and_in_a_badge() {
    let mut p = picker();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
    p.set_sessions(vec![SessionInfo { active_ms: now - 600_000, ..session("main", 1, None) }, SessionInfo { active_ms: now, ..session("b", 0, None) }]);
    let lines = side(&p);
    assert!(lines.iter().any(|l| l.contains("\u{e0b6}10분\u{e0b4}")) && lines.iter().any(|l| l.contains("\u{e0b6}방금\u{e0b4}")), "{lines:#?}");
}

#[test]
fn working_moves_in_one_cell_only_while_shown() {
    use std::time::Duration;

    let mut p = picker();
    let mut list = crate::tree::tests::listed(&["build", "review"]);
    for (session, state) in list.iter_mut().zip([Activity::Busy, Activity::Waiting]) {
        session.status = Some(subline_terminal_proto::Status { state, note: "check".into(), since_ms: 0 });
    }
    p.set_sessions(list);
    let step = crate::view::TICK;
    let first = Motion::at(Duration::ZERO);
    let next = Motion::at_tick(step, step);
    assert_ne!(first.glyph(), next.glyph());
    for motion in [Some(first), Some(next), None] {
        p.begin_frame(motion);
        let glyph = motion.map_or("▸", Motion::glyph);
        assert_eq!(width(glyph), 1);
        let lines = side(&p);
        assert!(lines.iter().any(|l| l.contains(&format!("{glyph} check"))));
        assert!(lines.iter().any(|l| l.contains("? check")));
        assert_eq!(p.work_changed(next), motion == Some(first));
    }
    typing(&mut p, "review");
    p.begin_frame(Some(first));
    assert!(side(&p).iter().any(|l| l.contains("? check")));
    assert!(p.work_changed(next), "the question stays still but the note changes colour");
    p.begin_frame(Some(first.with_text(TextEffect::Highlight, TextEffect::Off)));
    assert!(side(&p).iter().any(|l| l.contains("? check")));
    assert!(!p.work_changed(next));
}

#[test]
fn status_text_changes_ink_in_place_across_wide_cells() {
    use std::time::Duration;

    let mut p = picker();
    let mut s = session("review", 0, None);
    s.status = Some(subline_terminal_proto::Status { state: Activity::Waiting, note: "승인 요청".into(), since_ms: 0 });
    p.set_sessions(vec![s]);
    let (r, start) = find(&p, "승인 요청");
    let dark = Motion::default();
    let bright = Motion::at(Duration::from_millis(1800));
    p.begin_frame(Some(dark));
    let before = p.side_screen(30, 20, false);
    p.begin_frame(Some(bright));
    let after = p.side_screen(30, 20, false);
    assert_eq!(before.text(), after.text());
    let i = r * 30 + start;
    assert_eq!(after.cells[i - 2].c, '?');
    assert_eq!(after.cells[i - 2].fg, YELLOW);
    assert_ne!(before.cells[i].fg, after.cells[i].fg);
    assert_eq!(after.cells[i].fg, after.cells[i + 1].fg);
    assert_ne!(after.cells[i + 1].flags & flags::WIDE_SPACER, 0);
    p.simple = true;
    for ui in [false, true] {
        p.begin_frame(Some(bright));
        let (screen, headings) = p.side_layout(30, 20, false, ui);
        assert!(p.work_visible());
        assert!(screen.cells.iter().any(|c| c.c == '?' && c.fg == YELLOW));
        if ui {
            assert!(headings.iter().any(|h| h.text == "review"));
        }
    }
}

#[test]
fn a_sessions_second_row_says_what_it_is_doing_before_its_title() {
    let mut p = picker();
    let said = |state, note: &str| Some(subline_terminal_proto::Status { state, note: note.into(), since_ms: 0 });
    let mut build = session("build", 0, None);
    build.id = SessionId(1);
    build.status = said(Activity::Waiting, "permission");
    p.set_sessions(vec![session("main", 1, None), build.clone()]);
    let (row, _) = find(&p, "build");
    assert!(side(&p)[row + 1].contains("? permission"), "{:?}", side(&p)[row + 1]);
    build.status = said(Activity::Done, "");
    p.set_sessions(vec![session("main", 1, None), build.clone()]);
    assert!(side(&p)[row + 1].contains("✓ build's title"), "no note, the title: {:?}", side(&p)[row + 1]);
    build.status = said(Activity::Idle, "edited a.rs");
    p.set_sessions(vec![session("main", 1, None), build]);
    assert!(side(&p)[row + 1].trim_start_matches(['│', ' ']).starts_with("build's title"), "idle shows nothing: {:?}", side(&p)[row + 1]);
}

#[test]
fn the_session_that_waits_comes_before_one_finished_one_that_rang_and_one_unseen() {
    let mut p = picker();
    let said =
        |name: &str, state| SessionInfo { status: Some(subline_terminal_proto::Status { state, note: String::new(), since_ms: 0 }), ..session(name, 0, None) };
    let all =
        |more: Vec<SessionInfo>| std::iter::once(session("main", 1, None)).chain(more).zip(1..).map(|(s, id)| SessionInfo { id: SessionId(id), ..s }).collect();
    p.set_sessions(all(vec![session("a", 0, None), session("b", 0, None)]));
    assert_eq!(p.waiting_after("main"), None, "none wants looking at");
    p.set_sessions(all(vec![SessionInfo { unseen: true, ..session("a", 0, None) }, SessionInfo { bell: true, ..session("b", 0, None) }]));
    assert_eq!(p.waiting_after("main").as_deref(), Some("b"), "a bell before output");
    p.set_sessions(all(vec![
        said("a", Activity::Done),
        SessionInfo { bell: true, ..session("b", 0, None) },
        said("c", Activity::Waiting),
        said("d", Activity::Waiting),
    ]));
    assert_eq!(p.waiting_after("main").as_deref(), Some("c"));
    assert_eq!(p.waiting_after("c").as_deref(), Some("d"), "the next of them round the list");
    assert_eq!(p.waiting_after("d").as_deref(), Some("c"));
    p.set_sessions(all(vec![said("a", Activity::Busy), SessionInfo { ended: Some(Exit { code: Some(0) }), bell: true, ..session("b", 0, None) }]));
    assert_eq!(p.waiting_after("main"), None, "not one at work nor one that ended");
}

#[test]
fn a_session_row_says_the_locks_it_holds_and_waits_for() {
    use subline_terminal_proto::{Locker, SessionLock};
    crate::lang::set(crate::lang::Lang::En);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
    let held = |since_ms| SessionLock { name: "bench".into(), since_ms, holder: None };
    let holder = |session, pid| Locker { session, pid, command: "cargo bench".into(), since_ms: 0 };
    let waits = |h| SessionLock { name: "bench".into(), since_ms: now, holder: Some(h) };
    let mut p = Picker::over("main");
    let mut lead = SessionInfo { id: SessionId(1), locks: vec![held(now - 300_000)], ..session("lead", 0, None) };
    lead.title.clear();
    let member = SessionInfo { id: SessionId(2), locks: vec![waits(holder(Some(SessionId(1)), 40))], ..session("member", 0, None) };
    let outside = SessionInfo { id: SessionId(3), locks: vec![waits(holder(None, 41))], ..session("outside", 0, None) };
    p.set_sessions(vec![lead, member, outside]);
    let text = p.side_screen(40, 30, false).text().join("\n");
    assert!(text.contains("holds bench 5min"), "{text}");
    assert!(text.contains("waits for bench (lead)"), "{text}");
    assert!(text.contains("waits for bench (pid 41)"), "{text}");
}

#[test]
fn a_muted_session_is_marked_so_while_it_has_output_unseen_and_not_when_it_rang() {
    let row = |s: SessionInfo| {
        let mut p = Picker::default();
        p.set_sessions(vec![s]);
        side(&p)[find(&p, "worker").0].clone()
    };
    let muted = |unseen, bell| row(SessionInfo { muted: true, unseen, bell, ..session("worker", 0, None) });
    assert!(muted(false, false).contains('⊘') && muted(true, false).contains('⊘'), "{:?}", muted(true, false));
    assert!(muted(true, true).contains('!'));
    assert!(row(SessionInfo { unseen: true, ..session("worker", 0, None) }).contains('•'));
}
