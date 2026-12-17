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
    let (id, stream) =
        rig.view.effects().into_iter().find_map(|e| if let Effect::Listen(id, s) = e { Some((id, s)) } else { None }).expect("the machine reached");
    let (sender, incoming) = std::sync::mpsc::channel();
    crate::window::listen(id, stream, move |_, event| {
        let _ = sender.send(event);
    });
    while let Some(notice) = incoming.recv_timeout(Duration::from_secs(10)).unwrap() {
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
    let bar = rig.view.topbar().unwrap();
    let pill = bar.buttons.iter().find(|(b, _)| *b == TopButton::Remote).unwrap().1.text.clone();
    assert_eq!(pill, "⇄ box", "the machine beside the list's button");
    assert_eq!(bar.words[1].text, "s", "the name as it is");
    assert!(rig.view.window_title.starts_with("box: "), "{:?}", rig.view.window_title);
    rig.view.open_palette();
    let found = rig.view.palette.as_ref().unwrap().found();
    assert!(found.iter().all(|(i, _)| i.entry != crate::command_palette::Entry::Machine("box".into())), "not the machine it is on");
    assert!(found.iter().any(|(i, _)| i.entry == crate::command_palette::Entry::Machine("me@lab".into())));
    rig.view.palette = None;
    from_palette(&mut rig, lang::t().open_local);
    assert_eq!(opened(&mut rig), [None], "no machine reached for this one");
}

/// The remote dialog, when it is up.
fn dialog(rig: &Rig) -> Option<&crate::command_palette::Commands> {
    rig.view.palette.as_ref().filter(|c| c.kind == crate::command_palette::Kind::Remote)
}

/// What the dialog lists: each entry and what its right says.
fn listed(rig: &Rig) -> Vec<(crate::command_palette::Entry, String, bool)> {
    dialog(rig).unwrap().found().into_iter().map(|(i, _)| (i.entry, i.side, i.alarm)).collect()
}

#[test]
fn the_topbars_remote_button_brings_up_the_remote_dialog_and_puts_it_away() {
    use crate::command_palette::Entry;
    let mut rig = Rig::with(Start::New(None), config::Config { sidebar: false, ..Default::default() });
    rig.attached(&["$ "], Modes::default());
    let button = rig.view.topbar().unwrap().buttons.into_iter().find(|(b, _)| *b == TopButton::Remote).unwrap().1.rect;
    let at = middle(&rig, button);
    left_press(&mut rig, at);
    left_release(&mut rig, at);
    let entries: Vec<Entry> = listed(&rig).into_iter().map(|(e, ..)| e).collect();
    assert_eq!(entries, [Entry::Machine("box".into()), Entry::Machine("me@lab".into())], "the machines alone");
    let line = rig.view.probe_state().context.unwrap().0;
    assert!(line.starts_with(lang::t().remote_label), "{line:?}");
    left_press(&mut rig, at);
    left_release(&mut rig, at);
    assert!(rig.view.palette.is_none(), "pressed again, it goes");
}

#[test]
fn the_sidebars_remote_button_brings_up_the_dialog_and_names_the_machine_of_a_window_on_another() {
    let mut rig = beside_sidebar(&[]);
    let words = format!("⇄ {}", lang::t().side_remote);
    let row = side_row(&rig, &words);
    let line = side_text(&rig)[row].clone();
    let col = unicode_width::UnicodeWidthStr::width(&line[..line.find('⇄').unwrap()]);
    let at = side_point(&rig, row, col as f64 + 1.5);
    left_press(&mut rig, at);
    left_release(&mut rig, at);
    assert!(dialog(&rig).is_some(), "{line:?}");

    let mut remote = Rig::on(Some("box".into()), Start::New(None), config::Config { topbar: false, ..Default::default() }, Abilities::default());
    remote.view.set_scale(2.0);
    remote.attached(&["$ "], Modes::default());
    remote.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info("s") }]));
    let side = side_text(&remote);
    assert!(side[0].contains("⇄ box"), "the list's title says whose sessions: {side:#?}");
    assert!(side.iter().skip(1).any(|l| l.contains("⇄ box")), "and its button: {side:#?}");
}

#[test]
fn the_remote_dialog_says_on_the_row_how_the_machine_is_reached_and_stays_when_it_is_not() {
    use crate::command_palette::Entry;
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.open_remote();
    rig.view.palette.as_mut().unwrap().typed("me@unreached.lan");
    let typed = Entry::Machine("me@unreached.lan".into());
    assert_eq!(listed(&rig).last().unwrap(), &(typed.clone(), lang::t().kind_new_host.to_owned(), false), "a destination typed");
    press_key(&mut rig, Keysym::Return);
    assert_eq!(listed(&rig).last().unwrap(), &(typed.clone(), lang::t().reaching_side.to_owned(), false), "being reached");
    reach_comes(&mut rig);
    let (entry, side, alarm) = listed(&rig).last().unwrap().clone();
    assert!(entry == typed && alarm && side.contains("ssh could not reach"), "{side:?}");
    assert!(opened(&mut rig).is_empty(), "the dialog stays, to change the destination");

    rig.view.palette.as_mut().unwrap().query.clear();
    rig.view.palette.as_mut().unwrap().typed("box");
    press_key(&mut rig, Keysym::Return);
    reach_comes(&mut rig);
    assert_eq!(opened(&mut rig), [Some("box".to_owned())]);
    assert!(rig.view.palette.is_none(), "reached, the dialog goes");
}

#[test]
fn closing_the_remote_connection_lets_it_go_and_puts_a_window_on_this_machine_in_its_place() {
    use crate::command_palette::Entry;
    let mut rig = Rig::on_machine("box", Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.open_remote();
    assert_eq!(listed(&rig).first().map(|(e, ..)| e.clone()), Some(Entry::CloseRemote), "first");
    press_key(&mut rig, Keysym::Return);
    assert_eq!(*rig.let_go.borrow(), ["box"]);
    let effects = rig.view.effects();
    assert!(effects.iter().any(|e| matches!(e, Effect::OpenMachine(None))) && effects.iter().any(|e| matches!(e, Effect::Close)), "{effects:?}");
}

#[test]
fn the_remote_dialog_says_what_a_host_is_while_nothing_is_typed() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.open_remote();
    let line = rig.view.probe_state().context.unwrap().0;
    assert!(line.contains(lang::t().remote_hint), "{line:?}");
    rig.view.palette.as_mut().unwrap().typed("ssh://me@box:2222");
    assert!(!rig.view.probe_state().context.unwrap().0.contains(lang::t().remote_hint));
    let (entry, ..) = listed(&rig).last().unwrap().clone();
    assert_eq!(entry, crate::command_palette::Entry::Machine("ssh://me@box:2222".into()), "a destination with its port");
}
