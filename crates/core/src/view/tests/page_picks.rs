//! What the user picked on a page, pasted into the session the page was opened from.

use super::*;

fn asking() -> Modes {
    Modes { bracketed_paste: true, ..Modes::default() }
}

#[test]
fn what_was_picked_is_pasted_in_brackets_and_never_sent() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], asking());
    let origin = rig.view.page_origin();
    assert_eq!(rig.view.paste_picked(&origin, "note\npage: a\x1b[201~\rrm\r"), Ok(()));
    assert_eq!(rig.inputs(), [b"\x1b[200~note\rpage: a[201~\rrm\r\x1b[201~".to_vec()], "the brackets end once, after everything");
}

#[test]
fn a_program_without_bracketed_paste_gets_nothing_of_a_pick() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    let origin = rig.view.page_origin();
    assert_eq!(rig.view.paste_picked(&origin, "one line"), Err(lang::t().pick_unbracketed));
    assert!(rig.inputs().is_empty());
}

#[test]
fn a_pick_goes_to_the_session_of_its_page_or_nowhere() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], asking());
    let origin = rig.view.page_origin();
    rig.notice(Notice::Attached { name: "other".into() });
    rig.notice(Notice::Screen(screen(&["$ "], asking())));
    rig.drain();
    assert_eq!(rig.view.paste_picked(&origin, "a"), Err(lang::t().pick_gone), "another session is in its pane");
    let origin = rig.view.page_origin();
    rig.view.pane_mut().gone = true;
    assert_eq!(rig.view.paste_picked(&origin, "a"), Err(lang::t().pick_gone));
    assert!(rig.inputs().is_empty());
}

#[test]
fn a_pick_is_not_typed_into_what_covers_the_session() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], asking());
    let origin = rig.view.page_origin();
    rig.view.open_settings();
    assert_eq!(rig.view.paste_picked(&origin, "a"), Err(lang::t().pick_busy));
    assert!(rig.inputs().is_empty());
}

#[test]
fn a_program_that_hands_a_paste_on_is_known() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], asking());
    let origin = rig.view.page_origin();
    assert!(!rig.view.hands_on(&origin));
    rig.view.pane_mut().name = "slc-view-1".into();
    assert!(rig.view.hands_on(&origin), "one started after the page was opened counts");
}
