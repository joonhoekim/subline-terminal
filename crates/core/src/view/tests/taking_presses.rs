//! What takes a press: each thing that takes it over a split window, by the pointer and by a
//! finger's tap alike.

use super::*;

/// What presses: the pointer's left button, or a finger that taps.
#[derive(Clone, Copy, Debug)]
enum With {
    Pointer,
    Finger,
}

const BOTH: [With; 2] = [With::Pointer, With::Finger];

/// A press and its release at a surface point.
fn press(rig: &mut Rig, with: With, at: (f64, f64)) {
    match with {
        With::Pointer => {
            left_press(rig, at);
            left_release(rig, at);
        }
        With::Finger => {
            rig.view.touch_down(1, at);
            rig.view.touch_up(1, 10);
        }
    }
}

/// Two panes side by side, the first with the keys, both programs wanting the mouse: the
/// first, the other, and a surface point on the other's screen, high and to its right.
fn split() -> (Rig, PaneId, PaneId, (f64, f64)) {
    let mut rig = panes_rig(false);
    let first = rig.view.panes.focus;
    let other = rig.beside("t", &["$ "]);
    let mouse = || Notice::Screen(screen(&["$ "], Modes { mouse: true, sgr_mouse: true, ..Modes::default() }));
    rig.notice(mouse());
    let conn = rig.view.panes.all[&other].conn.id();
    rig.view.notice(conn, mouse());
    rig.drain();
    let body = tile_of(&rig, other).body;
    let s = rig.view.shared.scale;
    let at = ((body.x + 0.9 * body.w) as f64 / s, (body.y + 0.05 * body.h) as f64 / s);
    (rig, first, other, at)
}

/// Neither program heard a press, and the first pane keeps the keys.
fn nothing_to_the_panes(rig: &mut Rig, first: PaneId, with: With) {
    assert_eq!(rig.view.panes.focus, first, "{with:?}: the keys stay");
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new(), "{with:?}: no program hears it");
}

#[test]
fn with_the_palette_up_a_press_on_another_pane_puts_it_away_and_gives_that_pane_nothing() {
    for with in BOTH {
        let (mut rig, first, _, at) = split();
        rig.view.open_palette();
        assert_eq!(rig.view.target_at(at), None, "not on a row of it");
        press(&mut rig, with, at);
        assert!(rig.view.palette.is_none(), "{with:?}: put away");
        nothing_to_the_panes(&mut rig, first, with);
    }
}

#[test]
fn with_the_history_up_a_press_on_another_pane_puts_it_away_and_gives_that_pane_nothing() {
    for with in BOTH {
        let (mut rig, first, _, at) = split();
        rig.view.open_history();
        rig.drain();
        press(&mut rig, with, at);
        assert!(rig.view.pane().command_history.is_none(), "{with:?}: put away");
        nothing_to_the_panes(&mut rig, first, with);
    }
}

#[test]
fn with_the_menu_up_a_press_on_another_pane_puts_it_away_and_gives_that_pane_nothing() {
    for with in BOTH {
        let (mut rig, first, _, at) = split();
        let body = tile_of(&rig, first).body;
        rig.view.show_menu(middle(&rig, body), None);
        press(&mut rig, with, at);
        assert!(rig.view.pointer.menu.is_none(), "{with:?}: put away");
        nothing_to_the_panes(&mut rig, first, with);
    }
}

#[test]
fn with_a_page_up_a_press_where_another_pane_is_goes_to_the_page() {
    for with in BOTH {
        let (mut rig, first, _, at) = split();
        rig.view.open_settings();
        press(&mut rig, with, at);
        assert!(rig.view.page.is_some(), "{with:?}: the page stays");
        nothing_to_the_panes(&mut rig, first, with);
    }
}

#[test]
fn while_the_list_has_the_keys_a_press_on_another_pane_only_gives_them_back() {
    for with in BOTH {
        let (mut rig, first, _, at) = split();
        rig.view.side_focus();
        rig.drain();
        press(&mut rig, with, at);
        assert!(!rig.view.sidebar.focused, "{with:?}: given back");
        nothing_to_the_panes(&mut rig, first, with);
    }
}

#[test]
fn a_press_on_another_panes_badge_gives_it_the_keys_at_its_bottom() {
    for with in BOTH {
        let (mut rig, _, other, _) = split();
        rig.view.panes.all.get_mut(&other).unwrap().unseen = true;
        let a = rig.view.arrangement();
        let badge = rig.view.badge(&a, other).expect("the badge shows");
        let on = middle(&rig, badge.rect);
        press(&mut rig, with, on);
        assert_eq!(rig.view.panes.focus, other, "{with:?}: the keys to it");
        assert!(!rig.view.panes.all[&other].unseen, "{with:?}: at its bottom, nothing unseen");
        assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new(), "{with:?}: its program hears nothing");
    }
}

#[test]
fn a_press_on_another_pane_gives_it_the_keys_by_the_pointer_and_a_finger_alike() {
    for with in BOTH {
        let (mut rig, _, other, at) = split();
        press(&mut rig, with, at);
        assert_eq!(rig.view.panes.focus, other, "{with:?}");
        assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new(), "{with:?}: its program hears nothing");
        press(&mut rig, with, at);
        assert!(rig.requests_on(2).iter().any(|r| matches!(r, Request::Input(_))), "{with:?}: the next press is its program's");
    }
}

#[test]
fn a_press_on_another_panes_header_gives_it_the_keys_by_the_pointer_and_a_finger_alike() {
    for with in BOTH {
        let (mut rig, _, other, _) = split();
        let at = on_header(&rig, other, 0.3);
        press(&mut rig, with, at);
        assert_eq!(rig.view.panes.focus, other, "{with:?}");
        assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new(), "{with:?}: its program hears nothing");
    }
}

#[test]
fn while_the_list_has_the_keys_a_press_on_a_badge_only_gives_them_back() {
    for with in BOTH {
        let (mut rig, first, other, _) = split();
        rig.view.panes.all.get_mut(&other).unwrap().unseen = true;
        rig.view.side_focus();
        rig.drain();
        let a = rig.view.arrangement();
        let on = middle(&rig, rig.view.badge(&a, other).expect("the badge shows").rect);
        press(&mut rig, with, on);
        assert!(!rig.view.sidebar.focused, "{with:?}: given back");
        assert!(rig.view.panes.all[&other].unseen, "{with:?}: the badge not taken");
        nothing_to_the_panes(&mut rig, first, with);
    }
}

#[test]
fn a_press_on_another_pane_keeps_the_selection_of_the_one_that_had_the_keys() {
    for with in BOTH {
        let (mut rig, first, other, at) = split();
        let cell: selection::Point = (0, 0);
        rig.view.panes.all.get_mut(&first).unwrap().selection = Some(selection::Selection::new(cell, selection::Unit::Word));
        press(&mut rig, with, at);
        assert_eq!(rig.view.panes.focus, other, "{with:?}");
        assert!(rig.view.panes.all[&first].selection.is_some(), "{with:?}: kept");
    }
}

#[test]
fn two_taps_on_the_list_leave_a_magnified_pane_magnified() {
    let (mut rig, at) = three_beside();
    rig.view.pane_mut().magnified = 2.0;
    for _ in 0..2 {
        let on = at(&rig, "s");
        press(&mut rig, With::Finger, on);
    }
    assert_eq!(rig.view.pane().magnified, 2.0);
}
