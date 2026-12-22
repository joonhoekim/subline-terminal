//! The session shown: its title, ending and clearing away, going to another, what the daemon refuses.

use proto::settings::States;

use super::*;

#[test]
fn the_title_follows_the_session_and_a_screen_asks_for_a_frame() {
    let mut rig = Rig::new(Start::New(None));
    rig.view.set_size((800, 400));
    rig.view.effects();
    rig.notice(Notice::Attached { name: "work".into() });
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Title(t) if t == "work")));
    rig.notice(Notice::Title("vim".into()));
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Title(t) if t == "work — vim")));
    rig.notice(Notice::Screen(screen(&["hello"], Modes::default())));
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Redraw)));
    assert!(rig.view.dirty());
}

#[test]
fn a_program_that_exits_before_the_first_list_waits_for_a_running_session() {
    let mut rig = Rig::sided(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.notice(Notice::Exited(Exit { code: Some(1) }));
    assert_eq!(rig.requests(), [Request::List]);
    rig.window(Notice::Sessions(vec![info("other")]));
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("other"));
    rig.window(Notice::Sessions(vec![info("other")]));
    assert_eq!(attach_asked(&rig.requests()), None);
}

#[test]
fn a_failed_program_leaves_the_window_once_in_either_notice_order() {
    for exit_first in [true, false] {
        let mut rig = beside_sidebar(&["other"]);
        let other = proto::SessionInfo { id: SessionId(7), ..info("other") };
        rig.window(Notice::Sessions(vec![info("s"), other.clone()]));
        rig.requests();
        let exit = Exit { code: Some(1) };
        if exit_first {
            rig.notice(Notice::Exited(exit));
        }
        rig.window(Notice::Sessions(vec![other.clone(), proto::SessionInfo { ended: Some(exit), ..info("s") }]));
        if !exit_first {
            rig.notice(Notice::Exited(exit));
        }
        assert!(rig.view.sidebar.list.by_name("s").is_none());
        let requests = rig.requests();
        assert_eq!(attach_asked(&requests).as_deref(), Some("other"));
        assert!(!requests.contains(&Request::named("s", Act::Kill)));
        rig.window(Notice::Sessions(vec![other]));
        assert_eq!(attach_asked(&rig.requests()), None);
    }
}

#[test]
fn a_session_cleared_away_gives_its_place_to_the_next_on_the_list_not_the_one_used_last() {
    let used = |name: &str, used_ms: u64| proto::SessionInfo { id: SessionId(used_ms), used_ms, ..info(name) };
    let own = || proto::SessionInfo { attached: 1, ..info("s") };
    for (list, next) in [(vec![used("a", 90), own(), used("c", 20), used("d", 80)], "c"), (vec![used("a", 90), used("c", 20), own()], "c")] {
        let mut rig = Rig::sided(Start::New(None));
        rig.attached(&["$ "], Modes::default());
        rig.window(Notice::Sessions(list.clone()));
        rig.requests();
        rig.notice(Notice::Exited(Exit { code: Some(0) }));
        rig.window(Notice::Sessions(list.into_iter().filter(|s| s.name != "s").collect()));
        assert_eq!(attach_asked(&rig.requests()).as_deref(), Some(next));
    }
}

#[test]
fn a_session_another_took_off_the_list_gives_its_place_to_the_one_that_was_next() {
    let used = |name: &str, id: u64, used_ms: u64| proto::SessionInfo { id: SessionId(id), used_ms, ..info(name) };
    let mut rig = Rig::sided(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.window(Notice::Sessions(vec![used("a", 1, 90), proto::SessionInfo { attached: 1, id: SessionId(2), ..info("s") }, used("c", 3, 20), used("d", 4, 80)]));
    rig.requests();
    rig.notice(Notice::Exited(Exit { code: Some(0) }));
    rig.window(Notice::Sessions(vec![used("c", 3, 20), used("d", 4, 80)]));
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("c"), "though the one before it went too, and d was used last");
}

#[test]
fn removing_the_last_pane_shares_a_running_session_before_starting_a_shell() {
    let mut rig = beside_sidebar(&["other"]);
    let other = proto::SessionInfo { id: SessionId(7), attached: 1, ..info("other") };
    rig.window(Notice::Sessions(vec![info("s"), other.clone()]));
    rig.requests();
    rig.window(Notice::Sessions(vec![other]));
    rig.notice(Notice::Exited(Exit { code: None }));
    let requests = rig.requests();
    assert_eq!(attach_asked(&requests).as_deref(), Some("other"));
    assert!(!requests.iter().any(|r| matches!(r, Request::New { .. })));
}

#[test]
fn a_key_goes_to_the_session_that_waits() {
    let mut rig = beside_sidebar(&["b", "c"]);
    rig.hold(ctrl_shift());
    rig.key(&key('J'));
    assert_eq!(attach_asked(&rig.requests()), None, "none waits");
    let waiting = proto::Status { state: proto::Activity::Waiting, note: String::new(), since_ms: 0 };
    let mut sessions = crate::tree::tests::listed(&["s", "b", "c"]);
    sessions[0].attached = 1;
    sessions[2].status = Some(waiting);
    rig.window(Notice::Sessions(sessions));
    rig.key(&key('J'));
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("c"));
}

#[test]
fn ctrl_tab_goes_on_to_the_next_session_and_back_round() {
    let mut rig = beside_sidebar(&["b", "c"]);
    rig.hold(Modifiers { ctrl: true, ..Modifiers::default() });
    press_key(&mut rig, Keysym::Tab);
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("b"));
    rig.hold(ctrl_shift());
    rig.key(&Key { keysym: Keysym::ISO_Left_Tab, utf8: None });
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("c"), "before the first, the last");
    rig.key(&key('T'));
    assert!(rig.requests().iter().any(|r| matches!(r, Request::New { .. })));
    rig.key(&key('~'));
    assert!(rig.requests().iter().any(|r| matches!(r, Request::New { .. })), "Ctrl+Shift+` too, as in VS Code");
}

#[test]
fn the_last_session_key_goes_back_to_the_one_before_and_again_back() {
    let mut rig = beside_sidebar(&["b", "c"]);
    rig.view.perform(bindings::Action::LastSession);
    assert_eq!(attach_asked(&rig.requests()), None, "none before");
    rig.hold(Modifiers { ctrl: true, ..Modifiers::default() });
    press_key(&mut rig, Keysym::Tab);
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("b"));
    rig.notice(Notice::Attached { name: "b".into() });
    rig.view.perform(bindings::Action::LastSession);
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("s"));
    rig.notice(Notice::Attached { name: "s".into() });
    rig.view.perform(bindings::Action::LastSession);
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("b"), "and back");
}

#[test]
fn the_session_shown_is_not_attached_again_as_the_one_before() {
    let mut rig = beside_sidebar(&["b"]);
    // A new session asked for and not made (a name taken): the one shown is the one left.
    rig.view.perform(bindings::Action::NewSession);
    rig.requests();
    rig.view.perform(bindings::Action::LastSession);
    assert_eq!(attach_asked(&rig.requests()), None);
}

#[test]
fn a_session_that_ended_is_not_the_one_to_go_back_to() {
    let mut rig = beside_sidebar(&["b", "c"]);
    rig.hold(Modifiers { ctrl: true, ..Modifiers::default() });
    press_key(&mut rig, Keysym::Tab);
    rig.requests();
    rig.notice(Notice::Attached { name: "b".into() });
    rig.notice(Notice::Exited(Exit { code: Some(0) }));
    press_key(&mut rig, Keysym::Tab);
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("c"));
    rig.notice(Notice::Attached { name: "c".into() });
    rig.view.perform(bindings::Action::LastSession);
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("s"), "the one before the one that ended");
}

#[test]
fn ending_the_session_shown_is_asked_on_the_list_and_the_second_press_ends_it_the_window_staying() {
    let mut rig = beside_sidebar(&["other"]);
    let other = || proto::SessionInfo { id: SessionId(7), ..info("other") };
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info("s") }, other()]));
    rig.hold(ctrl_shift());
    rig.key(&key('Q'));
    assert!(rig.view.sidebar.focused, "the list asks");
    let c = rig.view.context().unwrap();
    assert!(c.tone == super::Tone::Alarm && c.words == lang::t().sure, "{:?}", c.words);
    assert!(!rig.requests().iter().any(|r| matches!(r, Request::Session(_, Act::Kill))), "not at once");
    // The modifiers let go and pressed again on the way to the second press.
    rig.hold(Modifiers::default());
    press_key(&mut rig, Keysym::Control_L);
    press_key(&mut rig, Keysym::Shift_L);
    rig.hold(ctrl_shift());
    rig.key(&key('Q'));
    assert!(rig.requests().contains(&Request::named("s", Act::Kill)));
    assert!(!rig.view.exited() && !rig.view.sidebar.focused, "the window stays, the keys back at the session");
    // Ended, it is off the list, and the pane goes on with no other key.
    rig.notice(Notice::Exited(Exit { code: None }));
    rig.window(Notice::Sessions(vec![other()]));
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("other"));
}

#[test]
fn another_key_calls_the_end_asked_off() {
    let mut rig = beside_sidebar(&["other"]);
    rig.hold(ctrl_shift());
    rig.key(&key('Q'));
    rig.hold(Modifiers::default());
    press_key(&mut rig, Keysym::Escape);
    assert!(!rig.view.sidebar.focused);
    rig.hold(ctrl_shift());
    rig.key(&key('Q'));
    assert!(!rig.requests().iter().any(|r| matches!(r, Request::Session(_, Act::Kill))), "asked anew");
}

#[test]
fn a_long_commands_end_is_told_unless_the_window_is_watching_it() {
    let told = |rig: &mut Rig| rig.view.effects().into_iter().find_map(|e| if let Effect::Notify { title, body, .. } = e { Some((title, body)) } else { None });
    let ended = |name: &str, ms| Notice::CommandEnded { name: name.into(), command: "cargo test".into(), status: Some(101), ms };
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.focus(false);
    rig.view.effects();
    rig.notice(ended("s", 45_000));
    assert_eq!(told(&mut rig), Some(("s".into(), "cargo test · ✕ 101 · 45.0s".into())));
    rig.notice(ended("s", 29_000));
    assert_eq!(told(&mut rig), None, "shorter than the settings' time");
    rig.view.focus(true);
    rig.view.effects();
    rig.notice(ended("s", 45_000));
    assert_eq!(told(&mut rig), None, "watched");
    rig.notice(ended("other", 45_000));
    assert_eq!(told(&mut rig).map(|t| t.0), Some("other".into()), "another session's, though this window is focused");
    let mut rig = Rig::with(Start::New(None), config::Config { command_after: 0.0, ..alone() });
    rig.attached(&["$ "], Modes::default());
    rig.view.focus(false);
    rig.view.effects();
    rig.notice(ended("s", 450_000));
    assert_eq!(told(&mut rig), None, "0 never tells");
}

#[test]
fn the_window_is_told_to_close_once() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.hold(ctrl_shift());
    rig.key(&key('W'));
    let effects = rig.view.effects();
    assert_eq!(effects.iter().filter(|e| matches!(e, Effect::Close)).count(), 1, "{effects:?}");
    assert!(rig.requests().contains(&Request::Detach));
    rig.view.close();
    assert!(rig.view.effects().is_empty() && rig.requests().is_empty(), "closing, it is not closed again");
}

#[test]
fn the_window_is_told_the_frames_colours_and_the_topbar_at_first_and_when_they_change() {
    let colors = |effects: &[Effect]| -> Vec<(Rgb, Rgb)> {
        effects.iter().filter_map(|e| if let Effect::Colors { background, foreground } = e { Some((*background, *foreground)) } else { None }).collect()
    };
    let topbars =
        |effects: &[Effect]| -> Vec<bool> { effects.iter().filter_map(|e| if let Effect::Topbar(shown) = e { Some(*shown) } else { None }).collect() };
    let mut rig = Rig::new(Start::New(None));
    let palette = rig.view.shared.palette.clone();
    let first = rig.view.effects();
    assert_eq!(colors(&first), [(palette.background, palette.foreground)]);
    assert_eq!(topbars(&first), [false]);
    rig.attached(&["$ "], Modes::default());
    rig.key(&key('a'));
    let later = rig.view.effects();
    assert!(colors(&later).is_empty() && topbars(&later).is_empty(), "not again while they stay");
    rig.view.shared.palette.background = [0.5, 0.25, 0.125];
    rig.view.shared.config.topbar = true;
    let changed = rig.view.effects();
    assert_eq!(colors(&changed), [([0.5, 0.25, 0.125], palette.foreground)]);
    assert_eq!(topbars(&changed), [true]);
    assert!(rig.view.effects().is_empty());
    let mut barred = Rig::with(Start::New(None), config::Config { sidebar: false, ..Default::default() });
    assert_eq!(topbars(&barred.view.effects()), [true], "a window with a topbar is told so at first");
}

#[test]
fn what_the_daemon_refuses_a_window_that_shows_its_session_is_said_on_the_windows_line() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.notice(Notice::Error("no session gone".into()));
    assert!(!rig.view.exited(), "the session it shows stays");
    let told = rig.view.shared.told.as_ref().expect("said where the window shows it");
    assert_eq!((told.words.as_str(), told.tone), ("no session gone", Tone::Alarm));

    let mut never = Rig::new(Start::Attach("gone".into()));
    never.notice(Notice::Error("no session gone".into()));
    assert!(never.view.exited(), "a window that never showed a session closes");
}

#[test]
fn ending_every_other_session_is_asked_on_the_list_and_the_second_press_ends_them_and_not_the_one_shown() {
    let mut rig = beside_sidebar(&["a", "b"]);
    rig.hold(ctrl_shift());
    rig.key(&key('L'));
    rig.hold(Modifiers { ctrl: true, ..Modifiers::default() });
    let ctrl_d = Key { keysym: Keysym::d, utf8: Some("\u{4}".into()) };
    rig.key(&ctrl_d);
    let asked = rig.view.context().expect("asked on the line along the bottom");
    assert!(asked.tone == super::Tone::Alarm && asked.words.contains('2'), "{:?}", asked.words);
    assert!(!rig.requests().iter().any(|r| matches!(r, Request::Session(_, Act::Kill))), "not at once");
    rig.key(&ctrl_d);
    let killed: Vec<String> =
        rig.requests().into_iter().filter_map(|r| if let Request::Session(proto::Target::Name(name), Act::Kill) = r { Some(name) } else { None }).collect();
    assert_eq!(killed, ["a", "b"], "the one this window shows stays");
    assert!(!rig.view.exited());
}

#[test]
fn a_name_the_daemon_refuses_comes_back_to_the_line_as_typed() {
    let mut rig = beside_sidebar(&["taken"]);
    rig.hold(ctrl_shift());
    rig.key(&key('R'));
    rig.hold(Modifiers::default());
    assert!(rig.view.sidebar.focused, "the list takes the name");
    let words = |rig: &Rig| rig.view.context().map(|c| c.words).unwrap_or_default();
    assert_eq!(words(&rig), format!("{}s▏", lang::t().new_name));
    press_key(&mut rig, Keysym::BackSpace);
    for c in "taken".chars() {
        rig.key(&key(c));
    }
    rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    assert!(!rig.requests().iter().any(|r| matches!(r, Request::Session(_, Act::Rename { .. }))), "a name on the list is refused here");
    assert!(words(&rig).starts_with(&format!("{}taken", lang::t().new_name)), "kept as typed: {}", words(&rig));
    rig.key(&key('2'));
    rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    assert!(rig.requests().contains(&Request::named("s", Act::Rename { to: "taken2".into(), numbered: false })));
    rig.window(Notice::Error("the name \"taken2\" is taken or empty".into()));
    assert!(words(&rig).starts_with(&format!("{}taken2", lang::t().new_name)), "the daemon refused it: back as typed: {}", words(&rig));
}

#[test]
fn the_colours_follow_the_os_mode_at_once_and_a_theme_from_the_palette_goes_to_the_modes_key() {
    std::fs::write(config::path(), "[colors]\ntheme = \"paper\"\ntheme_dark = \"golden-tree-dark\"\n").unwrap();
    let paper = config::hex("#fbfaf7").unwrap();
    let golden = config::hex("#13271b").unwrap();
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.effects();
    rig.requests();
    let told = |rig: &mut Rig| -> (Vec<Rgb>, usize) {
        let frames = rig.view.effects().iter().filter_map(|e| if let Effect::Colors { background, .. } = e { Some(*background) } else { None }).collect();
        let sessions = rig.requests().iter().filter(|r| matches!(r, Request::Colors(_))).count();
        (frames, sessions)
    };
    for (appearance, background) in [(config::Appearance::Dark, golden), (config::Appearance::Light, paper)] {
        rig.view.set_appearance(appearance);
        assert_eq!(rig.view.shared.palette.background, background, "{appearance:?}");
        assert_eq!(told(&mut rig), (vec![background], 1), "{appearance:?}: the frame and the session told");
    }
    rig.view.set_appearance(config::Appearance::Unknown);
    assert_eq!(rig.view.shared.palette.background, paper, "not known: colors.theme");
    rig.view.set_appearance(config::Appearance::Dark);
    told(&mut rig);
    rig.view.set_appearance(config::Appearance::Dark);
    assert_eq!(told(&mut rig), (vec![], 0), "the same mode again changes nothing");

    rig.view.open_palette();
    for c in "nord".chars() {
        rig.key(&key(c));
    }
    rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    let text = std::fs::read_to_string(config::path()).unwrap();
    assert!(text.contains("theme = \"paper\"") && text.contains("theme_dark = \"nord\""), "{text}");
}

#[test]
fn a_mode_that_changes_while_a_theme_is_looked_at_shows_once_that_ends() {
    std::fs::write(config::path(), "[colors]\ntheme = \"paper\"\ntheme_dark = \"golden-tree-dark\"\n").unwrap();
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.set_appearance(config::Appearance::Light);
    rig.view.open_settings();
    rig.view.input_method(String::new(), Some("colors.theme_light".into()));
    press_key(&mut rig, Keysym::Return);
    press_key(&mut rig, Keysym::Down);
    rig.key(&key('p'));
    let looked_at = rig.view.shared.palette.background;
    assert_ne!(looked_at, config::hex("#fbfaf7").unwrap(), "the theme chosen shows");
    rig.view.set_appearance(config::Appearance::Dark);
    assert_eq!(rig.view.shared.palette.background, looked_at, "still what is looked at");
    rig.key(&Key { keysym: Keysym::Escape, utf8: Some("\x1b".into()) });
    assert_eq!(rig.view.shared.palette.background, config::hex("#13271b").unwrap(), "then the mode's");
}

#[test]
fn a_state_a_session_came_to_is_told_as_the_settings_say() {
    let state = |state, ran_ms, worker| Notice::State { id: SessionId(4), name: "api".into(), state, note: "a note".into(), ran_ms, worker };
    let told = |rig: &mut Rig| {
        let effects = rig.view.effects();
        effects.into_iter().find_map(|e| if let Effect::Notify { title, body, .. } = e { Some(format!("{title}: {body}")) } else { None })
    };
    let rig = |config| {
        let mut rig = Rig::with(Start::New(None), config);
        rig.attached(&["$ "], Modes::default());
        rig
    };
    let (waits, done) = (state(Activity::Waiting, None, false), state(Activity::Done, Some(45_000), false));
    let mut all = rig(alone());
    let words = lang::t();
    all.window(waits.clone());
    assert_eq!(told(&mut all), Some(format!("api: {} · a note", words.state_waiting)));
    all.window(done.clone());
    assert_eq!(told(&mut all), Some(format!("api: {} · 45.0s · a note", words.state_done)));
    all.window(state(Activity::Done, Some(29_000), false));
    assert_eq!(told(&mut all), None, "a short turn");
    all.window(state(Activity::Waiting, None, true));
    assert_eq!(told(&mut all), None, "a worker");
    let mut waiting = rig(config::Config { notify_states: States::Waiting, notify_workers: true, ..alone() });
    waiting.window(done);
    assert_eq!(told(&mut waiting), None);
    waiting.window(state(Activity::Waiting, None, true));
    assert!(told(&mut waiting).is_some(), "workers too");
    let mut off = rig(config::Config { notify_states: States::Off, ..alone() });
    off.window(waits);
    assert_eq!(told(&mut off), None);
}

#[test]
fn a_state_of_a_session_shown_marks_its_pane_while_the_window_is_looked_at() {
    let mut rig = Rig::sided(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    let other = rig.beside("t", &["$ "]);
    rig.view.focus(true);
    let first = rig.view.panes.all.keys().copied().find(|id| *id != other).unwrap();
    rig.view.focus_pane(first);
    rig.drain();
    let conn = rig.view.panes.all[&other].conn.id();
    let state = Notice::State { id: SessionId(4), name: "t".into(), state: Activity::Waiting, note: String::new(), ran_ms: None, worker: false };
    rig.view.notice(conn, state.clone());
    assert!(rig.view.panes.all[&other].alerted);
    assert!(!rig.view.effects().iter().any(|e| matches!(e, Effect::Notify { .. })));
    rig.view.focus(false);
    rig.view.notice(conn, state);
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Notify { .. })));
}
