//! The settings and the help over the window.

use super::*;

#[test]
fn reloading_the_terminal_font_keeps_the_title_typeface() {
    let mut rig = Rig::sided(Start::New(None));
    let family = rig.view.shared.fonts.family.clone();
    let settings = format!("[ui]\nfont = {family:?}\n");
    std::fs::write(config::path(), &settings).unwrap();
    rig.view.reload();
    assert!(rig.view.shared.fonts.has_ui());
    std::fs::write(config::path(), format!("font = {family:?}\n{settings}")).unwrap();
    rig.view.reload();
    assert_eq!(rig.view.shared.config.font, Some(family));
    assert!(rig.view.shared.fonts.has_ui());
}

#[test]
fn the_settings_cover_the_window_and_their_sessions_tab_gives_the_list_the_keys() {
    let mut rig = beside_sidebar(&[]);
    rig.hold(ctrl_shift());
    rig.key(&key(','));
    assert!(rig.view.page.as_ref().is_some_and(|p| p.tab == picker::Tab::Settings));
    rig.hold(Modifiers { ctrl: true, ..Modifiers::default() });
    press_key(&mut rig, Keysym::Tab);
    assert!(rig.view.page.is_none() && rig.view.sidebar.focused);
}

#[test]
fn the_help_covers_the_window_from_its_key_and_the_sidebars_button_and_the_wheel_turns_it() {
    let mut rig = beside_sidebar(&[]);
    let shown = |rig: &Rig| rig.view.page.as_ref().map(|p| p.tab);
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
    let offset = rig.view.pane().history.offset();
    rig.pointer((300.0, 200.0), Pointer::Axis { horizontal: 0.0, vertical: 0.0, discrete: 1 });
    assert_eq!(rig.view.pane().history.offset(), offset, "the session under it stays");
    assert_ne!(rows(&rig), before, "turned");
    press_key(&mut rig, Keysym::Escape);
    assert!(rig.view.page.is_none() && !rig.view.sidebar.focused);

    rig.view.side_choose(picker::Choice::Help);
    assert_eq!(shown(&rig), Some(picker::Tab::Help), "the sidebar's button");
    rig.view.act(bindings::Action::OpenConfig);
    assert_eq!(shown(&rig), Some(picker::Tab::Settings), "asked from a menu, the settings take its place");
    rig.view.page = None;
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
    let screen = rig.view.page.as_ref().unwrap().screen(grid.cols, grid.rows);
    let top = &screen.text()[0];
    let col = top.find(lang::t().tab_sessions.trim()).map(|b| tui::width(&top[..b])).unwrap();
    let l = rig.view.cell_grid();
    let at = ((l.origin.0 + (col as f32 + 1.5) * l.cell.0) as f64 / 2.0, (l.origin.1 + 0.5 * l.cell.1) as f64 / 2.0);
    rig.pointer(at, Pointer::Motion);
    assert_eq!(rig.view.pointer.hover, Some(Target::Picker(picker::Hit::Tab(picker::Tab::Sessions))));
    rig.frame();
    let screen = rig.view.page.as_ref().unwrap().screen(grid.cols, grid.rows);
    assert_eq!(screen.cells[col + 1].bg, tui::SURFACE);
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    assert!(rig.view.page.is_none(), "the press did what the light showed");
}

/// The settings open on choosing `colors.cursor` beside the list: the surface point of the
/// middle of a column of the lightness bar, and its first and last columns.
fn lightness_bar() -> (Rig, impl Fn(usize) -> (f64, f64), usize, usize) {
    let mut rig = beside_sidebar(&[]);
    rig.view.open_settings();
    for c in "colors.cursor".chars() {
        rig.key(&key(c));
    }
    press_key(&mut rig, Keysym::Return);
    let grid = rig.view.full_grid();
    // Drawn once and looked through: hit_at draws the whole page for each cell.
    let drawn = rig.view.page.as_ref().unwrap().draw(grid.cols, grid.rows);
    let is_bar = |r: usize, c: usize| matches!(drawn.at(r, c), Some(picker::Hit::Settings(crate::settings::Hit::Bar(0, ..))));
    let bar = |r: usize| (0..grid.cols as usize).filter(|&c| is_bar(r, c)).collect::<Vec<_>>();
    let (row, cells) = (0..grid.rows as usize).map(|r| (r, bar(r))).find(|(_, cells)| !cells.is_empty()).expect("the bars drawn");
    let (first, last) = (cells[0], cells[cells.len() - 1]);
    let l = rig.view.cell_grid();
    let at = move |col: usize| ((l.origin.0 + (col as f32 + 0.5) * l.cell.0) as f64 / 2.0, (l.origin.1 + (row as f32 + 0.5) * l.cell.1) as f64 / 2.0);
    (rig, at, first, last)
}

#[test]
fn a_bar_of_the_colour_chosen_in_the_settings_follows_the_pointer_dragged_along_it() {
    let (mut rig, at, first, last) = lightness_bar();
    let before = rig.view.shared.palette.cursor;
    rig.pointer(at(first), Pointer::Press(Some(mouse::Button::Left)));
    assert_eq!(rig.view.shared.palette.cursor, [0.0; 3], "pressed at the left end: no lightness");
    rig.pointer(at(last + 5), Pointer::Motion);
    assert_eq!(rig.view.shared.palette.cursor, [1.0; 3], "dragged past the right end: kept at it, white");
    rig.pointer(at(last), Pointer::Release(Some(mouse::Button::Left)));
    rig.pointer(at(first), Pointer::Motion);
    assert_eq!(rig.view.shared.palette.cursor, [1.0; 3], "let go, it stays");
    press_key(&mut rig, Keysym::Escape);
    assert_eq!(rig.view.shared.palette.cursor, before, "Esc: the colour before");
}

#[test]
fn a_bar_of_the_colour_chosen_in_the_settings_follows_a_finger_dragged_along_it() {
    let (mut rig, at, first, last) = lightness_bar();
    rig.view.touch_down(1, at(first));
    assert_eq!(rig.view.shared.palette.cursor, [0.0; 3], "touched at the left end: no lightness");
    let (x, y) = at(last + 5);
    rig.view.touch_motion(1, 10, (x, y + 40.0));
    assert_eq!(rig.view.shared.palette.cursor, [1.0; 3], "dragged past the right end: kept at it, white");
    rig.view.touch_up(1, 20);
    assert!(rig.view.pointer.grab.is_none(), "let go");
    rig.view.touch_down(1, at(last));
    rig.view.touch_cancel();
    assert!(rig.view.pointer.grab.is_none(), "taken by the compositor: let go");
    assert_eq!(rig.view.shared.palette.cursor, [1.0; 3]);
}

#[test]
fn changing_style_shows_the_choice_without_leaving_settings() {
    let mut rig = beside_sidebar(&["review"]);
    rig.view.set_size((1540, 800));
    rig.view.set_scale(1.25);
    rig.view.open_settings();
    rig.view.input_method(String::new(), Some("ui.style".into()));
    for &style in config::Style::ALL.iter().cycle().skip(1).take(config::Style::ALL.len()) {
        press_key(&mut rig, Keysym::Right);
        assert_eq!(rig.view.shared.config.style, style);
        assert_eq!(rig.view.page.as_ref().unwrap().style, style);
        let area = rig.view.settings_preview().unwrap();
        let grid = rig.view.page_grid();
        assert!(grid.cols < rig.view.full_grid().cols);
        assert!(rig.view.labels(&rig.view.arrangement()).iter().any(|l| l.rect.x == area.x && l.text.ends_with(style.name())));
        let at = middle(&rig, area);
        assert_eq!(rig.view.side_point(at), None);
        rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
        assert!(rig.view.page.is_some());
        assert_eq!(rig.view.pane().name, "s");
        rig.frame();
    }
}

#[test]
fn the_settings_keep_the_whole_width_when_the_preview_would_cover_the_description() {
    let mut rig = beside_sidebar(&[]);
    rig.view.set_size((490, 480));
    rig.view.open_settings();
    assert!(rig.view.settings_preview().is_none());
    assert_eq!(rig.view.page_grid(), rig.view.full_grid());
}

#[test]
fn editions_change_type_style_and_colours_together_while_settings_stay_open() {
    let mut rig = beside_sidebar(&["review"]);
    rig.view.set_size((1560, 880));
    rig.view.open_settings();
    rig.view.input_method(String::new(), Some("ui.edition".into()));
    for &edition in crate::edition::Edition::ALL.iter().cycle().skip(1).take(crate::edition::Edition::ALL.len()) {
        press_key(&mut rig, Keysym::Right);
        let expected = edition.defaults();
        assert_eq!(rig.view.shared.config.edition, edition);
        assert_eq!(rig.view.shared.config.font, expected.font);
        assert_eq!(rig.view.font_size, expected.size);
        assert_eq!(rig.view.shared.config.theme_in_use(), expected.color_theme);
        assert_eq!(rig.view.page.as_ref().unwrap().style, expected.style);
        assert!(rig.view.settings_preview().is_some());
        rig.frame();
    }
}

#[test]
fn the_palette_applies_an_edition_by_name() {
    let mut rig = beside_sidebar(&[]);
    rig.view.open_palette();
    rig.view.input_method(String::new(), Some("workstation-day".into()));
    press_key(&mut rig, Keysym::Return);
    assert!(rig.view.palette.is_none());
    rig.view.reload();
    assert_eq!(rig.view.shared.config.edition, crate::edition::Edition::WorkstationDay);
}

#[test]
fn the_edition_list_changes_only_the_preview_until_enter() {
    let mut rig = beside_sidebar(&["proof"]);
    rig.view.set_size((1520, 860));
    rig.view.open_settings();
    rig.view.input_method(String::new(), Some("ui.edition".into()));
    let original = rig.view.grid_of(rig.view.panes.focus);
    let original_file = std::fs::read(config::path()).ok();
    press_key(&mut rig, Keysym::Return);
    let area = rig.view.settings_preview().unwrap();
    for edition in &crate::edition::Edition::ALL[1..] {
        press_key(&mut rig, Keysym::Down);
        let c = rig.view.page.as_ref().unwrap().edition_preview().unwrap();
        assert_eq!(c.edition, *edition);
        assert_eq!(rig.view.settings_preview().unwrap().tuple(), area.tuple());
        assert_eq!(rig.view.shared.config.edition, crate::edition::Edition::Custom);
        assert_eq!(rig.view.grid_of(rig.view.panes.focus), original);
        assert_eq!(std::fs::read(config::path()).ok(), original_file);
        assert!(rig.view.labels(&rig.view.arrangement()).iter().any(|l| l.text.ends_with(edition.name()) && l.bg == Ui::new(c, &c.palette, 1.0).surface));
        rig.frame();
    }
    press_key(&mut rig, Keysym::Escape);
    assert!(rig.view.page.as_ref().unwrap().edition_preview().is_none());
    assert_eq!(std::fs::read(config::path()).ok(), original_file);
    press_key(&mut rig, Keysym::Return);
    press_key(&mut rig, Keysym::Down);
    press_key(&mut rig, Keysym::Return);
    assert_eq!(rig.view.shared.config.edition, crate::edition::Edition::Classic);
}

#[test]
fn edition_cards_fit_beside_a_preview_without_the_settings_description_column() {
    let mut rig = beside_sidebar(&["review"]);
    rig.view.set_scale(1.0);
    let width = |v: &View, cols: f32| (v.ui().px(256.0) + 2.0 * v.pad() + cols * v.shared.fonts.cell_width).ceil() as u32;
    rig.view.set_size((width(&rig.view, 64.0), 640));
    rig.view.open_settings();
    rig.view.input_method(String::new(), Some("ui.edition".into()));
    press_key(&mut rig, Keysym::Return);
    let area = rig.view.settings_preview().unwrap();
    assert_eq!(rig.view.page_grid().cols, 64);
    rig.view.input_method(String::new(), Some("zzzzz".into()));
    assert_eq!(rig.view.settings_preview().unwrap().tuple(), area.tuple());
    rig.view.set_size((width(&rig.view, 48.0), 640));
    assert!(rig.view.settings_preview().is_none());
}

#[test]
fn compact_tabs_keep_help_reachable_in_every_style() {
    let mut rig = beside_sidebar(&[]);
    rig.view.open_settings();
    let page = rig.view.page.as_mut().unwrap();
    for &style in config::Style::ALL {
        page.style = style;
        let canvas = page.draw(32, 14);
        for tab in [picker::Tab::Sessions, picker::Tab::Settings, picker::Tab::Help] {
            assert!((0..32).any(|col| canvas.at(0, col) == Some(picker::Hit::Tab(tab))), "{style:?} {tab:?}");
        }
    }
}

#[test]
fn the_settings_preview_keeps_moving_without_a_working_session() {
    let mut rig = beside_sidebar(&[]);
    rig.view.set_size((1280, 820));
    rig.view.open_settings();
    rig.view.input_method(String::new(), Some("ui.activity_style".into()));
    let timer = |view: &mut View| {
        view.effects().into_iter().find_map(|e| match e {
            Effect::Hold { id: ACTIVITY, hold, after } => {
                assert!(!after.is_zero() && after <= proto::activity::Motion::until_next(Duration::ZERO));
                Some(hold)
            }
            _ => None,
        })
    };
    rig.frame();
    let hold = timer(&mut rig.view).expect("the animation has a deadline");
    rig.frame();
    assert_eq!(timer(&mut rig.view), None, "the earlier timer is still pending");
    let next = [Duration::ZERO, TICK].map(proto::activity::Motion::at).into_iter().find(|m| rig.view.page.as_ref().unwrap().work_changed(*m)).unwrap();
    rig.view.refresh_activity(hold, next);
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Redraw)));
    rig.frame();
    let hold = timer(&mut rig.view).expect("the next frame schedules its own timer");
    rig.view.shared.config.ui_motion = false;
    rig.frame();
    assert_eq!(timer(&mut rig.view), None);
    rig.view.hold_elapsed(ACTIVITY, hold);
    assert!(rig.view.effects().is_empty(), "a pending timer does nothing after disabling motion");
    rig.view.shared.config.ui_motion = true;
    rig.view.open_help();
    rig.frame();
    assert_eq!(timer(&mut rig.view), None, "the preview is hidden");
}
