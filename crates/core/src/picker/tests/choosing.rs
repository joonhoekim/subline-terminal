use super::*;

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
fn ctrl_enter_opens_the_chosen_session_beside() {
    let mut p = picker();
    typing(&mut p, "bu");
    assert_eq!(key(&mut p, Keysym::Return, Some("\r"), true, false), Some(Choice::Beside("build".into())));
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
