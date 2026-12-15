use super::*;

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
