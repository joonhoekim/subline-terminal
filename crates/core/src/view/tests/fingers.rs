//! Fingers and a trackpad's two: holding to select, pinching, moving the page.

use super::*;

#[test]
fn a_held_finger_selects_the_word_and_letting_go_offers_it() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["hello world"], Modes::default());
    let (cw, ch) = (rig.view.shared.fonts.cell_width as f64 / 2.0, rig.view.shared.fonts.cell_height as f64 / 2.0);
    let layout = rig.view.cell_grid();
    let at = (layout.origin.0 as f64 / 2.0 + 7.5 * cw, layout.origin.1 as f64 / 2.0 + 0.5 * ch);
    rig.view.touch_down(1, at);
    let hold = rig.view.effects().into_iter().find_map(|e| if let Effect::Hold { id, hold, .. } = e { Some((id, hold)) } else { None });
    let (id, hold) = hold.expect("a hold asked for");
    rig.view.hold_elapsed(id, hold);
    rig.view.touch_up(1, 600);
    let effects = rig.view.effects();
    assert!(effects.iter().any(|e| matches!(e, Effect::Primary(t) if t == "world")), "{effects:?}");
    assert!(rig.view.pointer.menu.is_some(), "the menu comes up");
}

#[test]
fn a_hold_after_the_finger_moved_or_went_selects_nothing() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["hello world"], Modes::default());
    rig.view.touch_down(1, (40.0, 40.0));
    let Some(Effect::Hold { id, hold, .. }) = rig.view.effects().into_iter().find(|e| matches!(e, Effect::Hold { .. })) else { panic!() };
    rig.view.touch_motion(1, 10, (40.0, 120.0));
    rig.view.hold_elapsed(id, hold);
    assert!(rig.view.pane().selection.is_none());
    rig.view.touch_up(1, 20);
    rig.view.hold_elapsed(id, hold);
    assert!(rig.view.pane().selection.is_none());
}

#[test]
fn a_trackpad_magnifies_and_its_two_fingers_move_the_magnified_page_about() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["hello world"; 2], Modes::default());
    rig.view.magnify_begin((200.0, 100.0));
    rig.view.magnify(1.0);
    rig.view.magnify_end();
    assert!(rig.view.pane().magnified > 1.5, "{}", rig.view.pane().magnified);
    let pan = rig.view.pane().pan;
    rig.view.pan_begin((200.0, 100.0));
    rig.view.pan_by((-50.0, 0.0), 10);
    rig.view.pan_by((-50.0, -40.0), 20);
    assert!(rig.view.pane().pan.0 < pan.0 && rig.view.pane().pan.1 < pan.1, "left and up: {pan:?} to {:?}", rig.view.pane().pan);
    rig.view.pan_end(30);
    assert!(rig.view.moving(), "it slides on");
    assert!(rig.view.pane().selection.is_none() && rig.view.pointer.menu.is_none(), "no tap, no hold");
}

#[test]
fn a_trackpad_pinch_only_zooms_about_where_it_began() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["hello world"; 2], Modes::default());
    let (x, y) = (200.0, 100.0);
    rig.view.magnify_begin((x as f64, y as f64));
    rig.view.magnify(1.0);
    rig.view.magnify(0.25);
    let (zoom, pan) = (rig.view.pane().magnified, rig.view.pane().pan);
    assert!(zoom > 2.0, "{zoom}");
    assert!(pan.0 < 0.0 && (pan.0 * y - pan.1 * x).abs() < 0.01, "about the point it began at: {zoom} {pan:?}");
}

/// A window on a history of a hundred lines, and the point two fingers rest on.
fn pan_rig() -> (Rig, (f64, f64)) {
    let mut rig = Rig::new(Start::New(None));
    let mut screen = screen(&["line"; 10], Modes::default());
    screen.history = 100;
    rig.notice(Notice::Attached { name: "a".into() });
    rig.notice(Notice::Screen(screen));
    let origin = rig.view.cell_grid().origin;
    (rig, (origin.0 as f64 / 2.0 + 100.0, origin.1 as f64 / 2.0 + 60.0))
}

#[test]
fn a_trackpads_two_fingers_move_the_page_as_a_finger_on_the_screen_does() {
    let (mut rig, at) = pan_rig();
    rig.view.pan_begin(at);
    rig.view.pan_by((0.0, 30.0), 10);
    rig.view.pan_by((0.0, 30.0), 20);
    let panned = rig.view.pane().scroller.px;
    assert!(panned > 0.0, "down with the fingers, into the history");

    let (mut touched, _) = pan_rig();
    touched.view.touch_down(1, at);
    touched.view.touch_motion(1, 10, (at.0, at.1 + 30.0));
    touched.view.touch_motion(1, 20, (at.0, at.1 + 60.0));
    assert_eq!(touched.view.pane().scroller.px, panned, "as far as a finger that went the same way");

    rig.view.pan_by((0.0, 0.0), 500);
    rig.view.pan_end(30);
    assert!(rig.view.moving(), "lifted it slides on, a move of nothing having told it nothing");
    assert!(rig.view.touch.finger.is_none() && rig.view.pointer.menu.is_none() && rig.view.pane().selection.is_none(), "no tap, no hold");
}

#[test]
fn two_fingers_that_did_not_begin_or_began_while_two_zoom_move_nothing() {
    let (mut rig, at) = pan_rig();
    rig.view.pan_by((0.0, 30.0), 10);
    rig.view.pan_end(20);
    assert_eq!(rig.view.pane().scroller.px, 0.0, "not begun");
    assert!(!rig.view.moving());

    rig.view.magnify_begin(at);
    rig.view.pan_begin(at);
    rig.view.pan_by((0.0, 30.0), 30);
    assert!(rig.view.touch.pinch.is_some() && rig.view.touch.finger.is_none(), "the zoom goes on alone");
    rig.view.magnify_end();
    rig.view.pan_by((0.0, 30.0), 40);
    rig.view.pan_end(50);
    assert_eq!(rig.view.pane().scroller.px, 0.0, "nor once the zoom ended: a gesture does one thing");

    rig.view.pan_begin(at);
    rig.view.pan_by((0.0, 30.0), 60);
    let panned = rig.view.pane().scroller.px;
    assert!(panned > 0.0, "begun again they do");
    rig.view.magnify_begin(at);
    rig.view.pan_by((0.0, 30.0), 70);
    rig.view.pan_end(80);
    assert_eq!(rig.view.pane().scroller.px, panned, "and a zoom that begins ends them");
    assert!(rig.view.touch.pinch.is_some(), "the lift of the two is not the zoom's end");
}
