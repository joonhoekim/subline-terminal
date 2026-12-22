//! A selection sent to a session chosen in the list, the daemon played at the other end of the
//! connection it goes by.

use super::*;

/// `one two` selected in session `s`, with `other` in the list beside it.
fn selected() -> Rig {
    let mut rig = beside_sidebar(&[]);
    rig.notice(Notice::Screen(screen(&["one two", "three"], Modes::default())));
    rig.window(Notice::Sessions(vec![info("s"), numbered(7, "other")]));
    select(&mut rig);
    rig.drain();
    rig
}

fn numbered(id: u64, name: &str) -> proto::SessionInfo {
    proto::SessionInfo { id: SessionId(id), ..info(name) }
}

fn select(rig: &mut Rig) {
    let mut all = selection::Selection::new((0, 0), selection::Unit::Line);
    all.head = (1, 0);
    rig.view.pane_mut().selection = Some(all);
}

fn line(rig: &Rig) -> String {
    rig.view.context().map(|c| c.words).unwrap_or_default()
}

fn press(rig: &mut Rig, keysym: Keysym) {
    rig.key(&Key { keysym, utf8: None });
}

/// `other` found by typing and taken.
fn choose_other(rig: &mut Rig) {
    rig.view.perform(bindings::Action::SendSelection);
    for c in "other".chars() {
        rig.key(&key(c));
    }
    press(rig, Keysym::Return);
}

/// Answers the connection opened last as a daemon with `sessions` does, until it closes: what
/// was asked besides the list and the look at the screen.
fn answer(rig: &mut Rig, sessions: Vec<proto::SessionInfo>, taken: bool, modes: Modes) -> Vec<Act> {
    let mut daemon = rig.daemon.borrow_mut().pop().unwrap();
    daemon.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut asked = Vec::new();
    while let Ok(Some(request)) = proto::read::<Request>(&mut daemon) {
        let answer = match request {
            Request::List => Notice::Sessions(sessions.clone()),
            Request::Session(target, act) => {
                assert_eq!(target, proto::Target::Id(SessionId(7)));
                match act {
                    Act::Peek { .. } => Notice::Peek { name: "other".into(), screen: Some(screen(&["$ "], modes)) },
                    Act::Hold { .. } => {
                        asked.push(act);
                        Notice::Held { taken, draft: true }
                    }
                    act => {
                        asked.push(act);
                        continue;
                    }
                }
            }
            other => panic!("{other:?}"),
        };
        proto::write(&mut daemon, &answer).unwrap();
    }
    asked
}

fn bracketed() -> Modes {
    Modes { bracketed_paste: true, ..Modes::default() }
}

#[test]
fn the_selection_is_pasted_into_the_session_chosen_without_enter_and_the_session_shown() {
    let mut rig = selected();
    rig.view.perform(bindings::Action::SendSelection);
    assert_eq!(line(&rig), (lang::t().send_ask)(2), "the list asks for a session");
    rig.view.side_unfocus();
    choose_other(&mut rig);
    let asked = answer(&mut rig, vec![info("s"), numbered(7, "other")], true, bracketed());
    let [Act::Hold { unless_draft: false }, Act::Send { bytes, .. }, Act::Release] = &asked[..] else { panic!("{asked:?}") };
    assert_eq!(String::from_utf8_lossy(bytes), "\x1b[200~session s:\r> one two\r> three\x1b[201~");
    rig.requests();
    work_ends(&mut rig);
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("other"));
    assert!(!rig.view.sidebar.focused);
}

#[test]
fn what_is_in_the_way_is_told_and_nothing_typed() {
    let waiting = proto::Status { state: proto::Activity::Waiting, note: String::new(), since_ms: 0 };
    let other = numbered(7, "other");
    let t = lang::t();
    let cases = [
        (vec![info("s")], true, bracketed(), t.send_gone),
        // Its number given again by a daemon that started anew.
        (vec![proto::SessionInfo { pid: Some(99), ..other.clone() }], true, bracketed(), t.send_gone),
        (vec![proto::SessionInfo { status: Some(waiting), ..other.clone() }], true, bracketed(), t.send_waiting),
        (vec![proto::SessionInfo { program: Some("/bin/slc".into()), ..other.clone() }], true, bracketed(), t.send_workbench),
        (vec![other.clone()], false, bracketed(), t.send_held),
        (vec![other], true, Modes::default(), t.send_no_paste),
    ];
    for (sessions, taken, modes, why) in cases {
        let mut rig = selected();
        choose_other(&mut rig);
        let asked = answer(&mut rig, sessions, taken, modes);
        assert!(!asked.iter().any(|a| matches!(a, Act::Send { .. })), "{asked:?}");
        rig.requests();
        work_ends(&mut rig);
        assert_eq!(rig.view.shared.told.as_ref().unwrap().words, why("other"));
        assert_eq!(attach_asked(&rig.requests()), None);
    }
}

#[test]
fn esc_and_a_press_on_the_terminal_give_it_up() {
    let mut rig = selected();
    let opened = rig.daemon.borrow().len();
    rig.view.perform(bindings::Action::SendSelection);
    press(&mut rig, Keysym::Escape);
    assert!(!rig.view.sidebar.focused);
    rig.view.side_focus();
    assert_eq!(rig.view.sending.asks(), None, "the list is as it always is");
    assert_eq!(rig.daemon.borrow().len(), opened, "nothing sent");
}

#[test]
fn no_session_is_made_while_one_is_to_be_chosen() {
    let mut rig = selected();
    rig.view.perform(bindings::Action::SendSelection);
    for c in "nowhere".chars() {
        rig.key(&key(c));
    }
    press(&mut rig, Keysym::Return);
    assert_eq!(rig.view.sending.asks(), Some(2), "still asked");
    assert!(!rig.requests().iter().any(|r| matches!(r, Request::New { .. })));
}

#[test]
fn the_menu_offers_it_for_a_selection_and_without_one_the_action_says_so() {
    let mut rig = selected();
    let offered = |rig: &mut Rig| {
        rig.view.show_menu((20.0, 20.0), None);
        rig.view.pointer.menu.take().unwrap().items.iter().any(|(item, _)| *item == context_menu::Item::SendSelection)
    };
    assert!(offered(&mut rig));
    rig.view.pane_mut().selection = None;
    assert!(!offered(&mut rig));
    rig.view.perform(bindings::Action::SendSelection);
    assert_eq!(rig.view.shared.told.as_ref().unwrap().words, lang::t().send_nothing);
    assert_eq!(rig.view.sending.asks(), None);
}

#[test]
fn s_sends_what_the_keys_selected() {
    let mut rig = selected();
    rig.view.pane_mut().selection = None;
    rig.view.toggle_select();
    for c in "Vs".chars() {
        rig.key(&key(c));
    }
    assert!(rig.requests().iter().any(|r| matches!(r, Request::TextRows { .. })));
    rig.notice(Notice::TextRows(vec![("one two".into(), false)]));
    assert_eq!(rig.view.sending.asks(), Some(1));
    assert!(!rig.view.effects().iter().any(|e| matches!(e, Effect::Clipboard(_))), "the clipboard is left as it was");
}
