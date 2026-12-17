//! Windows on other machines: one opened from the palette once its machine is reached, and a
//! window on another machine's daemon naming that machine.

use super::*;

/// The palette up, `text` typed, and Enter.
fn from_palette(rig: &mut Rig, text: &str) {
    rig.view.open_palette();
    rig.view.palette.as_mut().unwrap().typed(text);
    press_key(rig, Keysym::Return);
}

/// What the machine being reached comes to, read as the window reads a connection.
fn reach_comes(rig: &mut Rig) {
    let (id, mut stream) =
        rig.view.effects().into_iter().find_map(|e| if let Effect::Listen(id, s) = e { Some((id, s)) } else { None }).expect("the machine reached");
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    while let Ok(Some(notice)) = proto::read::<Notice>(&mut stream) {
        rig.view.heard(id, Some(notice));
    }
    rig.view.heard(id, None);
}

/// The windows on machines asked for since the last look.
fn opened(rig: &mut Rig) -> Vec<Option<String>> {
    rig.view.effects().into_iter().filter_map(|e| if let Effect::OpenMachine(host) = e { Some(host) } else { None }).collect()
}

#[test]
fn a_machine_chosen_in_the_palette_is_reached_and_then_a_window_opens_on_it() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    from_palette(&mut rig, "box");
    assert_eq!(rig.view.shared.told.as_ref().map(|t| t.words.clone()), Some((lang::t().reaching)("box")));
    reach_comes(&mut rig);
    assert_eq!(opened(&mut rig), [Some("box".to_owned())]);
    assert!(rig.view.shared.told.is_none(), "the line cleared");
}

#[test]
fn a_machine_that_cannot_be_reached_is_said_and_no_window_opens() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    from_palette(&mut rig, "me@unreached.lan");
    reach_comes(&mut rig);
    assert!(opened(&mut rig).is_empty());
    let told = rig.view.shared.told.as_ref().filter(|t| t.tone == Tone::Alarm).map(|t| t.words.clone()).unwrap_or_default();
    assert!(told.contains("me@unreached.lan") && told.contains("ssh could not reach"), "{told:?}");
}

#[test]
fn a_window_on_another_machine_names_it_and_offers_one_on_this_machine() {
    let mut rig = Rig::on_machine("box", Start::New(None));
    rig.attached(&["$ "], Modes::default());
    let name = rig.view.topbar().unwrap().words[1].text.clone();
    assert!(name.starts_with("box: "), "{name:?}");
    assert!(rig.view.window_title.starts_with("box: "), "{:?}", rig.view.window_title);
    rig.view.open_palette();
    let found = rig.view.palette.as_ref().unwrap().found();
    assert!(found.iter().all(|(i, _)| i.entry != crate::command_palette::Entry::Machine("box".into())), "not the machine it is on");
    assert!(found.iter().any(|(i, _)| i.entry == crate::command_palette::Entry::Machine("me@lab".into())));
    rig.view.palette = None;
    from_palette(&mut rig, lang::t().open_this_machine);
    assert_eq!(opened(&mut rig), [None], "no machine reached for this one");
}
