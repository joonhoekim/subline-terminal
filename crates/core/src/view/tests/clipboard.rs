//! Pasting, and the primary selection.

use super::*;

#[test]
fn pasted_text_ends_lines_in_cr_and_is_bracketed_when_asked() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes { bracketed_paste: true, ..Modes::default() });
    rig.view.paste("a\nb\x1b[201~\x07\tc".into());
    assert_eq!(rig.inputs(), [b"\x1b[200~a\rb[201~\tc\x1b[201~".to_vec()], "no control character but the tab and the line's end");
}

#[test]
fn characters_that_show_nothing_are_taken_out_of_a_paste_and_the_window_says_so() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.paste("cu\u{200b}rl \u{202e}👩\u{200d}💻".into());
    assert_eq!(rig.inputs(), ["curl 👩\u{200d}💻".as_bytes()], "a joined emoji stays one");
    assert_eq!(rig.view.context().unwrap().words, (lang::t().hidden_removed)(2));

    rig.view.paste("a\u{200b}\nb".into());
    let asked = rig.view.context().unwrap().words;
    assert!(asked.contains(&(lang::t().hidden_removed)(1)), "in the question: {asked}");
    rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    assert_eq!(rig.inputs(), [b"a\rb".to_vec()]);

    rig.view.shared.config.strip_hidden = false;
    rig.view.paste("a\u{200b}b".into());
    assert_eq!(rig.inputs(), ["a\u{200b}b".as_bytes()], "paste.strip_hidden");
}

#[test]
fn many_lines_are_asked_about_before_they_go_to_a_program_that_would_run_each() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.paste("one line".into());
    assert_eq!(rig.inputs(), [b"one line".to_vec()]);
    rig.view.paste("rm -rf a\nrm -rf b\n".into());
    assert!(rig.inputs().is_empty(), "held back");
    let context = rig.view.context().unwrap();
    assert_eq!((context.words.as_str(), context.tone), (format!("{} · rm -rf a", (lang::t().paste_ask)(2)).as_str(), Tone::Alarm));
    rig.key(&key('y'));
    assert!(rig.inputs().is_empty() && rig.view.context().is_none(), "another key lets it go, and is not typed");
    rig.view.paste("a\nb".into());
    rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    assert_eq!(rig.inputs(), [b"a\rb".to_vec()], "Enter pastes it, and is not typed after");
    // A middle click's text is not asked about, nor text for a program that takes it as pasted.
    rig.view.paste_primary();
    rig.view.paste("a\nb".into());
    assert_eq!(rig.inputs(), [b"a\rb".to_vec()]);
    rig.view.paste_clipboard();
    rig.notice(Notice::Screen(screen(&["$ "], Modes { bracketed_paste: true, ..Modes::default() })));
    rig.view.paste("a\nb".into());
    assert_eq!(rig.inputs(), [b"\x1b[200~a\rb\x1b[201~".to_vec()]);
    let config = config::Config { paste_confirm: config::PasteConfirm::Multiline, ..alone() };
    let mut rig = Rig::with(Start::New(None), config);
    rig.attached(&["$ "], Modes { bracketed_paste: true, ..Modes::default() });
    rig.view.paste("a\nb".into());
    assert!(rig.inputs().is_empty(), "asked even of a program that brackets");
}

#[test]
fn where_the_system_has_no_primary_selection_the_view_keeps_it_and_pastes_it() {
    let kept = Kept::default();
    let able = || Abilities { primary: Primary::Kept(kept.clone()) };
    let mut rig = Rig::able(Start::New(None), config::Config::default(), able());
    rig.attached(&["hello world"], Modes::default());
    let (cw, ch) = (rig.view.shared.fonts.cell_width as f64 / 2.0, rig.view.shared.fonts.cell_height as f64 / 2.0);
    let origin = rig.view.cell_grid().origin;
    let at = |col: f64| (origin.0 as f64 / 2.0 + (col + 0.5) * cw, origin.1 as f64 / 2.0 + 0.5 * ch);
    let middle = |rig: &mut Rig| {
        rig.pointer(at(8.0), Pointer::Press(Some(mouse::Button::Middle)));
        rig.pointer(at(8.0), Pointer::Release(Some(mouse::Button::Middle)));
    };
    middle(&mut rig);
    assert!(rig.inputs().is_empty() && rig.view.effects().iter().all(|e| !matches!(e, Effect::Paste(_))), "nothing selected yet, and the window is not asked");
    rig.pointer(at(0.0), Pointer::Press(Some(mouse::Button::Left)));
    rig.pointer(at(4.0), Pointer::Motion);
    rig.pointer(at(4.0), Pointer::Release(Some(mouse::Button::Left)));
    let effects = rig.view.effects();
    assert!(effects.iter().all(|e| !matches!(e, Effect::Primary(_))), "{effects:?}");
    assert_eq!(rig.view.probe_state().primary.as_deref(), Some("hello"));
    middle(&mut rig);
    assert_eq!(rig.inputs(), [b"hello".to_vec()], "pasted by the view");
    assert!(rig.view.effects().iter().all(|e| !matches!(e, Effect::Paste(_))));

    let mut other = Rig::able(Start::New(None), config::Config::default(), able());
    other.attached(&["$ "], Modes::default());
    middle(&mut other);
    assert_eq!(other.inputs(), [b"hello".to_vec()], "and by another window given the same one");
    assert_eq!(other.view.probe_state().primary, None, "which did not select it");
}

#[test]
fn where_the_system_has_a_primary_selection_the_window_sets_and_reads_it() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["hello world"], Modes::default());
    let (cw, ch) = (rig.view.shared.fonts.cell_width as f64 / 2.0, rig.view.shared.fonts.cell_height as f64 / 2.0);
    let origin = rig.view.cell_grid().origin;
    let at = |col: f64| (origin.0 as f64 / 2.0 + (col + 0.5) * cw, origin.1 as f64 / 2.0 + 0.5 * ch);
    rig.pointer(at(0.0), Pointer::Press(Some(mouse::Button::Left)));
    rig.pointer(at(4.0), Pointer::Motion);
    rig.pointer(at(4.0), Pointer::Release(Some(mouse::Button::Left)));
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Primary(text) if text == "hello")));
    assert_eq!(rig.view.probe_state().primary.as_deref(), Some("hello"));
    rig.pointer(at(8.0), Pointer::Press(Some(mouse::Button::Middle)));
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Paste(PasteSource::Primary))));
    assert!(rig.inputs().is_empty(), "until the window brings the text");
}
