//! What is on a pane's screen: links, hints, selecting with the keys, the mouse, pictures.

use super::*;

#[test]
fn a_link_goes_to_the_desktop_unless_the_settings_name_a_program() {
    let opened = |view: &mut View| view.effects().into_iter().filter(|e| matches!(e, Effect::Open(_))).count();
    let mut rig = Rig::new(Start::New(None));
    rig.view.effects();
    rig.view.shared.open("https://example.com");
    assert_eq!(opened(&mut rig.view), 1);
    // In a program the settings name, the window is asked to run it and not the desktop.
    let config = config::Config { open_url: "subline-terminal-no-such-browser {}".into(), ..alone() };
    let mut rig = Rig::with(Start::New(None), config);
    rig.view.effects();
    rig.view.shared.open("https://example.com");
    let effects = rig.view.effects();
    assert!(!effects.iter().any(|e| matches!(e, Effect::Open(_))), "{effects:?}");
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::Run { setting: "open.url", words } if words[..] == ["subline-terminal-no-such-browser", "https://example.com"])),
        "{effects:?}"
    );
}

#[test]
fn a_path_written_in_the_sessions_folder_is_underlined_under_the_pointer_and_opens_at_its_place() {
    let dir = std::env::temp_dir().join(format!("subline-terminal-links-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/main.rs"), "").unwrap();
    let config = config::Config { open_file: "subline-terminal-no-such-editor {}:{line}".into(), ..alone() };
    let mut rig = Rig::with(Start::New(None), config);
    rig.attached(&["`src/main.rs:12`에", "src/gone.rs"], Modes::default());
    let name = rig.view.pane().name.clone();
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, cwd: Some(dir.to_string_lossy().into()), ..info(&name) }]));
    let l = rig.view.cell_grid();
    let point = |row: f32, col: f32| ((l.origin.0 + col * l.cell.0) as f64 / 2.0, (l.origin.1 + row * l.cell.1) as f64 / 2.0);
    rig.pointer(point(0.5, 5.5), Pointer::Motion);
    let link = rig.view.pane().link_under.clone().expect("the path under the pointer");
    assert_eq!((link.target.as_str(), link.place), (dir.join("src/main.rs").to_str().unwrap(), Some((12, None))));
    assert_eq!(link.cells.len(), "src/main.rs:12".len(), "the path and its place, not the backticks or the particle");
    rig.pointer(point(1.5, 2.5), Pointer::Motion);
    assert_eq!(rig.view.pane().link_under, None, "no such file, no link");
    rig.pointer(point(0.5, 5.5), Pointer::Motion);
    assert!(rig.view.pane().link_under.is_some());
    rig.hold(Modifiers { ctrl: true, ..Modifiers::default() });
    rig.view.effects();
    rig.pointer(point(0.5, 5.5), Pointer::Press(Some(mouse::Button::Left)));
    let effects = rig.view.effects();
    assert!(!effects.iter().any(|e| matches!(e, Effect::Open(_))), "to the settings' editor, not the desktop");
    let ran = effects.iter().find_map(|e| if let Effect::Run { setting, words } = e { Some((*setting, words.clone())) } else { None });
    let (setting, words) = ran.expect("the window is asked to run it");
    assert_eq!(setting, "open.file");
    assert_eq!(words, ["subline-terminal-no-such-editor".to_owned(), format!("{}:12", dir.join("src/main.rs").display())]);
    assert!(rig.view.shared.told.is_none());
    rig.view.failed("open.file: nowhere: not found".into());
    let told = rig.view.shared.told.as_ref().expect("said on the window's line");
    assert_eq!((told.words.as_str(), told.tone), ("open.file: nowhere: not found", Tone::Alarm));
    rig.notice(Notice::Screen(screen(&["other"], Modes::default())));
    assert_eq!(rig.view.pane().link_under, None, "the screen changed under it");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ctrl_click_opens_a_link_where_the_program_takes_the_mouse_and_the_rest_goes_to_it() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["see https://x.org", "nothing here"], Modes { mouse: true, sgr_mouse: true, ..Modes::default() });
    let l = rig.view.cell_grid();
    let point = |row: f32, col: f32| ((l.origin.0 + col * l.cell.0) as f64 / 2.0, (l.origin.1 + row * l.cell.1) as f64 / 2.0);
    rig.hold(Modifiers { ctrl: true, ..Modifiers::default() });
    rig.pointer(point(0.5, 6.5), Pointer::Motion);
    assert!(rig.view.pane().link_under.is_some(), "underlined while Ctrl is held");
    rig.view.effects();
    rig.pointer(point(0.5, 6.5), Pointer::Press(Some(mouse::Button::Left)));
    rig.pointer(point(0.5, 6.5), Pointer::Release(Some(mouse::Button::Left)));
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Open(url) if url == "https://x.org")));
    assert!(rig.inputs().is_empty(), "the program hears nothing of it");
    rig.pointer(point(1.5, 2.5), Pointer::Press(Some(mouse::Button::Left)));
    assert!(!rig.inputs().is_empty(), "no link there: the program gets the click");
    rig.hold(Modifiers::default());
    rig.pointer(point(0.5, 7.5), Pointer::Motion);
    assert!(rig.view.pane().link_under.is_none(), "without Ctrl the program's");
}

#[cfg(unix)]
#[test]
fn a_path_ctrl_clicked_in_a_workbench_that_takes_it_goes_there_and_the_rest_opens() {
    let picture = std::env::temp_dir().join(format!("slt-taken-{}.png", std::process::id()));
    std::fs::write(&picture, "").unwrap();
    let modes = Modes { mouse: true, sgr_mouse: true, mouse_motion: true, ..Modes::default() };
    // The test's screen is 20 columns wide, so the picture's path goes on over several rows.
    let letters: Vec<char> = picture.to_str().unwrap().chars().collect();
    let wrapped: Vec<String> = letters.chunks(20).map(|row| row.iter().collect()).collect();
    let rows: Vec<&str> = ["see https://x.org", "see /etc/hosts"].into_iter().chain(wrapped.iter().map(String::as_str)).collect();
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&rows, modes);
    let l = rig.view.cell_grid();
    let point = |row: f32, col: f32| ((l.origin.0 + col * l.cell.0) as f64 / 2.0, (l.origin.1 + row * l.cell.1) as f64 / 2.0);
    let click = |rig: &mut Rig, at| {
        rig.pointer(point(1.5, 0.5), Pointer::Motion);
        rig.pointer(at, Pointer::Motion);
        let lit = rig.view.pane().link_under.is_some();
        rig.inputs();
        rig.view.effects();
        rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
        rig.pointer(at, Pointer::Release(Some(mouse::Button::Left)));
        (lit, rig.inputs().len(), rig.view.effects().iter().any(|e| matches!(e, Effect::Open(_))))
    };
    rig.hold(Modifiers { ctrl: true, ..Modifiers::default() });
    let (path, address, image) = (point(1.5, 5.5), point(0.5, 6.5), point(2.5, 5.5));
    assert_eq!(click(&mut rig, path), (true, 0, true), "another program's path is the window's to open");
    rig.view.pane_mut().name = "slc-view-1".into();
    assert_eq!(click(&mut rig, path), (true, 0, true), "an earlier workbench does not open paths");
    let mut marked = screen(&rows, modes);
    marked.links = vec![links::PATHS_TAKEN.into()];
    marked.cells[0].link = Some(0);
    for row in 2..rows.len() - 1 {
        marked.cells[(row + 1) * 20 - 1].flags |= proto::flags::WRAPPED;
    }
    rig.notice(Notice::Screen(marked));
    assert_eq!(click(&mut rig, path), (false, 2, false), "the workbench hears the press and the release");
    assert_eq!(click(&mut rig, address), (true, 0, true));
    assert_eq!(click(&mut rig, image), (true, 0, true), "the workbench shows no pictures");
    std::fs::remove_file(&picture).unwrap();
}

#[test]
fn labels_over_the_screens_links_are_typed_to_open_or_copy_them() {
    let dir = std::env::temp_dir().join(format!("subline-terminal-hints-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/a.rs"), "").unwrap();
    let config = config::Config { open_file: "subline-terminal-no-such-editor".into(), ..alone() };
    let mut rig = Rig::with(Start::New(None), config);
    rig.attached(&["d3b1b4b fix", "see src/a.rs:3", "https://x.org"], Modes::default());
    let name = rig.view.pane().name.clone();
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, cwd: Some(dir.to_string_lossy().into()), ..info(&name) }]));
    let copied = |rig: &mut Rig| rig.view.effects().into_iter().find_map(|e| if let Effect::Clipboard(text) = e { Some(text) } else { None });
    let start = |rig: &mut Rig| {
        rig.hold(ctrl_shift());
        rig.key(&key('E'));
        rig.hold(Modifiers::default());
        rig.view.effects();
    };
    start(&mut rig);
    let labels: Vec<String> = rig.view.pane().hints.as_ref().unwrap().hints.iter().map(|h| h.label.clone()).collect();
    assert_eq!(labels, ["a", "s", "d"], "the hash, the path, the address, from the top");
    assert_eq!(rig.view.context().unwrap().words, lang::t().hints_bar);
    rig.key(&Key { keysym: Keysym::Shift_L, utf8: None });
    assert!(rig.view.pane().hints.is_some(), "Shift alone is no key");
    rig.key(&key('a'));
    assert_eq!(copied(&mut rig).as_deref(), Some("d3b1b4b"), "a hash is copied");
    assert!(rig.view.pane().hints.is_none() && rig.inputs().is_empty(), "and the letter is not typed");
    start(&mut rig);
    rig.key(&key('S'));
    assert_eq!(copied(&mut rig), Some(dir.join("src/a.rs").to_string_lossy().into_owned()), "with Shift a path is copied, whole");
    start(&mut rig);
    rig.key(&key('d'));
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Open(url) if url == "https://x.org")), "an address is opened");
    start(&mut rig);
    rig.key(&key('x'));
    assert!(rig.view.pane().hints.is_none() && rig.inputs().is_empty(), "another key stops, and is not typed");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A shell with two rows of output, select mode started with the keys and `keys` typed in it.
fn selecting(keys: &str) -> Rig {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ echo one two", "one two", "$ "], Modes::default());
    rig.hold(ctrl_shift());
    rig.key(&Key { keysym: Keysym::space, utf8: Some(" ".into()) });
    rig.hold(Modifiers::default());
    for c in keys.chars() {
        rig.key(&key(c));
    }
    rig
}

fn cursor_at(rig: &Rig) -> Option<(usize, usize)> {
    rig.view.pane().select.as_ref().map(|s| s.cursor)
}

#[test]
fn select_mode_starts_a_cursor_at_the_terminals_own_and_says_its_keys() {
    let rig = selecting("");
    assert_eq!(cursor_at(&rig), Some((0, 0)), "at the terminal's cursor: the bottom row");
    assert_eq!(rig.view.context().unwrap().words, lang::t().select_bar);
}

#[test]
fn the_keys_move_the_cursor_by_rows_and_words() {
    let rig = selecting("kkww");
    assert_eq!(cursor_at(&rig), Some((2, 7)), "two rows up, two words on: one");
}

#[test]
fn v_marks_from_where_it_began_to_the_cursor_and_types_nothing() {
    let mut rig = selecting("kkwwvj0e");
    assert_eq!(cursor_at(&rig), Some((1, 2)), "the end of the row below's first word");
    let screen = rig.view.pane().screen.clone().unwrap();
    assert_eq!(rig.view.pane().select_span(&screen), Some(((0, 7), (1, 2))), "marked from where it began to the cursor");
    assert!(rig.inputs().is_empty(), "nothing is typed to the program");
}

#[test]
fn y_copies_what_is_selected_and_ends_selecting() {
    let mut rig = selecting("kkwwvj0e");
    rig.requests();
    rig.key(&key('y'));
    assert_eq!(rig.requests(), [Request::TextRows { top: 2, bottom: 1 }]);
    assert!(rig.view.pane().select.is_none(), "copying ends it");
    rig.view.effects();
    rig.notice(Notice::TextRows(vec![("$ echo one two      ".into(), false), ("one two             ".into(), false)]));
    let copied = rig.view.effects().into_iter().find_map(|e| if let Effect::Clipboard(text) = e { Some(text) } else { None });
    assert_eq!(copied.as_deref(), Some("one two\none"));
}

/// What was put on the clipboard last.
fn clipboard(rig: &mut Rig) -> Option<String> {
    rig.view.effects().into_iter().rev().find_map(|e| if let Effect::Clipboard(text) = e { Some(text) } else { None })
}

#[test]
fn a_capital_y_copies_without_the_indentation_the_rows_share() {
    let mut rig = selecting("kVj");
    rig.requests();
    rig.key(&key('Y'));
    assert_eq!(rig.requests(), [Request::TextRows { top: 2, bottom: 0 }], "the row above is asked for too: its line may go on");
    assert!(rig.view.pane().select.is_none(), "copying ends it");
    rig.notice(Notice::TextRows(vec![("$ cat a     ".into(), false), ("  if a      ".into(), false), ("    b       ".into(), false)]));
    assert_eq!(clipboard(&mut rig).as_deref(), Some("if a\n  b\n"));
}

#[test]
fn the_menu_copies_without_indentation_when_the_lines_selected_share_some() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["  if a {", "    b", "  }", "end"], Modes::default());
    let select = |rig: &mut Rig, last: usize| {
        let mut all = selection::Selection::new((0, 0), selection::Unit::Line);
        all.head = (last, 0);
        rig.view.pane_mut().selection = Some(all);
        rig.view.show_menu((20.0, 20.0), None);
        let items: Vec<context_menu::Item> = rig.view.pointer.menu.take().unwrap().items.into_iter().map(|(item, _)| item).collect();
        items.contains(&context_menu::Item::CopyWithoutIndent)
    };
    assert!(!select(&mut rig, 3), "the last line has none");
    assert!(select(&mut rig, 2));
    rig.view.menu_do(Some(context_menu::Item::CopyWithoutIndent));
    assert_eq!(clipboard(&mut rig).as_deref(), Some("if a {\n  b\n}"));
    select(&mut rig, 2);
    rig.view.perform(bindings::Action::Copy);
    assert_eq!(clipboard(&mut rig).as_deref(), Some("  if a {\n    b\n  }"), "the plain copy is as it was");
    rig.view.perform(bindings::Action::CopyWithoutIndent);
    assert_eq!(clipboard(&mut rig).as_deref(), Some("if a {\n  b\n}"), "and by a key or the command palette");
}

#[test]
fn a_capital_v_marks_whole_rows_and_o_goes_to_the_other_end() {
    let rig = selecting("kVko");
    assert_eq!(cursor_at(&rig), Some((1, 0)), "the cursor at the other end");
    let screen = rig.view.pane().screen.clone().unwrap();
    assert_eq!(rig.view.pane().select_span(&screen), Some(((0, 0), (1, 19))), "whole rows");
}

#[test]
fn esc_lets_the_selection_go_first_and_then_ends_select_mode() {
    let mut rig = selecting("V");
    rig.key(&Key { keysym: Keysym::Escape, utf8: None });
    assert!(rig.view.pane().select.as_ref().is_some_and(|s| s.anchor.is_none()), "Esc lets the selection go");
    rig.key(&Key { keysym: Keysym::Escape, utf8: None });
    assert!(rig.view.pane().select.is_none(), "and then ends");
    assert!(rig.inputs().is_empty());
}

#[test]
fn a_program_that_asked_for_pixels_hears_the_mouse_in_them() {
    let mut rig = Rig::new(Start::New(None));
    let cells = Modes { mouse: true, sgr_mouse: true, ..Modes::default() };
    rig.attached(&["full screen", ""], cells);
    let l = rig.view.cell_grid();
    // Half a cell into the cell at column 3 of row 1, in surface points (the scale is 2).
    let at = ((l.origin.0 + 3.5 * l.cell.0) as f64 / 2.0, (l.origin.1 + 1.5 * l.cell.1) as f64 / 2.0);
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    assert_eq!(rig.inputs(), [b"\x1b[<0;4;2M".to_vec()]);
    rig.pointer(at, Pointer::Release(Some(mouse::Button::Left)));
    rig.notice(Notice::Screen(screen(&["full screen", ""], Modes { sgr_pixels: true, ..cells })));
    rig.requests();
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    let size = rig.view.full_grid();
    let (x, y) = ((3.5 * size.cell_width as f64) as usize + 1, (1.5 * size.cell_height as f64) as usize + 1);
    assert_eq!(rig.inputs(), [format!("\x1b[<0;{x};{y}M").into_bytes()]);
}

fn pictured(version: u32) -> Screen {
    let mut shown = screen(&["", "", "$ "], Modes::default());
    for (i, cell) in crate::picture::tests::placed(1, 4, 2, 20).into_iter().enumerate().filter(|(_, c)| crate::picture::is_picture(c)) {
        shown.cells[i] = cell;
    }
    shown.images = vec![proto::ImageRef { id: 1, version, width: 8, height: 2, cols: 0, rows: 0 }];
    shown
}

fn image(version: u32) -> Notice {
    Notice::Image { id: 1, version, width: 8, height: 2, rgba: vec![version as u8; 8 * 2 * 4] }
}

#[test]
fn a_picture_the_screen_names_is_asked_for_and_drawn_in_its_cells_once_it_comes() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.notice(Notice::Screen(pictured(1)));
    assert_eq!(asked(&mut rig), [1]);
    rig.notice(Notice::Screen(pictured(1)));
    assert_eq!(asked(&mut rig), [0u32; 0], "asked once");
    let mut atlas = scene::Atlas::default();
    let frame = rig.view.frame(&mut atlas, &mut Nowhere);
    assert!(frame.panes[0].pictures.is_empty());
    let state = rig.view.probe_state();
    assert_eq!((state.picture_cells, state.pictured_cells, state.pictures.len()), (8, 0, 0));
    rig.view.effects();
    rig.notice(image(1));
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Redraw)));
    let frame = rig.view.frame(&mut atlas, &mut Nowhere);
    let [drawn] = &frame.panes[0].pictures[..] else { panic!("one picture") };
    assert_eq!((drawn.id, drawn.version, drawn.width, drawn.height), (1, 1, 8, 2));
    assert_eq!(drawn.vertices.len(), 8 * 6 * scene::FLOATS);
    let (layout, v) = (rig.view.cell_grid(), &drawn.vertices);
    let last = &v[7 * 6 * scene::FLOATS..];
    assert_eq!(
        last[..4],
        [layout.origin.0 + 3.0 * layout.cell.0, layout.origin.1 + layout.cell.1, 0.75, 0.5],
        "the cell's corner, and its part of the picture"
    );
    assert_eq!(last[4 * scene::FLOATS..][..4], [layout.origin.0 + 4.0 * layout.cell.0, layout.origin.1 + 2.0 * layout.cell.1, 1.0, 1.0]);
    let state = rig.view.probe_state();
    assert_eq!((state.picture_cells, state.pictured_cells, state.pictures), (8, 8, vec![(1, 1, 8, 2)]));
    let mut sel = selection::Selection::new((0, 0), selection::Unit::Char);
    sel.head = (2, 1);
    assert_eq!(sel.text(rig.view.pane().screen.as_ref().unwrap()), "\n\n$", "copied as blanks");
}

#[test]
fn a_picture_changed_is_asked_for_again_and_one_the_session_lacks_only_once() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.notice(Notice::Screen(pictured(1)));
    rig.notice(image(1));
    assert_eq!(asked(&mut rig), [1]);
    rig.notice(Notice::Screen(pictured(2)));
    assert_eq!(asked(&mut rig), [1], "other pixels under the id");
    rig.notice(image(2));
    let frame = rig.view.frame(&mut scene::Atlas::default(), &mut Nowhere);
    assert_eq!((frame.panes[0].pictures[0].version, frame.panes[0].pictures[0].rgba[0]), (2, 2));
    rig.notice(Notice::Screen(pictured(3)));
    assert_eq!(asked(&mut rig), [1]);
    rig.view.effects();
    rig.notice(Notice::Image { id: 1, version: 0, width: 0, height: 0, rgba: vec![] });
    assert!(rig.view.effects().is_empty(), "nothing to draw");
    rig.notice(Notice::Screen(pictured(3)));
    assert_eq!(asked(&mut rig), [0u32; 0], "the session has none: not asked again");
    let mut rows = pictured(3);
    rows.cells[45].c = 'x';
    let rows = rig.view.pane().screen.as_ref().unwrap().rows_to(&rows).unwrap();
    rig.notice(Notice::Rows(rows));
    assert_eq!(asked(&mut rig), [0u32; 0], "nor when only rows change");
}

#[test]
fn another_session_does_not_get_the_pictures_of_the_one_before() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.notice(Notice::Screen(pictured(1)));
    rig.notice(image(1));
    rig.notice(Notice::Screen(pictured(2)));
    assert_eq!(asked(&mut rig), [1, 1]);
    rig.view.choose(picker::Choice::Attach("other".into()));
    assert!(rig.view.probe_state().pictures.is_empty(), "dropped with the session");
    rig.notice(image(2));
    assert!(rig.view.probe_state().pictures.is_empty(), "the answer to what was asked of the session before");
    rig.notice(Notice::Attached { name: "other".into() });
    rig.notice(Notice::Screen(pictured(1)));
    assert_eq!(asked(&mut rig), [1], "the same id is another picture there");
    rig.notice(image(1));
    assert_eq!(rig.view.probe_state().pictures, [(1, 1, 8, 2)]);
    // Looked at from the list, another session's cells are not drawn with these pictures.
    rig.view.sidebar.browse = Some(("third".into(), Some(pictured(1))));
    let frame = rig.view.frame(&mut scene::Atlas::default(), &mut Nowhere);
    assert!(frame.panes[0].pictures[0].vertices.is_empty() && frame.panes[0].pictures.len() == 1, "kept, not drawn");
}

#[test]
fn embedded_picture_needs_live_pixels_and_an_uncovered_cell() {
    let mut rig = Rig::not_scaled(Start::Attach("s".into()), alone(), Abilities::default());
    rig.view.embed();
    rig.attached(&["$ "], Modes::default());
    rig.notice(Notice::Screen(pictured(1)));
    let grid = rig.view.cell_grid();
    let at = |col: f32| (f64::from(grid.origin.0 + grid.cell.0 * col), f64::from(grid.origin.1 + grid.cell.1 * 0.5));
    assert!(rig.view.embedded_picture(at(1.5)).is_none());
    rig.notice(image(1));
    assert_eq!(rig.view.embedded_picture(at(1.5)), Some((8, 2, vec![1; 64])));
    assert!(rig.view.embedded_picture(at(4.5)).is_none());
    rig.view.open_settings();
    assert!(rig.view.embedded_picture(at(1.5)).is_none());
}

#[test]
fn a_pasted_picture_previews_locally_and_only_its_path_is_typed() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes { bracketed_paste: true, ..Modes::default() });
    assert!(rig.view.paste_picture("/tmp/a b.png", (2, 1), vec![255; 8], None));
    assert_eq!(rig.inputs(), [b"\x1b[200~'/tmp/a b.png'\x1b[201~".to_vec()]);
    let preview = |rig: &mut Rig| {
        let frame = rig.view.frame(&mut scene::Atlas::default(), &mut Nowhere);
        let drawn = &frame.panes.last().unwrap().pictures[0];
        ((f64::from(drawn.vertices[0]) + 2.) / rig.view.shared.scale, (f64::from(drawn.vertices[1]) + 2.) / rig.view.shared.scale)
    };
    let small = preview(&mut rig);
    rig.pointer(small, Pointer::Press(Some(mouse::Button::Left)));
    let large = preview(&mut rig);
    assert_ne!(small, large);
    press_key(&mut rig, Keysym::Escape);
    assert!(rig.view.viewer.is_none());
    assert_eq!(rig.view.attachments.images.len(), 1);
    rig.pointer(small, Pointer::Press(Some(mouse::Button::Right)));
    assert!(rig.view.attachments.images.is_empty());
    assert!(rig.inputs().is_empty());
    for _ in 0..5 {
        assert!(rig.view.paste_picture("/tmp/drop.png", (1, 1), vec![0; 4], Some((100., 25.))));
    }
    assert_eq!(rig.view.attachments.images.len(), 4);
    assert_eq!(rig.inputs().len(), 5);
    assert!(!rig.view.paste_picture("/tmp/x\ny", (1, 1), vec![0; 4], None));
    rig.view.machine = Some("remote".into());
    assert!(!rig.view.paste_picture("/tmp/local.png", (1, 1), vec![0; 4], None));
    assert!(rig.inputs().is_empty());
}

#[test]
fn an_output_picture_opens_above_a_mouse_program_and_keeps_its_pixels() {
    let mut rig = Rig::new(Start::New(None));
    let modes = Modes { mouse: true, sgr_mouse: true, ..Modes::default() };
    rig.attached(&["$ "], modes);
    let mut s = pictured(1);
    s.modes = modes;
    rig.notice(Notice::Screen(s));
    rig.notice(image(1));
    rig.drain();
    let grid = rig.view.cell_grid();
    let at = (((grid.origin.0 + grid.cell.0 * 2.5) / 2.) as f64, ((grid.origin.1 + grid.cell.1 * 1.5) / 2.) as f64);
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    rig.pointer(at, Pointer::Release(Some(mouse::Button::Left)));
    assert!(rig.view.viewer.is_some());
    rig.notice(Notice::Screen(pictured(2)));
    rig.notice(image(2));
    let mut atlas = scene::Atlas::default();
    let mut drawn = |rig: &mut Rig| {
        let frame = rig.view.frame(&mut atlas, &mut Nowhere);
        let pic = &frame.panes.last().unwrap().pictures[0];
        assert_eq!(pic.rgba[0], 1);
        let pass = frame.passes().last().unwrap();
        assert_eq!(pass.texture, scene::Tex::Picture((u32::MAX - 1, 0)));
        pic.vertices[scene::FLOATS] - pic.vertices[0]
    };
    let fit = drawn(&mut rig);
    press_key(&mut rig, Keysym::_1);
    assert_eq!(drawn(&mut rig), 8., "1:1 counts buffer pixels, even at scale 2");
    rig.pointer(at, Pointer::Axis { horizontal: 0., vertical: 0., discrete: -1 });
    assert!(drawn(&mut rig) > 8.);
    rig.view.magnify_begin(at);
    rig.view.magnify(1.);
    rig.view.magnify_end();
    assert!(drawn(&mut rig) > 16.);
    press_key(&mut rig, Keysym::_0);
    assert_eq!(drawn(&mut rig), fit);
    rig.key(&key('z'));
    rig.view.input_method(String::new(), Some("test".into()));
    rig.view.paste("text".into());
    press_key(&mut rig, Keysym::Escape);
    assert!(rig.view.viewer.is_none());
    assert!(rig.inputs().is_empty());
    rig.key(&key('z'));
    assert_eq!(rig.inputs(), [b"z".to_vec()]);
}

#[test]
fn large_local_pictures_pan_inside_the_dialog_and_close_on_the_backdrop() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    assert!(rig.view.paste_picture("/tmp/screen.png", (3200, 1800), vec![222; 3200 * 1800 * 4], None));
    rig.drain();
    let mut atlas = scene::Atlas::default();
    let frame = rig.view.frame(&mut atlas, &mut Nowhere);
    let thumb = &frame.panes.last().unwrap().pictures[0];
    rig.pointer(((thumb.vertices[0] + 4.) as f64 / 2., (thumb.vertices[1] + 4.) as f64 / 2.), Pointer::Press(Some(mouse::Button::Left)));
    let (w, h) = rig.view.buffer_size();
    let margin = (w.min(h) as f32 * 0.045).min(64.).round() as f64 / 2.;
    let actual = (w as f64 / 2. - margin - 175., margin + 22.);
    rig.pointer(actual, Pointer::Press(Some(mouse::Button::Left)));
    let crop = |rig: &mut Rig, atlas: &mut scene::Atlas| {
        let frame = rig.view.frame(atlas, &mut Nowhere);
        let pic = &frame.panes.last().unwrap().pictures[0];
        assert_eq!((pic.width, pic.height), (3200, 1800));
        assert!(pic.vertices[1] > actual.1 as f32 * 2.);
        assert!(pic.vertices[2] > 0.);
        (pic.vertices[0], pic.vertices[2])
    };
    let (left, u) = crop(&mut rig, &mut atlas);
    let centre = (w as f64 / 4., h as f64 / 4.);
    rig.pointer(centre, Pointer::Press(Some(mouse::Button::Left)));
    rig.pointer((centre.0 + 30., centre.1), Pointer::Motion);
    rig.pointer(centre, Pointer::Release(Some(mouse::Button::Left)));
    let (new_left, new_u) = crop(&mut rig, &mut atlas);
    assert_eq!(new_left, left);
    assert!(((u - new_u) * 3200. - 60.).abs() < 0.01);
    rig.pointer((1., 1.), Pointer::Press(Some(mouse::Button::Left)));
    assert!(rig.view.viewer.is_none());
    assert!(rig.inputs().is_empty());
}

#[test]
fn a_web_offer_opens_only_on_activation_and_takes_its_click_from_the_program() {
    let mut rig = Rig::new(Start::New(None));
    let modes = Modes { mouse: true, sgr_mouse: true, ..Modes::default() };
    let rows = ["Open web", "ordinary"];
    rig.attached(&rows, modes);
    let mut offered = screen(&rows, modes);
    let link = "slt-web:abcdefghijklmnopqrstuvwx.html";
    offered.links.push(link.into());
    offered.cells[1].link = Some(0);
    rig.notice(Notice::Screen(offered.clone()));
    rig.notice(Notice::Screen(offered));
    let grid = rig.view.cell_grid();
    let at = ((grid.origin.0 + 1.5 * grid.cell.0) as f64 / 2., (grid.origin.1 + 0.5 * grid.cell.1) as f64 / 2.);
    rig.pointer(at, Pointer::Motion);
    assert!(!rig.view.effects().iter().any(|e| matches!(e, Effect::Web(_))));
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    rig.pointer(at, Pointer::Release(Some(mouse::Button::Left)));
    assert_eq!(rig.view.effects().iter().filter(|e| matches!(e, Effect::Web(url) if url == link)).count(), 1);
    assert!(rig.inputs().is_empty());
    rig.view.shared.open("slt-web:../bad.html");
    assert!(!rig.view.effects().iter().any(|e| matches!(e, Effect::Web(_) | Effect::Open(_) | Effect::Run { .. })));
}

#[test]
fn a_tap_on_a_web_button_opens_it_instead_of_reporting_a_mouse_click() {
    let mut rig = Rig::with(Start::New(None), alone());
    let modes = Modes { mouse: true, sgr_mouse: true, ..Modes::default() };
    let rows = ["  │ text"];
    rig.attached(&rows, modes);
    let link = "slt-web:abcdefghijklmnopqrstuvwx.html#1/4";
    let mut page = screen(&rows, modes);
    page.links.push(link.into());
    page.cells[2].link = Some(0);
    rig.notice(Notice::Screen(page));
    let grid = rig.view.cell_grid();
    let at = |col: f32| (f64::from((grid.origin.0 + (col + 0.5) * grid.cell.0) / grid.scale), f64::from((grid.origin.1 + 0.5 * grid.cell.1) / grid.scale));
    rig.view.touch_down(1, at(2.));
    assert!(!rig.view.effects().iter().any(|e| matches!(e, Effect::Web(_))));
    rig.view.touch_up(1, 20);
    assert_eq!(rig.view.effects().iter().filter(|e| matches!(e, Effect::Web(url) if url == link)).count(), 1);
    assert!(rig.inputs().is_empty());
    rig.view.touch_down(2, at(4.));
    rig.view.touch_up(2, 40);
    assert!(!rig.view.effects().iter().any(|e| matches!(e, Effect::Web(_))));
    assert_eq!(rig.inputs().len(), 2);
}

#[test]
fn web_rows_follow_the_visible_screen_and_stop_at_nested_panel_edges() {
    let mut rig = Rig::with(Start::New(None), alone());
    let rows = ["header", "  |           #", "  |           #", "  |           #", "  |           #", "footer"];
    rig.attached(&rows, Modes::default());
    let base = "slt-web:abcdefghijklmnopqrstuvwx.html";
    let link = format!("{base}#0/4");
    let mut page = screen(&rows, Modes::default());
    for i in 0..4 {
        page.links.push(format!("{base}#{i}/4"));
        page.cells[(i + 1) * 20 + 2].link = Some(i as u16);
    }
    rig.notice(Notice::Screen(page.clone()));
    let grid = rig.view.cell_grid();
    let [x, y, w, h, top, bottom] = rig.view.web_area(&link).unwrap();
    let (cw, ch) = (f64::from(grid.cell.0 / grid.scale), f64::from(grid.cell.1 / grid.scale));
    assert_eq!((x, y), (f64::from(grid.origin.0 / grid.scale) + 2. * cw, f64::from(grid.origin.1 / grid.scale) + ch));
    assert_eq!((w, h, top, bottom), (12. * cw, 4. * ch, y, y + 4. * ch));
    page.cells.drain(..40);
    page.rows -= 2;
    page.cursor.row -= 2;
    rig.notice(Notice::Screen(page.clone()));
    let area = rig.view.web_area(&link).unwrap();
    assert_eq!(area[1], y - 2. * ch);
    assert_eq!((area[3], area[4], area[5]), (h, top - ch, bottom - 2. * ch));
    page.cells[22].link = None;
    rig.notice(Notice::Screen(page));
    assert!(rig.view.web_area(&link).is_none(), "missing row must not cover unrelated output");
    rig.notice(Notice::Screen(screen(&rows, Modes::default())));
    assert!(rig.view.web_area(&link).is_none());
}

#[test]
fn the_terminal_menu_reaches_captured_questions_without_a_title_bar() {
    let mut rig = Rig::with(Start::New(None), alone());
    rig.attached(&["waiting"], Modes::default());
    rig.window(Notice::Sessions(vec![info("s")]));
    let link = "slt-web:abcdefghijklmnopqrstuvwx.wait";
    rig.view.response = Some((SessionId(0), link.to_owned()));
    rig.view.show_menu((100., 150.), None);
    let item = rig.view.pointer.menu.as_ref().unwrap().items[0].0.clone();
    assert_eq!(item, context_menu::Item::Reply(link.to_owned()));
    rig.view.menu_do(Some(item.clone()));
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Web(url) if url == link)));
    rig.view.response = None;
    rig.view.menu_do(Some(item));
    assert!(!rig.view.effects().iter().any(|e| matches!(e, Effect::Web(_))));
}

#[test]
fn inline_html_resizes_and_folds_without_changing_the_session_screen() {
    let mut rig = Rig::with(Start::New(None), alone());
    let rows = ["header", "web", "prompt", "", "", "", "", "", "", "", "", ""];
    rig.attached(&rows, Modes::default());
    let mut screen = screen(&rows, Modes::default());
    let link = "slt-web:abcdefghijklmnopqrstuvwx.html#inline";
    screen.links.push(link.into());
    for cell in &mut screen.cells[20..23] {
        cell.link = Some(0);
    }
    screen.cursor.row = 2;
    rig.notice(Notice::Screen(screen.clone()));
    rig.view.set_inline_web(Some(link));
    let grid = rig.view.cell_grid();
    let ch = f64::from(grid.cell.1 / grid.scale);
    let [x, y, w, h, _, _] = rig.view.web_area(link).unwrap();
    assert_eq!(h, 6. * ch);
    assert!(x > f64::from(grid.origin.0 / grid.scale));
    assert!(w < 20. * f64::from(grid.cell.0 / grid.scale));
    let gap = rig.view.active_gap().unwrap();
    let mut displayed = screen.clone();
    gap.apply(&mut displayed);
    assert_eq!(displayed.cursor.row, 7);
    assert_eq!(displayed.cells[140].c, 'p');
    assert_eq!(rig.view.cell_at(rig.view.panes.focus, (x, y + h + ch * 0.5)).unwrap().0, 2);
    rig.view.resize_inline_web(8. * ch);
    assert_eq!(rig.view.web_area(link).unwrap()[3], 8. * ch);
    rig.view.resize_inline_web(1000. * ch);
    assert_eq!(rig.view.web_area(link).unwrap()[3], 10. * ch);
    rig.view.resize_inline_web(-5.);
    assert_eq!(rig.view.web_area(link).unwrap()[3], 4. * ch);
    rig.frame();
    rig.view.set_inline_web(None);
    assert!(rig.view.active_gap().is_none());
    assert_eq!(rig.view.pane().screen.as_ref().unwrap().cells, screen.cells);
    assert!(rig.inputs().is_empty());
}

#[test]
fn the_gutter_scrolls_rows_displaced_by_an_inline_page_before_history() {
    let mut rig = Rig::with(Start::New(None), alone());
    let rows = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "web", "prompt"];
    rig.attached(&rows, Modes::default());
    let mut page = screen(&rows, Modes::default());
    let link = "slt-web:abcdefghijklmnopqrstuvwx.html#inline/6";
    page.links.push(link.into());
    for cell in &mut page.cells[200..203] {
        cell.link = Some(0);
    }
    rig.notice(Notice::Screen(page.clone()));
    rig.view.set_inline_web(Some(link));
    let [x, y, _, _, _, _] = rig.view.web_area(link).unwrap();
    let at = (x - 2., y + 15.);
    rig.pointer(at, Pointer::Axis { horizontal: 0., vertical: -75., discrete: -1 });
    let gap = rig.view.active_gap().unwrap();
    assert_eq!(gap.up, 2);
    assert!(rig.view.web_area(link).unwrap()[1] > y);
    gap.apply(&mut page);
    assert_eq!(page.cells[0].c, '2');
    rig.pointer(at, Pointer::Axis { horizontal: 0., vertical: 75., discrete: 1 });
    assert_eq!(rig.view.web_area(link).unwrap()[1], y);
    rig.frame();
    assert!(rig.inputs().is_empty());
}

#[test]
fn only_new_visible_inline_anchors_offer_automatic_opening() {
    let mut rig = Rig::with(Start::New(None), alone());
    let rows = ["web"; 12];
    rig.attached(&rows, Modes::default());
    let mut page = screen(&rows, Modes::default());
    page.cols = 40;
    page.cells.resize(480, page.cells[0].clone());
    for c in &mut page.cells {
        c.c = ' ';
    }
    page.cells[0].c = 'w';
    page.cells[0].link = Some(0);
    let link = "slt-web:abcdefghijklmnopqrstuvwx.html#inline";
    page.links.push(link.into());
    rig.notice(Notice::Screen(page.clone()));
    assert_eq!(rig.view.take_inline_offer().as_deref(), Some(link));
    rig.notice(Notice::Screen(page.clone()));
    assert_eq!(rig.view.take_inline_offer(), None);
    rig.view.shared.config.web_auto_open = false;
    page.links[0] = link.replace("abcd", "zyxw");
    rig.notice(Notice::Screen(page));
    assert_eq!(rig.view.take_inline_offer(), None);
}

#[test]
fn visible_png_links_open_in_the_window_without_typing_or_moving_the_grid() {
    let folder = subline_terminal_testkit::Scratch::new("view-link");
    let path = folder.join("shot.png");
    let mut encoder = png::Encoder::new(std::fs::File::create(&path).unwrap(), 2, 2);
    encoder.set_color(png::ColorType::Rgb);
    encoder.write_header().unwrap().write_image_data(&[90; 12]).unwrap();
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["shot", "", "", "", "", "", ""], Modes { mouse: true, ..Modes::default() });
    let mut session = proto::SessionInfo { attached: 1, cwd: Some(folder.to_string_lossy().into()), ..info("s") };
    rig.window(Notice::Sessions(vec![session.clone()]));
    let mut shown = rig.view.pane().screen.clone().unwrap();
    let path = path.to_string_lossy().replace('\\', "/");
    shown.links.push(format!("file:///{}", path.trim_start_matches('/')));
    for cell in &mut shown.cells[..4] {
        cell.link = Some(0);
    }
    rig.notice(Notice::Screen(shown.clone()));
    let point = subline_terminal_testkit::wait("linked PNG", || {
        rig.view.offered_picture();
        let (_, rect) = rig.view.link_boxes().into_iter().next()?;
        Some(((rect.x + 3.) as f64 / rig.view.shared.scale, (rect.y + 3.) as f64 / rig.view.shared.scale))
    });
    assert_eq!(rig.view.pane().screen.as_ref(), Some(&shown));
    assert!(matches!(rig.view.target_at(point), Some(Target::LinkPreview(0))));
    rig.notice(Notice::Screen(screen(&["no link"], Modes::default())));
    assert!(rig.view.link_boxes().is_empty());
    rig.notice(Notice::Screen(shown));
    rig.pointer(point, Pointer::Press(Some(mouse::Button::Left)));
    assert!(rig.view.viewer.is_some());
    press_key(&mut rig, Keysym::Escape);
    assert!(rig.inputs().is_empty());
    rig.view.shared.config.link_previews = false;
    assert!(rig.view.link_boxes().is_empty());
    rig.view.shared.config.link_previews = true;
    assert_eq!(rig.view.link_boxes().len(), 1);
    rig.pointer(point, Pointer::Press(Some(mouse::Button::Right)));
    rig.view.offered_picture();
    assert!(rig.view.link_boxes().is_empty());
    session.program = Some("ssh".into());
    rig.window(Notice::Sessions(vec![session]));
    rig.view.offered_picture();
    assert!(rig.view.link_boxes().is_empty());
    assert!(rig.inputs().is_empty());
}

/// A session showing `rows` with these settings, and where the middle of a cell is.
fn pointed(config: config::Config, rows: &[&str], modes: Modes) -> (Rig, impl Fn(usize, usize) -> (f64, f64) + use<>) {
    let mut rig = Rig::with(Start::New(None), config);
    rig.attached(rows, modes);
    let (cw, ch) = (rig.view.shared.fonts.cell_width as f64 / 2.0, rig.view.shared.fonts.cell_height as f64 / 2.0);
    let origin = rig.view.cell_grid().origin;
    (rig, move |row, col| (origin.0 as f64 / 2.0 + (col as f64 + 0.5) * cw, origin.1 as f64 / 2.0 + (row as f64 + 0.5) * ch))
}

fn drag(rig: &mut Rig, from: (f64, f64), to: (f64, f64)) {
    rig.pointer(from, Pointer::Press(Some(mouse::Button::Left)));
    rig.pointer(to, Pointer::Motion);
    rig.pointer(to, Pointer::Release(Some(mouse::Button::Left)));
}

fn copied(rig: &mut Rig) -> Vec<String> {
    rig.view.effects().into_iter().filter_map(|e| if let Effect::Clipboard(text) = e { Some(text) } else { None }).collect()
}

fn opened(rig: &mut Rig) -> usize {
    rig.view.effects().iter().filter(|e| matches!(e, Effect::Open(_))).count()
}

#[test]
fn what_the_mouse_selects_is_copied_when_the_settings_say_and_a_click_copies_nothing() {
    let copies = || config::Config { copy_on_select: true, ..alone() };
    let (mut rig, at) = pointed(copies(), &["hello world", ""], Modes::default());
    drag(&mut rig, at(0, 0), at(0, 4));
    assert_eq!(copied(&mut rig), ["hello"]);
    drag(&mut rig, at(0, 7), at(0, 7));
    assert!(copied(&mut rig).is_empty(), "a click");
    drag(&mut rig, at(1, 2), at(1, 8));
    assert!(copied(&mut rig).is_empty(), "blank cells");
    let (mut rig, at) = pointed(copies(), &["hello world", ""], Modes { mouse: true, sgr_mouse: true, ..Modes::default() });
    drag(&mut rig, at(0, 0), at(0, 4));
    assert!(copied(&mut rig).is_empty(), "the program's own drag");
    let (mut rig, at) = pointed(alone(), &["hello world", ""], Modes::default());
    drag(&mut rig, at(0, 0), at(0, 4));
    assert!(copied(&mut rig).is_empty(), "not unless asked for");
}

#[test]
fn the_settings_say_which_click_opens_a_link_and_the_menu_copies_it() {
    let link = "https://a.test/x";
    let ctrl = Modifiers { ctrl: true, ..Modifiers::default() };
    for (click, plain, held) in [(config::LinkClick::Ctrl, 0, 1), (config::LinkClick::Plain, 1, 1), (config::LinkClick::Menu, 0, 0)] {
        let (mut rig, at) = pointed(config::Config { link_click: click, ..alone() }, &[link], Modes::default());
        rig.drain();
        drag(&mut rig, at(0, 2), at(0, 2));
        assert_eq!(opened(&mut rig), plain, "{click:?}, a plain click");
        drag(&mut rig, at(0, 1), at(0, 6));
        assert_eq!(opened(&mut rig), 0, "{click:?}, a drag selects");
        rig.hold(ctrl);
        drag(&mut rig, at(0, 9), at(0, 9));
        assert_eq!(opened(&mut rig), held, "{click:?}, with Ctrl");
        rig.hold(Modifiers::default());
        rig.pointer(at(0, 2), Pointer::Press(Some(mouse::Button::Right)));
        rig.pointer(at(0, 2), Pointer::Release(Some(mouse::Button::Right)));
        let copy = rig.view.pointer.menu.as_ref().unwrap().items.iter().find(|(i, _)| matches!(i, context_menu::Item::CopyLink(_))).unwrap().0.clone();
        assert_eq!(copy.words(), lang::t().copy_link);
        rig.view.menu_do(Some(copy));
        assert_eq!(copied(&mut rig), [link]);
    }
}

#[test]
fn a_notch_of_the_wheel_moves_as_the_settings_say_apart_for_the_history_and_for_programs() {
    let config = || config::Config { scroll_lines: 7.0, scroll_program_lines: 2.0, ..alone() };
    let notch = Pointer::Axis { horizontal: 0.0, vertical: 0.0, discrete: -1 };
    let (mut rig, at) = pointed(config(), &["$ "], Modes::default());
    rig.notice(Notice::Screen(Screen { history: 100, ..screen(&["$ "], Modes::default()) }));
    rig.drain();
    rig.pointer(at(0, 0), notch);
    assert!(rig.requests().iter().any(|r| matches!(r, Request::Scroll { offset: 7, .. })));
    let (mut rig, at) = pointed(config(), &["$ "], Modes { alt_screen: true, ..Modes::default() });
    rig.pointer(at(0, 0), notch);
    assert_eq!(rig.inputs().len(), 2, "arrows to a full-screen program");
}

#[test]
fn the_cursor_blinks_as_the_settings_say_until_the_program_chooses_a_shape() {
    let (mut rig, _) = pointed(config::Config { cursor_blink: true, ..alone() }, &["$ "], Modes::default());
    rig.view.focus(true);
    let shaped = |shape| {
        let mut s = screen(&["$ "], Modes::default());
        s.cursor.shape = shape;
        Notice::Screen(s)
    };
    rig.notice(shaped(CursorShape::Default));
    rig.view.blink();
    assert!(!rig.view.blink_on, "off half the time");
    assert!(!rig.view.cursor_on(), "and is not drawn then");
    rig.notice(shaped(CursorShape::Block));
    rig.view.blink();
    assert!(rig.view.blink_on, "the program's own steady block, shown at once");
    rig.view.blink();
    assert!(rig.view.blink_on);
}
