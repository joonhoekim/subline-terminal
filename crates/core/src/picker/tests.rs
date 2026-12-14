use subline_terminal_proto::{Exit, SessionId};

use super::*;

const ENDED: Option<Exit> = Some(Exit { code: None });

fn session(name: &str, attached: u32, ended: Option<Exit>) -> SessionInfo {
    SessionInfo {
        name: name.into(),
        title: format!("{name}'s title"),
        attached,
        ended,
        active_ms: 0,
        used_ms: 0,
        unseen: false,
        bell: false,
        cwd: None,
        program: None,
        id: SessionId(0),
        status: None,
        notified_ms: 0,
        progress: None,
        parent: None,
        tail: Vec::new(),
        folded: false,
        pid: None,
        dir: None,
        said_ms: None,
        told: None,
        hook_ms: None,
        agents: Vec::new(),
        locks: Vec::new(),
    }
}

fn key(p: &mut Picker, sym: Keysym, text: Option<&str>, ctrl: bool, shift: bool) -> Option<Choice> {
    let event = Key { keysym: sym, utf8: text.map(str::to_owned) };
    p.key(&event, &Modifiers { ctrl, shift, ..Default::default() })
}

fn typing(p: &mut Picker, text: &str) {
    for c in text.chars() {
        key(p, Keysym::new(c as u32), Some(&c.to_string()), false, false);
    }
}

fn picker() -> Picker {
    let mut p = Picker::over("main");
    p.set_sessions(vec![session("old", 0, Some(Exit { code: Some(0) })), session("main", 1, None), session("build", 0, None)]);
    p
}

fn side(p: &Picker) -> Vec<String> {
    p.side_screen(30, 20, true).text()
}

#[test]
fn page_keys_go_a_screen_of_the_list() {
    let mut p = Picker::over("s00");
    p.set_sessions((0..40).map(|i| session(&format!("s{i:02}"), 0, None)).collect());
    let shown = |p: &Picker, rows: u16| {
        p.side_screen(30, rows, true);
        p.side_room.get()
    };
    for rows in [20, 40] {
        p.selected = 0;
        let room = shown(&p, rows);
        assert!(room > 2, "{room}");
        key(&mut p, Keysym::Page_Down, None, false, false);
        assert_eq!(p.selected, room - 1, "the last one seen is the first of the next screen ({rows} rows)");
        key(&mut p, Keysym::Page_Down, None, false, false);
        shown(&p, rows);
        key(&mut p, Keysym::Page_Up, None, false, false);
        assert_eq!(p.selected, room - 1, "and back");
    }
}

/// The (row, col) of the first cell of `text` on the list.
fn find(p: &Picker, text: &str) -> (usize, usize) {
    let lines = side(p);
    let row = lines.iter().position(|l| l.contains(text)).unwrap_or_else(|| panic!("no {text:?} in {lines:#?}"));
    (row, width(&lines[row][..lines[row].find(text).unwrap()]))
}

#[test]
fn the_session_shown_comes_first_chosen_and_typing_searches() {
    let mut p = picker();
    let text = side(&p).join("\n");
    assert!(text.contains("● main") && text.contains("✕ old") && text.contains("설정"), "{text}");
    assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, false), Some(Choice::Attach("main".into())));
    typing(&mut p, "bu");
    assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, true), Some(Choice::Open("build".into())), "found, in a new window");
    typing(&mut p, "z");
    assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, false), Some(Choice::New(Some("buz".into()))), "nothing found: a new one of that name");
    assert_eq!(key(&mut p, Keysym::Escape, None, false, false), None, "Esc clears the search first");
    assert_eq!(key(&mut p, Keysym::Escape, None, false, false), Some(Choice::Close));
}

#[test]
fn ending_is_asked_twice_and_renaming_edits_the_name() {
    let mut p = picker();
    assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None);
    assert_eq!(p.say(), Say::Alarm("정말? 한 번 더".into()));
    assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), Some(Choice::Kill("main".into())));
    key(&mut p, Keysym::r, Some("\u{12}"), true, false);
    key(&mut p, Keysym::BackSpace, None, false, false);
    key(&mut p, Keysym::X, Some("X"), false, false);
    assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, false), Some(Choice::Rename { from: "main".into(), to: "maiX".into() }));
    assert_eq!(key(&mut p, Keysym::n, Some("\u{e}"), true, false), Some(Choice::New(None)));
}

#[test]
fn the_lists_keys_are_the_keymaps_and_its_hint_says_them() {
    use crate::bindings::Combo;
    let mut p = picker();
    let mut keymap = Keymap::default();
    keymap.set_local(Local::ListEnd, vec![Combo::parse("Alt+K").unwrap()]);
    keymap.set_local(Local::ListRename, vec![]);
    p.set_keymap(&keymap);
    assert_eq!(p.side_keys(), "Esc 터미널로 · ^N 새로 · ⌥K 끝내기", "the one unbound left out");
    assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None);
    assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None, "Ctrl+X ends nothing now");
    assert_eq!(key(&mut p, Keysym::Delete, None, false, false), None);
    assert_eq!(p.say(), Say::Keys(p.side_keys()), "nor Delete");
    let alt = Modifiers { alt: true, ..Default::default() };
    let k = Key { keysym: Keysym::k, utf8: Some("k".into()) };
    assert_eq!(p.key(&k, &alt), None);
    p.key(&Key { keysym: Keysym::Alt_L, utf8: None }, &alt);
    assert_eq!(p.key(&k, &alt), Some(Choice::Kill("main".into())), "a modifier between calls nothing off");
    key(&mut p, Keysym::r, Some("\u{12}"), true, false);
    assert_eq!(p.say(), Say::Keys(p.side_keys()), "renaming has no key");
}

#[test]
fn an_end_asked_from_outside_is_ended_by_the_lists_key() {
    let mut p = picker();
    p.ask_end("build");
    assert_eq!(p.say(), Say::Alarm("정말? 한 번 더".into()));
    assert_eq!(p.end(), Some(Choice::Kill("build".into())));
    p.ask_end("build");
    key(&mut p, Keysym::Down, None, false, false);
    assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None, "another key called it off");
}

#[test]
fn ending_all_the_others_is_asked_twice_and_any_other_key_calls_it_off() {
    let mut p = picker();
    assert_eq!(key(&mut p, Keysym::d, Some("\u{4}"), true, false), None);
    assert!(matches!(p.say(), Say::Alarm(a) if a.contains("세션 2개")), "{:?}", p.say());
    key(&mut p, Keysym::Down, None, false, false);
    assert_eq!(key(&mut p, Keysym::d, Some("\u{4}"), true, false), None, "asked again after Down");
    assert_eq!(key(&mut p, Keysym::d, Some("\u{4}"), true, false), Some(Choice::KillAll(vec!["old".into(), "build".into()])));
}

#[test]
fn the_sessions_other_panes_show_are_marked_and_not_ended_with_the_others() {
    let mut p = picker();
    p.shown = vec!["build".into()];
    let rows = side(&p);
    let row = |name: &str| rows.iter().find(|l| l.contains(&format!("● {name}")) || l.contains(&format!("✕ {name}"))).unwrap().clone();
    assert!(row("main").starts_with('▌') && row("build").starts_with('▌'), "{rows:#?}");
    assert!(!row("old").starts_with('▌'));
    key(&mut p, Keysym::d, Some("\u{4}"), true, false);
    assert_eq!(key(&mut p, Keysym::d, Some("\u{4}"), true, false), Some(Choice::KillAll(vec!["old".into()])), "the one shown beside kept");
}

#[test]
fn ctrl_enter_opens_the_chosen_session_beside() {
    let mut p = picker();
    typing(&mut p, "bu");
    assert_eq!(key(&mut p, Keysym::Return, Some("\r"), true, false), Some(Choice::Beside("build".into())));
}

#[test]
fn the_sidebars_buttons_have_the_keymaps_keys_and_the_count_follows_the_title() {
    let mut p = picker();
    let mut keymap = crate::bindings::Keymap::default();
    keymap.set(crate::bindings::Action::NewSession, vec![]);
    p.set_keymap(&keymap);
    let lines = p.side_screen(30, 20, false).text();
    assert!(lines[0].starts_with(" 세션 · 3"), "{:?}", lines[0]);
    let button = |row: usize| lines[row].trim_end().trim_end_matches('│').trim().to_owned();
    assert_eq!(button(1).trim_matches(['\u{e0b6}', '\u{e0b4}']).trim(), "+ 새 세션", "the unbound one without a key");
    let key = if cfg!(target_os = "macos") { "⌘L" } else { "^⇧L" };
    assert!(button(2).starts_with("\u{e0b6}찾기 ") && button(2).ends_with(&format!("{key}\u{e0b4}")), "{:?}", lines[2]);
    assert!(!lines.join("\n").contains("숨기기"), "the topbar's button hides the sidebar");
    assert_eq!(p.side_tap(1, 2, 30, 20, Press::Plain), Some(Choice::New(None)));
    assert_eq!(p.side_tap(2, 2, 30, 20, Press::Plain), Some(Choice::Find));
    assert_eq!(p.side_tap(2, 27, 30, 20, Press::Plain), Some(Choice::Find), "the whole row is the button");
    let narrow = p.side_screen(10, 20, false).text();
    assert!(narrow[2].contains("찾기") && !narrow[2].contains(key), "narrow: the key goes: {:?}", narrow[2]);
    p.side_screen(30, 20, true);
    assert_ne!(p.side_tap(2, 2, 30, 20, Press::Plain), Some(Choice::Find), "with the keys the line is the search's");
}

#[test]
fn the_new_sessions_button_takes_the_name_searched_for_and_says_the_key_that_does_it() {
    let mut p = picker();
    assert!(side(&p)[1].contains("+ 새 세션") && side(&p)[1].contains("^N"), "with the keys, the list's key: {:?}", side(&p)[1]);
    typing(&mut p, "bu");
    assert!(side(&p)[1].contains("+ 새 세션 \"bu\""), "{:?}", side(&p)[1]);
    assert_eq!(p.side_tap(1, 3, 30, 20, Press::Plain), Some(Choice::New(Some("bu".into()))));
    typing(&mut p, "z");
    let lines = side(&p);
    assert!(lines[1].contains('⏎'), "nothing found: Enter starts it: {:?}", lines[1]);
    assert!(lines[4].contains("없음"), "{:?}", lines[4]);
    assert_eq!(p.side_session_at(4, 2, 30, 20), None);
    assert_eq!(key(&mut p, Keysym::Down, None, false, false), None, "nothing to choose");
    assert_eq!(key(&mut p, Keysym::Tab, Some("\t"), false, false), None, "nor to fill in");
    assert_eq!(p.query(), "buz");
    p.scroll_side(3.0);
    side(&p);
}

#[test]
fn a_session_shows_its_last_lines_under_it_and_its_title_for_a_name_that_is_a_number() {
    let mut p = picker();
    let build = SessionInfo { tail: vec!["a".into(), "Compiling x".into(), "Finished dev".into()], ..session("build", 0, None) };
    let three = SessionInfo { cwd: Some("/srv/www".into()), ..session("3", 0, None) };
    let bare = SessionInfo { title: String::new(), ..session("4", 0, None) };
    p.set_sessions(vec![session("main", 1, None), build, three, bare]);
    let tall = |p: &Picker| p.side_screen(30, 40, true).text();
    let row = |p: &Picker, text: &str| tall(p).iter().position(|l| l.contains(text)).unwrap_or_else(|| panic!("no {text:?} in {:#?}", tall(p)));
    let at = row(&p, "○ build");
    assert!(tall(&p)[at + 2].starts_with("────") && tall(&p)[at + 3].contains("○ 3"), "no lines asked for: two rows and a line under them: {:#?}", tall(&p));
    p.preview = 2;
    let lines = tall(&p);
    let at = row(&p, "○ build");
    assert!(lines[at + 2].contains("▏Compiling x") && lines[at + 3].contains("▏Finished dev"), "the last two: {lines:#?}");
    let long = SessionInfo { tail: vec!["result: api: 2 files, 0 folders, 0 links".into()], ..session("long", 0, None) };
    let mut narrow = picker();
    narrow.preview = 2;
    narrow.set_sessions(vec![session("main", 1, None), long]);
    let cut = tall(&narrow).into_iter().find(|l| l.contains("▏result")).expect("its last line");
    assert!(cut.contains('…') && !tall(&narrow).iter().any(|l| l.contains("links")), "a line wider than the list is cut, not wrapped: {cut:?}");
    assert_eq!(p.side_session_at(at + 3, 3, 30, 40).map(|s| s.name.as_str()), Some("build"), "its rows are the session's");
    assert_eq!(p.side_tap(at + 4, 3, 30, 40, Press::Plain), None, "the line between two sessions is neither's");
    assert_eq!(p.side_tap(at + 3, 3, 30, 40, Press::Plain), Some(Choice::Attach("build".into())));
    let at = row(&p, "3's title");
    assert!(lines[at].contains("○ 3's title") && lines[at + 1].contains("/srv/www"), "the title, and the folder under it: {lines:#?}");
    assert!(lines[at + 5].contains("○ 4"), "no title to show: the number: {lines:#?}");
    typing(&mut p, "3");
    assert_eq!(p.chosen_name().as_deref(), Some("3"), "found by the number all the same");
}

#[test]
fn lines_said_before_the_status_changed_are_faint_and_the_folder_said_shows() {
    use subline_terminal_proto::{Activity, Status, Teller, Telling, flags};
    let told = |changed_ms| Some(Telling { by: Teller::Command, group: 1, changed_ms });
    let said = |name: &str, changed_ms| SessionInfo {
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
fn up_and_down_go_round_the_list_and_the_page_keys_stop_at_its_ends() {
    let mut p = Picker::default();
    p.set_sessions(["a", "b", "c"].map(|n| session(n, 0, None)).to_vec());
    let mut chosen = |sym| {
        key(&mut p, sym, None, false, false);
        p.chosen_name().unwrap()
    };
    assert_eq!(chosen(Keysym::Up), "c", "above the first, the last");
    assert_eq!(chosen(Keysym::Down), "a", "below the last, the first");
    assert_eq!(chosen(Keysym::Page_Up), "a");
    assert_eq!(chosen(Keysym::End), "c");
    assert_eq!(chosen(Keysym::Page_Down), "c");
    assert_eq!(chosen(Keysym::Home), "a");
}

#[test]
fn the_one_chosen_ending_or_going_leaves_the_next_chosen() {
    let names = ["a", "b", "c", "d"];
    let all = |ended: &str| names.iter().map(|n| session(n, 0, (*n == ended).then_some(Exit { code: None }))).collect::<Vec<_>>();
    let mut p = Picker::default();
    p.set_sessions(all(""));
    key(&mut p, Keysym::Down, None, false, false);
    assert_eq!(p.chosen_name().as_deref(), Some("b"));
    p.set_sessions(all("b"));
    assert_eq!(p.chosen_name().as_deref(), Some("c"), "b ended and went under the running ones: the next");
    p.set_sessions(all("b"));
    assert_eq!(p.chosen_name().as_deref(), Some("c"), "and stays");
    key(&mut p, Keysym::Down, None, false, false);
    p.set_sessions(names[..3].iter().map(|n| session(n, 0, None)).collect());
    assert_eq!(p.chosen_name().as_deref(), Some("c"), "d, the last, went: the one before");
}

/// `main`, `build` and `more` running and `old` ended, their ids 1 to 4.
fn numbered() -> Picker {
    let mut p = Picker::default();
    let list = [("main", None), ("build", None), ("old", ENDED), ("more", None)];
    p.set_sessions(list.iter().zip(1..).map(|((name, ended), id)| SessionInfo { id: SessionId(id), ..session(name, 0, *ended) }).collect());
    p
}

/// What a key or a drag asks of the daemon: session `id`'s parent changed from `was` to `now`,
/// and its place before session `before` (`Some(None)`: the end).
fn moved(id: u64, parent: Option<(Option<u64>, Option<u64>)>, before: Option<Option<u64>>) -> Option<Moved> {
    let id_of = |n: Option<u64>| n.map(SessionId);
    Some(Moved { id: SessionId(id), parent: parent.map(|(was, now)| (id_of(was), id_of(now))), before: before.map(id_of) })
}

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

/// `lead` with `a` and `b` under it and `x` under `a`, then `solo`: ids 1 to 5.
fn grouped() -> Picker {
    let mut p = Picker::default();
    p.set_sessions(crate::tree::tests::listed(&["lead", "a<lead", "x<a", "b<lead", "solo"]));
    p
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

#[test]
fn a_session_dragged_goes_before_after_or_under_the_one_it_is_let_go_over() {
    let mut p = numbered();
    p.simple = true;
    let (top, _) = find(&p, "main");
    let over = |p: &mut Picker, item: usize, part: f64| p.move_over((top + item) as f64 + part);
    assert!(!p.move_start("old") && !p.moving(), "one ended is not dragged");
    assert!(p.move_start("main"));
    over(&mut p, 2, 0.1);
    let lines = side(&p);
    assert!(lines[top].contains("main") && lines[top + 2].contains("more"), "the list stays still: {lines:#?}");
    assert_eq!(p.move_done(), moved(1, None, Some(Some(4))), "the top quarter: before it");
    assert_eq!(p.running(), ["build", "main", "more"]);

    assert!(p.move_start("more"));
    over(&mut p, 0, 0.5);
    assert_eq!(p.move_done(), moved(4, Some((None, Some(2))), None), "the middle: its last child");
    assert_eq!(p.running(), ["build", "more", "main"]);
    assert!(p.move_start("build"));
    over(&mut p, 1, 0.5);
    assert_eq!(p.move_done(), None, "not under one of its own");
    assert!(p.move_start("main"));
    over(&mut p, 3, 0.5);
    assert_eq!(p.move_done(), None, "not under one ended");

    assert!(p.move_start("main"));
    over(&mut p, 0, 0.9);
    assert_eq!(
        p.move_done(),
        moved(1, Some((None, Some(2))), None),
        "the bottom quarter of a parent shown open: its first child, before more in the list already"
    );
    assert_eq!(p.running(), ["build", "main", "more"]);
    assert!(p.move_start("main"));
    over(&mut p, 9, 0.5);
    assert_eq!(p.move_done().and_then(|m| m.parent), Some((Some(SessionId(2)), None)), "under them all: the top");
    assert!(p.move_start("main"));
    over(&mut p, 1, 0.5);
    p.move_cancel();
    assert_eq!(p.parent_name("main"), None, "called off");

    p.simple = false;
    let each = p.item_rows() as f64;
    assert!(p.move_start("more"));
    p.move_over(top as f64 + each * 3.0 - 0.2);
    assert_eq!(p.move_done().and_then(|m| m.parent), Some((Some(SessionId(2)), None)), "the line under main is its bottom quarter: after it, at the top");
    assert_eq!(p.running(), ["build", "main", "more"]);
    assert!(p.move_start("build"));
    p.set_sessions(vec![SessionInfo { id: SessionId(1), ..session("main", 0, None) }]);
    assert!(!p.moving(), "the one dragged went");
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

/// The characters of column `col` of the sidebar, 30 × 60, in `rows`.
fn column(p: &Picker, col: usize, rows: std::ops::Range<usize>) -> String {
    let lines = p.side_screen(30, 60, true).text();
    lines[rows].iter().map(|l| l.chars().nth(col).unwrap()).collect()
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

#[test]
fn the_bars_of_neighbouring_sessions_shown_join_through_the_line_between() {
    let mut p = Picker::over("a");
    let mut list = crate::tree::tests::listed(&["lead", "a<lead", "b<lead", "solo", "g", "h<g", "far"]);
    list[4].folded = true;
    p.set_sessions(list);
    p.shown = vec!["lead".into(), "solo".into(), "h".into()];
    p.preview = 1;
    let each = p.item_rows();
    let (top, _) = find(&p, "lead");
    let bars = |p: &Picker, rows: std::ops::Range<usize>| -> Vec<Option<Color>> {
        let screen = p.side_screen(30, 60, false);
        rows.map(|r| &screen.cells[r * 30]).map(|cell| (cell.c == '▌').then_some(cell.fg)).collect()
    };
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
    let lines = p.side_screen(30, 60, false).text();
    assert!(lines[top + each - 1].starts_with("▌├──"), "the line to a from its guide, beside the bar: {lines:#?}");
    assert!(lines[top + 4 * each - 1].starts_with("▌───"), "the line to g: {lines:#?}");

    p.simple = true;
    let one = |colour: Option<Color>| vec![colour];
    assert_eq!(bars(&p, top..top + 6), [one(Some(DIM)), one(Some(ACCENT)), one(None), one(Some(DIM)), one(Some(DIM)), one(None)].concat());
}

#[test]
fn a_group_folds_to_its_row_with_a_count_of_what_its_descendants_do() {
    let mut p = Picker::over("x");
    let mut list = crate::tree::tests::listed(&["lead", "a<lead", "x<a", "b<lead", "solo"]);
    let status = |state| Some(subline_terminal_proto::Status { state, note: String::new(), since_ms: 0 });
    (list[1].status, list[2].status, list[3].status) = (status(Activity::Waiting), status(Activity::Done), status(Activity::Waiting));
    list[3].bell = true;
    p.set_sessions(list);
    key(&mut p, Keysym::Home, None, false, false);
    assert_eq!(key(&mut p, Keysym::Left, None, false, false), Some(Choice::Fold("lead".into(), true)));
    assert_eq!(p.running_drawn(), ["lead", "solo"], "the nth the eye counts");
    assert_eq!(p.running(), ["lead", "a", "x", "b", "solo"]);
    assert_eq!(p.waiting_after("solo").as_deref(), Some("a"), "into the group folded");
    let lines = side(&p);
    let (top, _) = find(&p, "lead");
    assert!(lines[top].starts_with('▌') && lines[top].contains("▸3") && lines[top].contains('!'), "x's pane and b's bell on the row: {lines:#?}");
    assert!(lines[top + 1].trim_end_matches(['│', ' ']).ends_with("?2 ✓1"), "{lines:#?}");
    assert!(!lines.join("\n").contains(" x"), "{lines:#?}");
    p.simple = true;
    assert!(side(&p)[top].contains("?2 ✓1 ▸3"), "{:#?}", side(&p));

    assert_eq!(key(&mut p, Keysym::Left, None, false, false), None, "folded already, and no parent");
    assert_eq!(key(&mut p, Keysym::Right, None, false, false), Some(Choice::Fold("lead".into(), false)));
    assert_eq!(key(&mut p, Keysym::Right, None, false, false), None);
    assert_eq!(p.chosen_name().as_deref(), Some("a"), "unfolded, → goes to its first child");
    key(&mut p, Keysym::Down, None, false, false);
    assert_eq!(key(&mut p, Keysym::Left, None, false, false), None);
    assert_eq!(p.chosen_name().as_deref(), Some("a"), "← from a child to its parent");

    // Folded by its count, the one chosen inside leaves its parent chosen.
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

#[test]
fn shift_marks_a_range_and_ctrl_one_more_to_end_together() {
    let mut p = numbered();
    (p.simple, p.current) = (true, Some("main".into()));
    let (top, _) = find(&p, "main");
    let press = |p: &mut Picker, k: usize, how| p.side_tap(top + k, 3, 30, 20, how);
    assert_eq!(press(&mut p, 2, Press::Range), None, "marked, not shown");
    assert_eq!(p.marked(), ["main", "build", "more"], "from the one shown to the one pressed");
    assert_eq!(press(&mut p, 1, Press::Range), None);
    assert_eq!(p.marked(), ["main", "build"], "from the same one again");
    press(&mut p, 3, Press::Toggle);
    press(&mut p, 0, Press::Toggle);
    assert_eq!(p.marked(), ["build", "old"], "one more, and one less");
    let (lines, canvas) = (side(&p), p.side(30, 20, false));
    assert!(lines[top + 1].contains("✓ build") && lines[top + 3].contains("✓ old") && !lines[top].contains('✓'), "{lines:#?}");
    let shade = |row: usize| canvas.cells[row * canvas.cols + 5].bg;
    assert_eq!((shade(top), shade(top + 1), shade(top + 3)), (Color::Background, tui::PRESSED, tui::PRESSED), "and shaded");

    assert_eq!(press(&mut p, 1, Press::Plain), Some(Choice::Attach("build".into())));
    assert!(p.marked().is_empty(), "a press alone takes the marks off");
    press(&mut p, 3, Press::Range);
    assert_eq!(p.marked(), ["build", "more", "old"], "from the one pressed alone");
    assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None);
    assert!(matches!(p.say(), Say::Alarm(a) if a.contains("세션 3개")), "{:?}", p.say());
    assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), Some(Choice::KillAll(vec!["build".into(), "more".into(), "old".into()])));
    assert!(p.marked().is_empty());

    p.choose_current();
    press(&mut p, 2, Press::Toggle);
    assert_eq!(p.marked(), ["main", "more"], "the first marked takes the one shown with it");
    assert_eq!(key(&mut p, Keysym::Escape, None, false, false), None, "Esc takes the marks off first");
    assert!(p.marked().is_empty());
    key(&mut p, Keysym::Up, None, false, true);
    assert_eq!(p.marked(), ["build", "more"], "Shift and an arrow, from the one chosen");
    key(&mut p, Keysym::Up, None, false, true);
    assert_eq!(p.marked(), ["main", "build", "more"]);
    key(&mut p, Keysym::Up, None, false, true);
    assert_eq!(p.marked(), ["main", "build", "more"]);
    assert_eq!(p.chosen_name().as_deref(), Some("main"), "marking stops at the first");
    key(&mut p, Keysym::Down, None, false, false);
    assert!(p.marked().is_empty(), "an arrow alone takes them off");
    press(&mut p, 1, Press::Toggle);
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
fn the_help_page_scrolls_and_esc_leaves_it() {
    let mut p = picker();
    let (row, col) = find(&p, "? 도움말");
    assert_eq!(row, 18, "over the settings");
    assert_eq!(p.side_tap(row, col, 30, 20, Press::Plain), Some(Choice::Help));
    p.show(Tab::Help);
    let page = p.screen(80, 12);
    assert!(page.text()[0].contains(" 도움말 ") && !page.cursor.visible, "{:?}", page.text()[0]);
    let first = page.text()[3].clone();
    typing(&mut p, "x");
    assert_eq!(p.typed("y"), None);
    assert_eq!(p.query(), "", "nothing is typed into it");
    key(&mut p, Keysym::Down, None, false, false);
    assert_ne!(p.screen(80, 12).text()[3], first, "a row down");
    key(&mut p, Keysym::End, None, false, false);
    p.scroll(500.0);
    let end = p.screen(80, 12).text();
    p.scroll(-1.0);
    assert_ne!(p.screen(80, 12).text(), end, "held at the end, a row back from it");
    p.show(Tab::Settings);
    let settings = p.screen(80, 12).text();
    p.scroll(3.0);
    assert_ne!(p.screen(80, 12).text(), settings, "the settings' list turns too");
    p.show(Tab::Help);
    key(&mut p, Keysym::End, None, false, false);
    key(&mut p, Keysym::Home, None, false, false);
    assert_eq!(p.screen(80, 12).text()[3], first);
    assert_eq!(key(&mut p, Keysym::Escape, None, false, false), Some(Choice::Close));
    assert_eq!(key(&mut p, Keysym::Tab, Some("\t"), true, false), None);
    assert_eq!(p.tab, Tab::Sessions, "the settings' key for the sessions");
}

#[test]
fn a_press_on_a_session_takes_it_up_and_the_settings_button_is_at_the_bottom() {
    let mut p = picker();
    let (row, col) = find(&p, "build");
    assert_eq!(p.side_tap(row, col, 30, 20, Press::Plain), Some(Choice::Attach("build".into())), "at once");
    let (row, col) = find(&p, "old");
    assert_eq!(p.side_tap(row, col, 30, 20, Press::Plain), None, "an ended one cannot be taken up");
    let (row, col) = find(&p, "⚙ 설정");
    assert_eq!(row, 19, "the bottom row");
    assert_eq!(p.side_tap(row, col, 30, 20, Press::Plain), Some(Choice::Settings));
    assert_eq!(p.side_tap(row, 27, 30, 20, Press::Plain), Some(Choice::Settings), "the whole row is the button");
    assert!(!side(&p)[19].contains("^⇧,"), "no key, none shown");
    p.keys.settings = Some("^⇧,".into());
    assert!(side(&p)[19].trim_end().ends_with("^⇧,\u{e0b4} │"), "{:?}", side(&p)[19]);
    assert!(side(&p)[3].ends_with("─┤"), "the line under the search meets the edge");
}

#[test]
fn the_ended_sessions_go_at_once_by_a_button_beside_the_settings_or_above_them() {
    let mut p = picker();
    p.keys.settings = Some("^⇧,".into());
    let wide = p.side_screen(50, 20, true).text();
    assert!(wide[19].contains("⚙ 설정") && wide[19].contains("✕ 끝난 세션 정리 1"), "beside: {:?}", wide[19]);
    let at = width(&wide[19][..wide[19].find('✕').unwrap()]);
    assert_eq!(p.side_tap(19, at, 50, 20, Press::Plain), Some(Choice::KillAll(vec!["old".into()])));
    assert_eq!(p.side_tap(19, 2, 50, 20, Press::Plain), Some(Choice::Settings));
    let narrow = side(&p);
    assert!(narrow[17].contains("✕ 끝난 세션 정리 1") && narrow[18].contains("? 도움말") && narrow[19].contains("⚙ 설정"), "stacked: {narrow:#?}");
    assert!(narrow[19].trim_end().ends_with("^⇧,\u{e0b4} │"), "the settings keep their key: {:?}", narrow[19]);
    assert_eq!(p.side_tap(17, 3, 30, 20, Press::Plain), Some(Choice::KillAll(vec!["old".into()])));
    p.set_sessions(vec![session("main", 1, None)]);
    let none = side(&p);
    assert!(!none.join("\n").contains('✕'), "none ended, no button: {none:#?}");
    assert!(none[19].contains("⚙ 설정"));
}

#[test]
fn a_sessions_second_row_says_what_it_is_doing_before_its_title() {
    let mut p = picker();
    let said = |state, note: &str| Some(subline_terminal_proto::Status { state, note: note.into(), since_ms: 0 });
    let mut build = session("build", 0, None);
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
    let all = |more: Vec<SessionInfo>| [vec![session("main", 1, None)], more].concat();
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
fn a_session_in_the_sidebar_is_found_by_its_cell() {
    let p = picker();
    let (row, col) = find(&p, "build");
    assert_eq!(p.side_session_at(row, col, 30, 20).map(|s| s.name.as_str()), Some("build"));
    assert_eq!(p.side_session_at(row + 1, col, 30, 20).map(|s| s.name.as_str()), Some("build"), "its second row too");
    let (row, col) = find(&p, "새 세션");
    assert_eq!(p.side_session_at(row, col, 30, 20), None, "the button is no session");
    assert_eq!(p.side_session_at(0, 1, 30, 20), None);
}

#[test]
fn a_long_list_follows_the_chosen_one_and_the_wheel_turns_it() {
    let mut p = Picker::default();
    p.set_sessions((0..30).map(|i| session(&format!("s{i}"), 0, None)).collect());
    for _ in 0..20 {
        key(&mut p, Keysym::Down, None, false, false);
    }
    let text = side(&p).join("\n");
    assert!(text.contains("s20") && !text.contains("s1 "), "{text}");
    p.side_follow();
    p.scroll_side(-200.0);
    let text = side(&p).join("\n");
    assert!(text.contains("s0 ") || text.contains("s0\n") || text.contains("○ s0"), "turned back to the top: {text}");
}

#[test]
fn fuzzy_finds_letters_apart_best_first_and_running_before_ended() {
    let mut p = Picker::default();
    p.set_sessions(vec![session("x-old", 0, ENDED), session("claude-work", 0, None), session("cargo-build", 0, None), session("misc", 0, None)]);
    let names = |p: &Picker| p.items().iter().map(|&i| p.sessions[i].name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&p), ["claude-work", "cargo-build", "misc", "x-old"], "running first, as made");
    assert_eq!(p.running(), ["claude-work", "cargo-build", "misc"]);
    typing(&mut p, "cw");
    assert_eq!(names(&p), ["claude-work"], "c…w, at words' starts");
    key(&mut p, Keysym::BackSpace, None, false, false);
    assert_eq!(names(&p)[..2], ["claude-work", "cargo-build"]);
    key(&mut p, Keysym::Tab, Some("\t"), false, false);
    assert_eq!(p.query(), "claude-work", "filled in");
    assert_eq!(fuzzy(&['b', 'd'], "cargo-build").map(|f| f.1), Some(vec![6, 10]));
    assert_eq!(fuzzy(&['z'], "cargo"), None);
    let q = |t: &str| tui::query(t);
    assert_eq!(fuzzy(&q("web 3000"), "3000 web").map(|f| f.1), Some(vec![0, 1, 2, 3, 5, 6, 7]), "words in any order");
    assert_eq!(fuzzy(&q("web zz"), "3000 web"), None, "every word");
    assert_eq!(fuzzy(&q("ab"), "a-x-ab").map(|f| f.1), Some(vec![4, 5]), "together, though later");
    let score = |query: &str, text: &str| fuzzy(&q(query), text).unwrap().0;
    assert!(score("build", "cargo-build") > score("build", "b-u-i-l-d"));
}

#[test]
fn a_session_renamed_stays_chosen_by_its_new_name() {
    let mut p = picker();
    p.rename("build");
    typing(&mut p, "d");
    let choice = key(&mut p, Keysym::Return, None, false, false);
    assert_eq!(choice, Some(Choice::Rename { from: "build".into(), to: "buildd".into() }));
    p.set_sessions(vec![session("old", 0, Some(Exit { code: Some(0) })), session("main", 1, None), session("buildd", 0, None)]);
    assert_eq!(p.chosen_name().as_deref(), Some("buildd"), "not the first one");
}

#[test]
fn a_refusal_shows_until_the_next_key() {
    let mut p = Picker::default();
    p.set_sessions((0..3).map(|i| session(&format!("s{i}"), 0, None)).collect());
    p.error("the name \"s1\" is taken".into());
    assert!(matches!(p.say(), Say::Alarm(a) if a.contains("is taken")));
    assert_eq!(key(&mut p, Keysym::Down, None, false, false), None);
    assert!(matches!(p.say(), Say::Keys(_)));
    assert_eq!(p.selected, 0, "the key only put it away");
}

#[test]
fn a_name_refused_stays_as_typed_to_be_mended() {
    let mut p = picker();
    key(&mut p, Keysym::r, Some("\u{12}"), true, false);
    for _ in 0.."main".len() {
        key(&mut p, Keysym::BackSpace, None, false, false);
    }
    typing(&mut p, "build");
    assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, false), None, "taken, refused here");
    let Say::Typing { text, why, .. } = p.say() else { panic!("{:?}", p.say()) };
    assert!(text == "build" && why.is_some_and(|w| w.contains("같은 이")));
    typing(&mut p, "2");
    assert!(matches!(p.say(), Say::Typing { why: None, .. }), "gone as it is mended");
    assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, false), Some(Choice::Rename { from: "main".into(), to: "build2".into() }));
    // The daemon refuses it after all: back as typed.
    p.error("the name \"build2\" is taken or empty".into());
    assert!(matches!(p.say(), Say::Typing { text, .. } if text == "build2"));
    key(&mut p, Keysym::Escape, None, false, false);
    // A new session of a name taken is refused beside the search, which stays.
    typing(&mut p, "old");
    assert_eq!(key(&mut p, Keysym::n, Some("\u{e}"), true, false), None);
    assert!(side(&p)[2].contains("찾기 › old"));
    assert!(matches!(p.say(), Say::Alarm(a) if a.starts_with("⚠")));
}

#[test]
fn the_list_and_the_pages_say_their_words_in_the_language_set_from_the_next_draw() {
    use crate::lang::{self, Lang};

    let mut p = picker();
    let said = |p: &Picker| side(p).join("\n");
    let before = said(&p);
    assert!(before.contains("설정"), "{before}");
    lang::set(Lang::En);
    let english = said(&p);
    assert!(english.contains("Settings") && !english.contains("설정"), "the same list, drawn again: {english}");
    assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None);
    assert_eq!(p.say(), Say::Alarm(lang::t().sure.into()), "what it asks too");
    let mut page = picker();
    page.show(Tab::Help);
    let title = |page: &Picker| page.screen(80, 12).text()[0].clone();
    let en = title(&page);
    lang::set(Lang::Ja);
    let ja = title(&page);
    assert!(en.contains(" Help ") && ja.contains(" ヘルプ ") && !ja.contains(" Help "), "the page over the window too: {en:?} {ja:?}");
    assert!(said(&p).contains("設定"));
    lang::set(Lang::Ko);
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
