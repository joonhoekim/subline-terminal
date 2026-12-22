//! Finding, the command history and the command palette.

use super::*;
use crate::config::Style;

const STYLED: [Style; 6] = [Style::Editorial, Style::Workstation, Style::Silence, Style::Garden, Style::Instrument, Style::Gameboy];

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
    let t = lang::t();
    assert_eq!(right, format!("F3 {} · ⇧⏎ {} · ^R {} · ^S {} · Esc {}", t.find_older, t.find_newer, t.find_regex, t.find_case, t.close));
    let found = |line| proto::Match { line, col: 0, len: 1 };
    rig.notice(Notice::Found(proto::Found { matches: vec![found(0), found(1), found(2)], why: None }));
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
fn find_looks_for_a_pattern_or_the_case_typed_and_opens_again_as_it_was() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    let toggle = |rig: &mut Rig| {
        rig.hold(ctrl_shift());
        rig.key(&key('F'));
        rig.hold(Modifiers::default());
    };
    let asked = |rig: &mut Rig| {
        rig.requests().into_iter().filter_map(|r| if let Request::Find { query, by } = r { Some((query, by.regex, by.case)) } else { None }).collect::<Vec<_>>()
    };
    let ctrl = |rig: &mut Rig, sym| {
        rig.hold(Modifiers { ctrl: true, ..Modifiers::default() });
        rig.key(&Key { keysym: sym, utf8: None });
        rig.hold(Modifiers::default());
    };
    toggle(&mut rig);
    rig.key(&key('a'));
    ctrl(&mut rig, Keysym::r);
    ctrl(&mut rig, Keysym::s);
    assert_eq!(asked(&mut rig), [("a".into(), false, false), ("a".into(), true, false), ("a".into(), true, true)], "looked for again at once");
    toggle(&mut rig);
    toggle(&mut rig);
    rig.key(&key('b'));
    assert_eq!(asked(&mut rig), [("b".into(), true, true)]);
}

fn command(line: usize, text: &str) -> proto::Command {
    proto::Command { line, text: text.into(), status: Some(0), ms: Some(5), done: true, n: None }
}

fn copied(rig: &mut Rig) -> Option<String> {
    rig.view.effects().into_iter().find_map(|e| if let Effect::Clipboard(text) = e { Some(text) } else { None })
}

fn history_in(style: config::Style) -> Rig {
    let mut rig = Rig::with(Start::New(None), config::Config { style, ..alone() });
    rig.attached(&["$ "], Modes::default());
    rig.view.open_history();
    rig.notice(Notice::History(vec![command(2, "cargo test"), command(9, "ls")]));
    rig.drain();
    rig
}

/// The history of `cargo test` and `ls` open on a shell, with Ctrl held.
fn history_open() -> Rig {
    let mut rig = history_in(config::Style::Classic);
    rig.hold(Modifiers { ctrl: true, ..Modifiers::default() });
    rig
}

#[test]
fn a_command_of_the_history_is_copied_alone() {
    let mut rig = history_open();
    rig.key(&key('y'));
    assert_eq!(copied(&mut rig).as_deref(), Some("cargo test"));
}

#[test]
fn a_command_of_the_history_is_copied_with_its_output_under_it() {
    let mut rig = history_open();
    rig.key(&key('b'));
    assert_eq!(rig.requests(), [Request::CommandOutput { below: 2 }]);
    rig.notice(Notice::CommandOutput("ok\n".into()));
    assert_eq!(copied(&mut rig).as_deref(), Some("$ cargo test\nok\n"));
}

#[test]
fn the_output_of_a_command_of_the_history_is_copied_alone() {
    let mut rig = history_open();
    rig.key(&key('c'));
    rig.notice(Notice::CommandOutput("ok\n".into()));
    assert_eq!(copied(&mut rig).as_deref(), Some("ok\n"));
}

#[test]
fn what_an_input_method_commits_or_a_paste_brings_while_the_history_has_the_keys_is_not_the_sessions() {
    let mut rig = history_open();
    rig.view.typed("한".as_bytes().to_vec());
    rig.view.paste_clipboard();
    rig.view.paste("ls\rpwd".into());
    assert!(rig.inputs().is_empty() && rig.view.pane().command_history.is_some() && rig.view.pane().pending_paste.is_none());
}

#[test]
fn a_command_of_the_history_is_typed_at_the_prompt_and_not_run_while_the_shell_is_in_front() {
    let mut rig = history_open();
    let name = rig.view.pane().name.clone();
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info(&name) }]));
    rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    assert_eq!(rig.inputs(), [b"cargo test".to_vec()]);
    assert!(rig.view.pane().command_history.is_none());
}

#[test]
fn a_command_of_the_history_is_not_typed_while_a_program_is_in_front() {
    let mut rig = history_open();
    let name = rig.view.pane().name.clone();
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, program: Some("vim".into()), ..info(&name) }]));
    rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    assert!(rig.inputs().is_empty() && rig.view.pane().command_history.is_some());
}

/// The tests that set `SUBLINE_TERMINAL_OUTPUT` take turns when they share a process.
static OUTPUT: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A window with the history open whose output files go to a folder of `test`'s own, which the
/// tests holding the guard share with no other.
fn output_in(test: &str) -> (Rig, std::path::PathBuf, std::sync::MutexGuard<'static, ()>) {
    let guard = OUTPUT.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("subline-terminal-output-{}-{test}", std::process::id()));
    // Safety: the tests that open output hold the guard.
    unsafe { std::env::set_var("SUBLINE_TERMINAL_OUTPUT", &dir) };
    let config = config::Config { open_file: "subline-terminal-no-such-editor".into(), ..alone() };
    let mut rig = Rig::with(Start::New(None), config);
    rig.attached(&["$ "], Modes::default());
    (rig, dir, guard)
}

#[test]
fn the_output_of_a_command_of_the_history_is_opened_from_a_file_of_its_own() {
    let (mut rig, dir, _guard) = output_in("history");
    rig.view.open_history();
    rig.notice(Notice::History(vec![command(2, "cargo test"), command(9, "ls")]));
    rig.drain();
    rig.hold(ctrl_shift());
    rig.key(&key('O'));
    assert_eq!(rig.requests(), [Request::CommandOutput { below: 2 }], "the chosen command's, from the history");
    rig.notice(Notice::CommandOutput("line one\nline two\n".into()));
    let written: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|f| f.path()).collect();
    assert_eq!(written.len(), 1);
    assert_eq!(std::fs::read_to_string(&written[0]).unwrap(), "line one\nline two\n");
    assert!(written[0].file_name().unwrap().to_string_lossy().starts_with(&format!("{}-", rig.view.pane().name)));
    assert_eq!(copied(&mut rig), None, "not the clipboard");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_scrollback_is_opened_from_a_file_of_its_own() {
    let (mut rig, dir, _guard) = output_in("scrollback");
    let name = rig.view.pane().name.clone();
    rig.view.perform(bindings::Action::OpenScrollback);
    assert!(rig.requests().iter().any(|r| matches!(r, Request::Session(_, Act::Peek { offset: 0, .. }))));
    rig.notice(Notice::Peek { name, screen: Some(screen(&["$ cargo test", "ok", ""], Modes::default())) });
    let all: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|f| std::fs::read_to_string(f.path()).unwrap()).collect();
    assert!(all.contains(&"$ cargo test\nok\n".to_owned()), "{all:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_output_that_cannot_be_written_is_said_on_the_windows_line() {
    let (mut rig, dir, _guard) = output_in("unwritable");
    let name = rig.view.pane().name.clone();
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
fn history_uses_the_editions_lettering_and_row_density_independently_of_terminal_zoom() {
    let sample = |rig: &Rig| {
        let a = rig.view.arrangement();
        let id = rig.view.panes.focus;
        let panel = rig.view.history_body(&a, id).unwrap();
        let labels = rig.view.history_rows(&a, id).unwrap().remove(0).labels;
        let Lettering::Text { size, mono: false } = labels[1].lettering else { panic!("not UI lettering") };
        (panel.rect.w, labels[1].rect.h, labels[3].rect.w, size)
    };
    let mut heights = Vec::new();
    for style in STYLED {
        let mut rig = history_in(style);
        rig.view.set_scale(1.25);
        let before = sample(&rig);
        rig.view.set_font_size(32.0);
        assert_eq!(sample(&rig), before);
        let expected = match style {
            Style::Gameboy | Style::Garden | Style::Editorial => 16.0,
            Style::Silence => 12.0,
            Style::Instrument => 13.0,
            _ => 14.0,
        };
        assert_eq!(before.3, expected * 1.25);
        heights.push(before.1);
    }
    assert!(heights[0] > heights[1], "Workstation fits more commands in the same space");
    assert!(heights[3] > heights[2] && heights[2] > heights[4], "Garden leaves more space than Silence; Instrument is the densest");
}

#[test]
fn gameboy_history_reverses_the_chosen_command_without_reversing_its_status_or_copy_button() {
    let mut rig = history_in(Style::Gameboy);
    rig.view.set_size((1600, 800));
    press_key(&mut rig, Keysym::Up);
    let p = &rig.view.shared.palette;
    let rows = rig.view.history_rows(&rig.view.arrangement(), rig.view.panes.focus).unwrap();
    let chosen = &rows[1].labels;
    let words: Vec<_> = chosen.iter().take(4).map(|l| l.text.as_str()).collect();
    assert_eq!(words, ["✓", "ls", "5ms", lang::t().copy]);
    assert_eq!((chosen[1].fg, chosen[1].bg), (p.background, p.foreground));
    assert_eq!((chosen[0].fg, chosen[3].fg, rows[0].labels[1].fg), (p.foreground, p.foreground, p.foreground));
}

#[test]
fn narrow_garden_history_leaves_out_the_vine_to_make_room_for_the_command() {
    let mut rig = history_in(Style::Garden);
    for (width, expected) in [(900, true), (90, false)] {
        rig.view.set_size((width, 400));
        let rows = rig.view.history_rows(&rig.view.arrangement(), rig.view.panes.focus).unwrap();
        let labels = &rows[0].labels;
        let leaf = labels.iter().find(|l| matches!(l.lettering, Lettering::Shape(crate::style::Shape::Leaf)));
        assert_eq!(leaf.is_some(), expected);
        if let Some(leaf) = leaf {
            assert!(leaf.rect.right() <= labels[0].rect.x, "the leaf stays before the status");
            assert_eq!(leaf.fg, rig.view.shared.palette.rgb(tui::GREEN));
        }
    }
}

#[test]
fn instrument_history_aligns_durations_even_for_an_unfinished_command() {
    let mut rig = history_in(Style::Instrument);
    rig.notice(Notice::History(vec![proto::Command { done: false, ms: None, status: None, ..command(1, "make") }, command(2, "ls")]));
    let rows = rig.view.history_rows(&rig.view.arrangement(), rig.view.panes.focus).unwrap();
    let a = &rows[0].labels[2];
    let b = &rows[1].labels[2];
    assert_ne!(a.text, b.text);
    assert_eq!((a.rect.x, a.rect.w), (b.rect.x, b.rect.w));
    assert!(matches!(b.lettering, Lettering::Text { mono: true, .. }) && b.bold);
}

#[test]
fn classic_history_keeps_its_cell_lettering_and_row_height() {
    let mut rig = history_in(config::Style::Classic);
    for size in [12.0, 24.0] {
        rig.view.set_font_size(size);
        let row = rig.view.history_rows(&rig.view.arrangement(), rig.view.panes.focus).unwrap().remove(0);
        assert!(row.labels.iter().all(|l| matches!(l.lettering, Lettering::Cell)));
        assert_eq!(row.labels[1].rect.h, (rig.view.shared.fonts.cell_height * 1.5).round());
    }
}

#[test]
fn the_copy_edge_in_styled_history_separates_copying_from_going_to_a_command() {
    for style in STYLED {
        let mut rig = history_in(style);
        rig.view.set_scale(1.25);
        rig.notice(Notice::Screen(Screen { history: 100, ..screen(&["$ "], Modes::default()) }));
        rig.drain();
        let labels = rig.view.history_rows(&rig.view.arrangement(), rig.view.panes.focus).unwrap().remove(1).labels;
        let copy = labels[3].rect;
        let edge = (copy.x as f64 / rig.view.shared.scale, middle(&rig, copy).1);
        let before = (edge.0 - 0.25, edge.1);
        assert_eq!(rig.view.history_hit(before), Some((1, false)));
        assert_eq!(rig.view.history_hit(edge), Some((1, true)));
        assert_eq!(rig.view.history_hit((copy.right() as f64 / rig.view.shared.scale, edge.1)), None);
        left_press(&mut rig, edge);
        left_release(&mut rig, edge);
        assert_eq!(rig.requests(), [Request::CommandOutput { below: 9 }]);
        assert_eq!(rig.view.pane().command_history.as_ref().unwrap().selected, 0);
        left_press(&mut rig, before);
        assert!(rig.view.pane().command_history.is_none());
        assert_eq!(rig.view.pane().history.offset(), 9);
    }
}

#[test]
fn hover_and_press_light_the_history_row_or_its_copy_button_without_moving_the_selection() {
    for style in STYLED {
        let mut rig = history_in(style);
        let row = |rig: &Rig| rig.view.history_rows(&rig.view.arrangement(), rig.view.panes.focus).unwrap().remove(1).labels;
        let plain = row(&rig);
        let command = middle(&rig, plain[1].rect);
        let copy = middle(&rig, plain[3].rect);
        rig.pointer(command, Pointer::Motion);
        assert_eq!(rig.view.pointer.hover, Some(Target::History(1, false)));
        assert_ne!(row(&rig)[1].bg, plain[1].bg);
        assert_eq!(row(&rig)[3].bg, plain[3].bg);
        rig.pointer(copy, Pointer::Motion);
        assert_eq!(rig.view.pointer.hover, Some(Target::History(1, true)));
        let over = row(&rig)[3].bg;
        assert_ne!(over, plain[3].bg);
        left_press(&mut rig, copy);
        assert_ne!(row(&rig)[3].bg, over);
        left_release(&mut rig, copy);
        rig.pointer(copy, Pointer::Leave);
        assert_eq!(row(&rig)[1].bg, plain[1].bg);
        assert_eq!(row(&rig)[3].bg, plain[3].bg);
        assert_eq!(rig.view.pane().command_history.as_ref().unwrap().selected, 0);
    }
}

#[test]
fn a_small_history_never_paints_or_takes_a_row_outside_its_panel() {
    for style in STYLED {
        let mut rig = history_in(style);
        rig.view.set_scale(1.25);
        for (width, height) in [(72, 160), (200, 1)] {
            rig.view.set_size((width, height));
            let a = rig.view.arrangement();
            let id = rig.view.panes.focus;
            let panel = rig.view.history_body(&a, id).unwrap().rect;
            let rows = rig.view.history_rows(&a, id).unwrap();
            assert_eq!(rows.is_empty(), height == 1);
            for row in rows {
                for label in row.labels {
                    let r = label.rect;
                    assert!(r.w >= 0.0 && r.h >= 0.0 && r.x >= panel.x && r.y >= panel.y);
                    assert!(r.right() <= panel.right() + 0.001 && r.bottom() <= panel.bottom() + 0.001);
                }
            }
            assert_eq!(rig.view.history_hit((panel.x as f64 / 1.25, panel.bottom() as f64 / 1.25)), None);
        }
    }
}

#[test]
fn a_short_styled_history_leaves_the_output_above_it_visible() {
    for style in STYLED {
        let mut rig = history_in(style);
        let a = rig.view.arrangement();
        let id = rig.view.panes.focus;
        let panel = rig.view.history_body(&a, id).unwrap().rect;
        let rows = rig.view.history_rows(&a, id).unwrap();
        assert_eq!(panel.y, rows.last().unwrap().labels[1].rect.y);
        assert_eq!(panel.bottom(), rows[0].labels[1].rect.bottom());
        let outside = (middle(&rig, panel).0, panel.y as f64 / rig.view.shared.scale - 1.0);
        left_press(&mut rig, outside);
        assert!(rig.view.pane().command_history.is_none());
    }
}

#[test]
fn a_history_too_short_to_draw_still_takes_its_keys() {
    for style in STYLED {
        let mut rig = history_in(style);
        rig.view.set_size((240, 1));
        press_key(&mut rig, Keysym::Up);
        rig.hold(Modifiers { ctrl: true, ..Modifiers::default() });
        rig.key(&key('y'));
        assert_eq!(copied(&mut rig).as_deref(), Some("ls"));
        press_key(&mut rig, Keysym::Escape);
        assert!(rig.view.pane().command_history.is_none());
    }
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
fn gameboy_palette_moves_its_stepped_pointer_and_reverse_video_with_the_selection() {
    let mut rig = Rig::with(Start::New(None), config::Config { style: Style::Gameboy, ..alone() });
    rig.view.open_palette();
    press_key(&mut rig, Keysym::Down);
    let found = rig.view.palette.as_ref().unwrap().found();
    let rows = rig.view.palette_rows().unwrap();
    let p = &rig.view.shared.palette;
    for i in [0, 1] {
        let labels = &rows.iter().find(|(index, _)| *index == i).unwrap().1;
        assert_eq!(labels[1].text, found[i].0.words);
        assert_eq!((labels[0].bg, labels[2].bg), (p.background, p.background));
        let chosen = i == 1;
        assert_eq!((labels[1].bg, labels[1].fg), if chosen { (p.foreground, p.background) } else { (p.background, p.foreground) });
        let mid = labels[0].rect.y + labels[0].rect.h / 2.0;
        let marker: Vec<_> = labels[3..].iter().filter(|l| l.rect.right() <= labels[1].rect.x && l.rect.y <= mid && mid < l.rect.bottom()).collect();
        if chosen {
            assert_eq!(marker.len(), 3);
            assert!(marker.windows(2).all(|pair| pair[0].rect.right() == pair[1].rect.x && pair[0].rect.h > pair[1].rect.h));
        } else {
            assert_eq!(marker.len(), 1);
            assert_eq!(marker[0].rect.w, marker[0].rect.h);
        }
    }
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
    let top = |rig: &Rig| rig.view.pane().history.offset() + 9;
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
    assert_eq!(rig.view.pane().history.offset(), 0, "down past the last prompt is the bottom");
    rig.key(&key('Z'));
    rig.key(&key('X'));
    rig.notice(prompts());
    assert_eq!(rig.view.pane().history.offset(), 0, "up and down again is where it was");
}

#[test]
fn a_styled_command_is_only_active_inside_its_painted_row() {
    for style in STYLED {
        let mut rig = Rig::with(Start::New(None), config::Config { style, ..alone() });
        rig.view.set_size((1400, 720));
        rig.view.set_scale(1.25);
        rig.view.act(bindings::Action::Palette);
        let (i, labels) = rig.view.palette_rows().unwrap().remove(0);
        let rect = labels[0].rect;
        let inside = middle(&rig, rect);
        rig.pointer(inside, Pointer::Motion);
        assert_eq!(rig.view.pointer.hover, Some(Target::Palette(i)));
        rig.pointer(((rect.right() + 1.0) as f64 / 1.25, inside.1), Pointer::Motion);
        assert_eq!(rig.view.pointer.hover, None);
    }
}

#[test]
fn what_is_looked_for_shows_on_a_line_too_narrow_for_the_keys() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.perform(bindings::Action::Find);
    rig.view.paste("needle".into());
    let cell = rig.view.shared.fonts.cell_width;
    let shown = |cells: f32| {
        let labels = rig.view.line_labels(&rig.view.context_of(context::Line::Find, rig.view.panes.focus), Rect::new(0.0, 0.0, cells * cell, 20.0));
        (labels[1].rect.w / cell, labels.len())
    };
    let (narrow, wide) = (shown(45.0), shown(200.0));
    assert!(narrow.0 >= 15.0, "the words have {} cells", narrow.0);
    assert_eq!((narrow.1, wide.1), (2, 3), "the keys show where there is room");
}
