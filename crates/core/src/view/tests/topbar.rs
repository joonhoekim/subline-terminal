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
    let first_right = bar.buttons.iter().filter(|(b, _)| !matches!(b, TopButton::Sidebar | TopButton::Remote)).map(|(_, l)| l.rect.x).fold(f32::MAX, f32::min);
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
    for which in [TopButton::Split, TopButton::History, TopButton::Find, TopButton::More] {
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
fn only_the_working_meter_lamp_pulses() {
    let mut rig = workstation();
    let status = Some(proto::Status { state: proto::Activity::Busy, note: String::new(), since_ms: 0 });
    rig.window(Notice::Sessions(vec![proto::SessionInfo { status, ..info("s") }]));
    let meter = |rig: &mut Rig, motion| {
        rig.view.sidebar.list.begin_frame(motion);
        rig.view.instruments(&rig.view.arrangement())
    };
    let still = meter(&mut rig, None);
    let dimmer = meter(&mut rig, Some(proto::activity::Motion::at(TICK)));
    assert_eq!(still.len(), dimmer.len());
    let mut changed = 0;
    for (a, b) in still.iter().zip(dimmer) {
        assert_eq!(a.text, b.text);
        assert_eq!(a.rect, b.rect);
        if a.alpha != b.alpha {
            assert!(b.alpha > 0.0 && b.alpha < a.alpha && a.text.is_empty());
            changed += 1;
        }
    }
    assert_eq!(changed, 1);
    rig.view.shared.config.ui_motion = false;
    rig.frame();
    assert!(!rig.view.sidebar.list.work_changed(proto::activity::Motion::at_tick(TICK, TICK)));
}

#[test]
fn the_workstation_meter_counts_only_states_shown_on_the_list() {
    let mut rig = workstation();
    let status = |state| Some(proto::Status { state, note: String::new(), since_ms: 0 });
    rig.window(Notice::Sessions(vec![
        proto::SessionInfo { id: SessionId(1), status: status(proto::Activity::Busy), ..info("s") },
        proto::SessionInfo { id: SessionId(2), parent: Some(SessionId(1)), program: Some("build".into()), notified_ms: 2, ..info("build") },
        proto::SessionInfo { id: SessionId(3), status: status(proto::Activity::Done), ..info("done") },
        proto::SessionInfo { id: SessionId(4), status: status(proto::Activity::Error), ended: Some(Exit { code: Some(1) }), ..info("old") },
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
fn the_topbar_names_the_waiting_source_and_counts_it_once() {
    let mut rig = workstation();
    let mut list = crate::tree::tests::listed(&["s", "mid<s", "job<mid"]);
    list[2].status = Some(proto::Status { state: proto::Activity::Waiting, note: "permission".into(), since_ms: 0 });
    rig.window(Notice::Sessions(list));
    let top = rig.view.topbar().unwrap();
    assert!(top.words.iter().any(|l| l.text == "? s ← job"));
    assert!(top.words.iter().any(|l| l.text == "? 1"));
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
    let right = bar.buttons.iter().filter(|(b, _)| !matches!(b, TopButton::Sidebar | TopButton::Remote));
    assert!(right.into_iter().all(|(_, button)| button.rect.x >= path.rect.right()));
    rig.frame();
}

#[test]
fn silence_omits_the_topbar_unless_it_holds_the_window_controls() {
    let mut rig = workstation();
    rig.view.shared.config.style = config::Style::Silence;
    assert!(rig.view.topbar().is_none());
    assert_eq!(rig.view.area().y, 0.0);
    rig.view.shared.config.decorations = config::Decorations::Client;
    assert!(rig.view.topbar().unwrap().buttons.iter().any(|(button, _)| *button == TopButton::Close));
}

fn deck() -> (Rig, [PaneId; 3]) {
    let (mut rig, ids, _) = three_panes();
    rig.view.shared.config.style = config::Style::Instrument;
    rig.view.shared.config.topbar = true;
    rig.view.set_size((1320, 760));
    rig.view.set_scale(1.25);
    (rig, ids)
}

#[test]
fn the_instrument_dials_pick_their_panes_by_click_and_tap() {
    let (mut rig, ids) = deck();
    let meter = rig.view.meter().unwrap();
    assert_eq!(meter.bottom(), rig.view.area().y);
    let dials: Vec<_> = rig.view.instruments(&rig.view.arrangement()).into_iter().filter(|l| matches!(l.text.as_str(), "01" | "02" | "03")).collect();
    assert_eq!(dials.len(), 3);
    for dial in dials {
        let at = middle(&rig, dial.rect);
        let id = rig.view.channel_at(at).unwrap();
        assert!(ids.contains(&id));
        let name = rig.view.panes.all[&id].name.clone();
        assert!(
            rig.view.instruments(&rig.view.arrangement()).iter().any(|l| l.text == name && l.rect.x > dial.rect.right() && l.rect.x < dial.rect.right() + 40.0)
        );
        if dial.text == "02" {
            rig.view.touch_down(4, at);
            rig.view.touch_up(4, 20);
        } else {
            left_press(&mut rig, at);
            left_release(&mut rig, at);
        }
        assert_eq!(rig.view.panes.focus, id);
    }
    rig.frame();
}

#[test]
fn settings_hide_the_selector_without_reflowing_the_panes() {
    let (mut rig, ids) = deck();
    let grid = rig.view.grid_of(ids[1]);
    let at = middle(&rig, rig.view.meter().unwrap());
    assert!(rig.view.channel_at(at).is_some());
    rig.view.open_settings();
    assert_eq!(rig.view.channel_at(at), None);
    assert_eq!(rig.view.grid_of(ids[1]), grid);
    rig.view.set_size((320, 600));
    assert!(rig.view.meter().is_none());
}

#[test]
fn an_instrument_channel_names_the_session_it_monitors() {
    let (mut rig, _) = deck();
    let mut list = crate::tree::tests::listed(&["s", "t", "u", "job<u"]);
    list[3].program = Some("make".into());
    rig.window(Notice::Sessions(list));
    let labels = rig.view.instruments(&rig.view.arrangement());
    assert!(labels.iter().any(|l| l.text == "◉ ← job"));
}

#[test]
fn an_instrument_channel_reports_the_progress_of_its_own_session() {
    let (mut rig, _) = deck();
    let progress = Some(proto::Progress { kind: proto::ProgressKind::Normal, percent: 58 });
    rig.window(Notice::Sessions(vec![info("s"), proto::SessionInfo { progress, ..info("t") }, info("u")]));
    let labels = rig.view.instruments(&rig.view.arrangement());
    assert!(labels.iter().any(|l| l.text.ends_with("58%")));
    assert!(labels.iter().any(|l| matches!(l.lettering,Lettering::Shape(crate::style::Shape::Dial(t)) if (t-0.58).abs()<0.001)));
}

#[test]
fn the_focus_transition_settles_without_changing_a_grid() {
    for style in [config::Style::Instrument, config::Style::Garden] {
        let (mut rig, ids) = deck();
        rig.view.shared.config.style = style;
        rig.view.focus_pane(ids[0]);
        let grid = rig.view.grid_of(ids[0]);
        let now = Instant::now();
        rig.view.animate(now);
        rig.view.animate(now + Duration::from_millis(90));
        let mid = rig.view.focus_transition.as_ref().unwrap().fraction;
        assert!(mid > 0.0 && mid < 1.0);
        rig.frame();
        assert!(rig.view.moving());
        rig.view.animate(now + Duration::from_millis(330));
        assert!(!rig.view.moving());
        assert_eq!(grid, rig.view.grid_of(ids[0]));
        rig.view.shared.config.ui_motion = false;
        rig.view.focus_pane(ids[1]);
        assert!(!rig.view.moving());
    }
}

#[test]
fn an_unknown_fraction_has_no_percentage_or_dial() {
    let (mut rig, _) = deck();
    let progress = Some(proto::Progress { kind: proto::ProgressKind::Indeterminate, percent: 0 });
    rig.window(Notice::Sessions(vec![info("s"), proto::SessionInfo { progress, ..info("t") }, info("u")]));
    let labels = rig.view.instruments(&rig.view.arrangement());
    assert!(labels.iter().any(|l| l.text.ends_with('…')));
    assert!(!labels.iter().any(|l| l.text.contains('%') || matches!(l.lettering, Lettering::Shape(crate::style::Shape::Dial(_)))));
}

#[test]
fn the_right_channel_owns_the_shared_edge_and_the_pane_owns_the_row_below() {
    let (rig, _) = deck();
    let r = rig.view.meter().unwrap();
    let scale = rig.view.shared.scale;
    let seam = r.x + (r.w / 3.0).round();
    let pick = |x: f32| rig.view.channel_at((x as f64 / scale, (r.y + 2.0) as f64 / scale));
    assert_ne!(pick(seam - 1.0), pick(seam));
    assert_eq!(pick(seam), pick(seam + 1.0));
    assert!(rig.view.meter_at((seam as f64 / scale, r.bottom() as f64 / scale)).is_none());
}

#[test]
fn the_drawer_covers_both_the_dials_and_their_targets() {
    let mut rig = workstation();
    rig.view.shared.config.style = config::Style::Instrument;
    rig.view.side_focus();
    let a = rig.view.arrangement();
    let meter = rig.view.meter().unwrap();
    let at = middle(&rig, Rect { w: 90.0, ..meter });
    assert!(rig.view.side_point(at).is_some());
    assert!(!matches!(rig.view.target_at(at), Some(Target::Channel(_))));
    assert!(rig.view.chrome(&a).iter().any(|l| l.rect == meter));
    assert!(!rig.view.labels(&a).iter().any(|l| l.rect == meter));
}

#[test]
fn swiping_the_selector_neither_changes_focus_nor_scrolls_the_program() {
    let (mut rig, _) = deck();
    let focus = rig.view.panes.focus;
    let r = rig.view.meter().unwrap();
    let at = middle(&rig, Rect { w: r.w / 3.0, ..r });
    rig.view.pane_mut().screen.as_mut().unwrap().modes.alt_screen = true;
    rig.drain();
    rig.view.touch_down(5, at);
    rig.view.touch_motion(5, 10, (at.0, at.1 + 120.0));
    rig.view.touch_up(5, 20);
    rig.view.pan_begin(at);
    rig.view.pan_by((0.0, 120.0), 40);
    rig.view.pan_end(50);
    assert_eq!(rig.view.panes.focus, focus);
    assert!(rig.requests().is_empty());
}

#[test]
fn folded_channels_report_the_grid_the_program_keeps() {
    let (mut rig, [_, second, _]) = deck();
    let before = rig.view.panes.all[&second].sent.unwrap();
    rig.view.perform(bindings::Action::FoldPanes);
    let a = rig.view.arrangement();
    assert!(a.tile(second).folded);
    let labels = rig.view.instruments(&a);
    let title = labels.iter().find(|l| l.text == "t").unwrap();
    assert!(labels.iter().any(|l| l.rect.x > title.rect.x && l.rect.x < title.rect.right() && l.text == format!("{} × {}", before.cols, before.rows)));
}
