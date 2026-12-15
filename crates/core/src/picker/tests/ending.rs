use super::*;

#[test]
fn ending_is_asked_twice() {
    let mut p = picker();
    assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None);
    assert_eq!(p.say(), Say::Alarm("정말? 한 번 더".into()));
    assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), Some(Choice::Kill("main".into())));
}

#[test]
fn renaming_edits_the_name() {
    let mut p = picker();
    key(&mut p, Keysym::r, Some("\u{12}"), true, false);
    key(&mut p, Keysym::BackSpace, None, false, false);
    key(&mut p, Keysym::X, Some("X"), false, false);
    assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, false), Some(Choice::Rename { from: "main".into(), to: "maiX".into() }));
}

#[test]
fn ctrl_n_asks_for_a_new_session() {
    let mut p = picker();
    assert_eq!(key(&mut p, Keysym::n, Some("\u{e}"), true, false), Some(Choice::New(None)));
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
