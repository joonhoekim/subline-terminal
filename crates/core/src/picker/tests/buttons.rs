use super::*;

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
fn a_session_in_the_sidebar_is_found_by_its_cell() {
    let p = picker();
    let (row, col) = find(&p, "build");
    assert_eq!(p.side_session_at(row, col, 30, 20).map(|s| s.name.as_str()), Some("build"));
    assert_eq!(p.side_session_at(row + 1, col, 30, 20).map(|s| s.name.as_str()), Some("build"), "its second row too");
    let (row, col) = find(&p, "새 세션");
    assert_eq!(p.side_session_at(row, col, 30, 20), None, "the button is no session");
    assert_eq!(p.side_session_at(0, 1, 30, 20), None);
}
