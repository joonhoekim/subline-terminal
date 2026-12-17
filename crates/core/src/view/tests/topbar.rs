//! The topbar: its words, its buttons and their tooltips.

use super::*;

#[test]
fn a_folder_too_long_for_the_topbar_keeps_its_end() {
    let mut rig = Rig::with(Start::New(None), config::Config { sidebar: false, ..Default::default() });
    rig.attached(&["$ "], Modes::default());
    let cwd = "/srv/projects/a/very/long/way/down/to/subline-terminal";
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, cwd: Some(cwd.into()), ..info("s") }]));
    let rest = |rig: &Rig| rig.view.topbar().unwrap().words[2].text.clone();
    assert_eq!(rest(&rig), format!(" · {cwd}"), "room for it all");
    rig.view.set_size((370, 400));
    let cut = rest(&rig);
    assert!(cut.starts_with(" · …") && cut.ends_with("line-terminal"), "{cut:?}");
}

#[test]
fn a_topbar_that_is_the_windows_title_bar_leaves_its_left_to_the_windows_buttons_and_moves_the_window() {
    let mut rig = Rig::with(Start::New(None), config::Config { sidebar: false, ..Default::default() });
    rig.attached(&["$ "], Modes::default());
    let moved = |rig: &mut Rig| rig.view.effects().iter().any(|e| matches!(e, Effect::MoveWindow));
    let bar = rig.view.topbar().unwrap();
    let empty = (bar.words[0].rect.w as f64 / rig.view.shared.scale * 0.7, 4.0);
    let (button, name) = (bar.buttons[0].1.rect, bar.words[1].rect);
    left_press(&mut rig, empty);
    left_release(&mut rig, empty);
    assert!(!moved(&mut rig), "the window has a title bar of its own");

    rig.view.set_title_lead(Some(78.0));
    let lead = 78.0 * rig.view.shared.scale as f32;
    let bar = rig.view.topbar().unwrap();
    assert_eq!(bar.buttons[0].1.rect.x, button.x + lead, "the list's button after the window's");
    assert_eq!(bar.words[1].rect.x, name.x + lead, "and the name after it");
    let first_right = bar.buttons[1..].iter().map(|(_, l)| l.rect.x).fold(f32::MAX, f32::min);
    assert!(bar.words[2].rect.x + bar.words[2].rect.w <= first_right, "the words end before the buttons on the right");
    left_press(&mut rig, empty);
    assert!(moved(&mut rig));
    left_release(&mut rig, empty);
    let on_button = middle(&rig, bar.buttons[0].1.rect);
    left_press(&mut rig, on_button);
    assert!(!moved(&mut rig), "a button is a button");
    left_release(&mut rig, on_button);

    rig.view.set_title_lead(None);
    assert_eq!(rig.view.topbar().unwrap().buttons[0].1.rect.x, button.x);
}

/// A window with the topbar and no sidebar over a shell.
fn bar_rig() -> Rig {
    let mut rig = Rig::with(Start::New(None), config::Config { sidebar: false, ..Default::default() });
    rig.attached(&["$ "], Modes::default());
    rig
}

fn button(rig: &Rig, which: TopButton) -> Label {
    rig.view.topbar().unwrap().buttons.into_iter().find(|(w, _)| *w == which).unwrap().1
}

#[test]
fn the_pointer_over_a_topbar_button_lights_it_and_asks_for_a_frame_and_a_rest() {
    let mut rig = bar_rig();
    let find = button(&rig, TopButton::Find).rect;
    let plain = rig.view.topbar().unwrap().buttons[0].1.bg;
    rig.pointer(middle(&rig, find), Pointer::Motion);
    assert_eq!(rig.view.pointer.hover, Some(Target::Top(TopButton::Find)));
    assert_ne!(button(&rig, TopButton::Find).bg, plain, "lighter");
    let effects = rig.view.effects();
    assert!(effects.iter().any(|e| matches!(e, Effect::Redraw)));
    let Some(&Effect::Hold { after, .. }) = effects.iter().find(|e| matches!(e, Effect::Hold { .. })) else { panic!("{effects:?}") };
    assert_eq!(after, TIP_AFTER);
}

#[test]
fn the_pointer_moving_over_the_same_button_draws_nothing_again_and_shows_no_tip_yet() {
    let mut rig = bar_rig();
    let find = button(&rig, TopButton::Find).rect;
    rig.pointer(middle(&rig, find), Pointer::Motion);
    rig.view.effects();
    let (x, y) = middle(&rig, find);
    rig.pointer((x + 1.0, y + 1.0), Pointer::Motion);
    assert_eq!(redraws(&mut rig), 0, "the same button: nothing to draw again");
    assert!(rig.view.tip_label().is_none(), "not yet");
}

#[test]
fn a_rest_on_a_topbar_button_tells_what_it_does_and_its_key_under_it() {
    let mut rig = bar_rig();
    let find = button(&rig, TopButton::Find).rect;
    rig.pointer(middle(&rig, find), Pointer::Motion);
    let (id, hold) = hold_asked(&mut rig).unwrap();
    rig.view.hold_elapsed(id, hold);
    let tip = rig.view.tip_label().expect("after the rest");
    let key = rig.view.shared.config.keys.short_of(bindings::Action::Find).unwrap();
    assert_eq!(tip.text, format!("{}  {key}", (lang::t().action)(bindings::Action::Find)));
    assert!(tip.rect.y >= find.bottom(), "under the button");
    assert_eq!(redraws(&mut rig), 1);
}

#[test]
fn a_tip_at_the_windows_edge_stays_inside_and_an_older_rest_is_not_this_ones() {
    let mut rig = bar_rig();
    let more = button(&rig, TopButton::More).rect;
    rig.pointer(middle(&rig, more), Pointer::Motion);
    let (id, hold) = hold_asked(&mut rig).unwrap();
    rig.view.hold_elapsed(id, hold - 1);
    assert!(rig.view.tip_label().is_none(), "an older rest is not this one's");
    rig.view.hold_elapsed(id, hold);
    let tip = rig.view.tip_label().unwrap();
    assert!(tip.rect.x + tip.rect.w <= rig.view.buffer_size().0 as f32, "{:?}", tip.rect);
}

#[test]
fn the_pointer_leaving_the_window_takes_the_light_and_the_tip_away() {
    let mut rig = bar_rig();
    let find = button(&rig, TopButton::Find).rect;
    rig.pointer(middle(&rig, find), Pointer::Motion);
    let (id, hold) = hold_asked(&mut rig).unwrap();
    rig.view.hold_elapsed(id, hold);
    rig.view.effects();
    rig.pointer((0.0, 0.0), Pointer::Leave);
    assert_eq!(rig.view.pointer.hover, None);
    assert!(rig.view.tip_label().is_none());
    assert_eq!(redraws(&mut rig), 1);
}

#[test]
fn a_press_on_a_topbar_button_looks_pressed_until_let_go_or_left() {
    let mut rig = Rig::with(Start::New(None), config::Config { sidebar: false, ..Default::default() });
    rig.attached(&["$ "], Modes::default());
    let rect = |rig: &Rig, b| rig.view.topbar().unwrap().buttons.into_iter().find(|(w, _)| *w == b).unwrap().1;
    let at = middle(&rig, rect(&rig, TopButton::Find).rect);
    rig.pointer(at, Pointer::Motion);
    let hovered = rect(&rig, TopButton::Find).bg;
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    assert_eq!(rig.view.pointer.pressed, Some(Target::Top(TopButton::Find)));
    assert_ne!(rect(&rig, TopButton::Find).bg, hovered, "pressed is not only over it");
    rig.pointer(at, Pointer::Release(Some(mouse::Button::Left)));
    assert_eq!((rig.view.pointer.pressed, rig.view.pointer.hover), (None, Some(Target::Top(TopButton::Find))));

    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    rig.pointer((at.0, at.1 + 100.0), Pointer::Motion);
    assert_eq!(rig.view.pointer.pressed, None, "moved away");

    // A finger: pressed while it is down, never over.
    rig.pointer(at, Pointer::Leave);
    rig.view.touch_down(1, at);
    assert_eq!((rig.view.pointer.pressed, rig.view.pointer.hover), (Some(Target::Top(TopButton::Find)), None));
    rig.view.touch_up(1, 0);
    assert_eq!(rig.view.pointer.pressed, None);
    rig.view.touch_down(1, at);
    rig.view.touch_cancel();
    assert_eq!(rig.view.pointer.pressed, None);
}

#[test]
fn a_split_window_has_a_button_left_of_the_split_button_that_starts_resizing_the_panes() {
    let mut rig = panes_in(Rig::with(Start::New(None), config::Config { sidebar: false, ..Default::default() }), false);
    let buttons = |rig: &Rig| rig.view.topbar().unwrap().buttons.into_iter().map(|(b, l)| (b, l.rect)).collect::<Vec<_>>();
    let one = buttons(&rig);
    assert!(!one.iter().any(|(b, _)| *b == TopButton::Resize), "one pane: nothing to resize");
    split_by_key(&mut rig, "t");
    let two = buttons(&rig);
    let at = |list: &[(TopButton, Rect)], which| list.iter().find(|(b, _)| *b == which).unwrap().1;
    for which in [TopButton::Split, TopButton::History, TopButton::Find, TopButton::Remote, TopButton::More] {
        assert_eq!(at(&two, which), at(&one, which), "{which:?} stays where it was");
    }
    let resize = at(&two, TopButton::Resize);
    assert_eq!(resize.x + resize.w, at(&two, TopButton::Split).x, "at the split button's left");
    let words = rig.view.topbar().unwrap().words;
    assert!(words[2].rect.x + words[2].rect.w <= resize.x, "the words end before it");

    rig.pointer(middle(&rig, resize), Pointer::Motion);
    let (id, hold) = hold_asked(&mut rig).unwrap();
    rig.view.hold_elapsed(id, hold);
    let key = rig.view.shared.config.keys.short_of(bindings::Action::ResizePanes).unwrap();
    assert_eq!(rig.view.tip_label().unwrap().text, format!("{}  {key}", (lang::t().action)(bindings::Action::ResizePanes)));

    rig.requests();
    let on = middle(&rig, resize);
    left_press(&mut rig, on);
    left_release(&mut rig, on);
    assert!(rig.view.resize.on, "pressed, the keys size the panes as Ctrl+Shift+S has them");
    let focus = rig.view.panes.focus;
    let cols = tile_of(&rig, focus).cols;
    press_key(&mut rig, Keysym::Left);
    assert_ne!(tile_of(&rig, focus).cols, cols, "the arrows move the border");
    assert!(rig.inputs().is_empty(), "nothing typed");
}

#[test]
fn a_split_window_has_a_button_that_folds_the_other_panes_and_shows_them_again() {
    let with_topbar = || panes_in(Rig::with(Start::New(None), config::Config { sidebar: false, ..Default::default() }), false);
    let (mut rig, [_, second, third], _) = three_panes_in(with_topbar());
    let button = |rig: &Rig| rig.view.topbar().unwrap().buttons.into_iter().find(|(b, _)| *b == TopButton::Fold).map(|(_, l)| l);
    let off = button(&rig).expect("with more panes than one");
    for folded in [vec![second, third], vec![]] {
        let on = middle(&rig, off.rect);
        left_press(&mut rig, on);
        left_release(&mut rig, on);
        rig.pointer((0.0, 0.0), Pointer::Leave);
        assert_eq!(rig.view.panes.tree.folded(), folded);
        let now = button(&rig).unwrap();
        assert_eq!((now.text != off.text, now.bg != off.bg), (!folded.is_empty(), !folded.is_empty()), "it shows whether they are folded");
    }
    assert!(with_topbar().view.topbar().unwrap().buttons.iter().all(|(b, _)| *b != TopButton::Fold));
}

fn workstation() -> Rig {
    let mut rig = Rig::with(Start::New(None), config::Config { style: config::Style::Workstation, sidebar: false, topbar: true, ..Default::default() });
    rig.view.set_size((1100, 660));
    rig.attached(&["$ "], Modes::default());
    rig
}

#[test]
fn the_workstation_meter_counts_only_states_shown_on_the_list() {
    let mut rig = workstation();
    let status = |state| Some(proto::Status { state, note: String::new(), since_ms: 0 });
    rig.window(Notice::Sessions(vec![
        proto::SessionInfo { status: status(proto::Activity::Busy), ..info("s") },
        proto::SessionInfo { program: Some("build".into()), notified_ms: 2, ..info("build") },
        proto::SessionInfo { status: status(proto::Activity::Done), ..info("done") },
        proto::SessionInfo { status: status(proto::Activity::Error), ended: Some(Exit { code: Some(1) }), ..info("old") },
        info("idle"),
    ]));
    let a = rig.view.arrangement();
    let meter = rig.view.instruments(&a);
    for (name, count) in lang::t().meter_labels.iter().zip([1, 1, 1, 0]) {
        assert!(meter.iter().any(|l| l.text == format!("{name} {count:02}")), "{name}");
    }
    let tile = a.tile(rig.view.panes.focus);
    assert!(meter.iter().any(|l| l.text == format!("{} × {}", tile.cols, tile.rows)));
    rig.frame();
}

#[test]
fn a_page_covers_the_workstation_meter_without_resizing_the_program() {
    let mut rig = workstation();
    rig.view.set_scale(1.25);
    let r = rig.view.meter().unwrap();
    let size = rig.view.grid_of(rig.view.panes.focus);
    assert_eq!(r.y, rig.view.area().bottom());
    let point = middle(&rig, r);
    assert!(rig.view.off_panes(point));
    assert!(rig.view.pane_at(point).is_none());
    rig.view.open_settings();
    assert!(rig.view.instruments(&rig.view.arrangement()).is_empty());
    assert_eq!(size, rig.view.grid_of(rig.view.panes.focus));
}

#[test]
fn the_meter_leaves_the_whole_terminal_area_to_a_small_window_or_another_style() {
    let mut rig = workstation();
    rig.view.set_size((390, 700));
    assert!(rig.view.meter().is_none());
    rig.view.set_size((1024, 300));
    assert!(rig.view.meter().is_none());
    rig.view.set_size((1100, 660));
    rig.view.shared.config.topbar = false;
    assert!(rig.view.meter().is_none());
    rig.view.shared.config.topbar = true;
    for style in [config::Style::Classic, config::Style::Editorial] {
        rig.view.shared.config.style = style;
        assert!(rig.view.meter().is_none());
        assert_eq!(rig.view.area().bottom(), rig.view.buffer_size().1 as f32);
    }
}

#[test]
fn editorial_places_the_folder_after_the_shaped_title_before_the_buttons() {
    let mut rig = bar_rig();
    rig.view.shared.config.style = config::Style::Editorial;
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, cwd: Some("/work".into()), ..info("s") }]));
    let bar = rig.view.topbar().unwrap();
    let heading = bar.words.iter().find(|l| l.text == "s").unwrap();
    let path = bar.words.iter().find(|l| l.text == " · /work").unwrap();
    assert!(matches!(heading.lettering, Lettering::Inline { underline: Some(_), .. }));
    assert!(matches!(path.lettering, Lettering::Inline { mono: true, underline: None, .. }));
    assert_eq!(heading.rect.tuple(), path.rect.tuple());
    assert!(bar.buttons[1..].iter().all(|(_, button)| button.rect.x >= path.rect.right()));
    rig.frame();
}
