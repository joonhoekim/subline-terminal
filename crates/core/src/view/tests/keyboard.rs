//! Keys: to the session, the terminal's own, and the modifiers held.

use super::*;

#[test]
fn shift_enter_pastes_a_newline_only_at_a_prompt_that_accepts_it() {
    let mut rig = Rig::new(Start::New(None));
    let enter = Key { keysym: Keysym::Return, utf8: Some("\r".into()) };
    let prompt = Modes { bracketed_paste: true, ..Modes::default() };
    rig.attached(&["$ "], prompt);
    rig.key(&enter);
    rig.hold(Modifiers { shift: true, ..Modifiers::default() });
    rig.key(&enter);
    rig.key_release(&enter);
    rig.key(&Key { keysym: Keysym::KP_Enter, ..enter.clone() });
    assert_eq!(rig.inputs(), [b"\r".to_vec(), keys::bracketed("\r"), keys::bracketed("\r")]);

    for modes in [Modes::default(), Modes { alt_screen: true, ..prompt }] {
        rig.notice(Notice::Screen(screen(&["$ "], modes)));
        rig.key(&enter);
        assert_eq!(rig.inputs(), [b"\r".to_vec()]);
    }
    rig.notice(Notice::Screen(screen(&["$ "], Modes { kitty: proto::kitty::DISAMBIGUATE, ..prompt })));
    rig.key(&enter);
    assert_eq!(rig.inputs(), [b"\x1b[13;2u".to_vec()]);
    rig.notice(Notice::Screen(screen(&["$ "], prompt)));
    rig.view.shared.config.shift_enter_newline = false;
    rig.key(&enter);
    assert_eq!(rig.inputs(), [b"\r".to_vec()]);
}

#[test]
fn shift_enter_follows_the_foreground_program_on_the_alternate_screen() {
    let mut rig = Rig::new(Start::New(None));
    let modes = Modes { bracketed_paste: true, alt_screen: true, ..Modes::default() };
    rig.attached(&["draft"], modes);
    rig.hold(Modifiers { shift: true, ..Modifiers::default() });
    let editor = ("vim", b"\r".to_vec());
    let chat = (proto::PARKS_DRAFTS, keys::bracketed("\r"));
    let workbench = ("slc", b"\x1b[13;2u".to_vec());
    for (program, expected) in [editor.clone(), chat, workbench, editor] {
        rig.window(Notice::Sessions(vec![proto::SessionInfo { program: Some(program.into()), ..info("s") }]));
        rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
        assert_eq!(rig.inputs(), [expected], "{program}");
    }
}

#[test]
fn a_typed_key_goes_to_the_session_and_the_input_method_commits_too() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.key(&key('a'));
    rig.view.input_method("하".into(), None);
    assert_eq!(rig.view.ime.preedit, "하");
    rig.view.input_method(String::new(), Some("한".into()));
    assert_eq!(rig.inputs(), [b"a".to_vec(), "한".as_bytes().to_vec()]);
}

#[test]
fn a_key_not_the_terminals_is_left_to_the_window_system() {
    let rig = Rig::new(Start::New(None));
    let cmd = Modifiers { logo: true, ..Modifiers::default() };
    assert!(rig.view.takes_key(Keysym::C, &ctrl_shift()));
    assert!(!rig.view.takes_key(Keysym::t, &cmd));
}

#[test]
fn cmd_left_and_right_send_home_and_end_without_cmd() {
    let mut keys = bindings::Keymap::default();
    keys.set(bindings::Action::LineStart, vec![bindings::Combo::parse("Cmd+Left").unwrap()]);
    keys.set(bindings::Action::LineEnd, vec![bindings::Combo::parse("Cmd+Right").unwrap()]);
    let mut rig = Rig::with(Start::New(None), config::Config { keys, ..alone() });
    rig.attached(&["$ "], Modes::default());
    let cmd = Modifiers { logo: true, ..Modifiers::default() };
    assert!(rig.view.takes_key(Keysym::Left, &cmd), "not left to macOS");
    rig.hold(cmd);
    press_key(&mut rig, Keysym::Left);
    press_key(&mut rig, Keysym::Right);
    assert_eq!(rig.inputs(), [b"\x1b[H".to_vec(), b"\x1b[F".to_vec()]);
    rig.attached(&["$ "], Modes { app_cursor: true, kitty: 1, ..Modes::default() });
    rig.hold(cmd);
    press_key(&mut rig, Keysym::Left);
    assert_eq!(rig.inputs(), [b"\x1bOH".to_vec()], "as Home itself is, not as Cmd+Home");
}

#[test]
fn option_left_and_right_send_alt_b_and_alt_f() {
    let mut keys = bindings::Keymap::default();
    keys.set(bindings::Action::WordBack, vec![bindings::Combo::parse("Alt+Left").unwrap()]);
    keys.set(bindings::Action::WordForward, vec![bindings::Combo::parse("Alt+Right").unwrap()]);
    let mut rig = Rig::with(Start::New(None), config::Config { keys, ..alone() });
    rig.attached(&["$ "], Modes::default());
    rig.hold(Modifiers { alt: true, ..Modifiers::default() });
    press_key(&mut rig, Keysym::Left);
    press_key(&mut rig, Keysym::Right);
    assert_eq!(rig.inputs(), [b"\x1bb".to_vec(), b"\x1bf".to_vec()]);
    rig.attached(&["$ "], Modes { kitty: proto::kitty::ALL_AS_ESCAPES, ..Modes::default() });
    rig.hold(Modifiers { alt: true, ..Modifiers::default() });
    press_key(&mut rig, Keysym::Left);
    assert_eq!(rig.inputs(), [b"\x1b[98;3u".to_vec()], "as Alt+B itself is in the kitty protocol");
}

#[test]
fn the_line_editing_keys_send_ctrl_u_ctrl_k_and_alt_d() {
    let mut keys = bindings::Keymap::default();
    keys.set(bindings::Action::DeleteToLineStart, vec![bindings::Combo::parse("Cmd+Backspace").unwrap()]);
    keys.set(bindings::Action::DeleteToLineEnd, vec![bindings::Combo::parse("Cmd+Delete").unwrap()]);
    keys.set(bindings::Action::DeleteWordForward, vec![bindings::Combo::parse("Alt+Delete").unwrap()]);
    let mut rig = Rig::with(Start::New(None), config::Config { keys, ..alone() });
    rig.attached(&["$ "], Modes::default());
    rig.hold(Modifiers { logo: true, ..Modifiers::default() });
    press_key(&mut rig, Keysym::BackSpace);
    press_key(&mut rig, Keysym::Delete);
    rig.hold(Modifiers { alt: true, ..Modifiers::default() });
    press_key(&mut rig, Keysym::Delete);
    assert_eq!(rig.inputs(), [b"\x15".to_vec(), b"\x0b".to_vec(), b"\x1bd".to_vec()]);
    rig.attached(&["$ "], Modes { kitty: proto::kitty::DISAMBIGUATE, ..Modes::default() });
    rig.hold(Modifiers { logo: true, ..Modifiers::default() });
    press_key(&mut rig, Keysym::BackSpace);
    assert_eq!(rig.inputs(), [b"\x1b[117;5u".to_vec()], "as Ctrl+U itself is in the kitty protocol");
}

#[test]
fn clearing_the_history_asks_the_daemon_and_goes_back_to_the_live_screen() {
    let mut keys = bindings::Keymap::default();
    keys.set(bindings::Action::ClearHistory, vec![bindings::Combo::parse("Cmd+K").unwrap()]);
    let mut rig = Rig::with(Start::New(None), config::Config { keys, ..alone() });
    rig.attached(&["$ "], Modes::default());
    rig.hold(Modifiers { logo: true, ..Modifiers::default() });
    press_key(&mut rig, Keysym::k);
    let requests = rig.requests();
    assert!(requests.contains(&Request::ClearHistory), "{requests:?}");
    assert!(!requests.iter().any(|r| matches!(r, Request::Input(_))), "nothing typed to the program");
}

#[test]
fn a_key_and_the_pointer_bring_the_modifiers_held_with_them() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["hello world"], Modes { mouse: true, sgr_mouse: true, ..Modes::default() });
    let shift = Modifiers { shift: true, ..Modifiers::default() };
    rig.view.key(&key('V'), ctrl_shift());
    assert!(
        rig.view.effects().iter().any(|e| matches!(e, Effect::Paste(PasteSource::Clipboard))),
        "the terminal's own key, with no word of the modifiers before it"
    );
    rig.view.key(&key('v'), Modifiers::default());
    assert_eq!(rig.inputs(), [b"v".to_vec()], "and the same key without them is typed");
    let at = (100.0, 20.0);
    rig.view.pointer(at, Pointer::Press(Some(mouse::Button::Left)), shift);
    rig.view.pointer(at, Pointer::Release(Some(mouse::Button::Left)), shift);
    assert!(rig.inputs().is_empty(), "with Shift the press is the terminal's, not the program's");
    rig.view.pointer(at, Pointer::Press(Some(mouse::Button::Left)), Modifiers::default());
    rig.view.pointer(at, Pointer::Release(Some(mouse::Button::Left)), Modifiers::default());
    assert_eq!(rig.inputs().len(), 2, "without it the program hears the press and the release");
    rig.view.modifiers_changed(shift);
    rig.view.touch_down(1, at);
    rig.view.touch_up(1, 10);
    assert!(rig.inputs().is_empty(), "a finger goes by the modifiers last told");
}
