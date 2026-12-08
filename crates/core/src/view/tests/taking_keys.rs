//! What a key goes to: each thing that takes the keys, and which takes them when two are up.

use super::*;

fn enter() -> Key {
    Key { keysym: Keysym::Return, utf8: Some("\r".into()) }
}

fn escape() -> Key {
    Key { keysym: Keysym::Escape, utf8: Some("\x1b".into()) }
}

fn shift_alone() -> Key {
    Key { keysym: Keysym::Shift_L, utf8: None }
}

/// A window on session `s`, whose screen has a link on it.
fn shown() -> Rig {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["see https://example.com", "$ "], Modes::default());
    rig
}

fn with_hints(rig: &mut Rig) {
    rig.view.perform(bindings::Action::Hints);
    assert!(rig.view.pane().hints.is_some());
}

fn with_paste_asked(rig: &mut Rig) {
    rig.view.paste("a\nb".into());
    assert!(rig.view.pane().pending_paste.is_some());
}

#[test]
fn a_key_goes_to_the_session_when_nothing_else_has_the_keys() {
    let mut rig = shown();
    rig.key(&key('x'));
    assert_eq!(rig.inputs(), [b"x".to_vec()]);
    rig.key(&shift_alone());
    assert!(rig.inputs().is_empty(), "a modifier alone is no input");
}

#[test]
fn a_paste_asked_about_takes_the_next_key_and_a_modifier_alone_is_not_one() {
    let mut rig = shown();
    with_paste_asked(&mut rig);
    rig.key(&shift_alone());
    assert!(rig.view.pane().pending_paste.is_some(), "Shift alone answers nothing");
    rig.key(&key('x'));
    assert!(rig.view.pane().pending_paste.is_none() && rig.inputs().is_empty(), "let go, and the key not typed");
    with_paste_asked(&mut rig);
    rig.key(&enter());
    assert_eq!(rig.inputs(), [b"a\rb".to_vec()], "Enter pastes, and is not typed after");
}

#[test]
fn hints_take_the_next_key_and_a_modifier_alone_is_not_one() {
    let mut rig = shown();
    with_hints(&mut rig);
    rig.key(&shift_alone());
    assert!(rig.view.pane().hints.is_some(), "Shift alone picks nothing");
    rig.key(&escape());
    assert!(rig.view.pane().hints.is_none() && rig.inputs().is_empty(), "stopped, and the key not typed");
}

#[test]
fn selecting_with_the_keys_takes_them_but_its_own_and_the_fonts() {
    let mut rig = shown();
    rig.view.toggle_select();
    let at = rig.view.pane().select.clone().unwrap().cursor;
    press_key(&mut rig, Keysym::Up);
    assert_ne!(rig.view.pane().select.clone().unwrap().cursor, at, "the arrow moves its cursor");
    rig.hold(ctrl_shift());
    rig.key(&key('P'));
    assert!(rig.view.palette.is_none() && rig.view.pane().select.is_some(), "the terminal's other keys do nothing");
    let size = rig.view.font_size;
    rig.key(&key('+'));
    assert!(rig.view.font_size > size, "the font's do");
    rig.hold(Modifiers::default());
    assert!(rig.inputs().is_empty());
}

#[test]
fn a_page_over_the_window_takes_the_keys() {
    let mut rig = shown();
    rig.view.open_settings();
    rig.requests();
    rig.key(&escape());
    assert!(rig.view.page.is_none() && rig.inputs().is_empty(), "Esc closes it, and is not typed");
    rig.view.open_settings();
    rig.requests();
    rig.key(&key('x'));
    assert!(rig.view.page.is_some() && rig.inputs().is_empty(), "nor is a letter");
}

#[test]
fn the_palette_takes_the_keys() {
    let mut rig = shown();
    rig.view.open_palette();
    rig.key(&key('x'));
    assert_eq!(rig.view.palette.as_ref().map(|p| p.query.as_str()), Some("x"));
    assert!(rig.inputs().is_empty());
}

#[test]
fn the_command_history_takes_the_keys_and_no_text() {
    let mut rig = shown();
    rig.view.open_history();
    rig.requests();
    rig.key(&key('x'));
    assert!(rig.view.pane().command_history.is_some() && rig.inputs().is_empty());
    rig.key(&escape());
    assert!(rig.view.pane().command_history.is_none() && rig.inputs().is_empty());
}

#[test]
fn the_list_with_the_keys_takes_them_while_it_shows() {
    let mut rig = beside_sidebar(&["other"]);
    rig.view.side_focus();
    rig.requests();
    press_key(&mut rig, Keysym::Down);
    let asked = rig.requests();
    assert!(asked.iter().any(|r| matches!(r, Request::Session(proto::Target::Name(name), Act::Peek { .. }) if name == "other")), "{asked:?}");
    rig.key(&key('x'));
    assert!(rig.inputs().is_empty(), "typed into its search");
}

#[test]
fn sizing_the_panes_takes_the_keys_and_another_key_ends_it_unheard() {
    let (mut rig, ..) = three_panes();
    rig.view.start_resizing();
    rig.requests();
    let before = rig.view.reopen_args();
    press_key(&mut rig, Keysym::Left);
    assert!(rig.view.resize.on);
    assert_ne!(rig.view.reopen_args(), before, "the arrow moved a border");
    rig.key(&shift_alone());
    assert!(rig.view.resize.on, "a modifier alone does not end it");
    rig.key(&key('x'));
    assert!(!rig.view.resize.on && rig.inputs().is_empty());
}

#[test]
fn an_ended_session_takes_no_key_but_enter_and_the_terminals_own() {
    let mut rig = beside_sidebar(&["other"]);
    rig.notice(Notice::Exited(Exit { code: Some(0) }));
    rig.requests();
    rig.key(&key('x'));
    assert!(rig.requests().is_empty(), "nothing typed, nothing asked");
    rig.hold(ctrl_shift());
    rig.key(&key('P'));
    rig.hold(Modifiers::default());
    assert!(rig.view.palette.is_some(), "the terminal's own keys go on");
    rig.key(&escape());
    rig.key(&enter());
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("other"), "Enter clears it away");
}

#[test]
fn finding_takes_the_keys_but_the_terminals_own() {
    let mut rig = shown();
    rig.view.perform(bindings::Action::Find);
    rig.key(&key('x'));
    assert_eq!(rig.view.pane().find.as_ref().map(|f| f.query.as_str()), Some("x"));
    rig.hold(ctrl_shift());
    rig.key(&key('P'));
    rig.hold(Modifiers::default());
    assert!(rig.view.palette.is_some(), "the terminal's own keys go on");
    assert!(rig.inputs().is_empty());
}

#[test]
fn a_paste_asked_about_then_hints_then_selecting_take_a_key_before_a_page_does() {
    // A paste asked about before hints, hints before selecting.
    let mut rig = shown();
    with_hints(&mut rig);
    with_paste_asked(&mut rig);
    rig.key(&key('x'));
    assert!(rig.view.pane().pending_paste.is_none() && rig.view.pane().hints.is_some(), "the paste's question first");

    let mut rig = shown();
    rig.view.toggle_select();
    with_hints(&mut rig);
    rig.key(&escape());
    assert!(rig.view.pane().hints.is_none() && rig.view.pane().select.is_some(), "then the hints");

    // Selecting before a page over the window.
    let mut rig = shown();
    rig.view.toggle_select();
    rig.view.open_settings();
    rig.key(&escape());
    assert!(rig.view.pane().select.is_none() && rig.view.page.is_some(), "selecting, though a page is over it");
    rig.key(&escape());
    assert!(rig.view.page.is_none());
}

#[test]
fn of_the_windows_and_the_panes_the_page_then_the_palette_then_the_history_take_a_key() {
    let mut rig = shown();
    rig.view.open_palette();
    rig.view.open_settings();
    rig.key(&escape());
    assert!(rig.view.page.is_none() && rig.view.palette.is_some(), "the page before the palette");

    // The history before sizing the panes, which is before finding.
    let (mut rig, ..) = three_panes();
    rig.view.start_resizing();
    rig.view.open_history();
    rig.key(&escape());
    assert!(rig.view.pane().command_history.is_none() && rig.view.resize.on, "the history, though the keys size the panes");
    rig.view.perform(bindings::Action::Find);
    rig.key(&key('x'));
    assert!(!rig.view.resize.on && rig.view.pane().find.as_ref().is_some_and(|f| f.query.is_empty()), "sizing, not finding");
    assert!(rig.inputs().is_empty());
}

#[test]
fn finding_in_an_ended_session_takes_no_key_though_its_line_shows() {
    let mut rig = shown();
    rig.notice(Notice::Exited(Exit { code: Some(0) }));
    rig.view.perform(bindings::Action::Find);
    assert!(rig.view.context().is_some_and(|c| c.words.contains('▏')), "the line is the one finding types on");
    rig.key(&key('x'));
    assert_eq!(rig.view.pane().find.as_ref().map(|f| f.query.as_str()), Some(""), "the ended session takes the key");
    assert!(rig.inputs().is_empty());
}

#[test]
fn a_key_let_go_is_heard_by_a_program_that_asked_unless_a_page_has_the_keys() {
    let asked = Modes { kitty: proto::kitty::EVENT_TYPES | proto::kitty::ALL_AS_ESCAPES, ..Modes::default() };
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], asked);
    rig.key_release(&key('x'));
    assert_eq!(rig.inputs().len(), 1, "to the session");
    rig.view.perform(bindings::Action::Find);
    rig.key_release(&key('x'));
    assert_eq!(rig.inputs().len(), 1, "and while finding");
    rig.view.open_settings();
    rig.requests();
    rig.key_release(&key('x'));
    assert!(rig.inputs().is_empty(), "not under a page");
}

#[test]
fn what_takes_the_keys_alone_is_what_the_focused_panes_line_is_up_for() {
    type Up = fn(&mut Rig);
    let ups: [(Up, KeysTo, Option<Line>); 9] = [
        (|_| {}, KeysTo::Session, None),
        (with_paste_asked, KeysTo::PendingPaste, Some(Line::Paste)),
        (with_hints, KeysTo::Hints, Some(Line::Hints)),
        (|rig| rig.view.toggle_select(), KeysTo::Select, Some(Line::Select)),
        (|rig| rig.view.open_settings(), KeysTo::Page, None),
        (|rig| rig.view.open_palette(), KeysTo::Palette, Some(Line::Palette)),
        (|rig| rig.view.open_history(), KeysTo::History, Some(Line::History)),
        (|rig| rig.notice(Notice::Exited(Exit { code: Some(0) })), KeysTo::Ended, Some(Line::Ended)),
        (
            |rig| {
                rig.view.perform(bindings::Action::Find);
            },
            KeysTo::Find,
            Some(Line::Find),
        ),
    ];
    for (up, keys, line) in ups {
        let mut rig = shown();
        up(&mut rig);
        assert_eq!((rig.view.keys_to(), rig.view.line()), (keys, line));
    }
    let (mut rig, ..) = three_panes();
    rig.view.start_resizing();
    assert_eq!((rig.view.keys_to(), rig.view.line()), (KeysTo::Resize, Some(Line::Resize)));
    let mut rig = beside_sidebar(&["other"]);
    rig.view.side_focus();
    assert_eq!((rig.view.keys_to(), rig.view.line()), (KeysTo::Sidebar, Some(Line::ListKeys)));
}

// TODO(미결): with two up, the line that shows is not always of what takes the keys.
#[test]
fn of_two_up_the_line_shown_is_the_lines_own_first_and_not_always_what_takes_the_keys() {
    let mut rig = shown();
    rig.view.toggle_select();
    with_hints(&mut rig);
    assert_eq!((rig.view.keys_to(), rig.view.line()), (KeysTo::Hints, Some(Line::Select)));

    let mut rig = shown();
    rig.notice(Notice::Exited(Exit { code: Some(0) }));
    rig.view.perform(bindings::Action::Find);
    assert_eq!((rig.view.keys_to(), rig.view.line()), (KeysTo::Ended, Some(Line::Find)));

    let (mut rig, ..) = three_panes();
    rig.notice(Notice::Screen(screen(&["see https://example.com", "$ "], Modes::default())));
    rig.view.start_resizing();
    with_hints(&mut rig);
    assert_eq!((rig.view.keys_to(), rig.view.line()), (KeysTo::Hints, Some(Line::Resize)));
    rig.key(&escape());
    rig.view.open_history();
    assert_eq!((rig.view.keys_to(), rig.view.line()), (KeysTo::History, Some(Line::Resize)));
}
