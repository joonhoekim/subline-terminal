//! The view without a window: input in, what it asks of the window and the daemon out. The
//! daemon is the other end of a socket pair, read here.

use std::{os::unix::net::UnixStream, time::Duration};

use subline_terminal_proto::{self as proto, Color, Cursor, CursorShape, Modes, Notice, Request, Screen};

use super::*;
use crate::tui::Canvas;

struct Rig {
    view: View,
    daemon: UnixStream,
}

impl Rig {
    fn new(start: Start) -> Self {
        let (ours, theirs) = UnixStream::pair().unwrap();
        theirs.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
        let mut view = View::new(start, config::Config::default(), ours, (800, 400));
        view.set_scale(2.0);
        Self { view, daemon: theirs }
    }

    /// The requests sent since the last look.
    fn requests(&mut self) -> Vec<Request> {
        let mut out = Vec::new();
        self.daemon.set_nonblocking(true).unwrap();
        while let Ok(Some(request)) = proto::read::<Request>(&mut self.daemon) {
            out.push(request);
        }
        self.daemon.set_nonblocking(false).unwrap();
        out
    }

    fn inputs(&mut self) -> Vec<Vec<u8>> {
        self.requests().into_iter().filter_map(|r| if let Request::Input(bytes) = r { Some(bytes) } else { None }).collect()
    }

    /// A session attached, showing `rows`.
    fn attached(&mut self, rows: &[&str], modes: Modes) {
        self.view.set_size((800, 400));
        self.view.notice(Notice::Attached { name: "s".into() });
        self.view.notice(Notice::Screen(screen(rows, modes)));
        self.requests();
        self.view.effects();
    }
}

fn screen(rows: &[&str], modes: Modes) -> Screen {
    let cols = 20;
    let mut canvas: Canvas<()> = Canvas::new(cols, rows.len());
    for (i, row) in rows.iter().enumerate() {
        canvas.put(i, 0, cols, row, Color::Foreground, Color::Background, 0);
    }
    let cursor = Cursor { col: 0, row: rows.len() as u16 - 1, shape: CursorShape::Block, visible: true, blinking: false };
    Screen { cols: cols as u16, rows: rows.len() as u16, cells: canvas.cells, cursor, modes, offset: 0, history: 0, above: 0, links: vec![], scrolled: 0 }
}

fn key(c: char) -> Key {
    Key { keysym: Keysym::new(c as u32), utf8: Some(c.to_string()) }
}

#[test]
fn the_first_size_starts_the_session_and_later_ones_resize_it() {
    let mut rig = Rig::new(Start::New(Some("a".into())));
    rig.view.set_size((800, 400));
    let first = rig.requests();
    let Some(Request::New { name, size, .. }) = first.first() else { panic!("{first:?}") };
    assert_eq!(name.as_deref(), Some("a"));
    assert!(size.cols > 2 && size.rows > 1, "{size:?}");
    rig.view.set_size((400, 400));
    assert!(rig.requests().iter().any(|r| matches!(r, Request::Resize(s) if s.cols < size.cols)));
    assert!(matches!(rig.view.effects().first(), Some(Effect::Resized)));
}

#[test]
fn a_typed_key_goes_to_the_session_and_the_input_method_commits_too() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.key(&key('a'));
    rig.view.input_method("하".into(), None);
    assert_eq!(rig.view.preedit, "하");
    rig.view.input_method(String::new(), Some("한".into()));
    assert_eq!(rig.inputs(), [b"a".to_vec(), "한".as_bytes().to_vec()]);
}

#[test]
fn the_title_follows_the_session_and_a_screen_asks_for_a_frame() {
    let mut rig = Rig::new(Start::New(None));
    rig.view.set_size((800, 400));
    rig.view.effects();
    rig.view.notice(Notice::Attached { name: "work".into() });
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Title(t) if t == "work")));
    rig.view.notice(Notice::Title("vim".into()));
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Title(t) if t == "work — vim")));
    rig.view.notice(Notice::Screen(screen(&["hello"], Modes::default())));
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Redraw)));
    assert!(rig.view.dirty());
}

#[test]
fn pasted_text_ends_lines_in_cr_and_is_bracketed_when_asked() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes { bracketed_paste: true, ..Modes::default() });
    rig.view.paste("a\nb\x1b[201~".into());
    assert_eq!(rig.inputs(), [b"\x1b[200~a\rb\x1b[201~".to_vec()]);
}

#[test]
fn a_held_finger_selects_the_word_and_letting_go_offers_it() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["hello world"], Modes::default());
    let (cw, ch) = (rig.view.fonts.cell_width as f64 / 2.0, rig.view.fonts.cell_height as f64 / 2.0);
    let layout = rig.view.layout();
    let at = (layout.origin.0 as f64 / 2.0 + 7.5 * cw, layout.origin.1 as f64 / 2.0 + 0.5 * ch);
    rig.view.touch_down(1, at);
    let hold = rig.view.effects().into_iter().find_map(|e| if let Effect::Hold { id, hold, .. } = e { Some((id, hold)) } else { None });
    let (id, hold) = hold.expect("a hold asked for");
    rig.view.hold_elapsed(id, hold);
    rig.view.touch_up(1, 600);
    let effects = rig.view.effects();
    assert!(effects.iter().any(|e| matches!(e, Effect::Primary(t) if t == "world")), "{effects:?}");
    assert!(rig.view.menu.is_some(), "the menu comes up");
}

#[test]
fn a_hold_after_the_finger_moved_or_went_selects_nothing() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["hello world"], Modes::default());
    rig.view.touch_down(1, (40.0, 40.0));
    let Some(Effect::Hold { id, hold, .. }) = rig.view.effects().into_iter().find(|e| matches!(e, Effect::Hold { .. })) else { panic!() };
    rig.view.touch_motion(1, 10, (40.0, 120.0));
    rig.view.hold_elapsed(id, hold);
    assert!(rig.view.selection.is_none());
    rig.view.touch_up(1, 20);
    rig.view.hold_elapsed(id, hold);
    assert!(rig.view.selection.is_none());
}

#[test]
fn a_frame_tells_the_input_method_where_the_cursor_is_once() {
    #[derive(Default)]
    struct Nowhere;
    impl scene::Texture for Nowhere {
        fn upload(&mut self, _: i32, _: i32, _: i32, _: i32, _: &[u8]) {}
        fn clear(&mut self) {}
    }
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    let mut atlas = scene::Atlas::default();
    let frame = rig.view.frame(&mut atlas, &mut Nowhere);
    assert!(!frame.screen.is_empty());
    assert!(!rig.view.dirty());
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::ImeCursor(_))));
    rig.view.frame(&mut atlas, &mut Nowhere);
    assert!(!rig.view.effects().iter().any(|e| matches!(e, Effect::ImeCursor(_))), "told once while it stays");
}

#[test]
fn a_trackpad_zooms_and_its_two_fingers_move_the_zoomed_page_about() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["hello world"; 2], Modes::default());
    rig.view.magnify_begin((200.0, 100.0));
    rig.view.magnify(1.0);
    rig.view.magnify_end();
    assert!(rig.view.zoom > 1.5, "{}", rig.view.zoom);
    let pan = rig.view.pan;
    assert!(rig.view.drag_begin((200.0, 100.0)));
    rig.view.touch_motion(DRAG, 10, (150.0, 100.0));
    rig.view.touch_motion(DRAG, 20, (100.0, 60.0));
    assert!(rig.view.pan.0 < pan.0 && rig.view.pan.1 < pan.1, "left and up: {pan:?} to {:?}", rig.view.pan);
    rig.view.touch_up(DRAG, 30);
    assert!(rig.view.moving(), "it slides on");
    assert!(rig.view.selection.is_none() && rig.view.menu.is_none(), "no tap, no hold");
}

fn ctrl_shift() -> Modifiers {
    Modifiers { ctrl: true, shift: true, ..Modifiers::default() }
}

#[test]
fn the_terminals_keys_work_over_the_sessions_list_and_paste_into_its_search() {
    let mut rig = Rig::new(Start::Pick);
    rig.view.set_size((800, 400));
    rig.view.effects();
    rig.view.set_modifiers(ctrl_shift());
    rig.view.key(&key('N'));
    assert!(rig.requests().contains(&Request::Cwd), "a new window");
    rig.view.key(&key('V'));
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Paste(Selection::Clipboard))));
    rig.view.set_modifiers(Modifiers::default());
    rig.view.paste("ab".into());
    let picker = rig.view.picker.as_ref().expect("the list stays");
    assert_eq!(picker.query(), "ab");
    rig.view.set_modifiers(ctrl_shift());
    rig.view.key(&key('W'));
    assert!(rig.view.exited());
}

#[test]
fn the_terminals_keys_work_while_finding_and_paste_into_what_is_found() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes { bracketed_paste: true, ..Modes::default() });
    rig.view.set_modifiers(ctrl_shift());
    rig.view.key(&key('F'));
    rig.view.key(&key('V'));
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Paste(Selection::Clipboard))));
    rig.view.set_modifiers(Modifiers::default());
    rig.view.paste("ab".into());
    assert_eq!(rig.view.find.as_ref().map(|f| f.query.as_str()), Some("ab"), "not bracketed, not the letter V");
    rig.view.set_modifiers(ctrl_shift());
    rig.view.key(&key('W'));
    assert!(rig.view.exited());
    assert!(rig.inputs().is_empty(), "nothing typed to the session");
}

#[test]
fn a_key_not_the_terminals_is_left_to_the_window_system() {
    let rig = Rig::new(Start::New(None));
    let cmd = Modifiers { logo: true, ..Modifiers::default() };
    assert!(rig.view.takes_key(Keysym::C, &ctrl_shift()));
    assert!(!rig.view.takes_key(Keysym::t, &cmd));
}

#[test]
fn the_sidebar_takes_its_cells_and_a_press_on_a_session_shows_it_here() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    let full = rig.view.grid().cols;
    rig.view.set_modifiers(ctrl_shift());
    rig.view.key(&key('B'));
    rig.view.set_modifiers(Modifiers::default());
    let width = rig.view.config.sidebar_width as u16;
    let requests = rig.requests();
    assert!(requests.contains(&Request::Resize(Size { cols: full - width, ..rig.view.grid() })), "{requests:?}");
    assert!(requests.contains(&Request::List));
    rig.view.notice(Notice::Sessions(vec![info("s"), info("other")]));
    let side = rig.view.sidebar.as_ref().unwrap().side_screen(width, rig.view.full_grid().rows, false).text();
    assert!(side.iter().any(|l| l.contains("● s")) && side.iter().any(|l| l.contains("○ other")), "{side:#?}");
    // Typing goes to the session until the sidebar is pressed.
    rig.view.key(&key('a'));
    assert_eq!(rig.inputs(), [b"a".to_vec()]);
    let (cw, ch) = (rig.view.fonts.cell_width as f64 / 2.0, rig.view.fonts.cell_height as f64 / 2.0);
    let (ox, oy) = rig.view.side_origin();
    let row = side.iter().position(|l| l.contains("other")).unwrap() as f64;
    rig.view.pointer((ox as f64 / 2.0 + 4.5 * cw, oy as f64 / 2.0 + (row + 0.5) * ch), Pointer::Press(Some(mouse::Button::Left)));
    let requests = rig.requests();
    assert!(requests.iter().any(|r| matches!(r, Request::Attach { name, size } if name == "other" && size.cols == full - width)), "{requests:?}");
    assert!(!rig.view.side_focus, "the keys back to the terminal");
}

#[test]
fn the_sessions_key_gives_the_sidebar_the_keys_to_search_and_esc_takes_them_back() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.set_modifiers(ctrl_shift());
    rig.view.key(&key('B'));
    rig.view.notice(Notice::Sessions(vec![info("s"), info("build")]));
    rig.view.key(&key('L'));
    assert!(rig.view.side_focus && rig.view.picker.is_none(), "the sidebar first, not the list over the window");
    rig.view.set_modifiers(Modifiers::default());
    rig.view.key(&key('b'));
    rig.view.paste("u".into());
    assert!(rig.inputs().is_empty(), "nothing to the session");
    rig.view.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    assert!(rig.requests().iter().any(|r| matches!(r, Request::Attach { name, .. } if name == "build")));
    rig.view.notice(Notice::Attached { name: "build".into() });
    rig.view.set_modifiers(ctrl_shift());
    rig.view.key(&key('L'));
    rig.view.set_modifiers(Modifiers::default());
    rig.view.key(&Key { keysym: Keysym::Escape, utf8: None });
    assert!(!rig.view.side_focus && !rig.view.exited());
    rig.view.set_modifiers(ctrl_shift());
    rig.view.key(&key('L'));
    rig.view.key(&key('L'));
    assert!(rig.view.picker.is_some(), "again: the list over the window");
}

#[test]
fn beside_the_sidebar_a_program_that_ends_leaves_the_list_up() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.set_modifiers(ctrl_shift());
    rig.view.key(&key('B'));
    rig.view.notice(Notice::Exited { code: Some(0) });
    assert!(!rig.view.exited() && rig.view.picker.is_some());
}

fn info(name: &str) -> proto::SessionInfo {
    proto::SessionInfo { name: name.into(), title: String::new(), attached: 0, ended: None, active_ms: 0 }
}

#[test]
fn the_sidebar_key_works_over_the_list_too() {
    let mut rig = Rig::new(Start::Pick);
    rig.view.set_size((800, 400));
    rig.view.notice(Notice::Sessions(vec![info("s")]));
    rig.view.set_modifiers(ctrl_shift());
    rig.view.key(&key('B'));
    assert!(rig.view.sidebar.is_some() && rig.view.picker.is_some(), "no session yet: the list stays");
    rig.view.key(&key('B'));
    assert!(rig.view.sidebar.is_none());

    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    let full = rig.view.grid().cols;
    rig.view.set_modifiers(ctrl_shift());
    rig.view.key(&key('L'));
    assert!(rig.view.picker.is_some());
    rig.view.key(&key('B'));
    assert!(rig.view.sidebar.is_some() && rig.view.picker.is_none(), "over a session: the list goes");
    assert!(rig.requests().iter().any(|r| matches!(r, Request::Resize(s) if s.cols < full)));
}

/// A session attached beside the sidebar, which lists `names`.
fn beside_sidebar(names: &[&str]) -> Rig {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.set_modifiers(ctrl_shift());
    rig.view.key(&key('B'));
    rig.view.set_modifiers(Modifiers::default());
    rig.view.notice(Notice::Sessions(names.iter().map(|n| info(n)).collect()));
    rig.requests();
    rig.view.effects();
    rig
}

#[test]
fn beside_the_sidebar_long_lines_and_the_zoomed_page_keep_to_the_pane() {
    let mut rig = beside_sidebar(&["s"]);
    let left = rig.view.pane_left() as f64;
    assert!(left > 0.0);
    let (bw, _) = rig.view.buffer_size();
    let pad = (rig.view.config.padding * rig.view.scale as f32) as f64;
    assert_eq!(rig.view.pane_width(), bw as f64 - pad - left);
    rig.view.unwrap = true;
    let wide = "x".repeat(300);
    let mut long = screen(&["$ "], Modes::default());
    long.cols = 300;
    long.cells = (0..300).map(|i| proto::Cell { c: wide.as_bytes()[i] as char, ..Canvas::<()>::blank() }).collect();
    rig.view.notice(Notice::Screen(long));
    let cw = rig.view.fonts.cell_width as f64;
    assert_eq!(rig.view.max_hscroll(), 300.0 * cw - rig.view.pane_width(), "the last cells can be reached");
    rig.view.zoom = 2.0;
    assert_eq!(rig.view.pan_range()[0], bw as f64 - left, "the zoomed page moves over the pane only");
    rig.view.pan = (-10_000.0, 0.0);
    rig.view.clamp_pan();
    assert_eq!(rig.view.pan.0 as f64, -(bw as f64 - left));
}

#[test]
fn beside_the_sidebar_the_wheel_turns_the_list_and_the_input_method_follows_the_keys() {
    let mut rig = beside_sidebar(&["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n"]);
    let (ox, oy) = rig.view.side_origin();
    let at = (ox as f64 / 2.0 + 5.0, oy as f64 / 2.0 + 60.0);
    rig.view.pointer(at, Pointer::Axis { horizontal: 0.0, vertical: 0.0, discrete: 3 });
    assert!(!rig.requests().iter().any(|r| matches!(r, Request::Scroll { .. })), "not the session");
    let rows = rig.view.full_grid().rows;
    let side = rig.view.sidebar.as_ref().unwrap();
    side.side_screen(28, rows, false);
    assert!(side.side_first.get() > 0, "turned down");

    struct Nowhere;
    impl scene::Texture for Nowhere {
        fn upload(&mut self, _: i32, _: i32, _: i32, _: i32, _: &[u8]) {}
        fn clear(&mut self) {}
    }
    let mut atlas = scene::Atlas::default();
    rig.view.frame(&mut atlas, &mut Nowhere);
    rig.view.effects();
    rig.view.set_modifiers(ctrl_shift());
    rig.view.key(&key('L'));
    rig.view.frame(&mut atlas, &mut Nowhere);
    let rect = rig.view.effects().into_iter().find_map(|e| if let Effect::ImeCursor(r) = e { Some(r) } else { None });
    let left = (rig.view.pane_left() / 2.0) as i32;
    assert!(rect.is_some_and(|r| r.0 < left), "on the sidebar's search: {rect:?}");
}
