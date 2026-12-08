//! The settings and the help over the window.

use super::*;

#[test]
fn the_settings_cover_the_window_and_their_sessions_tab_gives_the_list_the_keys() {
    let mut rig = beside_sidebar(&[]);
    rig.hold(ctrl_shift());
    rig.key(&key(','));
    assert!(rig.view.picker.as_ref().is_some_and(|p| p.tab == picker::Tab::Settings));
    rig.hold(Modifiers { ctrl: true, ..Modifiers::default() });
    press_key(&mut rig, Keysym::Tab);
    assert!(rig.view.picker.is_none() && rig.view.sidebar.focused);
}

#[test]
fn the_help_covers_the_window_from_its_key_and_the_sidebars_button_and_the_wheel_turns_it() {
    let mut rig = beside_sidebar(&[]);
    let shown = |rig: &Rig| rig.view.picker.as_ref().map(|p| p.tab);
    rig.hold(ctrl_shift());
    rig.key(&key('?'));
    assert_eq!(shown(&rig), Some(picker::Tab::Help));
    rig.key(&key(','));
    assert_eq!(shown(&rig), Some(picker::Tab::Settings), "the settings asked for take its place");
    rig.key(&key('?'));
    assert_eq!(shown(&rig), Some(picker::Tab::Help));
    rig.hold(Modifiers::default());
    let rows = |rig: &Rig| rig.view.probe_state().picker.unwrap();
    let before = rows(&rig);
    let offset = rig.view.pane().offset;
    rig.pointer((300.0, 200.0), Pointer::Axis { horizontal: 0.0, vertical: 0.0, discrete: 1 });
    assert_eq!(rig.view.pane().offset, offset, "the session under it stays");
    assert_ne!(rows(&rig), before, "turned");
    press_key(&mut rig, Keysym::Escape);
    assert!(rig.view.picker.is_none() && !rig.view.sidebar.focused);

    rig.view.side_choose(picker::Choice::Help);
    assert_eq!(shown(&rig), Some(picker::Tab::Help), "the sidebar's button");
    rig.view.act(bindings::Action::OpenConfig);
    assert_eq!(shown(&rig), Some(picker::Tab::Settings), "asked from a menu, the settings take its place");
    rig.view.picker = None;
    rig.view.act(bindings::Action::Help);
    assert_eq!(shown(&rig), Some(picker::Tab::Help));
}

#[test]
fn the_pointer_over_the_sessions_tab_of_the_full_list_lifts_it() {
    let mut rig = beside_sidebar(&[]);
    rig.hold(ctrl_shift());
    rig.key(&key(','));
    rig.hold(Modifiers::default());
    let grid = rig.view.full_grid();
    let screen = rig.view.picker.as_ref().unwrap().screen(grid.cols, grid.rows);
    let top = &screen.text()[0];
    let col = top.find(lang::t().tab_sessions.trim()).map(|b| tui::width(&top[..b])).unwrap();
    let l = rig.view.cell_grid();
    let at = ((l.origin.0 + (col as f32 + 1.5) * l.cell.0) as f64 / 2.0, (l.origin.1 + 0.5 * l.cell.1) as f64 / 2.0);
    rig.pointer(at, Pointer::Motion);
    assert_eq!(rig.view.pointer.hover, Some(Target::Picker(picker::Hit::Tab(picker::Tab::Sessions))));
    rig.frame();
    let screen = rig.view.picker.as_ref().unwrap().screen(grid.cols, grid.rows);
    assert_eq!(screen.cells[col + 1].bg, tui::SURFACE);
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    assert!(rig.view.picker.is_none(), "the press did what the light showed");
}
