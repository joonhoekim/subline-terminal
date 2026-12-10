//! Finding, the command history and the command palette.

use super::*;

#[test]
fn the_terminals_keys_work_while_finding_and_paste_into_what_is_found() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes { bracketed_paste: true, ..Modes::default() });
    rig.hold(ctrl_shift());
    rig.key(&key('F'));
    rig.key(&key('V'));
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Paste(PasteSource::Clipboard))));
    rig.hold(Modifiers::default());
    rig.view.paste("ab".into());
    assert_eq!(rig.view.pane().find.as_ref().map(|f| f.query.as_str()), Some("ab"), "not bracketed, not the letter V");
    rig.hold(ctrl_shift());
    rig.key(&key('W'));
    assert!(rig.view.exited());
    assert!(rig.inputs().is_empty(), "nothing typed to the session");
}

#[test]
fn the_keys_of_finding_and_of_the_history_are_the_settings() {
    use bindings::{Combo, Local};
    let mut config = alone();
    config.keys.set_local(Local::FindOlder, vec![Combo::parse("F3").unwrap()]);
    config.keys.set_local(Local::HistoryCopy, vec![Combo::parse("Alt+C").unwrap()]);
    let mut rig = Rig::with(Start::New(None), config);
    rig.attached(&["$ "], Modes::default());
    rig.hold(ctrl_shift());
    rig.key(&key('F'));
    rig.hold(Modifiers::default());
    let right = rig.view.context().unwrap().right;
    assert_eq!(right, format!("F3 {} · ⇧⏎ {} · Esc {}", lang::t().find_older, lang::t().find_newer, lang::t().close));
    let found = |line| proto::Match { line, col: 0, len: 1 };
    rig.notice(Notice::Found(vec![found(0), found(1), found(2)]));
    let at = |rig: &Rig| rig.view.pane().find.as_ref().unwrap().current;
    press_key(&mut rig, Keysym::F3);
    assert_eq!(at(&rig), 1, "the key set goes on");
    rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    assert_eq!(at(&rig), 1, "Enter no longer does");
    rig.hold(Modifiers { shift: true, ..Modifiers::default() });
    rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    assert_eq!(at(&rig), 0, "the other way with its own key");
    rig.hold(Modifiers::default());
    press_key(&mut rig, Keysym::Escape);
    rig.view.open_history();
    rig.notice(Notice::History(vec![]));
    assert!(rig.view.context().unwrap().right.contains(&format!("⌥C {}", lang::t().copy_output)));
}

#[test]
fn a_command_of_the_history_is_copied_typed_again_or_opened_with_its_output() {
    let dir = std::env::temp_dir().join(format!("subline-terminal-output-{}", std::process::id()));
    // Safety: the tests of this file that open output are this one.
    unsafe { std::env::set_var("SUBLINE_TERMINAL_OUTPUT", &dir) };
    let config = config::Config { open_file: "subline-terminal-no-such-editor".into(), ..alone() };
    let mut rig = Rig::with(Start::New(None), config);
    rig.attached(&["$ "], Modes::default());
    let command = |line, text: &str| proto::Command { line, text: text.into(), status: Some(0), ms: Some(5), done: true, n: None };
    let copied = |rig: &mut Rig| rig.view.effects().into_iter().find_map(|e| if let Effect::Clipboard(text) = e { Some(text) } else { None });
    let ctrl = Modifiers { ctrl: true, ..Modifiers::default() };
    let open = |rig: &mut Rig| {
        rig.hold(Modifiers::default());
        rig.view.open_history();
        rig.notice(Notice::History(vec![command(2, "cargo test"), command(9, "ls")]));
        rig.drain();
        rig.hold(ctrl);
    };
    open(&mut rig);
    rig.key(&key('y'));
    assert_eq!(copied(&mut rig).as_deref(), Some("cargo test"), "the command alone");
    rig.key(&key('b'));
    assert_eq!(rig.requests(), [Request::CommandOutput { below: 2 }]);
    rig.notice(Notice::CommandOutput("ok\n".into()));
    assert_eq!(copied(&mut rig).as_deref(), Some("$ cargo test\nok\n"), "under its command");
    rig.key(&key('c'));
    rig.notice(Notice::CommandOutput("ok\n".into()));
    assert_eq!(copied(&mut rig).as_deref(), Some("ok\n"), "the output alone again after");

    // What an input method commits or a paste brings while the history has the keys is not the
    // session's.
    rig.view.typed("한".as_bytes().to_vec());
    rig.view.paste_clipboard();
    rig.view.paste("ls\rpwd".into());
    assert!(rig.inputs().is_empty() && rig.view.pane().command_history.is_some() && rig.view.pane().pending_paste.is_none());

    // Typed at the prompt, not run: only while the shell is in front.
    let name = rig.view.pane().name.clone();
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, program: Some("vim".into()), ..info(&name) }]));
    rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    assert!(rig.inputs().is_empty() && rig.view.pane().command_history.is_some(), "a program is in front");
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info(&name) }]));
    rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    assert_eq!(rig.inputs(), [b"cargo test".to_vec()]);
    assert!(rig.view.pane().command_history.is_none());

    // Opened: written to a file of its own.
    open(&mut rig);
    rig.hold(ctrl_shift());
    rig.key(&key('O'));
    assert_eq!(rig.requests(), [Request::CommandOutput { below: 2 }], "the chosen command's, from the history");
    rig.notice(Notice::CommandOutput("line one\nline two\n".into()));
    let written: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|f| f.path()).collect();
    assert_eq!(written.len(), 1);
    assert_eq!(std::fs::read_to_string(&written[0]).unwrap(), "line one\nline two\n");
    assert!(written[0].file_name().unwrap().to_string_lossy().starts_with(&format!("{name}-")));
    assert_eq!(copied(&mut rig), None, "not the clipboard");
    press_key(&mut rig, Keysym::Escape);
    rig.view.perform(bindings::Action::OpenScrollback);
    assert!(rig.requests().iter().any(|r| matches!(r, Request::Session(_, Act::Peek { offset: 0, .. }))));
    rig.notice(Notice::Peek { name: name.clone(), screen: Some(screen(&["$ cargo test", "ok", ""], Modes::default())) });
    let all: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|f| std::fs::read_to_string(f.path()).unwrap()).collect();
    assert!(all.contains(&"$ cargo test\nok\n".to_owned()), "{all:?}");
    std::fs::remove_dir_all(&dir).unwrap();

    // Not written: said on the window's line.
    std::fs::write(&dir, "").unwrap();
    rig.view.perform(bindings::Action::OpenScrollback);
    rig.notice(Notice::Peek { name, screen: Some(screen(&["$ cargo test", "ok", ""], Modes::default())) });
    let said = rig.view.shared.told.as_ref().map(|t| (t.words.clone(), t.tone)).expect("said");
    assert!(said.0.contains(&dir.display().to_string()) && said.1 == Tone::Alarm, "{said:?}");
    std::fs::remove_file(&dir).unwrap();
}

#[test]
fn up_and_down_go_round_the_command_history() {
    let mut rig = Rig::with(Start::New(None), alone());
    rig.attached(&["$ "], Modes::default());
    let command = |line, text: &str| proto::Command { line, text: text.into(), status: Some(0), ms: Some(5), done: true, n: None };
    rig.view.open_history();
    rig.notice(Notice::History(vec![command(2, "make"), command(5, "cargo test"), command(9, "ls")]));
    rig.drain();
    let selected = |rig: &Rig| rig.view.pane().command_history.as_ref().map(|h| h.selected);
    assert_eq!(selected(&rig), Some(0), "the newest");
    press_key(&mut rig, Keysym::Down);
    assert_eq!(selected(&rig), Some(2), "below the newest, the oldest");
    press_key(&mut rig, Keysym::Up);
    assert_eq!(selected(&rig), Some(0), "above the oldest, the newest");
    press_key(&mut rig, Keysym::Up);
    assert_eq!(selected(&rig), Some(1));
}

#[test]
fn an_empty_history_says_why_once_the_daemon_has_answered() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.open_history();
    assert!(rig.requests().contains(&Request::History));
    assert_eq!(rig.view.history_body(&rig.view.arrangement(), rig.view.panes.focus).unwrap().text, "", "not yet heard");
    rig.notice(Notice::History(vec![]));
    let said = rig.view.history_body(&rig.view.arrangement(), rig.view.panes.focus).unwrap().text;
    assert!(!said.is_empty() && lang::t().history_empty.starts_with(&said), "{said:?}");
}

#[test]
fn the_pointer_over_a_row_of_the_palette_lights_that_row() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.open_palette();
    let rows = rig.view.palette_rows().unwrap();
    let (i, labels) = rows.iter().find(|(i, _)| *i == 1).unwrap();
    let before = labels[0].bg;
    rig.pointer(middle(&rig, labels[0].rect), Pointer::Motion);
    assert_eq!(rig.view.pointer.hover, Some(Target::Palette(*i)));
    let lit = rig.view.palette_rows().unwrap().into_iter().find(|(k, _)| k == i).unwrap().1[0].bg;
    assert_ne!(lit, before);
    rig.pointer((0.0, 0.0), Pointer::Leave);
    assert_eq!(rig.view.palette_rows().unwrap().into_iter().find(|(k, _)| k == i).unwrap().1[0].bg, before);
}

#[test]
fn a_held_arrow_moves_through_the_palette_and_types_nothing() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.open_palette();
    rig.inputs();
    let down = Key { keysym: Keysym::Down, utf8: None };
    rig.key(&down);
    rig.key_repeat(&down);
    rig.key_repeat(&down);
    let commands = rig.view.palette.as_ref().unwrap();
    assert_eq!(commands.query, "");
    assert_eq!(commands.selected, 3);
    assert!(rig.inputs().is_empty());
}

#[test]
fn each_press_to_a_prompt_moves_one_prompt_however_soon_the_prompts_come() {
    let mut rig = Rig::new(Start::New(None));
    let mut screen = screen(&["line"; 10], Modes::default());
    screen.history = 100;
    rig.notice(Notice::Attached { name: "s".into() });
    rig.notice(Notice::Screen(screen));
    rig.drain();
    let prompts = || Notice::Prompts(vec![30, 60, 90]);
    let top = |rig: &Rig| rig.view.pane().offset + 9;
    rig.hold(ctrl_shift());
    rig.key(&key('Z'));
    rig.key(&key('Z'));
    assert_eq!(rig.requests().iter().filter(|r| matches!(r, Request::Prompts)).count(), 2, "each press asks");
    rig.notice(prompts());
    assert_eq!(top(&rig), 60, "two prompts up as the first answer comes");
    rig.notice(prompts());
    assert_eq!(top(&rig), 60, "the second answer moves no further");
    rig.key(&key('Z'));
    rig.notice(prompts());
    assert_eq!(top(&rig), 90, "one press, one prompt");
    rig.key(&key('X'));
    rig.key(&key('X'));
    rig.key(&key('X'));
    rig.notice(prompts());
    assert_eq!(rig.view.pane().offset, 0, "down past the last prompt is the bottom");
    rig.key(&key('Z'));
    rig.key(&key('X'));
    rig.notice(prompts());
    assert_eq!(rig.view.pane().offset, 0, "up and down again is where it was");
}
