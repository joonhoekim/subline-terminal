//! Long lines shown whole: how far along them the view is as a line is typed, as output comes
//! and as it is moved by hand.

use super::*;

/// A screen of two lines 300 cells long, the cursor at `col` of line `row`.
fn long(row: u16, col: u16) -> Screen {
    let mut long = screen(&["", ""], Modes::default());
    long.cols = 300;
    long.cells = (0..600).map(|_| proto::Cell { c: 'x', ..Canvas::<()>::blank() }).collect();
    long.cursor = Cursor { col, row, ..long.cursor };
    long
}

/// A window that shows long lines whole, the cursor at the start of the first.
fn unwrapped() -> Rig {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["", ""], Modes::default());
    rig.view.pane_mut().unwrap = true;
    rig.notice(Notice::Screen(long(0, 2)));
    rig
}

fn types(rig: &mut Rig, sym: Keysym, text: &str) {
    rig.key(&Key { keysym: sym, utf8: Some(text.into()) });
}

/// Whether column `col` is in sight.
fn in_sight(rig: &Rig, col: u16) -> bool {
    let (cw, width) = (rig.view.shared.fonts.cell_width as f64, rig.view.place().text.w as f64);
    let left = rig.view.pane().hscroll.px;
    let x = col as f64 * cw;
    left <= x && x + cw <= left + width
}

#[test]
fn the_view_follows_the_line_typed_through_each_screen_its_echo_comes_in() {
    let mut rig = unwrapped();
    types(&mut rig, Keysym::b, "b");
    for col in [3, 150, 250] {
        rig.notice(Notice::Screen(long(0, col)));
        assert!(in_sight(&rig, col), "the cursor at {col}, the view at {}", rig.view.pane().hscroll.px);
    }
}

#[test]
fn after_enter_the_view_goes_to_the_next_line_and_does_not_follow_the_output() {
    let mut rig = unwrapped();
    types(&mut rig, Keysym::b, "b");
    types(&mut rig, Keysym::Return, "\r");
    rig.notice(Notice::Screen(long(0, 250)));
    assert!(in_sight(&rig, 250), "the line typed, its echo come after Enter");
    rig.notice(Notice::Screen(long(1, 0)));
    assert!(in_sight(&rig, 0), "the line under it");
    rig.notice(Notice::Screen(long(1, 250)));
    assert!(in_sight(&rig, 0), "output on that line");
}

#[test]
fn a_view_moved_along_by_hand_stays_there_until_something_is_typed() {
    let mut rig = unwrapped();
    types(&mut rig, Keysym::b, "b");
    rig.notice(Notice::Screen(long(0, 250)));
    rig.pointer((300.0, 200.0), Pointer::Axis { horizontal: -100_000.0, vertical: 0.0, discrete: 0 });
    assert_eq!(rig.view.pane().hscroll.px, 0.0);
    rig.notice(Notice::Screen(long(0, 250)));
    assert_eq!(rig.view.pane().hscroll.px, 0.0, "a screen that comes after");
    types(&mut rig, Keysym::b, "b");
    rig.notice(Notice::Screen(long(0, 251)));
    assert!(in_sight(&rig, 251));
}
