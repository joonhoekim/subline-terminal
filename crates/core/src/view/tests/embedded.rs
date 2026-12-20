//! The host's first grid, focused session and guard against replacing a view in use.

use super::*;

fn embedded(config: config::Config) -> Rig {
    let mut rig = Rig::not_scaled(Start::Attach("s".into()), config, Abilities::default());
    rig.view.embed();
    rig
}

fn listed() -> Rig {
    let mut rig = embedded(config::Config::default());
    rig.attached(&["hello world"], Modes::default());
    rig.window(Notice::Sessions(vec![proto::SessionInfo { id: SessionId(17), ..info("s") }]));
    rig
}

#[test]
fn the_host_owns_the_window_controls_even_after_reloading_settings() {
    let mut rig = embedded(config::Config { topbar: true, decorations: config::Decorations::Client, ..Default::default() });
    assert!(rig.requests().is_empty(), "embedding alone does not start the attachment");
    rig.view.set_size((1000, 600));
    let region = rig.view.area();
    assert_eq!(region.tuple(), (0.0, 0.0, 1000.0, 600.0));
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Topbar(false))));
    std::fs::write(config::path(), "[ui]\nstyle = 'instrument'\n[window]\ntopbar = true\ndecorations = 'client'\n").unwrap();
    rig.view.reload();
    assert_eq!(rig.view.shared.config.style, config::Style::Instrument);
    assert_eq!(rig.view.area(), region, "no space reserved for the topbar or meter");
    assert!(rig.view.topbar().is_none());
}

#[test]
fn the_configured_key_opens_and_collapses_the_embedded_sidebar() {
    let mut config = config::Config { sidebar: true, ..Default::default() };
    config.keys.set(bindings::Action::Sidebar, vec![bindings::Combo::parse("F12").unwrap()]);
    let mut rig = embedded(config);
    rig.attached(&["$ "], Modes::default());
    assert!(!rig.view.sidebar.expanded);
    press_key(&mut rig, Keysym::F12);
    assert!(rig.view.sidebar.expanded);
    press_key(&mut rig, Keysym::F12);
    assert!(!rig.view.sidebar.expanded);
}

#[test]
fn replacement_waits_for_a_listed_attachment_and_its_screen() {
    let mut rig = embedded(config::Config::default());
    rig.view.set_size((800, 400));
    assert!(rig.view.embedded_busy());
    rig.notice(Notice::Attached { name: "s".into() });
    assert_eq!(rig.view.embedded_session(), None);
    rig.window(Notice::Sessions(vec![proto::SessionInfo { id: SessionId(17), ..info("s") }]));
    assert_eq!(rig.view.embedded_session(), Some((SessionId(17), "s".into())));
    assert!(rig.view.embedded_busy());
    rig.notice(Notice::Screen(screen(&["$ "], Modes::default())));
    assert!(!rig.view.embedded_busy());
    rig.notice(Notice::Exited(Exit { code: Some(0) }));
    assert_eq!(rig.view.embedded_session(), None, "an old list is not proof of a live session");
    assert!(rig.view.embedded_busy());
}

#[test]
fn pane_focus_changes_the_session_reported_without_making_the_layout_replaceable() {
    let mut rig = listed();
    let other = rig.beside("t", &["$ "]);
    rig.window(Notice::Sessions(vec![proto::SessionInfo { id: SessionId(17), ..info("s") }, proto::SessionInfo { id: SessionId(38), ..info("t") }]));
    assert!(rig.view.embedded_busy());
    rig.view.focus_pane(other);
    assert_eq!(rig.view.embedded_session(), Some((SessionId(38), "t".into())));
    assert!(rig.view.embedded_busy());
}

#[test]
fn replacement_waits_for_both_the_scroll_request_and_the_displayed_viewport() {
    let mut rig = listed();
    let live = Screen { history: 20, ..screen(&["last line"], Modes::default()) };
    rig.notice(Notice::Screen(live.clone()));
    let focus = rig.view.panes.focus;
    rig.view.scroll(focus, -2.0, (40.0, 40.0));
    assert!(rig.view.embedded_busy(), "scroll requested, live screen still displayed");
    rig.notice(Notice::Screen(Screen { offset: 2, ..live.clone() }));
    rig.view.go_to_bottom(focus);
    assert!(rig.view.embedded_busy(), "live screen requested but not yet displayed");
    rig.notice(Notice::Screen(live));
    assert!(!rig.view.embedded_busy());
}

#[test]
fn replacement_waits_for_composition() {
    let mut rig = listed();
    rig.view.input_method("한".into(), None);
    assert!(rig.view.embedded_busy());
    rig.view.input_method_gone();
    assert!(!rig.view.embedded_busy());
}

#[test]
fn replacement_waits_for_both_stages_of_a_paste() {
    let mut rig = listed();
    rig.view.paste_clipboard();
    assert!(rig.view.embedded_busy());
    rig.view.paste("one\ntwo".into());
    assert!(rig.view.embedded_busy());
    press_key(&mut rig, Keysym::Escape);
    assert!(!rig.view.embedded_busy());
}

#[test]
fn replacement_waits_for_a_drag_and_the_selection_it_leaves() {
    let mut rig = listed();
    let grid = rig.view.cell_grid();
    let at = (f64::from(grid.origin.0 + grid.cell.0 / 2.0), f64::from(grid.origin.1 + grid.cell.1 / 2.0));
    let end = (at.0 + f64::from(grid.cell.0) * 3.0, at.1);
    left_press(&mut rig, at);
    assert!(rig.view.embedded_busy());
    rig.pointer(end, Pointer::Motion);
    left_release(&mut rig, end);
    assert!(rig.view.embedded_busy());
    rig.key(&key('a'));
    assert!(!rig.view.embedded_busy());
}

#[test]
fn replacement_leaves_settings_edits_in_place() {
    let mut rig = listed();
    rig.view.open_settings();
    assert!(rig.view.embedded_busy());
}
