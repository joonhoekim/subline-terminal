//! The view without a window: input in, what it asks of the window and the daemon out. The
//! daemon is the other end of a socket pair, read here.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use subline_terminal_proto::{self as proto, Color, Cursor, CursorShape, Modes, Notice, Request, Screen};

use super::*;
use crate::tui::Canvas;

struct Rig {
    view: View,
    /// The modifiers held, which the rig sends with each key and pointer event as a window does.
    held: Modifiers,
    /// The daemon's ends of the window's connections, in the order they were opened: the
    /// window's own first, then the pane's.
    daemon: Rc<RefCell<Vec<proto::Stream>>>,
    /// How many connections the daemon takes in all, when it is to refuse the ones past them.
    takes: Rc<Cell<Option<usize>>>,
}

/// Connections that are socket pairs, the daemon's ends kept for the test; none past `takes`.
struct Pairs {
    daemon: Rc<RefCell<Vec<proto::Stream>>>,
    takes: Rc<Cell<Option<usize>>>,
}

impl Connector for Pairs {
    fn connect(&mut self, _: LinkKind) -> std::io::Result<proto::Stream> {
        if self.takes.get().is_some_and(|most| self.daemon.borrow().len() >= most) {
            return Err(std::io::ErrorKind::ConnectionRefused.into());
        }
        let (ours, theirs) = proto::Stream::pair()?;
        theirs.set_read_timeout(Some(Duration::from_millis(200)))?;
        self.daemon.borrow_mut().push(theirs);
        Ok(ours)
    }

    fn successor(&self, _: &std::path::Path) -> Option<std::path::PathBuf> {
        None
    }
}

impl Rig {
    /// A window with the session alone, its list collapsed.
    fn new(start: Start) -> Self {
        Self::with(start, alone())
    }

    /// A window with the list beside the session.
    fn sided(start: Start) -> Self {
        Self::with(start, config::Config { topbar: false, ..Default::default() })
    }

    fn with(start: Start, config: config::Config) -> Self {
        Self::able(start, config, Abilities::default())
    }

    fn able(start: Start, config: config::Config, abilities: Abilities) -> Self {
        let (daemon, takes) = (Rc::new(RefCell::new(Vec::new())), Rc::new(Cell::new(None)));
        let mut view = View::new(start, config, Box::new(Pairs { daemon: daemon.clone(), takes: takes.clone() }), abilities, (800, 400)).unwrap();
        view.set_scale(2.0);
        Self { view, daemon, takes, held: Modifiers::default() }
    }

    /// The modifiers held from now on.
    fn hold(&mut self, modifiers: Modifiers) {
        self.held = modifiers;
        self.view.modifiers_changed(modifiers);
    }

    fn key(&mut self, key: &Key) {
        self.view.key(key, self.held);
    }

    fn key_repeat(&mut self, key: &Key) {
        self.view.key_repeat(key, self.held);
    }

    fn key_release(&mut self, key: &Key) {
        self.view.key_release(key, self.held);
    }

    fn pointer(&mut self, at: (f64, f64), kind: Pointer) {
        self.view.pointer(at, kind, self.held);
    }

    /// The requests sent on connection `i` (in the order opened) since the last look.
    fn requests_on(&mut self, i: usize) -> Vec<Request> {
        let mut out = Vec::new();
        let mut daemon = self.daemon.borrow_mut();
        let Some(stream) = daemon.get_mut(i) else { return out };
        stream.set_nonblocking(true).unwrap();
        while let Ok(Some(request)) = proto::read::<Request>(stream) {
            out.push(request);
        }
        stream.set_nonblocking(false).unwrap();
        out
    }

    /// The requests sent on every connection since the last look, a connection's after the
    /// one's opened before it.
    fn requests(&mut self) -> Vec<Request> {
        let opened = self.daemon.borrow().len();
        (0..opened).flat_map(|i| self.requests_on(i)).collect()
    }

    fn inputs(&mut self) -> Vec<Vec<u8>> {
        self.requests().into_iter().filter_map(|r| if let Request::Input(bytes) = r { Some(bytes) } else { None }).collect()
    }

    /// A notice on the focused pane's connection.
    fn notice(&mut self, notice: Notice) {
        let link = self.view.pane().link.id();
        self.view.notice(link, notice);
    }

    /// A notice on the window's own connection.
    fn window(&mut self, notice: Notice) {
        let link = self.view.window.id();
        self.view.notice(link, notice);
    }

    /// A frame drawn, for what drawing it tells.
    fn frame(&mut self) {
        self.view.frame(&mut scene::Atlas::default(), &mut Nowhere);
    }

    /// A session attached, showing `rows`.
    fn attached(&mut self, rows: &[&str], modes: Modes) {
        self.view.set_size((800, 400));
        self.notice(Notice::Attached { name: "s".into() });
        self.notice(Notice::Screen(screen(rows, modes)));
        self.requests();
        self.view.effects();
    }
}

/// The settings of a window with the session alone: no list beside it, no topbar.
fn alone() -> config::Config {
    config::Config { sidebar: false, topbar: false, ..Default::default() }
}

fn screen(rows: &[&str], modes: Modes) -> Screen {
    let cols = 20;
    let mut canvas: Canvas<()> = Canvas::new(cols, rows.len());
    for (i, row) in rows.iter().enumerate() {
        canvas.put(i, 0..cols, row, Color::Foreground, Color::Background, 0);
    }
    let cursor = Cursor { col: 0, row: rows.len() as u16 - 1, shape: CursorShape::Block, visible: true, blinking: false };
    Screen {
        cols: cols as u16,
        rows: rows.len() as u16,
        cells: canvas.cells,
        cursor,
        modes,
        offset: 0,
        history: 0,
        above: 0,
        links: vec![],
        scrolled: 0,
        images: vec![],
    }
}

/// An atlas texture that keeps nothing.
struct Nowhere;

impl scene::Texture for Nowhere {
    fn upload(&mut self, _: i32, _: i32, _: i32, _: i32, _: &[u8]) {}
    fn clear(&mut self) {}
}

fn key(c: char) -> Key {
    Key { keysym: Keysym::new(c as u32), utf8: Some(c.to_string()) }
}

#[test]
fn the_first_size_starts_the_session_and_later_ones_resize_it() {
    let mut rig = Rig::new(Start::New(Some("a".into())));
    let listened: Vec<LinkId> = rig.view.effects().into_iter().filter_map(|e| if let Effect::Listen(id, _) = e { Some(id) } else { None }).collect();
    assert_eq!(listened, [rig.view.window.id(), rig.view.pane().link.id()], "the window reads both connections");
    rig.view.set_size((800, 400));
    assert_eq!(rig.requests_on(0), [Request::Subscribe], "the window's own connection subscribes to the list");
    let first = rig.requests_on(1);
    // Told none, the session starts in the daemon's environment.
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
    rig.key(&key('a'));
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
    rig.notice(Notice::Attached { name: "work".into() });
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Title(t) if t == "work")));
    rig.notice(Notice::Title("vim".into()));
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Title(t) if t == "work — vim")));
    rig.notice(Notice::Screen(screen(&["hello"], Modes::default())));
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Redraw)));
    assert!(rig.view.dirty());
}

#[test]
fn pasted_text_ends_lines_in_cr_and_is_bracketed_when_asked() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes { bracketed_paste: true, ..Modes::default() });
    rig.view.paste("a\nb\x1b[201~\x07\tc".into());
    assert_eq!(rig.inputs(), [b"\x1b[200~a\rb[201~\tc\x1b[201~".to_vec()], "no control character but the tab and the line's end");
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
fn a_held_finger_selects_the_word_and_letting_go_offers_it() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["hello world"], Modes::default());
    let (cw, ch) = (rig.view.shared.fonts.cell_width as f64 / 2.0, rig.view.shared.fonts.cell_height as f64 / 2.0);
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
    assert!(rig.view.pane().selection.is_none());
    rig.view.touch_up(1, 20);
    rig.view.hold_elapsed(id, hold);
    assert!(rig.view.pane().selection.is_none());
}

#[test]
fn a_frame_tells_the_input_method_where_the_cursor_is_once() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    let mut atlas = scene::Atlas::default();
    let frame = rig.view.frame(&mut atlas, &mut Nowhere);
    assert!(!frame.panes[0].vertices.is_empty());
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
    assert!(rig.view.pane().zoom > 1.5, "{}", rig.view.pane().zoom);
    let pan = rig.view.pane().pan;
    rig.view.pan_begin((200.0, 100.0));
    rig.view.pan_by((-50.0, 0.0), 10);
    rig.view.pan_by((-50.0, -40.0), 20);
    assert!(rig.view.pane().pan.0 < pan.0 && rig.view.pane().pan.1 < pan.1, "left and up: {pan:?} to {:?}", rig.view.pane().pan);
    rig.view.pan_end(30);
    assert!(rig.view.moving(), "it slides on");
    assert!(rig.view.pane().selection.is_none() && rig.view.menu.is_none(), "no tap, no hold");
}

#[test]
fn a_trackpad_pinch_only_zooms_about_where_it_began() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["hello world"; 2], Modes::default());
    let (x, y) = (200.0, 100.0);
    rig.view.magnify_begin((x as f64, y as f64));
    rig.view.magnify(1.0);
    rig.view.magnify(0.25);
    let (zoom, pan) = (rig.view.pane().zoom, rig.view.pane().pan);
    assert!(zoom > 2.0, "{zoom}");
    assert!(pan.0 < 0.0 && (pan.0 * y - pan.1 * x).abs() < 0.01, "about the point it began at: {zoom} {pan:?}");
}

fn ctrl_shift() -> Modifiers {
    Modifiers { ctrl: true, shift: true, ..Modifiers::default() }
}

#[test]
fn the_terminals_keys_work_while_finding_and_paste_into_what_is_found() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes { bracketed_paste: true, ..Modes::default() });
    rig.hold(ctrl_shift());
    rig.key(&key('F'));
    rig.key(&key('V'));
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Paste(Selection::Clipboard))));
    rig.hold(Modifiers::default());
    rig.view.paste("ab".into());
    assert_eq!(rig.view.pane().find.as_ref().map(|f| f.query.as_str()), Some("ab"), "not bracketed, not the letter V");
    rig.hold(ctrl_shift());
    rig.key(&key('W'));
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

fn info(name: &str) -> proto::SessionInfo {
    proto::SessionInfo {
        name: name.into(),
        title: String::new(),
        attached: 0,
        ended: None,
        active_ms: 0,
        used_ms: 0,
        unseen: false,
        bell: false,
        cwd: None,
        program: None,
        id: 0,
        status: None,
        notified_ms: 0,
        progress: None,
        beside: None,
        tail: Vec::new(),
    }
}

/// A session `s` attached beside the list, which has `s` and `names` in it.
fn beside_sidebar(names: &[&str]) -> Rig {
    let mut rig = Rig::sided(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    let mut all = vec![proto::SessionInfo { attached: 1, ..info("s") }];
    all.extend(names.iter().map(|n| info(n)));
    rig.window(Notice::Sessions(all));
    rig.requests();
    rig.view.effects();
    rig
}

fn attach_asked(requests: &[Request]) -> Option<String> {
    requests.iter().find_map(|r| if let Request::Attach { name, .. } = r { Some(name.clone()) } else { None })
}

fn press_key(rig: &mut Rig, sym: Keysym) {
    rig.key(&Key { keysym: sym, utf8: None });
}

#[test]
fn a_window_with_no_session_named_takes_the_one_used_last_that_no_window_shows() {
    let mut rig = Rig::sided(Start::Pick);
    rig.view.set_size((800, 400));
    assert_eq!(rig.requests_on(0), [Request::Subscribe], "the list comes as the window subscribes");
    assert_eq!(attach_asked(&rig.requests()), None, "not before it comes");
    let at = |name: &str, used_ms, attached, ended| proto::SessionInfo { used_ms, attached, ended, ..info(name) };
    rig.window(Notice::Sessions(vec![at("shown", 9, 1, None), at("old", 3, 0, None), at("used", 5, 0, None), at("gone", 8, 0, Some(None))]));
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("used"));
    rig.window(Notice::Sessions(vec![at("x", 1, 0, None)]));
    assert_eq!(attach_asked(&rig.requests()), None, "only when the window opens");

    let mut rig = Rig::sided(Start::Pick);
    rig.view.set_size((800, 400));
    rig.window(Notice::Sessions(vec![at("shown", 9, 1, None)]));
    assert!(rig.requests().iter().any(|r| matches!(r, Request::New { .. })), "none free: a new one");
}

#[test]
fn the_list_takes_its_cells_and_a_press_on_a_session_shows_it_here() {
    let mut rig = Rig::sided(Start::New(None));
    rig.view.set_size((800, 400));
    let requests = rig.requests_on(1);
    let size = match requests.iter().find(|r| matches!(r, Request::New { .. })) {
        Some(Request::New { size, .. }) => *size,
        _ => panic!("{requests:?}"),
    };
    assert_eq!(size.cols, rig.view.full_grid().cols - rig.view.shared.config.sidebar_width as u16, "less the list");
    rig.notice(Notice::Attached { name: "s".into() });
    rig.notice(Notice::Screen(screen(&["$ "], Modes::default())));
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info("s") }, info("other")]));
    rig.requests();
    let side = rig.view.list.side_screen(28, rig.view.full_grid().rows, false).text();
    assert!(side.iter().any(|l| l.contains("● s")) && side.iter().any(|l| l.contains("○ other")), "{side:#?}");
    rig.key(&key('a'));
    assert_eq!(rig.inputs(), [b"a".to_vec()], "the keys go to the session");
    let (cw, ch) = (rig.view.shared.fonts.cell_width as f64 / 2.0, rig.view.shared.fonts.cell_height as f64 / 2.0);
    let (ox, oy) = rig.view.side_origin();
    let row = side.iter().position(|l| l.contains("other")).unwrap() as f64;
    rig.pointer((ox as f64 / 2.0 + 4.5 * cw, oy as f64 / 2.0 + (row + 0.5) * ch), Pointer::Press(Some(mouse::Button::Left)));
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("other"));
    assert!(!rig.view.side_focus, "the keys back to the session");
}

#[test]
fn the_list_with_the_keys_finds_looks_at_what_it_chooses_and_takes_it_up() {
    let mut rig = beside_sidebar(&["build", "logs"]);
    rig.hold(ctrl_shift());
    rig.key(&key('L'));
    rig.hold(Modifiers::default());
    assert!(rig.view.side_focus);
    press_key(&mut rig, Keysym::Down);
    let requests = rig.requests();
    assert!(requests.iter().any(|r| matches!(r, Request::Peek { name, .. } if name == "build")), "looked at: {requests:?}");
    assert_eq!(attach_asked(&requests), None, "not attached");
    rig.window(Notice::Peek { name: "build".into(), screen: Some(screen(&["building"], Modes::default())) });
    rig.key(&key('x'));
    assert!(rig.inputs().is_empty(), "no key to the session or the one looked at");
    press_key(&mut rig, Keysym::BackSpace);
    press_key(&mut rig, Keysym::Escape);
    assert!(!rig.view.side_focus && rig.view.browse.is_none(), "Esc: back to the session as it was");
    rig.hold(ctrl_shift());
    rig.key(&key('L'));
    rig.hold(Modifiers::default());
    rig.key(&key('l'));
    rig.view.paste("o".into());
    rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("logs"));
    assert!(rig.inputs().is_empty());
}

#[test]
fn a_session_that_ends_stays_under_a_bar_until_it_is_cleared_away() {
    let mut rig = beside_sidebar(&["other"]);
    rig.notice(Notice::Exited { code: Some(1) });
    assert!(!rig.view.exited() && rig.view.pane().ended == Some(Some(1)));
    assert!(rig.view.labels(&rig.view.arrangement()).iter().any(|l| l.text.contains("코드 1") || l.text.contains("code 1")));
    rig.key(&key('a'));
    assert!(rig.inputs().is_empty(), "no keys to an ended session");
    rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    let requests = rig.requests();
    assert!(requests.contains(&Request::Kill { name: "s".into() }));
    assert_eq!(attach_asked(&requests).as_deref(), Some("other"));
}

#[test]
fn a_session_cleared_away_gives_its_place_to_the_next_on_the_list_not_the_one_used_last() {
    let used = |name: &str, used_ms: u64| proto::SessionInfo { used_ms, ..info(name) };
    let own = || proto::SessionInfo { attached: 1, ..info("s") };
    for (list, next) in [(vec![used("a", 90), own(), used("c", 20), used("d", 80)], "c"), (vec![used("a", 90), used("c", 20), own()], "c")] {
        let mut rig = Rig::sided(Start::New(None));
        rig.attached(&["$ "], Modes::default());
        rig.window(Notice::Sessions(list));
        rig.requests();
        rig.notice(Notice::Exited { code: Some(0) });
        rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
        assert_eq!(attach_asked(&rig.requests()).as_deref(), Some(next));
    }
}

/// Session `s` beside the list, with `b` and `c` after it, their ids 1 to 3; and the surface
/// point of the middle of a session's first row.
fn three_beside() -> (Rig, impl Fn(&Rig, &str) -> (f64, f64)) {
    let mut rig = Rig::sided(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    let list = [("s", 1), ("b", 0), ("c", 0)].iter().zip(1..).map(|((name, attached), id)| proto::SessionInfo { id, attached: *attached, ..info(name) });
    rig.window(Notice::Sessions(list.collect()));
    rig.requests();
    rig.view.effects();
    let at = |rig: &Rig, name: &str| {
        let side = rig.view.list.side_screen(rig.view.side_shown() as u16, rig.view.full_grid().rows, false).text();
        let row = side.iter().position(|l| l.contains(&format!(" {name} "))).unwrap_or_else(|| panic!("{name} in {side:#?}")) as f64;
        let (cw, ch) = (rig.view.shared.fonts.cell_width as f64 / 2.0, rig.view.shared.fonts.cell_height as f64 / 2.0);
        let (ox, oy) = rig.view.side_origin();
        (ox as f64 / 2.0 + 4.5 * cw, oy as f64 / 2.0 + (row + 0.5) * ch)
    };
    (rig, at)
}

fn moves(requests: &[Request]) -> Vec<(u64, Option<u64>)> {
    requests.iter().filter_map(|r| if let Request::Move { id, before } = r { Some((*id, *before)) } else { None }).collect()
}

#[test]
fn a_session_dragged_in_the_sidebar_is_moved_where_it_is_let_go() {
    let (mut rig, at) = three_beside();
    let (from, to) = (at(&rig, "b"), at(&rig, "c"));
    rig.pointer(from, Pointer::Press(Some(mouse::Button::Left)));
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("b"), "pressed, it is shown");
    rig.pointer((from.0 + 1.0, from.1 + 1.0), Pointer::Motion);
    assert!(!rig.view.list.moving(), "not for a hand that shook");
    rig.pointer(to, Pointer::Motion);
    assert!(rig.view.list.moving());
    assert_eq!(at(&rig, "b"), to, "shown where it would go");
    rig.pointer(to, Pointer::Release(Some(mouse::Button::Left)));
    assert_eq!(moves(&rig.requests()), [(2, None)]);
    assert_eq!(rig.view.list.running(), ["s", "c", "b"]);

    rig.pointer(at(&rig, "c"), Pointer::Press(Some(mouse::Button::Left)));
    rig.pointer(at(&rig, "s"), Pointer::Motion);
    press_key(&mut rig, Keysym::Escape);
    rig.pointer(at(&rig, "s"), Pointer::Release(Some(mouse::Button::Left)));
    assert_eq!(moves(&rig.requests()), [], "Esc calls it off");
    assert_eq!(rig.view.list.running(), ["s", "c", "b"]);
}

#[test]
fn a_finger_held_on_a_session_gets_its_menu_and_dragged_on_moves_it() {
    let (mut rig, at) = three_beside();
    let (from, to) = (at(&rig, "c"), at(&rig, "s"));
    rig.view.touch_down(1, from);
    let hold = rig.view.effects().into_iter().find_map(|e| if let Effect::Hold { id, hold, .. } = e { Some((id, hold)) } else { None });
    let (id, hold) = hold.expect("a hold asked for");
    rig.view.hold_elapsed(id, hold);
    assert!(rig.view.menu.is_some(), "its menu");
    rig.view.touch_motion(1, 300, to);
    assert!(rig.view.menu.is_none() && rig.view.list.moving(), "dragged: the menu goes");
    rig.view.touch_up(1, 600);
    assert_eq!(moves(&rig.requests()), [(3, Some(1))]);
    assert_eq!(attach_asked(&rig.requests()), None, "not shown for that");

    rig.view.touch_down(1, from);
    let hold = rig.view.effects().into_iter().find_map(|e| if let Effect::Hold { id, hold, .. } = e { Some((id, hold)) } else { None });
    let (id, hold) = hold.expect("a hold asked for");
    rig.view.hold_elapsed(id, hold);
    rig.view.touch_up(1, 600);
    assert!(rig.view.menu.is_some() && !rig.view.list.moving(), "let go without moving, the menu stays");
    assert_eq!(moves(&rig.requests()), []);
}

#[test]
fn the_keys_move_the_session_shown_or_chosen_and_go_to_the_sessions_and_back() {
    let (mut rig, _) = three_beside();
    rig.hold(ctrl_shift());
    press_key(&mut rig, Keysym::Page_Down);
    assert_eq!(moves(&rig.requests()), [(1, Some(3))], "the one shown, a place down");
    press_key(&mut rig, Keysym::Page_Up);
    assert_eq!(moves(&rig.requests()), [(1, Some(2))]);
    assert!(rig.inputs().is_empty(), "the program hears none of it");

    press_key(&mut rig, Keysym::Up);
    assert_eq!(rig.inputs().len(), 1, "with one pane there is nowhere up: the program's key");
    press_key(&mut rig, Keysym::Left);
    assert!(rig.view.side_focus, "left of the only pane are the sessions");
    press_key(&mut rig, Keysym::Down);
    assert_eq!(rig.view.list.chosen_name().as_deref(), Some("b"), "down the sessions");
    press_key(&mut rig, Keysym::Page_Down);
    assert_eq!(moves(&rig.requests()), [(2, None)], "the one chosen");
    assert_eq!(rig.view.list.chosen_name().as_deref(), Some("b"));
    press_key(&mut rig, Keysym::Up);
    assert_eq!(rig.view.list.chosen_name().as_deref(), Some("c"));
    press_key(&mut rig, Keysym::Right);
    assert!(!rig.view.side_focus, "and back to the pane");
    assert!(rig.inputs().is_empty());

    rig.key(&key('B'));
    press_key(&mut rig, Keysym::Left);
    assert!(!rig.view.side_focus, "collapsed, there is nothing at the left");
    assert_eq!(rig.inputs().len(), 1, "and the program gets the key");
}

#[test]
fn the_sessions_marked_end_from_the_menu_of_one_and_a_session_opens_in_a_window_from_its_menu() {
    let (mut rig, at) = three_beside();
    let (b, c) = (at(&rig, "b"), at(&rig, "c"));
    rig.pointer(c, Pointer::Press(Some(mouse::Button::Right)));
    let items: Vec<context_menu::Item> = rig.view.menu.as_ref().expect("the menu").items.iter().map(|(item, _)| item.clone()).collect();
    assert!(items.contains(&context_menu::Item::OpenWindow("c".into())), "{items:?}");
    rig.view.menu_do(Some(context_menu::Item::OpenWindow("c".into())));
    let effects = rig.view.effects();
    assert!(effects.iter().any(|e| matches!(e, Effect::NewWindow { args, .. } if args.iter().any(|a| a == "c"))), "{effects:?}");

    rig.hold(Modifiers { shift: true, ..Default::default() });
    rig.pointer(c, Pointer::Press(Some(mouse::Button::Left)));
    rig.pointer(c, Pointer::Release(Some(mouse::Button::Left)));
    assert_eq!(rig.view.list.marked(), ["s", "b", "c"], "Shift: from the one shown to the one pressed");
    let own = at(&rig, "s");
    let one_more = if cfg!(target_os = "macos") { Modifiers { logo: true, ..Default::default() } } else { Modifiers { ctrl: true, ..Default::default() } };
    rig.hold(one_more);
    rig.pointer(own, Pointer::Press(Some(mouse::Button::Left)));
    rig.pointer(own, Pointer::Release(Some(mouse::Button::Left)));
    rig.pointer(b, Pointer::Motion);
    assert!(!rig.view.list.moving(), "a marking press drags nothing");
    assert_eq!(attach_asked(&rig.requests()), None, "marked, not shown");
    assert_eq!(rig.view.list.marked(), ["b", "c"], "Ctrl, on macOS Cmd: the one pressed alone");
    if cfg!(target_os = "macos") {
        rig.hold(Modifiers { ctrl: true, ..Default::default() });
        rig.pointer(c, Pointer::Press(Some(mouse::Button::Left)));
        assert!(rig.view.menu.take().is_some(), "Ctrl and a press there: the menu");
        assert_eq!(rig.view.list.marked(), ["b", "c"]);
    }
    rig.hold(Modifiers::default());
    rig.pointer(c, Pointer::Press(Some(mouse::Button::Right)));
    let items: Vec<context_menu::Item> = rig.view.menu.as_ref().expect("the menu").items.iter().map(|(item, _)| item.clone()).collect();
    assert_eq!(items, [context_menu::Item::EndSessions(vec!["b".into(), "c".into()])]);
    rig.view.menu_do(items.into_iter().next());
    let killed: Vec<String> = rig.requests().into_iter().filter_map(|r| if let Request::Kill { name } = r { Some(name) } else { None }).collect();
    assert_eq!(killed, ["b", "c"]);
    assert!(rig.view.list.marked().is_empty());
}

#[test]
fn a_finger_and_a_trackpads_two_turn_the_sessions_under_them() {
    let mut rig = Rig::sided(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.window(Notice::Sessions((0..40).map(|n| info(&format!("n{n}"))).collect()));
    rig.view.effects();
    let row = rig.view.shared.fonts.cell_height as f64 / 2.0;
    let (ox, oy) = rig.view.side_origin();
    let at = (ox as f64 / 2.0 + 20.0, oy as f64 / 2.0 + 12.0 * row);
    let first = |rig: &Rig| {
        rig.view.list.side_screen(rig.view.side_shown() as u16, rig.view.full_grid().rows, false);
        rig.view.list.side_first.get()
    };
    assert_eq!(first(&rig), 0);
    rig.view.touch_down(1, at);
    rig.view.touch_motion(1, 10, (at.0, at.1 - 8.0 * row));
    rig.view.touch_up(1, 20);
    let after = first(&rig);
    assert!(after > 0, "a finger moved up shows those further down");
    assert_eq!(attach_asked(&rig.requests()), None, "and takes none up");
    rig.view.pan_begin(at);
    rig.view.pan_by((0.0, 40.0 * row), 30);
    rig.view.pan_end(40);
    assert_eq!(first(&rig), 0, "and back");
}

#[test]
fn a_session_another_took_off_the_list_gives_its_place_to_the_one_that_was_next() {
    let used = |name: &str, id: u64, used_ms: u64| proto::SessionInfo { id, used_ms, ..info(name) };
    let mut rig = Rig::sided(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.window(Notice::Sessions(vec![used("a", 1, 90), proto::SessionInfo { attached: 1, id: 2, ..info("s") }, used("c", 3, 20), used("d", 4, 80)]));
    rig.requests();
    rig.notice(Notice::Exited { code: Some(0) });
    rig.window(Notice::Sessions(vec![used("c", 3, 20), used("d", 4, 80)]));
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("c"), "though the one before it went too, and d was used last");
}

#[test]
fn collapsing_gives_the_session_the_whole_width_and_the_list_comes_over_it_for_a_while() {
    let mut rig = beside_sidebar(&["other"]);
    let full = rig.view.full_grid().cols;
    rig.hold(ctrl_shift());
    rig.key(&key('B'));
    assert!(rig.requests().iter().any(|r| matches!(r, Request::Resize(s) if s.cols == full)));
    rig.key(&key('L'));
    assert!(rig.view.side_focus && rig.view.drawer && rig.view.side_shown() > 0 && rig.view.side_cols() == 0);
    assert!(!rig.requests().iter().any(|r| matches!(r, Request::Resize(_))), "over the session, not beside it");
    rig.hold(Modifiers::default());
    press_key(&mut rig, Keysym::Escape);
    assert!(!rig.view.drawer && rig.view.side_shown() == 0);
}

#[test]
fn a_key_goes_to_the_session_that_waits() {
    let mut rig = beside_sidebar(&["b", "c"]);
    rig.hold(ctrl_shift());
    rig.key(&key('J'));
    assert_eq!(attach_asked(&rig.requests()), None, "none waits");
    let waiting = proto::Status { state: proto::Activity::Waiting, note: String::new(), since_ms: 0 };
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info("s") }, info("b"), proto::SessionInfo { status: Some(waiting), ..info("c") }]));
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
fn a_key_typed_as_the_daemon_goes_does_not_close_the_window() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.daemon.borrow_mut().clear();
    for c in "typed".chars() {
        rig.key(&key(c));
    }
    assert!(!rig.view.exited(), "it connects again once the reader tells");
}

#[test]
fn a_connection_that_ends_takes_the_window_to_the_daemon_again_and_the_pane_back_to_its_session() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.focus(true);
    rig.view.set_env(vec![b"HOME=/h".to_vec()]);
    rig.requests();
    let (window, pane) = (rig.view.window.id(), rig.view.pane().link.id());
    rig.view.link_ended(pane);
    assert!(!rig.view.exited());
    let listened: Vec<LinkId> = rig.view.effects().into_iter().filter_map(|e| if let Effect::Listen(id, _) = e { Some(id) } else { None }).collect();
    assert_eq!(listened, [rig.view.window.id(), rig.view.pane().link.id()], "both connections anew");
    assert!(!listened.contains(&window) && !listened.contains(&pane), "under new ids");
    assert_eq!(rig.requests_on(2), [Request::Subscribe], "the window's own first");
    let again = rig.requests_on(3);
    assert!(matches!(again.first(), Some(Request::Environment(env)) if env.contains(&b"HOME=/h".to_vec())), "the environment the window was told: {again:?}");
    assert!(matches!(again.get(1), Some(Request::Attach { name, .. }) if name == "s"), "the pane's session again: {again:?}");
    assert!(again.contains(&Request::Focus(true)), "{again:?}");

    // The other connection's end, and what the old ones said late, are of connections gone.
    rig.view.link_ended(window);
    assert_eq!(rig.daemon.borrow().len(), 4, "not connected again");
    rig.view.notice(pane, Notice::Screen(screen(&["old"], Modes::default())));
    rig.view.notice(window, Notice::Sessions(vec![info("old")]));
    assert!(rig.view.list.sessions.is_empty());
    rig.notice(Notice::Screen(screen(&["new"], Modes::default())));
    assert_eq!(rig.view.pane().screen.as_ref().map(|s| s.text()[0].clone()).as_deref(), Some("new"));
}

#[test]
fn notices_are_of_the_connection_they_came_on() {
    let mut rig = Rig::sided(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.notice(Notice::Sessions(vec![info("s"), info("other")]));
    assert!(rig.view.list.sessions.is_empty(), "the list is the window's own connection's");
    rig.window(Notice::Sessions(vec![info("s"), info("other")]));
    assert_eq!(rig.view.list.sessions.len(), 2);
    rig.hold(ctrl_shift());
    rig.key(&key('L'));
    rig.hold(Modifiers::default());
    press_key(&mut rig, Keysym::Down);
    assert!(rig.requests_on(0).iter().any(|r| matches!(r, Request::Peek { name, .. } if name == "other")), "looked at on the window's");
    rig.notice(Notice::Peek { name: "other".into(), screen: Some(screen(&["looked at"], Modes::default())) });
    assert!(rig.view.browse.as_ref().is_some_and(|(_, s)| s.is_none()), "not an answer on the pane's");
    rig.window(Notice::Peek { name: "other".into(), screen: Some(screen(&["looked at"], Modes::default())) });
    assert!(rig.view.browse.as_ref().is_some_and(|(_, s)| s.is_some()));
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
    rig.notice(Notice::Exited { code: Some(0) });
    press_key(&mut rig, Keysym::Tab);
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("c"));
    rig.notice(Notice::Attached { name: "c".into() });
    rig.view.perform(bindings::Action::LastSession);
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("s"), "the one before the one that ended");
}

#[test]
fn the_settings_cover_the_window_and_their_sessions_tab_gives_the_list_the_keys() {
    let mut rig = beside_sidebar(&[]);
    rig.hold(ctrl_shift());
    rig.key(&key(','));
    assert!(rig.view.picker.as_ref().is_some_and(|p| p.tab == picker::Tab::Settings));
    rig.hold(Modifiers { ctrl: true, ..Modifiers::default() });
    press_key(&mut rig, Keysym::Tab);
    assert!(rig.view.picker.is_none() && rig.view.side_focus);
}

#[test]
fn the_help_covers_the_window_from_its_key_and_the_sidebars_button_and_the_wheel_turns_it() {
    let mut rig = beside_sidebar(&[]);
    let shown = |rig: &Rig| rig.view.picker.as_ref().map(|p| p.tab);
    rig.hold(ctrl_shift());
    rig.key(&key('?'));
    assert_eq!(shown(&rig), Some(picker::Tab::Help));
    rig.key(&key(','));
    assert_eq!(shown(&rig), Some(picker::Tab::Settings), "the settings asked for take its place");
    rig.key(&key('?'));
    assert_eq!(shown(&rig), Some(picker::Tab::Help));
    rig.hold(Modifiers::default());
    let rows = |rig: &Rig| rig.view.probe_state().picker.unwrap();
    let before = rows(&rig);
    let offset = rig.view.pane().offset;
    rig.pointer((300.0, 200.0), Pointer::Axis { horizontal: 0.0, vertical: 0.0, discrete: 1 });
    assert_eq!(rig.view.pane().offset, offset, "the session under it stays");
    assert_ne!(rows(&rig), before, "turned");
    press_key(&mut rig, Keysym::Escape);
    assert!(rig.view.picker.is_none() && !rig.view.side_focus);

    rig.view.side_choose(picker::Choice::Help);
    assert_eq!(shown(&rig), Some(picker::Tab::Help), "the sidebar's button");
    rig.view.act(bindings::Action::OpenConfig);
    assert_eq!(shown(&rig), Some(picker::Tab::Settings), "asked from a menu, the settings take its place");
    rig.view.picker = None;
    rig.view.act(bindings::Action::Help);
    assert_eq!(shown(&rig), Some(picker::Tab::Help));
}

#[test]
fn a_first_press_on_the_session_while_the_list_has_the_keys_only_takes_them_back() {
    let mut rig = beside_sidebar(&[]);
    rig.notice(Notice::Screen(screen(&["$ "], Modes { mouse: true, ..Modes::default() })));
    rig.hold(ctrl_shift());
    rig.key(&key('L'));
    rig.hold(Modifiers::default());
    let l = rig.view.layout();
    let at = (l.origin.0 as f64 / 2.0 + 10.0, l.origin.1 as f64 / 2.0 + 5.0);
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    assert!(!rig.view.side_focus && rig.inputs().is_empty(), "taken back, not reported");
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    assert!(!rig.inputs().is_empty(), "the next press goes to the program");
}

#[test]
fn beside_the_list_long_lines_and_the_zoomed_page_keep_to_the_pane() {
    let mut rig = beside_sidebar(&[]);
    let place = rig.view.place();
    let (left, width, body) = (place.text.x as f64, place.text.w as f64, place.body.x as f64);
    let (bw, _) = rig.view.buffer_size();
    let pad = (rig.view.shared.config.padding * rig.view.shared.scale as f32) as f64;
    let side = rig.view.shared.config.sidebar_width as f64 * rig.view.shared.fonts.cell_width as f64;
    assert_eq!((left, body), (pad + side, side), "the cells right after the list's");
    assert_eq!(width, bw as f64 - pad - left);
    rig.view.pane_mut().unwrap = true;
    let mut long = screen(&["$ "], Modes::default());
    long.cols = 300;
    long.cells = (0..300).map(|_| proto::Cell { c: 'x', ..Canvas::<()>::blank() }).collect();
    rig.notice(Notice::Screen(long));
    let cw = rig.view.shared.fonts.cell_width as f64;
    assert_eq!(rig.view.max_hscroll(), 300.0 * cw - width, "the last cells can be reached");
    rig.view.pane_mut().zoom = 2.0;
    assert_eq!(rig.view.pan_range()[0], bw as f64 - body, "the zoomed page moves over the pane only");
    rig.view.pane_mut().pan = (-10_000.0, 0.0);
    rig.view.clamp_pan();
    assert_eq!(rig.view.pane().pan.0 as f64, -(bw as f64 - body));
}

#[test]
fn the_probe_tells_the_one_pane_beside_the_list_as_its_flat_fields_do() {
    let rig = beside_sidebar(&[]);
    let state = rig.view.probe_state();
    let [pane] = &state.panes[..] else { panic!("one pane: {}", state.panes.len()) };
    assert_eq!((pane.name.as_str(), pane.cols, pane.rows, pane.offset), (state.name.as_str(), state.cols, state.rows, state.offset));
    let (x, y) = (state.origin.0 - state.pad, state.origin.1 - state.pad);
    let near = |a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)| [a.0 - b.0, a.1 - b.1, a.2 - b.2, a.3 - b.3].iter().all(|d| d.abs() < 0.01);
    assert!(x > 0.0, "right of the list");
    assert!(near(pane.rect, (x, y, state.size.0 as f32 - x, state.size.1 as f32 - y)), "the rest of the window, its margin round the cells: {:?}", pane.rect);
    assert_eq!(state.focus, 0);
    let layout = serde_json::to_value(&state.layout).unwrap();
    assert_eq!(layout, serde_json::json!({ "mode": "master-stack", "tree": 0, "borders": [] }));
}

#[test]
fn the_lists_line_lies_over_an_ended_pane_and_the_pane_shows_its_own_again_after() {
    let mut rig = beside_sidebar(&["other"]);
    rig.notice(Notice::Exited { code: Some(1) });
    let words = |rig: &Rig| rig.view.context().map(|c| c.words);
    assert_eq!(words(&rig), Some((lang::t().ended_bar)(Some(1))));
    rig.hold(ctrl_shift());
    rig.key(&key('L'));
    rig.hold(Modifiers::default());
    assert_eq!(words(&rig).as_deref(), Some(rig.view.list.side_keys().as_str()), "the window's line over the pane's");
    assert_eq!(rig.view.context_lines(&rig.view.arrangement()).len(), 1, "one line where they meet");
    press_key(&mut rig, Keysym::Escape);
    assert_eq!(words(&rig), Some((lang::t().ended_bar)(Some(1))));
}

#[test]
fn beside_the_list_the_wheel_turns_it_and_the_input_method_follows_the_keys() {
    let mut rig = beside_sidebar(&["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n"]);
    let (ox, oy) = rig.view.side_origin();
    let at = (ox as f64 / 2.0 + 5.0, oy as f64 / 2.0 + 60.0);
    rig.pointer(at, Pointer::Axis { horizontal: 0.0, vertical: 0.0, discrete: 3 });
    assert!(!rig.requests().iter().any(|r| matches!(r, Request::Scroll { .. })), "not the session");
    rig.view.list.side_screen(28, rig.view.full_grid().rows, false);
    assert!(rig.view.list.side_first.get() > 0, "turned down");

    let mut atlas = scene::Atlas::default();
    rig.view.frame(&mut atlas, &mut Nowhere);
    rig.view.effects();
    rig.hold(ctrl_shift());
    rig.key(&key('L'));
    rig.view.frame(&mut atlas, &mut Nowhere);
    let rect = rig.view.effects().into_iter().find_map(|e| if let Effect::ImeCursor(r) = e { Some(r) } else { None });
    let left = (rig.view.place().text.x / 2.0) as i32;
    assert!(rect.is_some_and(|r| r.0 < left), "on the list's search: {rect:?}");
}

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
    let l = rig.view.layout();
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
    assert!(rig.view.told.is_none());
    rig.view.failed("open.file: nowhere: not found".into());
    let told = rig.view.told.as_ref().expect("said on the window's line");
    assert_eq!((told.words.as_str(), told.tone), ("open.file: nowhere: not found", Tone::Alarm));
    rig.notice(Notice::Screen(screen(&["other"], Modes::default())));
    assert_eq!(rig.view.pane().link_under, None, "the screen changed under it");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_list_with_the_keys_says_them_along_the_bottom_where_a_new_name_is_typed() {
    let mut rig = beside_sidebar(&["other"]);
    let words = |rig: &Rig| rig.view.context().map(|c| c.words);
    assert_eq!(words(&rig), None);
    rig.hold(ctrl_shift());
    rig.key(&key('L'));
    rig.hold(Modifiers { ctrl: true, ..Modifiers::default() });
    assert_eq!(words(&rig).as_deref(), Some(rig.view.list.side_keys().as_str()));
    rig.key(&Key { keysym: Keysym::r, utf8: Some("\u{12}".into()) });
    rig.hold(Modifiers::default());
    rig.key(&key('2'));
    rig.view.input_method("한".into(), None);
    assert_eq!(words(&rig), Some(format!("{}s2한▏", lang::t().new_name)));
    let caret = rig.view.context_caret(&rig.view.arrangement()).expect("typed on the line");
    let line = rig.view.context_line().unwrap()[0].rect;
    assert!(caret.1 as f32 >= line.y / 2.0 && caret.0 as f32 > line.x / 2.0, "{caret:?} on {line:?}");
    rig.frame();
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::ImeCursor(r) if *r == caret)), "the input method composes there");
    rig.view.input_method(String::new(), None);
    press_key(&mut rig, Keysym::Escape);
    rig.hold(Modifiers { ctrl: true, ..Modifiers::default() });
    rig.key(&Key { keysym: Keysym::x, utf8: Some("\u{18}".into()) });
    let c = rig.view.context().unwrap();
    assert!(c.tone == super::Tone::Alarm && c.words == lang::t().sure, "{:?}", c.words);
}

#[test]
fn ending_the_session_shown_is_asked_on_the_list_and_the_second_press_ends_it_the_window_staying() {
    let mut rig = beside_sidebar(&["other"]);
    rig.hold(ctrl_shift());
    rig.key(&key('Q'));
    assert!(rig.view.side_focus, "the list asks");
    let c = rig.view.context().unwrap();
    assert!(c.tone == super::Tone::Alarm && c.words == lang::t().sure, "{:?}", c.words);
    assert!(!rig.requests().iter().any(|r| matches!(r, Request::Kill { .. })), "not at once");
    // The modifiers let go and pressed again on the way to the second press.
    rig.hold(Modifiers::default());
    press_key(&mut rig, Keysym::Control_L);
    press_key(&mut rig, Keysym::Shift_L);
    rig.hold(ctrl_shift());
    rig.key(&key('Q'));
    assert!(rig.requests().contains(&Request::Kill { name: "s".into() }));
    assert!(!rig.view.exited() && !rig.view.side_focus, "the window stays, the keys back at the session");
    // Ended, the same key clears it away for the one used last.
    rig.notice(Notice::Exited { code: None });
    rig.requests();
    rig.key(&key('Q'));
    let requests = rig.requests();
    assert!(requests.contains(&Request::Kill { name: "s".into() }));
    assert_eq!(attach_asked(&requests).as_deref(), Some("other"));
}

#[test]
fn another_key_calls_the_end_asked_off() {
    let mut rig = beside_sidebar(&["other"]);
    rig.hold(ctrl_shift());
    rig.key(&key('Q'));
    rig.hold(Modifiers::default());
    press_key(&mut rig, Keysym::Escape);
    assert!(!rig.view.side_focus);
    rig.hold(ctrl_shift());
    rig.key(&key('Q'));
    assert!(!rig.requests().iter().any(|r| matches!(r, Request::Kill { .. })), "asked anew");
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
        rig.requests();
        rig.view.effects();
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
    assert!(rig.inputs().is_empty() && rig.view.pane().history.is_some() && rig.view.pane().pending_paste.is_none());

    // Typed at the prompt, not run: only while the shell is in front.
    let name = rig.view.pane().name.clone();
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, program: Some("vim".into()), ..info(&name) }]));
    rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    assert!(rig.inputs().is_empty() && rig.view.pane().history.is_some(), "a program is in front");
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info(&name) }]));
    rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    assert_eq!(rig.inputs(), [b"cargo test".to_vec()]);
    assert!(rig.view.pane().history.is_none());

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
    assert!(rig.requests().iter().any(|r| matches!(r, Request::Peek { offset: 0, .. })));
    rig.notice(Notice::Peek { name: name.clone(), screen: Some(screen(&["$ cargo test", "ok", ""], Modes::default())) });
    let all: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|f| std::fs::read_to_string(f.path()).unwrap()).collect();
    assert!(all.contains(&"$ cargo test\nok\n".to_owned()), "{all:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_long_commands_end_is_told_unless_the_window_is_watching_it() {
    let told = |rig: &mut Rig| rig.view.effects().into_iter().find_map(|e| if let Effect::Notify { title, body } = e { Some((title, body)) } else { None });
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
fn ctrl_click_opens_a_link_where_the_program_takes_the_mouse_and_the_rest_goes_to_it() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["see https://x.org", "nothing here"], Modes { mouse: true, sgr_mouse: true, ..Modes::default() });
    let l = rig.view.layout();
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

#[test]
fn the_keys_move_a_cursor_of_the_terminals_own_and_copy_what_is_selected() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ echo one two", "one two", "$ "], Modes::default());
    let at = |rig: &Rig| rig.view.pane().select.as_ref().map(|s| s.cursor);
    rig.hold(ctrl_shift());
    rig.key(&Key { keysym: Keysym::space, utf8: Some(" ".into()) });
    rig.hold(Modifiers::default());
    assert_eq!(at(&rig), Some((0, 0)), "at the terminal's cursor: the bottom row");
    assert_eq!(rig.view.context().unwrap().words, lang::t().select_bar);
    for c in ['k', 'k', 'w', 'w'] {
        rig.key(&key(c));
    }
    assert_eq!(at(&rig), Some((2, 7)), "two rows up, two words on: one");
    rig.key(&key('v'));
    rig.key(&key('j'));
    rig.key(&key('0'));
    rig.key(&key('e'));
    assert_eq!(at(&rig), Some((1, 2)), "the end of the row below's first word");
    let screen = rig.view.pane().screen.clone().unwrap();
    assert_eq!(rig.view.pane().select_span(&screen), Some(((0, 7), (1, 2))), "marked from where it began to the cursor");
    assert!(rig.inputs().is_empty(), "nothing is typed to the program");
    rig.key(&key('y'));
    assert_eq!(rig.requests(), [Request::TextRows { top: 2, bottom: 1 }]);
    assert!(rig.view.pane().select.is_none(), "copying ends it");
    rig.view.effects();
    rig.notice(Notice::TextRows(vec![("$ echo one two      ".into(), false), ("one two             ".into(), false)]));
    let copied = rig.view.effects().into_iter().find_map(|e| if let Effect::Clipboard(text) = e { Some(text) } else { None });
    assert_eq!(copied.as_deref(), Some("one two\none"));

    // Whole lines, the other end, and Esc: the selection first, then the mode.
    rig.view.perform(bindings::Action::SelectMode);
    rig.key(&key('k'));
    rig.key(&key('V'));
    rig.key(&key('k'));
    rig.key(&key('o'));
    assert_eq!(at(&rig), Some((1, 0)), "the cursor at the other end");
    assert_eq!(rig.view.pane().select_span(&screen), Some(((0, 0), (1, 19))), "whole rows");
    rig.key(&Key { keysym: Keysym::Escape, utf8: None });
    assert!(rig.view.pane().select.as_ref().is_some_and(|s| s.anchor.is_none()), "Esc lets the selection go");
    rig.key(&Key { keysym: Keysym::Escape, utf8: None });
    assert!(rig.view.pane().select.is_none(), "and then ends");
    assert!(rig.inputs().is_empty());
}

#[test]
fn a_folder_too_long_for_the_topbar_keeps_its_end() {
    let mut rig = Rig::with(Start::New(None), config::Config { sidebar: false, ..Default::default() });
    rig.attached(&["$ "], Modes::default());
    let cwd = "/srv/projects/a/very/long/way/down/to/subline-terminal";
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, cwd: Some(cwd.into()), ..info("s") }]));
    let rest = |rig: &Rig| rig.view.topbar().unwrap().words[2].text.clone();
    assert_eq!(rest(&rig), format!(" · {cwd}"), "room for it all");
    rig.view.set_size((340, 400));
    let cut = rest(&rig);
    assert!(cut.starts_with(" · …") && cut.ends_with("line-terminal"), "{cut:?}");
}

#[test]
fn an_empty_history_says_why_once_the_daemon_has_answered() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.open_history();
    assert!(rig.requests().contains(&Request::History));
    assert_eq!(rig.view.history_body(&rig.view.arrangement(), rig.view.focus).unwrap().text, "", "not yet heard");
    rig.notice(Notice::History(vec![]));
    let said = rig.view.history_body(&rig.view.arrangement(), rig.view.focus).unwrap().text;
    assert!(!said.is_empty() && lang::t().history_empty.starts_with(&said), "{said:?}");
}

/// The middle of a rectangle of buffer pixels, as a surface point.
fn middle(rig: &Rig, r: panes::Rect) -> (f64, f64) {
    let s = rig.view.shared.scale;
    ((r.x + r.w / 2.0) as f64 / s, (r.y + r.h / 2.0) as f64 / s)
}

fn redraws(rig: &mut Rig) -> usize {
    rig.view.effects().into_iter().filter(|e| matches!(e, Effect::Redraw)).count()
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

#[test]
fn the_pointer_over_a_topbar_button_lights_it_and_a_rest_there_tells_what_it_does() {
    let mut rig = Rig::with(Start::New(None), config::Config { sidebar: false, ..Default::default() });
    rig.attached(&["$ "], Modes::default());
    let bar = rig.view.topbar().unwrap();
    let [find, more] = [TopButton::Find, TopButton::More].map(|b| bar.buttons.iter().find(|(w, _)| *w == b).unwrap().1.rect);
    let plain = bar.buttons[0].1.bg;
    rig.pointer(middle(&rig, find), Pointer::Motion);
    assert_eq!(rig.view.hover, Some(Target::Top(TopButton::Find)));
    let lit = rig.view.topbar().unwrap().buttons.into_iter().find(|(w, _)| *w == TopButton::Find).unwrap().1.bg;
    assert_ne!(lit, plain, "lighter");
    let effects = rig.view.effects();
    assert!(effects.iter().any(|e| matches!(e, Effect::Redraw)));
    let Some(&Effect::Hold { id, hold, after }) = effects.iter().find(|e| matches!(e, Effect::Hold { .. })) else { panic!("{effects:?}") };
    assert_eq!(after, TIP_AFTER);
    let (x, y) = middle(&rig, find);
    rig.pointer((x + 1.0, y + 1.0), Pointer::Motion);
    assert_eq!(redraws(&mut rig), 0, "the same button: nothing to draw again");
    assert!(rig.view.tip_label().is_none(), "not yet");

    rig.view.hold_elapsed(id, hold);
    let tip = rig.view.tip_label().expect("after the rest");
    let key = rig.view.shared.config.keys.short_of(bindings::Action::Find).unwrap();
    assert_eq!(tip.text, format!("{}  {key}", (lang::t().action)(bindings::Action::Find)));
    assert!(tip.rect.y >= find.bottom(), "under the button");
    assert_eq!(redraws(&mut rig), 1);

    // At the window's edge it stays inside.
    rig.pointer(middle(&rig, more), Pointer::Motion);
    let Some(Effect::Hold { id, hold, .. }) = rig.view.effects().into_iter().find(|e| matches!(e, Effect::Hold { .. })) else { panic!() };
    rig.view.hold_elapsed(id, hold - 1);
    assert!(rig.view.tip_label().is_none(), "an older rest is not this one's");
    rig.view.hold_elapsed(id, hold);
    let tip = rig.view.tip_label().unwrap();
    assert!(tip.rect.x + tip.rect.w <= rig.view.buffer_size().0 as f32, "{:?}", tip.rect);
    rig.view.effects();

    rig.pointer((0.0, 0.0), Pointer::Leave);
    assert_eq!(rig.view.hover, None);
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
    assert_eq!(rig.view.pressed, Some(Target::Top(TopButton::Find)));
    assert_ne!(rect(&rig, TopButton::Find).bg, hovered, "pressed is not only over it");
    rig.pointer(at, Pointer::Release(Some(mouse::Button::Left)));
    assert_eq!((rig.view.pressed, rig.view.hover), (None, Some(Target::Top(TopButton::Find))));

    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    rig.pointer((at.0, at.1 + 100.0), Pointer::Motion);
    assert_eq!(rig.view.pressed, None, "moved away");

    // A finger: pressed while it is down, never over.
    rig.pointer(at, Pointer::Leave);
    rig.view.touch_down(1, at);
    assert_eq!((rig.view.pressed, rig.view.hover), (Some(Target::Top(TopButton::Find)), None));
    rig.view.touch_up(1, 0);
    assert_eq!(rig.view.pressed, None);
    rig.view.touch_down(1, at);
    rig.view.touch_cancel();
    assert_eq!(rig.view.pressed, None);
}

#[test]
fn the_pointer_over_a_session_of_the_list_lifts_both_its_rows() {
    let mut rig = beside_sidebar(&["other"]);
    let rows = rig.view.full_grid().rows;
    let side = rig.view.list.side_screen(rig.view.side_shown() as u16, rows, false);
    let row = side.text().iter().position(|l| l.contains("other")).unwrap();
    let (cw, ch) = (rig.view.shared.fonts.cell_width as f64 / 2.0, rig.view.shared.fonts.cell_height as f64 / 2.0);
    let (ox, oy) = rig.view.side_origin();
    let at = |row: f64| (ox as f64 / 2.0 + 4.5 * cw, oy as f64 / 2.0 + (row + 0.5) * ch);
    rig.pointer(at(row as f64), Pointer::Motion);
    assert!(matches!(rig.view.hover, Some(Target::Side(_))), "{:?}", rig.view.hover);
    rig.view.effects();
    rig.pointer(at(row as f64 + 1.0), Pointer::Motion);
    assert_eq!(redraws(&mut rig), 0, "its second row is the same session");
    rig.frame();
    let cols = rig.view.side_shown();
    let side = rig.view.list.side_screen(cols as u16, rows, false);
    let bg = |r: usize| (0..cols - 1).map(|c| side.cells[r * cols + c].bg).collect::<Vec<_>>();
    assert!(bg(row).iter().chain(&bg(row + 1)).all(|&c| c == tui::SURFACE || c == tui::RAISED), "{:?}", bg(row));
    assert_eq!((bg(row)[5], bg(row + 1)[5]), (tui::SURFACE, tui::SURFACE));
    assert!(bg(row - 2).iter().all(|&c| c != tui::SURFACE), "the session above is not lifted");

    rig.view.touch_down(1, at(row as f64));
    rig.frame();
    let side = rig.view.list.side_screen(cols as u16, rows, false);
    assert_eq!(side.cells[row * cols + 5].bg, tui::RAISED, "held");
    rig.view.touch_motion(1, 10, at(row as f64 - 4.0));
    assert_eq!(rig.view.pressed, None, "the finger went off it");

    rig.pointer((0.0, 0.0), Pointer::Leave);
    rig.frame();
    assert_eq!(rig.view.list.lit, None);
}

#[test]
fn the_pointer_over_the_sessions_tab_of_the_full_list_lifts_it() {
    let mut rig = beside_sidebar(&[]);
    rig.hold(ctrl_shift());
    rig.key(&key(','));
    rig.hold(Modifiers::default());
    let grid = rig.view.full_grid();
    let screen = rig.view.picker.as_ref().unwrap().screen(grid.cols, grid.rows);
    let top = &screen.text()[0];
    let col = top.find(lang::t().tab_sessions.trim()).map(|b| tui::width(&top[..b])).unwrap();
    let l = rig.view.layout();
    let at = ((l.origin.0 + (col as f32 + 1.5) * l.cell.0) as f64 / 2.0, (l.origin.1 + 0.5 * l.cell.1) as f64 / 2.0);
    rig.pointer(at, Pointer::Motion);
    assert_eq!(rig.view.hover, Some(Target::Picker(picker::Hit::Tab(picker::Tab::Sessions))));
    rig.frame();
    let screen = rig.view.picker.as_ref().unwrap().screen(grid.cols, grid.rows);
    assert_eq!(screen.cells[col + 1].bg, tui::SURFACE);
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    assert!(rig.view.picker.is_none(), "the press did what the light showed");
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
    assert_eq!(rig.view.hover, Some(Target::Palette(*i)));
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
    let commands = rig.view.commands.as_ref().unwrap();
    assert_eq!(commands.query, "");
    assert_eq!(commands.selected, 3);
    assert!(rig.inputs().is_empty());
}

/// Logical point of the `text` in the sidebar, as drawn without the keys.
fn on_side(rig: &mut Rig, text: &str) -> (f64, f64) {
    let side = rig.view.list.side_screen(rig.view.side_shown() as u16, rig.view.full_grid().rows, false).text();
    let row = side.iter().position(|l| l.contains(text)).unwrap_or_else(|| panic!("no {text:?} in {side:#?}"));
    let col = unicode_width::UnicodeWidthStr::width(&side[row][..side[row].find(text).unwrap()]) as f64;
    let (cw, ch) = (rig.view.shared.fonts.cell_width as f64 / 2.0, rig.view.shared.fonts.cell_height as f64 / 2.0);
    let (ox, oy) = rig.view.side_origin();
    (ox as f64 / 2.0 + (col + 0.5) * cw, oy as f64 / 2.0 + (row as f64 + 0.5) * ch)
}

fn menu_words(rig: &Rig) -> Vec<&'static str> {
    rig.view.menu.as_ref().map(|m| m.items.iter().map(|(i, _)| i.words()).collect()).unwrap_or_default()
}

#[test]
fn a_session_in_the_sidebar_has_a_menu_to_rename_end_or_remove_it() {
    let mut rig = Rig::sided(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    let gone = proto::SessionInfo { ended: Some(Some(0)), ..info("gone") };
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info("s") }, info("build"), gone]));
    rig.requests();
    rig.view.list.simple = true;
    let t = lang::t();
    // The right button on a running one: rename or end it.
    let at = on_side(&mut rig, "build");
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Right)));
    assert_eq!(menu_words(&rig), [t.rename_session, t.end_session, t.open_window, t.open_beside]);
    let end = rig.view.menu.as_ref().unwrap().items[1].1;
    rig.pointer(((end.x + 1.0) as f64 / 2.0, (end.y + 1.0) as f64 / 2.0), Pointer::Press(Some(mouse::Button::Left)));
    assert!(rig.requests().contains(&Request::Kill { name: "build".into() }));
    assert!(rig.view.menu.is_none());
    // On an ended one: rename or take it off the list.
    let at = on_side(&mut rig, "gone");
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Right)));
    assert_eq!(menu_words(&rig), [t.rename_session, t.remove_session]);
    rig.view.menu_do(Some(context_menu::Item::RenameSession("gone".into())));
    assert!(rig.view.side_focus, "the keys to the list, to type the name");
    assert!(matches!(rig.view.list.say(), picker::Say::Typing { text, .. } if text == "gone"), "{:?}", rig.view.list.say());
    // A finger held on a session: the same menu, and letting go does nothing more.
    let mut rig = beside_sidebar(&["build"]);
    let at = on_side(&mut rig, "build");
    rig.view.touch_down(1, at);
    let hold = rig.view.effects().into_iter().find_map(|e| if let Effect::Hold { id, hold, .. } = e { Some((id, hold)) } else { None });
    let (id, hold) = hold.expect("a hold asked for on a session");
    rig.view.hold_elapsed(id, hold);
    rig.view.touch_up(1, 600);
    assert_eq!(menu_words(&rig), [t.rename_session, t.end_session, t.open_window, t.open_beside]);
    assert_eq!(attach_asked(&rig.requests()), None, "not taken up");
}

#[test]
fn a_programs_progress_shows_in_the_list_and_along_the_topbar() {
    let mut rig = Rig::with(Start::New(None), config::Config { sidebar: false, ..Default::default() });
    rig.attached(&["$ "], Modes::default());
    let far = |kind, percent| Some(proto::Progress { kind, percent });
    let told = |rig: &mut Rig, progress| {
        rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, program: Some("cargo".into()), progress, ..info("s") }]));
        let bar = rig.view.topbar().unwrap();
        (bar.words[2].text.clone(), bar.words.iter().find(|l| l.text.is_empty() && l.rect.h < 8.0).map(|l| l.rect.w))
    };
    let (w, _) = rig.view.buffer_size();
    assert_eq!(told(&mut rig, None), (" · cargo".into(), None));
    assert_eq!(told(&mut rig, far(proto::ProgressKind::Normal, 40)), (" · cargo 40%".into(), Some((w as f32 * 0.4).round())));
    assert_eq!(told(&mut rig, far(proto::ProgressKind::Indeterminate, 0)), (" · cargo …".into(), Some(w as f32)), "how far not known: all along");
    assert_eq!(told(&mut rig, far(proto::ProgressKind::Error, 70)).0, " · cargo ✕ 70%");
    let side = rig.view.list.side_screen(28, 10, false).text();
    assert!(side.iter().any(|l| l.contains("✕ 70%")), "{side:#?}");
}

#[test]
fn a_program_that_asked_for_pixels_hears_the_mouse_in_them() {
    let mut rig = Rig::new(Start::New(None));
    let cells = Modes { mouse: true, sgr_mouse: true, ..Modes::default() };
    rig.attached(&["full screen", ""], cells);
    let l = rig.view.layout();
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

fn asked(rig: &mut Rig) -> Vec<u32> {
    rig.requests().into_iter().filter_map(|r| if let Request::Image { id } = r { Some(id) } else { None }).collect()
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
    let (layout, v) = (rig.view.layout(), &drawn.vertices);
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
    rig.view.browse = Some(("third".into(), Some(pictured(1))));
    let frame = rig.view.frame(&mut scene::Atlas::default(), &mut Nowhere);
    assert!(frame.panes[0].pictures[0].vertices.is_empty() && frame.panes[0].pictures.len() == 1, "kept, not drawn");
}

#[test]
fn a_finger_on_the_list_chooses_there_even_when_the_program_asked_for_the_mouse() {
    let mut rig = Rig::sided(Start::New(None));
    rig.view.set_size((800, 400));
    rig.notice(Notice::Attached { name: "s".into() });
    rig.notice(Notice::Screen(screen(&["full screen"], Modes { mouse: true, sgr_mouse: true, ..Modes::default() })));
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info("s") }, info("other")]));
    rig.requests();
    let side = rig.view.list.side_screen(28, rig.view.full_grid().rows, false).text();
    let (cw, ch) = (rig.view.shared.fonts.cell_width as f64 / 2.0, rig.view.shared.fonts.cell_height as f64 / 2.0);
    let (ox, oy) = rig.view.side_origin();
    let row = side.iter().position(|l| l.contains("other")).unwrap() as f64;
    rig.view.touch_down(1, (ox as f64 / 2.0 + 4.5 * cw, oy as f64 / 2.0 + (row + 0.5) * ch));
    rig.view.touch_up(1, 50);
    let asked = rig.requests();
    assert!(!asked.iter().any(|r| matches!(r, Request::Input(_))), "no click for the program: {asked:?}");
    assert_eq!(attach_asked(&asked).as_deref(), Some("other"));
}

#[test]
fn a_finger_on_a_session_in_the_list_shows_it_though_the_program_asks_for_the_mouse() {
    let mut rig = Rig::sided(Start::New(None));
    rig.view.set_size((800, 400));
    rig.notice(Notice::Attached { name: "s".into() });
    rig.notice(Notice::Screen(screen(&["full screen"], Modes { mouse: true, sgr_mouse: true, ..Modes::default() })));
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info("s") }, info("other")]));
    rig.requests();
    let side = rig.view.list.side_screen(28, rig.view.full_grid().rows, false).text();
    let (cw, ch) = (rig.view.shared.fonts.cell_width as f64 / 2.0, rig.view.shared.fonts.cell_height as f64 / 2.0);
    let (ox, oy) = rig.view.side_origin();
    let row = side.iter().position(|l| l.contains("other")).unwrap() as f64;
    rig.view.touch_down(1, (ox as f64 / 2.0 + 4.5 * cw, oy as f64 / 2.0 + (row + 0.5) * ch));
    rig.view.touch_up(1, 50);
    let requests = rig.requests();
    assert_eq!(attach_asked(&requests).as_deref(), Some("other"), "{requests:?}");
    assert!(!requests.iter().any(|r| matches!(r, Request::Input(_))), "the program hears nothing of it: {requests:?}");
}

impl Rig {
    /// A second pane at the right of the first, showing session `name`; the first keeps the keys.
    fn beside(&mut self, name: &str, rows: &[&str]) -> PaneId {
        let view = &mut self.view;
        let id = PaneId(view.next_pane);
        view.next_pane += 1;
        let link = view.links.open(LinkKind::Pane, None, &mut view.shared.out).unwrap();
        let heard = link.id();
        view.panes.insert(id, Pane::new(link, false));
        let first = panes::Node::Pane(view.focus);
        view.tree = panes::Layout::with_root(
            panes::Mode::MasterStack,
            panes::Node::Split { dir: panes::Dir::Row, children: vec![(0.5, first), (0.5, panes::Node::Pane(id))] },
        );
        view.notice(heard, Notice::Attached { name: name.into() });
        view.notice(heard, Notice::Screen(screen(rows, Modes::default())));
        self.requests();
        self.view.effects();
        id
    }
}

#[test]
fn each_pane_is_drawn_in_its_own_rectangle_through_its_own_zoom() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["left"], Modes::default());
    let other = rig.beside("t", &["right"]);
    rig.view.panes.get_mut(&other).unwrap().zoom = 2.0;
    let a = rig.view.arrangement();
    let (one, two) = (*a.tile(rig.view.focus), *a.tile(other));
    let frame = rig.view.frame(&mut scene::Atlas::default(), &mut Nowhere);
    let ids: Vec<u32> = frame.panes.iter().map(|p| p.id).collect();
    assert_eq!(ids, [rig.view.focus.0, other.0], "in front order");
    let clip = |r: Rect| (r.x.floor() as i32, r.y.floor() as i32, (r.right().ceil() - r.x.floor()) as i32, (r.bottom().ceil() - r.y.floor()) as i32);
    assert_eq!(frame.panes[0].clip, clip(one.text));
    assert_eq!(frame.panes[1].clip, clip(two.text));
    assert!(frame.panes[0].clip.0 + frame.panes[0].clip.2 <= frame.panes[1].clip.0, "side by side");
    assert_eq!((frame.panes[0].view, frame.panes[0].smooth), ((1.0, 0.0, 0.0), false));
    let body = two.body;
    assert_eq!((frame.panes[1].view, frame.panes[1].smooth), ((2.0, -body.x, -body.y), true), "zoomed about its own body's corner");
    rig.view.panes.get_mut(&other).unwrap().sharp = true;
    let frame = rig.view.frame(&mut scene::Atlas::default(), &mut Nowhere);
    assert_eq!((frame.panes[0].view, frame.panes[1].view, frame.panes[1].smooth), ((1.0, 0.0, 0.0), (1.0, 0.0, 0.0), false), "its cells drawn bigger");
}

#[test]
fn with_two_panes_each_has_a_header_and_the_one_without_the_keys_is_dimmed() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["left"], Modes::default());
    assert!(rig.view.chrome(&rig.view.arrangement()).is_empty(), "one pane: as it was");
    let other = rig.beside("build", &["right"]);
    let mut build = info("build");
    build.status = Some(proto::Status { state: proto::Activity::Waiting, note: "asks".into(), since_ms: 0 });
    rig.window(Notice::Sessions(vec![info("s"), build]));
    rig.view.panes.get_mut(&other).unwrap().alerted = true;
    let a = rig.view.arrangement();
    let (one, two) = (*a.tile(rig.view.focus), *a.tile(other));
    let chrome = rig.view.chrome(&a);
    let texts: Vec<&str> = chrome.iter().map(|l| l.text.as_str()).filter(|t| !t.is_empty()).collect();
    assert_eq!(texts, ["s", crate::boxes::CLOSE.encode_utf8(&mut [0; 4]), "!", "?", "build", "asks", crate::boxes::CLOSE.encode_utf8(&mut [0; 4])]);
    let header = |tile: &panes::Tile| chrome.iter().find(|l| l.rect == tile.header.unwrap()).expect("its header's ground");
    let p = &rig.view.shared.palette;
    assert_eq!((header(&one).bg, header(&two).bg), (p.mix(0.16), p.mix(0.06)), "strong where the keys are");
    let name = chrome.iter().find(|l| l.text == "build").unwrap();
    assert_eq!((name.rect.x, name.rect.y), (two.text.x + 2.0 * rig.view.shared.fonts.cell_width, two.rect.y), "after its mark, from where its cells begin");
    let close = chrome.iter().rfind(|l| l.text.starts_with(crate::boxes::CLOSE)).unwrap();
    assert_eq!(
        close.rect,
        panes::Rect::new(two.rect.right() - two.header.unwrap().h, two.rect.y, two.header.unwrap().h, two.header.unwrap().h),
        "at its right end"
    );
    let border = a.tiles.borders[0].line;
    assert!(chrome.iter().any(|l| l.rect == border && l.alpha == 1.0), "the border between them");
    let dim = rig.view.shared.config.dim;
    let dimmed: Vec<_> = chrome.iter().filter(|l| l.bg == p.background && l.alpha == dim).map(|l| l.rect).collect();
    assert_eq!(dimmed, [two.body], "only the pane without the keys, below its header");
    let at = |f: &dyn Fn(&Label) -> bool| chrome.iter().position(f).unwrap();
    assert!(at(&|l| l.rect == border) > at(&|l| l.alpha == dim), "the border is not dimmed with the pane it lies on");
    rig.view.shared.config.dim = 0.0;
    let chrome = rig.view.chrome(&a);
    assert!(!chrome.iter().any(|l| l.rect == two.body), "panes.dim = 0: none dimmed");
}

#[test]
fn a_pane_without_the_keys_draws_its_cursor_as_an_empty_box() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["a"], Modes::default());
    rig.view.focused = true;
    let other = rig.beside("t", &["a"]);
    let frame = rig.view.frame(&mut scene::Atlas::default(), &mut Nowhere);
    let cursor = rig.view.shared.palette.cursor;
    let filled = |vertices: &[f32]| vertices.chunks(6 * scene::FLOATS).filter(|q| q[4..7] == cursor).count();
    assert_eq!(filled(&frame.panes[0].vertices), 1, "a block where the keys go");
    assert_eq!(filled(&frame.panes[1].vertices), 4, "four sides of a box in pane {other:?}");
}

/// A window on session `s`, the first split's hint taken as shown unless `hint`.
fn panes_rig(hint: bool) -> Rig {
    panes_in(Rig::new(Start::New(None)), hint)
}

/// `rig` with its own state file, which says the first split's hint was shown unless `hint`, and
/// a session attached.
fn panes_in(mut rig: Rig, hint: bool) -> Rig {
    static MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let made = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let state = config::path().with_file_name(format!("state-{made}.toml"));
    if !hint {
        std::fs::write(&state, "split_hint = true\n").unwrap();
    }
    rig.view.state_file = state;
    rig.attached(&["$ "], Modes::default());
    rig
}

/// The focused pane split with the key, the new pane's connection told the folder and the
/// session started there: the index of that connection.
fn split_by_key(rig: &mut Rig, name: &str) -> usize {
    rig.hold(ctrl_shift());
    rig.key(&key('D'));
    rig.hold(Modifiers::default());
    assert!(rig.requests().contains(&Request::Cwd), "the folder asked of the focused pane's session");
    rig.notice(Notice::Cwd(Some(std::env::temp_dir())));
    let opened = rig.daemon.borrow().len() - 1;
    rig.notice(Notice::Attached { name: name.into() });
    rig.notice(Notice::Screen(screen(&["$ "], Modes::default())));
    opened
}

fn closed(rig: &Rig, i: usize) -> bool {
    let mut daemon = rig.daemon.borrow_mut();
    let stream = &mut daemon[i];
    stream.set_nonblocking(true).unwrap();
    let eof = matches!(proto::read::<Request>(stream), Ok(None));
    stream.set_nonblocking(false).unwrap();
    eof
}

#[test]
fn a_split_starts_a_new_session_in_the_focused_ones_folder_on_a_connection_of_its_own() {
    let mut rig = panes_rig(true);
    let first = rig.view.focus;
    rig.hold(ctrl_shift());
    rig.key(&key('D'));
    assert_eq!(rig.requests_on(1), [Request::Cwd]);
    assert_eq!(rig.view.panes.len(), 1, "not before the folder comes");
    rig.notice(Notice::Cwd(Some(std::env::temp_dir())));
    assert_eq!(rig.daemon.borrow().len(), 3, "a connection for the new pane");
    let new = rig.view.focus;
    assert_ne!(new, first, "the new pane has the keys");
    assert_eq!(rig.view.tree.panes(), [first, new]);
    let size = rig.view.grid_of(new);
    let asked = rig.requests_on(2);
    assert_eq!(asked.first(), Some(&Request::New { name: None, size, cwd: Some(std::env::temp_dir()) }), "{asked:?}");
    assert!(rig.requests_on(1).contains(&Request::Resize(rig.view.grid_of(first))), "the first pane made room");
    // The first split says which keys are the panes' now, once.
    let told = rig.view.told.as_ref().map(|t| t.words.clone()).expect("the hint");
    let left = rig.view.shared.config.keys.short_of(bindings::Action::FocusLeft).unwrap();
    assert!(told.contains(&left[..left.len() - "←".len()]), "{told:?}");
    for action in [bindings::Action::PromotePane, bindings::Action::NextPane, bindings::Action::ResizePanes, bindings::Action::ZoomPane] {
        let key = rig.view.shared.config.keys.short_of(action).unwrap();
        assert!(told.contains(key.chars().last().unwrap()), "{action:?} in {told:?}");
    }
    rig.view.told = None;
    rig.notice(Notice::Attached { name: "t".into() });
    split_by_key(&mut rig, "u");
    assert_eq!(rig.view.panes.len(), 3);
    assert!(rig.view.told.is_none(), "not again");
    let mut again = Rig::new(Start::New(None));
    again.view.state_file = rig.view.state_file.clone();
    again.attached(&["$ "], Modes::default());
    split_by_key(&mut again, "t");
    assert!(again.view.told.is_none(), "nor in another window: the state file has it");
}

#[test]
fn a_split_without_room_says_so_and_opens_nothing() {
    let mut rig = panes_rig(false);
    rig.view.set_size((120, 400));
    rig.requests();
    rig.hold(ctrl_shift());
    rig.key(&key('D'));
    assert_eq!(rig.requests(), [], "no folder asked");
    assert_eq!(rig.view.panes.len(), 1);
    assert_eq!(rig.view.told.as_ref().map(|t| t.words.as_str()), Some(lang::t().no_room));
    assert_eq!(rig.view.window_line(), Some(Line::Told));
}

#[test]
fn the_panes_keys_are_the_terminals_only_in_a_split_window() {
    let mut rig = panes_rig(false);
    assert!(!rig.view.takes_key(Keysym::Left, &ctrl_shift()), "one pane: the program's");
    rig.hold(ctrl_shift());
    press_key(&mut rig, Keysym::Left);
    assert!(!rig.inputs().is_empty(), "typed to the program");
    rig.hold(Modifiers::default());
    let first = rig.view.focus;
    split_by_key(&mut rig, "t");
    let second = rig.view.focus;
    rig.requests();
    assert!(rig.view.takes_key(Keysym::Left, &ctrl_shift()));
    rig.hold(ctrl_shift());
    press_key(&mut rig, Keysym::Left);
    assert_eq!(rig.view.focus, first);
    press_key(&mut rig, Keysym::Right);
    assert_eq!(rig.view.focus, second);
    press_key(&mut rig, Keysym::bracketright);
    assert_eq!(rig.view.focus, first, "the next in front order, round");
    assert!(rig.inputs().is_empty(), "nothing typed");
}

#[test]
fn only_the_focused_panes_session_hears_the_window_has_the_keys() {
    let mut rig = panes_rig(false);
    let first = rig.view.focus;
    let other = rig.beside("t", &["$ "]);
    rig.view.focus(true);
    assert_eq!(rig.requests_on(1), [Request::Focus(true)]);
    assert_eq!(rig.requests_on(2), []);
    rig.view.focus_pane(other);
    assert_eq!((rig.requests_on(1), rig.requests_on(2)), (vec![Request::Focus(false)], vec![Request::Focus(true)]));
    rig.view.focus(false);
    assert_eq!((rig.requests_on(1), rig.requests_on(2)), (vec![], vec![Request::Focus(false)]));
    rig.view.focus_pane(first);
    assert_eq!((rig.requests_on(1), rig.requests_on(2)), (vec![], vec![]), "the window does not have them");
}

#[test]
fn what_is_composed_goes_to_the_pane_it_was_typed_in_before_the_keys_move() {
    let mut rig = panes_rig(false);
    let other = rig.beside("t", &["$ "]);
    rig.view.preedit = "한".into();
    rig.view.focus_pane(other);
    assert_eq!(rig.requests_on(1), [Request::Input("한".as_bytes().to_vec())]);
    assert!(rig.view.preedit.is_empty());
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::DiscardComposing)));
}

#[test]
fn a_press_on_another_pane_gives_it_the_keys_and_its_program_hears_nothing() {
    let mut rig = panes_rig(false);
    let other = rig.beside("t", &["$ "]);
    let mouse = || Notice::Screen(screen(&["$ "], Modes { mouse: true, sgr_mouse: true, ..Modes::default() }));
    rig.notice(mouse());
    let link = rig.view.panes[&other].link.id();
    rig.view.notice(link, mouse());
    rig.requests();
    let tile = *rig.view.arrangement().tile(other);
    let at = middle(&rig, tile.body);
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    assert_eq!(rig.view.focus, other);
    rig.pointer((at.0 + 30.0, at.1), Pointer::Motion);
    rig.pointer((at.0 + 30.0, at.1), Pointer::Release(Some(mouse::Button::Left)));
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new(), "neither program hears the press, its drag or its release");
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
    assert!(rig.requests_on(2).iter().any(|r| matches!(r, Request::Input(_))), "the next press is its program's");
}

#[test]
fn closing_a_pane_leaves_its_session_and_says_how_to_end_it() {
    let mut rig = panes_rig(false);
    let first = rig.view.focus;
    let opened = split_by_key(&mut rig, "t");
    rig.requests();
    rig.hold(ctrl_shift());
    rig.key(&key('W'));
    assert_eq!(rig.requests_on(opened), [Request::Detach]);
    assert!(closed(&rig, opened), "its connection closed after");
    assert!(!rig.view.exited());
    assert_eq!((rig.view.focus, rig.view.tree.panes()), (first, vec![first]));
    assert!(rig.requests_on(1).contains(&Request::Resize(rig.view.grid_of(first))), "the room back");
    let told = rig.view.told.as_ref().map(|t| t.words.clone()).unwrap();
    assert!(told.contains(&rig.view.shared.config.keys.short_of(bindings::Action::EndSession).unwrap()), "{told:?}");
    rig.key(&key('W'));
    assert!(rig.view.exited(), "the last pane closes the window");
}

#[test]
fn closing_the_master_promotes_the_first_of_the_stack() {
    let mut rig = panes_rig(false);
    let master = rig.view.focus;
    split_by_key(&mut rig, "t");
    let second = rig.view.focus;
    split_by_key(&mut rig, "u");
    let third = rig.view.focus;
    assert_eq!(rig.view.tree.master(), Some(master));
    rig.view.close_pane(master, None);
    assert_eq!(rig.view.tree.master(), Some(second));
    assert_eq!(rig.view.focus, third, "the focused one keeps the keys");
}

#[test]
fn choosing_a_session_another_pane_shows_only_moves_the_keys_there() {
    let mut rig = panes_rig(false);
    let other = rig.beside("t", &["$ "]);
    rig.window(Notice::Sessions(vec![
        proto::SessionInfo { attached: 1, ..info("s") },
        proto::SessionInfo { attached: 1, id: 1, ..info("t") },
        proto::SessionInfo { id: 2, ..info("u") },
    ]));
    rig.requests();
    assert_eq!(rig.view.list.shown, ["t"]);
    rig.view.choose(picker::Choice::Attach("t".into()));
    assert_eq!(rig.view.focus, other);
    assert_eq!(attach_asked(&rig.requests()), None);
    assert_eq!(rig.view.list.shown, ["s"]);
    // The next session skips the ones shown.
    rig.view.step_session(1);
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("u"));
}

#[test]
fn a_session_opened_beside_gets_a_pane_of_its_own() {
    let mut rig = panes_rig(false);
    let first = rig.view.focus;
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info("s") }, proto::SessionInfo { id: 1, ..info("t") }]));
    rig.requests();
    rig.view.choose(picker::Choice::Beside("t".into()));
    let new = rig.view.focus;
    assert_ne!(new, first);
    assert_eq!(rig.requests_on(2).first(), Some(&Request::Attach { name: "t".into(), size: rig.view.grid_of(new) }));
    rig.view.choose(picker::Choice::Beside("s".into()));
    assert_eq!((rig.view.focus, rig.view.panes.len()), (first, 2), "shown already: the keys go there");
}

/// Session `name` asked for beside pane `from`'s session, on that pane's connection.
fn asked_beside(rig: &mut Rig, from: PaneId, name: &str, focus: bool, ticket: u64) {
    let link = rig.view.panes[&from].link.id();
    rig.view.notice(link, Notice::ShowBeside { name: name.into(), focus, ticket });
}

#[test]
fn a_session_asked_for_beside_a_pane_goes_at_the_stacks_end_and_the_keys_stay() {
    let mut rig = panes_rig(false);
    let first = rig.view.focus;
    let two = split_by_key(&mut rig, "t");
    let second = rig.view.focus;
    with(&mut rig, ctrl_shift(), Keysym::Return);
    assert!(rig.view.zoomed);
    rig.requests();
    rig.view.effects();

    asked_beside(&mut rig, first, "w", false, 7);
    let new = *rig.view.tree.panes().last().unwrap();
    assert_eq!(rig.view.tree.panes(), [first, second, new], "at the stack's end");
    assert_eq!(rig.view.focus, second, "the keys stay");
    assert!(!rig.view.zoomed, "every pane shown");
    let opened = rig.daemon.borrow().len() - 1;
    assert_eq!(rig.requests_on(opened).first(), Some(&Request::Attach { name: "w".into(), size: rig.view.grid_of(new) }));
    assert!(!rig.requests_on(opened).iter().any(|r| matches!(r, Request::Focus(_))), "nor told it has them");
    assert_eq!(rig.requests_on(1), [Request::Shown { ticket: 7, result: Ok(()) }], "answered on the pane told");
    assert!(rig.requests_on(two).iter().all(|r| matches!(r, Request::Resize(_))), "{two}: only made room");

    // Shown already in a pane the zoomed one hides: every pane shown again, the keys left.
    rig.view.focus_pane(first);
    with(&mut rig, ctrl_shift(), Keysym::Return);
    assert!(rig.view.zoomed);
    rig.requests();
    asked_beside(&mut rig, first, "t", false, 8);
    assert_eq!((rig.view.focus, rig.view.panes.len(), rig.view.zoomed), (first, 3, false));
    assert_eq!(shown(&rig), [first, second, new]);
    assert!(rig.requests_on(1).contains(&Request::Shown { ticket: 8, result: Ok(()) }));
    asked_beside(&mut rig, first, "t", true, 9);
    assert_eq!((rig.view.focus, rig.view.panes.len()), (second, 3), "shown already: the keys go there");
    assert!(rig.requests_on(1).contains(&Request::Shown { ticket: 9, result: Ok(()) }));

    rig.view.set_size((120, 400));
    rig.requests();
    asked_beside(&mut rig, first, "x", false, 10);
    let refused = rig.requests_on(1);
    let [Request::Shown { ticket: 10, result: Err(why) }] = refused.as_slice() else { panic!("{refused:?}") };
    assert_eq!(rig.view.panes.len(), 3);
    assert_eq!(rig.view.told.as_ref().map(|t| t.words.as_str()), Some(why.as_str()), "said on the window's line too");
}

#[test]
fn a_new_panes_session_refused_closes_that_pane_alone_and_says_why() {
    let mut rig = panes_rig(false);
    let first = rig.view.focus;
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info("s") }]));
    rig.view.choose(picker::Choice::Beside("gone".into()));
    rig.notice(Notice::Error("no session gone".into()));
    assert!(!rig.view.exited());
    assert_eq!((rig.view.focus, rig.view.panes.len()), (first, 1));
    assert_eq!(rig.view.told.as_ref().map(|t| t.words.as_str()), Some("no session gone"));
}

#[test]
fn a_session_ended_elsewhere_closes_its_pane() {
    let mut rig = panes_rig(false);
    let first = rig.view.focus;
    let other = rig.beside("t", &["$ "]);
    let all = vec![proto::SessionInfo { attached: 1, ..info("s") }, proto::SessionInfo { attached: 1, id: 1, ..info("t") }];
    rig.window(Notice::Sessions(all.clone()));
    rig.window(Notice::Sessions(all[..1].to_vec()));
    assert!(!rig.view.panes.contains_key(&other));
    assert_eq!(rig.view.focus, first);
    // Renamed elsewhere: the same session, the pane stays.
    let other = rig.beside("t", &["$ "]);
    rig.window(Notice::Sessions(all.clone()));
    rig.window(Notice::Sessions(vec![all[0].clone(), proto::SessionInfo { name: "t2".into(), ..all[1].clone() }]));
    assert!(rig.view.panes.contains_key(&other));
}

#[test]
fn a_session_ended_here_in_a_split_window_closes_its_pane_once_cleared() {
    let mut rig = panes_rig(false);
    let other = rig.beside("t", &["$ "]);
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info("s") }, proto::SessionInfo { attached: 1, id: 1, ..info("t") }]));
    rig.view.focus_pane(other);
    rig.view.dismiss();
    assert!(rig.requests().contains(&Request::Kill { name: "t".into() }));
    assert!(!rig.view.panes.contains_key(&other));
}

#[test]
fn a_notification_from_a_pane_without_the_keys_marks_it_while_the_window_is_looked_at() {
    let mut rig = panes_rig(false);
    let first = rig.view.focus;
    let other = rig.beside("t", &["$ "]);
    rig.view.focus(true);
    let link = rig.view.panes[&other].link.id();
    rig.view.notice(link, Notice::Bell);
    assert!(rig.view.panes[&other].alerted);
    assert!(!rig.view.effects().iter().any(|e| matches!(e, Effect::Notify { .. })), "no banner");
    assert_eq!(rig.view.list.alerted, ["t"]);
    rig.view.focus_pane(other);
    assert!(!rig.view.panes[&other].alerted, "seen");
    rig.view.focus(false);
    let link = rig.view.panes[&first].link.id();
    rig.view.notice(link, Notice::Bell);
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Notify { .. })), "a banner while the window is not looked at");
}

#[test]
fn three_panes_handed_on_come_back_as_they_were() {
    let mut rig = panes_rig(false);
    rig.notice(Notice::Attached { name: "a".into() });
    split_by_key(&mut rig, "b");
    split_by_key(&mut rig, "--c");
    let focus = rig.view.tree.panes().iter().position(|p| *p == rig.view.focus).unwrap();
    let args = rig.view.reopen_args();
    assert_eq!(args[0], "restore");
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let Some(start @ Start::Restore(_)) = Start::from_words(&words) else { panic!("{args:?}") };
    let mut back = Rig::new(start);
    back.view.set_size((800, 400));
    assert_eq!(attach_asked(&back.requests()), None, "not before the list comes");
    back.window(Notice::Sessions(["a", "b", "--c"].iter().enumerate().map(|(i, n)| proto::SessionInfo { id: i as u64, ..info(n) }).collect()));
    let names: Vec<String> = back.view.tree.panes().iter().map(|p| back.view.panes[p].name.clone()).collect();
    assert_eq!(names, ["a", "b", "--c"]);
    assert_eq!(back.view.tree.panes().iter().position(|p| *p == back.view.focus), Some(focus));
    assert_eq!(back.view.tree.mode(), panes::Mode::MasterStack);
    let attached: Vec<String> = (1..4).filter_map(|i| attach_asked(&back.requests_on(i))).collect();
    assert_eq!(attached, ["a", "b", "--c"], "each on its own connection");
    assert_eq!(back.view.reopen_args(), args);
    // Of those gone, the panes left out; none left: the session used last, as `pick`.
    let mut gone = Rig::new(start_of(&words));
    gone.view.set_size((800, 400));
    gone.window(Notice::Sessions(vec![proto::SessionInfo { id: 1, ..info("b") }, proto::SessionInfo { id: 5, ..info("x") }]));
    assert_eq!(gone.view.panes.len(), 1);
    assert_eq!(attach_asked(&gone.requests()).as_deref(), Some("b"));
    let mut none = Rig::new(start_of(&words));
    none.view.set_size((800, 400));
    none.window(Notice::Sessions(vec![proto::SessionInfo { id: 5, ..info("x") }]));
    assert_eq!(attach_asked(&none.requests()).as_deref(), Some("x"));
}

fn kept(requests: &[Request]) -> Vec<proto::Layout> {
    requests.iter().find_map(|r| if let Request::KeepLayouts(batch) = r { Some(batch.clone()) } else { None }).unwrap_or_default()
}

#[test]
fn a_window_of_panes_closed_leaves_its_layout_with_the_daemon_and_one_of_one_pane_does_not() {
    let mut rig = panes_rig(false);
    rig.notice(Notice::Attached { name: "a".into() });
    split_by_key(&mut rig, "b");
    split_by_key(&mut rig, "c");
    rig.view.perform(bindings::Action::ZoomPane);
    rig.requests();
    let handed_on = rig.view.handed_on();
    rig.view.close();
    let batch = kept(&rig.requests_on(0));
    assert_eq!(batch, std::slice::from_ref(&handed_on), "one batch of its one layout, on the window's connection");
    assert_eq!((batch[0].names(), batch[0].focus, batch[0].zoom), (vec!["a", "b", "c"], 2, true));
    assert!(rig.view.exited());

    let mut one = panes_rig(false);
    one.view.close();
    let requests = one.requests();
    assert!(kept(&requests).is_empty() && requests.contains(&Request::Detach), "{requests:?}");
}

#[test]
fn windows_closing_together_keep_every_layout_in_their_order_of_one_pane_too() {
    let mut split = panes_rig(false);
    split.notice(Notice::Attached { name: "a".into() });
    split_by_key(&mut split, "b");
    let mut one = panes_rig(false);
    one.notice(Notice::Attached { name: "c".into() });
    let mut closing = panes_rig(false);
    closing.notice(Notice::Attached { name: "d".into() });
    closing.view.close();
    for rig in [&mut one, &mut closing, &mut split] {
        rig.requests();
        rig.view.effects();
    }
    View::close_together([&mut one.view, &mut closing.view, &mut split.view]);
    let batch = kept(&one.requests_on(0));
    assert_eq!(batch.iter().map(proto::Layout::names).collect::<Vec<_>>(), [vec!["c"], vec!["a", "b"]], "not the one already closed");
    assert!(kept(&split.requests()).is_empty() && kept(&closing.requests()).is_empty(), "one batch, on the first window's connection");
    let closes = |rig: &mut Rig| rig.view.effects().iter().filter(|e| matches!(e, Effect::Close)).count();
    assert_eq!((closes(&mut one), closes(&mut closing), closes(&mut split)), (1, 0, 1), "each told to close once");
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

/// A window opened as `start = recent`, told the sessions `there`, then the batch `batch`.
fn recent(there: Vec<proto::SessionInfo>, batch: Vec<proto::Layout>) -> Rig {
    let mut rig = Rig::new(Start::Recent);
    rig.view.set_size((800, 400));
    assert_eq!(rig.requests_on(0), [Request::Subscribe, Request::TakeLayouts], "the sessions, then the layouts kept");
    rig.window(Notice::Sessions(there.into_iter().enumerate().map(|(i, s)| proto::SessionInfo { id: i as u64, ..s }).collect()));
    assert_eq!(attach_asked(&rig.requests()), None, "not before the layouts come");
    rig.window(Notice::Layouts(batch));
    rig
}

fn names_of(rig: &Rig) -> Vec<String> {
    rig.view.tree.panes().iter().map(|p| rig.view.panes[p].name.clone()).collect()
}

#[test]
fn a_window_opened_as_recent_takes_back_the_layout_kept_last() {
    let mut rig = panes_rig(false);
    rig.notice(Notice::Attached { name: "a".into() });
    split_by_key(&mut rig, "b");
    split_by_key(&mut rig, "c");
    rig.view.rearrange(|tree, _, room, master| tree.set_mode(panes::Mode::Bsp, room, master));
    let focus = rig.view.tree.panes().iter().position(|p| *p == rig.view.focus);
    let args = rig.view.reopen_args();
    rig.requests();
    rig.view.close();
    let batch = kept(&rig.requests_on(0));

    let mut back = recent(["a", "b", "c"].map(info).to_vec(), batch);
    assert_eq!(names_of(&back), ["a", "b", "c"]);
    assert_eq!(back.view.tree.mode(), panes::Mode::Bsp);
    assert_eq!(back.view.tree.panes().iter().position(|p| *p == back.view.focus), focus);
    assert_eq!(back.view.reopen_args(), args, "the same tree and shares");
    let attached: Vec<String> = (1..4).filter_map(|i| attach_asked(&back.requests_on(i))).collect();
    assert_eq!(attached, ["a", "b", "c"], "each on its own connection");
    assert!(!back.view.effects().iter().any(|e| matches!(e, Effect::NewWindow { .. })));
}

#[test]
fn of_a_batch_taken_back_each_other_layout_opens_a_window_and_sessions_shown_elsewhere_are_left_out() {
    use proto::layout::{Dir, Node};
    let pane = |name: &str| Node::Pane(name.to_owned());
    let layout = |names: &[&str]| {
        let stack = match &names[1..] {
            [one] => pane(one),
            rest => Node::Split { dir: Dir::Column, children: rest.iter().map(|n| (500, pane(n))).collect() },
        };
        proto::Layout {
            mode: panes::Mode::MasterStack,
            root: Node::Split { dir: Dir::Row, children: vec![(600, pane(names[0])), (400, stack)] },
            focus: 0,
            zoom: false,
        }
    };
    let shown = proto::SessionInfo { attached: 1, ..info("shown") };
    let there = vec![info("a"), info("b"), shown, info("d")];
    let mut rig = recent(there, vec![layout(&["a", "shown", "b"]), layout(&["d", "a"]), layout(&["shown", "gone"])]);
    assert_eq!(names_of(&rig), ["a", "b"], "the session another window shows left out, as closing its pane");
    let opened: Vec<Vec<String>> =
        rig.view.effects().into_iter().filter_map(|e| if let Effect::NewWindow { args, .. } = e { Some(args) } else { None }).collect();
    assert_eq!(opened, [["restore", "master-stack", "pane", "d"]], "a taken by the first; the last with nothing left");

    let mut none = recent(vec![info("x")], vec![layout(&["gone", "shown"])]);
    assert_eq!(none.requests_on(0), [Request::TakeLayouts], "nothing left of it: the batch before");
    none.window(Notice::Layouts(Vec::new()));
    assert_eq!(attach_asked(&none.requests()).as_deref(), Some("x"), "none kept: the session used last");
}

fn start_of(words: &[&str]) -> Start {
    Start::from_words(words).unwrap()
}

#[test]
fn a_window_of_one_pane_is_opened_again_by_its_sessions_name() {
    let mut rig = panes_rig(false);
    assert_eq!(rig.view.reopen_args(), ["attach", "s"]);
    rig.notice(Notice::Attached { name: "--odd".into() });
    assert_eq!(rig.view.reopen_args(), ["restore", "master-stack", "pane", "--odd"]);
}

/// A window of three panes in master stack, each on a connection of its own: the panes in front
/// order, and the places of their connections.
fn three_panes() -> (Rig, [PaneId; 3], [usize; 3]) {
    let mut rig = panes_rig(false);
    let first = rig.view.focus;
    let two = split_by_key(&mut rig, "t");
    let second = rig.view.focus;
    let three = split_by_key(&mut rig, "u");
    let third = rig.view.focus;
    rig.requests();
    rig.view.effects();
    (rig, [first, second, third], [1, two, three])
}

fn tile_of(rig: &Rig, id: PaneId) -> panes::Tile {
    *rig.view.arrangement().tile(id)
}

/// A surface point `fx` of the way along pane `id`'s header, its middle down.
fn on_header(rig: &Rig, id: PaneId, fx: f32) -> (f64, f64) {
    let h = tile_of(rig, id).header.unwrap();
    let s = rig.view.shared.scale;
    ((h.x + fx * h.w) as f64 / s, (h.y + h.h / 2.0) as f64 / s)
}

fn resized(rig: &mut Rig, i: usize) -> bool {
    rig.requests_on(i).iter().any(|r| matches!(r, Request::Resize(_)))
}

fn left_press(rig: &mut Rig, at: (f64, f64)) {
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
}

fn left_release(rig: &mut Rig, at: (f64, f64)) {
    rig.pointer(at, Pointer::Release(Some(mouse::Button::Left)));
}

#[test]
fn a_pane_dragged_by_its_header_onto_anothers_middle_swaps_and_only_the_two_are_resized() {
    let (mut rig, [first, second, third], conns) = three_panes();
    let (master, bottom) = (tile_of(&rig, first), tile_of(&rig, third));
    let from = on_header(&rig, first, 0.3);
    left_press(&mut rig, from);
    assert_eq!(rig.view.focus, first, "the press gives it the keys");
    rig.pointer((from.0 + 2.0, from.1), Pointer::Motion);
    assert!(rig.view.dock_zone().is_none(), "not dragged before it moves 4 pixels");
    let over = middle(&rig, bottom.body);
    rig.pointer(over, Pointer::Motion);
    let zone = rig.view.dock_zone().expect("a place to dock");
    assert_eq!(zone, panes::Zone { dock: panes::Dock::Swap(third), place: Ok(bottom.rect) });
    let shown = rig.view.chrome(&rig.view.arrangement());
    let cursor = rig.view.shared.palette.cursor;
    let zone = |l: &&Label| l.bg == cursor && l.alpha < 1.0;
    let last = shown.last().unwrap();
    assert!(zone(&last) && last.rect == bottom.rect, "where it would go, over the panes");
    assert!(rig.requests().is_empty(), "nothing told while it is dragged");
    left_release(&mut rig, over);
    assert_eq!(rig.view.tree.panes(), [third, second, first]);
    assert_eq!((tile_of(&rig, first).rect, tile_of(&rig, third).rect), (bottom.rect, master.rect));
    assert_eq!(rig.view.focus, first, "the keys stay");
    assert!(resized(&mut rig, conns[0]) && resized(&mut rig, conns[2]));
    assert!(!resized(&mut rig, conns[1]), "the pane whose size stayed is not told");
    assert!(!rig.view.chrome(&rig.view.arrangement()).iter().any(|l| zone(&l)), "the place no longer shown");
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new());
}

#[test]
fn a_stack_pane_dropped_on_the_areas_left_edge_takes_a_third_of_it() {
    let (mut rig, [first, second, third], conns) = three_panes();
    // Wide enough that a third of the area and the stack's share of the rest keep 20 columns.
    rig.view.set_size((1400, 400));
    rig.requests();
    let grids = |rig: &Rig| [first, second, third].map(|id| rig.view.grid_of(id));
    let before = grids(&rig);
    let area = rig.view.area();
    let s = rig.view.shared.scale;
    let from = on_header(&rig, third, 0.3);
    left_press(&mut rig, from);
    let edge = ((area.x as f64) / s + 5.0, (area.y + area.h / 2.0) as f64 / s);
    rig.pointer(edge, Pointer::Motion);
    assert_eq!(rig.view.dock_zone().map(|z| z.dock), Some(panes::Dock::Edge(panes::Side::Left)), "the band comes before the master under it");
    assert!(rig.view.dock_zone().is_some_and(|z| z.place.is_ok()), "room for it there");
    left_release(&mut rig, edge);
    assert_eq!(rig.view.tree.panes(), [third, first, second]);
    let Some(panes::Node::Split { dir: panes::Dir::Row, children }) = Some(rig.view.tree.root()) else { panic!("{:?}", rig.view.tree.root()) };
    assert_eq!(children.len(), 3);
    assert!((children[0].0 - 1.0 / 3.0).abs() < 1e-4, "{children:?}");
    let after = grids(&rig);
    for i in 0..3 {
        assert_eq!(resized(&mut rig, conns[i]), before[i] != after[i], "pane {i} told its size only when it changed");
    }
}

#[test]
fn escape_or_a_place_outside_the_panes_puts_the_dragged_pane_back() {
    let (mut rig, [first, _, third], _) = three_panes();
    let before = rig.view.tree.panes();
    let from = on_header(&rig, third, 0.3);
    left_press(&mut rig, from);
    let over = middle(&rig, tile_of(&rig, first).body);
    rig.pointer(over, Pointer::Motion);
    assert!(rig.view.dock_zone().is_some());
    press_key(&mut rig, Keysym::Escape);
    assert!(rig.view.dock_zone().is_none());
    left_release(&mut rig, over);
    assert_eq!(rig.view.tree.panes(), before);
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new(), "Esc is not typed");
    let from = on_header(&rig, third, 0.3);
    left_press(&mut rig, from);
    rig.pointer(over, Pointer::Motion);
    rig.pointer((over.0, -20.0), Pointer::Motion);
    assert!(rig.view.dock_zone().is_none(), "above the window");
    left_release(&mut rig, (over.0, -20.0));
    assert_eq!(rig.view.tree.panes(), before);
}

#[test]
fn a_press_on_a_header_only_gives_the_keys_and_its_button_closes_the_pane() {
    let (mut rig, [first, second, third], conns) = three_panes();
    let mouse = || Notice::Screen(screen(&["$ "], Modes { mouse: true, sgr_mouse: true, ..Modes::default() }));
    for id in [first, third] {
        let link = rig.view.panes[&id].link.id();
        rig.view.notice(link, mouse());
    }
    rig.requests();
    let on = on_header(&rig, third, 0.3);
    left_press(&mut rig, on);
    left_release(&mut rig, on);
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new(), "the focused pane's program hears nothing of a press on its header");
    rig.pointer(on_header(&rig, first, 0.3), Pointer::Press(Some(mouse::Button::Right)));
    assert_eq!(rig.view.focus, first);
    assert!(rig.view.menu.is_none(), "no menu over a header");
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new());
    let close = drag::close_button(tile_of(&rig, second).header.unwrap());
    let at = middle(&rig, close);
    left_press(&mut rig, at);
    assert_eq!(rig.view.tree.panes(), [first, third], "the pane closed, not just focused");
    assert_eq!(rig.requests_on(conns[1]), [Request::Detach]);
    assert_eq!(rig.view.focus, first);
}

#[test]
fn a_border_dragged_resizes_its_two_panes_when_let_go_and_pressed_twice_evens_them() {
    let mut rig = panes_rig(false);
    let first = rig.view.focus;
    let two = split_by_key(&mut rig, "t");
    let second = rig.view.focus;
    rig.requests();
    let s = rig.view.shared.scale;
    let line = rig.view.arranged().borders[0].line;
    let (cols, others) = (tile_of(&rig, first).cols, tile_of(&rig, second).cols);
    let at = ((line.x as f64) / s + 3.0, 200.0);
    left_press(&mut rig, at);
    assert_eq!(rig.view.focus, second, "a border gives no pane the keys");
    rig.pointer((at.0 - 100.0, at.1), Pointer::Motion);
    let narrower = tile_of(&rig, first).cols;
    assert!(narrower < cols && tile_of(&rig, second).cols > others, "drawn at the new sizes: {narrower} of {cols}");
    assert!(rig.requests().is_empty(), "not told while dragged");
    left_release(&mut rig, (at.0 - 100.0, at.1));
    assert!(rig.requests_on(1).contains(&Request::Resize(rig.view.grid_of(first))));
    assert!(rig.requests_on(two).contains(&Request::Resize(rig.view.grid_of(second))));
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new());
    let line = rig.view.arranged().borders[0].line;
    let at = ((line.x as f64) / s, 200.0);
    for _ in 0..2 {
        left_press(&mut rig, at);
        left_release(&mut rig, at);
    }
    let panes::Node::Split { children, .. } = rig.view.tree.root() else { panic!("a split") };
    assert!((children[0].0 - rig.view.shared.config.master).abs() < 1e-4, "the master's share again: {children:?}");
    assert_eq!(tile_of(&rig, first).cols, cols);
}

#[test]
fn the_pointer_over_a_border_or_the_lists_edge_shows_which_way_it_drags() {
    let mut rig = panes_rig(false);
    let first = rig.view.focus;
    split_by_key(&mut rig, "t");
    split_by_key(&mut rig, "u");
    rig.view.effects();
    let shapes = |rig: &mut Rig| -> Vec<PointerShape> {
        rig.view.effects().into_iter().filter_map(|e| if let Effect::Pointer(s) = e { Some(s) } else { None }).collect()
    };
    let s = rig.view.shared.scale;
    let borders = rig.view.arranged().borders;
    let upright = borders.iter().find(|b| b.line.w <= b.line.h).expect("the master's border").line;
    let level = borders.iter().find(|b| b.line.w > b.line.h).expect("a border in the stack").line;
    // Not at their middles, where the upright one meets a header of the stack.
    let on = |line: panes::Rect| ((line.x + line.w * 0.3) as f64 / s, (line.y + line.h * 0.3) as f64 / s);
    let inside = {
        let tile = rig.view.arranged().tiles.iter().find(|(id, _)| *id == first).map(|(_, t)| t.text).expect("the first pane");
        ((tile.x + tile.w / 2.0) as f64 / s, (tile.y + tile.h / 2.0) as f64 / s)
    };

    rig.pointer(on(upright), Pointer::Motion);
    assert_eq!(shapes(&mut rig), [PointerShape::Columns]);
    rig.pointer(on(upright), Pointer::Motion);
    assert_eq!(shapes(&mut rig), [], "told once");
    // A header lies right under a border of the stack: the border is taken from above it.
    rig.pointer((on(level).0, (level.y - 2.0) as f64 / s), Pointer::Motion);
    assert_eq!(shapes(&mut rig), [PointerShape::Rows]);
    rig.pointer(inside, Pointer::Motion);
    assert_eq!(shapes(&mut rig), [PointerShape::Usual]);

    // Held, it stays as it is wherever the pointer goes, until let go.
    left_press(&mut rig, on(upright));
    rig.pointer(inside, Pointer::Motion);
    assert_eq!(shapes(&mut rig), [PointerShape::Columns]);
    left_release(&mut rig, inside);
    assert_eq!(shapes(&mut rig), [PointerShape::Usual]);

    // The list's right edge is dragged across too; off the window, the usual one again.
    let mut rig = beside_sidebar(&[]);
    let cw = rig.view.shared.fonts.cell_width as f64;
    let edge = ((rig.view.pad() as f64 + (rig.view.side_cols() as f64 - 0.5) * cw) / s, 200.0);
    rig.pointer(edge, Pointer::Motion);
    assert_eq!(shapes(&mut rig), [PointerShape::Columns]);
    rig.pointer(edge, Pointer::Leave);
    assert_eq!(shapes(&mut rig), [PointerShape::Usual]);
}

#[test]
fn a_finger_takes_a_border_from_further_than_the_pointer() {
    let mut rig = panes_rig(false);
    split_by_key(&mut rig, "t");
    let s = rig.view.shared.scale;
    let line = rig.view.arranged().borders[0].line;
    let near = ((line.x as f64) / s - 9.0, 200.0);
    assert!(rig.view.border_at(near, true).is_some() && rig.view.border_at(near, false).is_none());
    let before = tile_of(&rig, rig.view.focus).cols;
    rig.view.touch_down(0, near);
    rig.view.touch_motion(0, 10, (near.0 + 60.0, near.1));
    rig.view.touch_up(0, 20);
    assert!(tile_of(&rig, rig.view.focus).cols < before, "the right pane narrower");
}

#[test]
fn a_finger_held_on_a_header_drags_the_pane_to_dock() {
    let (mut rig, [first, second, third], _) = three_panes();
    let on = on_header(&rig, second, 0.3);
    rig.view.touch_down(0, on);
    let (id, hold) = rig.view.effects().into_iter().find_map(|e| if let Effect::Hold { id, hold, .. } = e { Some((id, hold)) } else { None }).unwrap();
    rig.view.touch_motion(0, 10, (on.0 + 3.0, on.1));
    assert!(rig.view.dock_zone().is_none(), "not before the hold");
    rig.view.hold_elapsed(id, hold);
    assert_eq!(rig.view.focus, second);
    let area = rig.view.area();
    let bottom = (on.0, (area.bottom() as f64) / rig.view.shared.scale - 10.0);
    rig.view.touch_motion(0, 20, bottom);
    assert_eq!(rig.view.dock_zone().map(|z| z.dock), Some(panes::Dock::Edge(panes::Side::Bottom)), "24 pixels from the edge for a finger");
    rig.view.touch_up(0, 30);
    assert_eq!(rig.view.tree.panes(), [first, third, second]);
    assert!(rig.view.panes.values().all(|p| p.selection.is_none()), "nothing selected by the hold");
    assert!(rig.view.menu.is_none());
}

#[test]
fn the_wheel_and_a_finger_scroll_the_pane_under_them_and_the_keys_stay() {
    let mut rig = panes_rig(false);
    let first = rig.view.focus;
    let two = split_by_key(&mut rig, "t");
    let second = rig.view.focus;
    rig.view.focus_pane(first);
    let full = Notice::Screen(screen(&["$ "], Modes { alt_screen: true, ..Modes::default() }));
    rig.view.notice(rig.view.panes[&second].link.id(), full);
    rig.requests();
    let over = middle(&rig, tile_of(&rig, second).body);
    rig.pointer(over, Pointer::Motion);
    rig.pointer(over, Pointer::Axis { horizontal: 0.0, vertical: 0.0, discrete: 1 });
    let arrows = |r: Vec<Request>| r.into_iter().filter(|r| matches!(r, Request::Input(_))).count();
    assert_eq!((arrows(rig.requests_on(1)), arrows(rig.requests_on(two))), (0, 3), "three lines down, as arrows, to the pane under the pointer");
    assert_eq!(rig.view.focus, first);
    rig.view.touch_down(0, over);
    rig.view.touch_motion(0, 10, (over.0, over.1 - 40.0));
    rig.view.touch_motion(0, 20, (over.0, over.1 - 80.0));
    rig.view.touch_up(0, 30);
    assert_eq!(arrows(rig.requests_on(1)), 0);
    assert!(arrows(rig.requests_on(two)) > 0, "the finger's pane scrolled");
    assert_eq!(rig.view.focus, first, "scrolling does not move the keys");
}

#[test]
fn a_finger_on_the_close_button_of_a_pane_below_a_border_closes_it() {
    let (mut rig, [first, second, third], conns) = three_panes();
    let header = tile_of(&rig, third).header.unwrap();
    let border = rig.view.arranged().borders.iter().find(|b| b.node == [1]).unwrap().line;
    assert!((header.y - border.y).abs() < 2.0, "the border above lies on its header");
    let close = middle(&rig, drag::close_button(header));
    rig.view.touch_down(0, close);
    rig.view.touch_up(0, 10);
    assert_eq!(rig.view.tree.panes(), [first, second], "closed, its border not taken");
    assert_eq!(rig.requests_on(conns[2]), [Request::Detach]);
    let on = on_header(&rig, first, 0.3);
    rig.view.effects();
    rig.view.touch_down(0, on);
    let (id, hold) = rig.view.effects().into_iter().find_map(|e| if let Effect::Hold { id, hold, .. } = e { Some((id, hold)) } else { None }).unwrap();
    rig.view.hold_elapsed(id, hold);
    assert!(
        matches!(rig.view.grab, Some(Grab::Dock { pane, .. }) if pane == first),
        "the master's header held drags it, the root border beside it notwithstanding"
    );
}

#[test]
fn another_press_while_a_pane_is_dragged_puts_it_back() {
    let (mut rig, [first, second, third], _) = three_panes();
    let before = rig.view.tree.panes();
    let from = on_header(&rig, third, 0.3);
    left_press(&mut rig, from);
    let over = middle(&rig, tile_of(&rig, first).body);
    rig.pointer(over, Pointer::Motion);
    assert!(rig.view.dock_zone().is_some());
    let elsewhere = middle(&rig, tile_of(&rig, second).body);
    rig.pointer(elsewhere, Pointer::Press(Some(mouse::Button::Right)));
    assert_eq!(rig.view.focus, second);
    assert!(rig.view.dock_zone().is_none(), "the drag ended");
    rig.pointer(elsewhere, Pointer::Release(Some(mouse::Button::Right)));
    left_release(&mut rig, over);
    assert_eq!(rig.view.tree.panes(), before, "nothing docked");
}

#[test]
fn the_window_losing_focus_ends_a_drag_and_a_change_to_the_tree_lets_go_of_a_border() {
    let (mut rig, [first, _, third], conns) = three_panes();
    let before = rig.view.tree.panes();
    let from = on_header(&rig, third, 0.3);
    left_press(&mut rig, from);
    let over = middle(&rig, tile_of(&rig, first).body);
    rig.pointer(over, Pointer::Motion);
    rig.view.focus(false);
    assert!(rig.view.grab.is_none());
    left_release(&mut rig, over);
    assert_eq!(rig.view.tree.panes(), before, "nothing docked");

    let s = rig.view.shared.scale;
    let line = rig.view.arranged().borders[0].line;
    // Beside the upper of the stack, below its header.
    let at = ((line.x as f64) / s + 1.0, 100.0);
    left_press(&mut rig, at);
    rig.pointer((at.0 - 60.0, at.1), Pointer::Motion);
    rig.requests();
    rig.view.focus(false);
    assert!(rig.view.grab.is_none());
    assert!(resized(&mut rig, conns[0]), "the border left where it was dragged, the panes told");

    let line = rig.view.arranged().borders[0].line;
    let at = ((line.x as f64) / s + 1.0, 100.0);
    left_press(&mut rig, at);
    assert!(matches!(rig.view.grab, Some(Grab::Border { .. })));
    rig.view.perform(bindings::Action::RetilePanes);
    assert!(rig.view.grab.is_none(), "its place in the tree may be another's after");
}

#[test]
fn a_trackpads_two_fingers_scroll_a_pane_from_its_header() {
    let (mut rig, [first, second, _], conns) = three_panes();
    let full = Notice::Screen(screen(&["$ "], Modes { alt_screen: true, ..Modes::default() }));
    rig.view.notice(rig.view.panes[&second].link.id(), full);
    rig.requests();
    let on = on_header(&rig, second, 0.3);
    rig.view.pan_begin(on);
    rig.view.pan_by((0.0, -40.0), 10);
    rig.view.pan_by((0.0, -40.0), 20);
    rig.view.pan_end(30);
    assert!(rig.requests_on(conns[1]).iter().any(|r| matches!(r, Request::Input(_))), "scrolled as the wheel does");
    assert_ne!(rig.view.focus, first);
}

fn sizes(rig: &mut Rig, i: usize) -> Vec<Size> {
    rig.requests_on(i).into_iter().filter_map(|r| if let Request::Resize(size) = r { Some(size) } else { None }).collect()
}

fn shown(rig: &Rig) -> Vec<PaneId> {
    rig.view.arranged().tiles.iter().map(|(id, _)| *id).collect()
}

fn with(rig: &mut Rig, m: Modifiers, sym: Keysym) {
    rig.hold(m);
    press_key(rig, sym);
    rig.hold(Modifiers::default());
}

#[test]
fn a_pane_zoomed_is_the_only_one_resized_and_unzoomed_the_sizes_come_back() {
    let (mut rig, [first, second, third], conns) = three_panes();
    rig.view.focus_pane(second);
    rig.requests();
    let before = [first, second, third].map(|id| rig.view.grid_of(id));
    with(&mut rig, ctrl_shift(), Keysym::Return);
    assert!(rig.view.zoomed && rig.view.alone());
    assert_eq!(shown(&rig), [second]);
    let whole = tile_of(&rig, second);
    assert_eq!((whole.rect, whole.header), (rig.view.area(), None), "the whole area, no header");
    assert_eq!(sizes(&mut rig, conns[1]), [rig.view.grid_of(second)]);
    assert_ne!(rig.view.grid_of(second), before[1]);
    assert_eq!((sizes(&mut rig, conns[0]), sizes(&mut rig, conns[2])), (vec![], vec![]), "the hidden keep their sizes");
    assert_eq!((rig.view.grid_of(first), rig.view.grid_of(third)), (before[0], before[2]));
    assert!(rig.view.chrome(&rig.view.arrangement()).is_empty(), "no headers or borders");
    assert_eq!(rig.view.reopen_args().last().map(String::as_str), Some("zoom"), "handed on");
    assert!(rig.view.probe_state().alone);

    with(&mut rig, ctrl_shift(), Keysym::Return);
    assert!(!rig.view.alone());
    assert_eq!(shown(&rig), [first, second, third]);
    assert_eq!(sizes(&mut rig, conns[1]), [before[1]], "back to its size");
    assert_eq!((sizes(&mut rig, conns[0]), sizes(&mut rig, conns[2])), (vec![], vec![]));

    let on = on_header(&rig, third, 0.3);
    for _ in 0..2 {
        left_press(&mut rig, on);
        left_release(&mut rig, on);
    }
    assert!(rig.view.zoomed, "a header pressed twice");
    assert_eq!(shown(&rig), [third]);
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new());
    with(&mut rig, ctrl_shift(), Keysym::bracketright);
    assert_eq!(rig.view.focus, first, "the next pane");
    assert!(!rig.view.zoomed, "the keys moving show every pane again");
    assert_eq!(shown(&rig), [first, second, third]);
    assert_eq!(sizes(&mut rig, conns[2]), [before[2]]);
}

#[test]
fn a_window_narrowing_collapses_the_sidebar_first_then_shows_the_focused_pane_alone() {
    let mut rig = panes_in(Rig::sided(Start::New(None)), false);
    let first = rig.view.focus;
    let two = split_by_key(&mut rig, "t");
    let second = rig.view.focus;
    rig.requests();
    let fonts = &rig.view.shared.fonts;
    let (cw, s) = (fonts.cell_width, rig.view.shared.scale);
    let (least, _) = rig.view.tree.least((cw, fonts.cell_height), rig.view.pad());
    let side = rig.view.shared.config.sidebar_width * cw;
    let logical = |px: f32| (px as f64 / s).round() as u32;
    assert!(rig.view.side_cols() > 0);

    rig.view.set_size((logical(least + side / 2.0), 400));
    assert_eq!(rig.view.side_cols(), 0, "the sidebar collapses first");
    assert!(!rig.view.alone());
    assert_eq!(shown(&rig), [first, second]);
    rig.requests();

    rig.view.set_size((logical(least) - 4, 400));
    assert!(rig.view.narrow() && rig.view.alone());
    assert_eq!(shown(&rig), [second]);
    assert_eq!(tile_of(&rig, second).rect, rig.view.area());
    assert_eq!(sizes(&mut rig, two), [rig.view.grid_of(second)], "the focused one takes the area");
    assert_eq!(sizes(&mut rig, 1), [], "the hidden one keeps its size");

    with(&mut rig, ctrl_shift(), Keysym::Left);
    assert_eq!(shown(&rig), [first], "the keys to focus change the pane shown");
    assert_eq!(sizes(&mut rig, 1), [rig.view.grid_of(first)]);
    with(&mut rig, ctrl_shift(), Keysym::bracketright);
    assert_eq!(shown(&rig), [second]);
    rig.requests();

    use bindings::Action;
    for action in [Action::Split, Action::ZoomPane, Action::ResizePanes, Action::EqualizePanes, Action::RetilePanes, Action::MovePaneLeft, Action::PromotePane]
    {
        rig.view.told = None;
        rig.view.perform(action);
        assert_eq!(rig.view.told.as_ref().map(|t| t.words.as_str()), Some(lang::t().narrow), "{action:?}");
    }
    assert!(!rig.view.zoomed && !rig.view.resizing);
    assert_eq!(rig.view.tree.panes(), [first, second]);
    assert!(rig.requests().is_empty(), "nothing asked, nothing resized");

    rig.view.set_size((800, 400));
    assert!(!rig.view.alone() && rig.view.side_cols() > 0, "wide again: as it was");
    assert_eq!(shown(&rig), [first, second]);
    assert_eq!(sizes(&mut rig, 1), [rig.view.grid_of(first)]);
    assert_eq!(sizes(&mut rig, two), [rig.view.grid_of(second)]);
}

#[test]
fn move_pane_left_swaps_with_the_neighbour_and_does_nothing_without_one() {
    let (mut rig, [first, second, third], conns) = three_panes();
    rig.view.perform(bindings::Action::MovePaneLeft);
    assert_eq!(rig.view.tree.panes(), [third, second, first], "the stack's lower with the master");
    assert_eq!(rig.view.focus, third, "the keys go with it");
    assert!(resized(&mut rig, conns[0]) && resized(&mut rig, conns[2]));
    assert!(!resized(&mut rig, conns[1]), "the pane left where it was is not told");
    for action in [bindings::Action::MovePaneLeft, bindings::Action::MovePaneUp, bindings::Action::MovePaneDown] {
        rig.view.perform(action);
        assert_eq!(rig.view.tree.panes(), [third, second, first], "none toward {action:?} of the master");
    }
    assert!(rig.requests().is_empty());
}

#[test]
fn resize_panes_moves_a_border_with_the_arrows_and_the_pane_with_ctrl_and_any_other_key_ends_it() {
    let (mut rig, [first, second, third], conns) = three_panes();
    rig.view.focus_pane(second);
    rig.requests();
    rig.hold(ctrl_shift());
    rig.key(&key('S'));
    rig.hold(Modifiers::default());
    assert!(rig.view.resizing);
    assert_eq!(rig.view.context().map(|c| c.words), Some(lang::t().resize_bar.to_owned()), "on the pane's line");
    rig.view.effects();
    let settle = |rig: &mut Rig| {
        let holds: Vec<(u64, Duration)> =
            rig.view.effects().into_iter().filter_map(|e| if let Effect::Hold { id: SETTLE, hold, after } = e { Some((hold, after)) } else { None }).collect();
        assert_eq!(holds.len(), 1, "{holds:?}");
        assert_eq!(holds[0].1, Duration::from_millis(100));
        holds[0].0
    };
    let cols = |rig: &Rig| [first, second, third].map(|id| tile_of(rig, id).cols);
    let rows = |rig: &Rig| [first, second, third].map(|id| tile_of(rig, id).rows);
    let (c, r) = (cols(&rig), rows(&rig));

    press_key(&mut rig, Keysym::Right);
    assert_eq!(cols(&rig), [c[0] + 4, c[1] - 4, c[2] - 4], "the stack has no right border: its left one moves");
    let early = settle(&mut rig);
    press_key(&mut rig, Keysym::Down);
    assert_eq!(rows(&rig), [r[0], r[1] + 2, r[2] - 2], "its bottom border, two rows");
    let last = settle(&mut rig);
    assert!(rig.requests().is_empty(), "not told while the keys go on");
    rig.view.hold_elapsed(SETTLE, early);
    assert!(rig.requests().is_empty(), "a key came after");
    rig.view.hold_elapsed(SETTLE, last);
    assert_eq!(sizes(&mut rig, conns[1]), [rig.view.grid_of(second)]);
    assert!(resized(&mut rig, conns[0]) && resized(&mut rig, conns[2]));

    with(&mut rig, Modifiers { shift: true, ..Modifiers::default() }, Keysym::Left);
    assert_eq!(cols(&rig)[0], c[0] + 4 - 16, "with Shift four times as far");
    with(&mut rig, Modifiers { ctrl: true, ..Modifiers::default() }, Keysym::Left);
    assert_eq!(rig.view.tree.panes(), [second, first, third], "Ctrl and an arrow move the pane");
    assert_eq!(rig.view.focus, second);
    rig.key(&key('m'));
    assert_eq!(rig.view.tree.panes(), [first, second, third], "m: the master with the stack's first");
    rig.key(&key('='));
    let panes::Node::Split { children, .. } = rig.view.tree.root() else { panic!("a split") };
    assert!((children[0].0 - rig.view.shared.config.master).abs() < 1e-4, "=: even again");
    assert!(rig.view.resizing);
    assert!(rig.requests().iter().all(|r| !matches!(r, Request::Resize(_))), "still waiting");

    rig.key(&key('x'));
    assert!(!rig.view.resizing, "another key ends it");
    assert!(rig.view.context().is_none());
    let requests = rig.requests();
    assert!(!requests.iter().any(|r| matches!(r, Request::Input(_))), "and is not typed");
    assert!(requests.iter().any(|r| matches!(r, Request::Resize(_))), "the sizes told as it ends");

    rig.hold(ctrl_shift());
    rig.key(&key('S'));
    rig.hold(Modifiers::default());
    press_key(&mut rig, Keysym::Escape);
    assert!(!rig.view.resizing);
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new());
}

fn start_resizing(rig: &mut Rig) {
    rig.hold(ctrl_shift());
    rig.key(&key('S'));
    rig.hold(Modifiers::default());
    assert!(rig.view.resizing);
}

fn discards(rig: &mut Rig) -> bool {
    rig.view.effects().iter().any(|e| matches!(e, Effect::DiscardComposing))
}

#[test]
fn text_from_the_input_method_ends_resizing_or_selecting_and_is_dropped() {
    let (mut rig, [first, ..], _) = three_panes();
    start_resizing(&mut rig);
    rig.view.effects();
    rig.view.input_method("ㅌ".into(), None);
    assert!(!rig.view.resizing, "composing ends it");
    assert!(rig.view.preedit.is_empty() && discards(&mut rig), "and the input method drops it");
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new(), "nothing reaches the shell");

    start_resizing(&mut rig);
    let panes = rig.view.tree.panes();
    rig.view.input_method(String::new(), Some("ㅡ".into()));
    assert!(!rig.view.resizing && discards(&mut rig));
    assert_eq!(rig.view.tree.panes(), panes, "not taken for m");
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new());

    rig.view.input_method("가".into(), None);
    start_resizing(&mut rig);
    assert_eq!(rig.inputs(), ["가".as_bytes().to_vec()], "what was composed before goes to the pane first");
    assert!(rig.view.preedit.is_empty() && discards(&mut rig));
    press_key(&mut rig, Keysym::Escape);

    rig.view.focus_pane(first);
    rig.view.toggle_select();
    assert!(rig.view.pane().select.is_some());
    rig.view.input_method("ㅗ".into(), None);
    assert!(rig.view.pane().select.is_none() && discards(&mut rig), "selecting with the keys too");
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new());
}

#[test]
fn closing_a_zoomed_pane_resizes_only_those_left_once() {
    let (mut rig, [first, second, third], conns) = three_panes();
    rig.view.focus_pane(first);
    rig.view.perform(bindings::Action::ZoomPane);
    rig.requests();
    rig.view.close_focused();
    assert!(!rig.view.zoomed && !rig.view.alone(), "zoom ends");
    assert_eq!(rig.view.tree.panes(), [second, third]);
    assert_eq!(rig.requests_on(conns[0]), [Request::Detach], "the pane closing is not resized");
    assert_eq!(sizes(&mut rig, conns[1]), [rig.view.grid_of(second)]);
    assert_eq!(sizes(&mut rig, conns[2]), [rig.view.grid_of(third)]);
}

#[test]
fn resizing_ends_and_tells_the_sizes_when_the_keys_go_elsewhere() {
    let (mut rig, [first, second, _], conns) = three_panes();
    let mut times = 0;
    let mut pending = |rig: &mut Rig| {
        start_resizing(rig);
        times += 1;
        press_key(rig, if times % 2 == 1 { Keysym::Right } else { Keysym::Left });
        assert!(rig.view.settle.is_some());
        rig.requests();
    };
    pending(&mut rig);
    rig.view.focus(false);
    assert!(!rig.view.resizing && rig.view.settle.is_none(), "the window losing focus");
    assert!(resized(&mut rig, conns[0]), "the sizes told at once");
    rig.view.focus(true);

    pending(&mut rig);
    rig.view.focus_pane(second);
    assert!(!rig.view.resizing);
    assert!(resized(&mut rig, conns[0]), "the keys moving to another pane tell them too");
    rig.view.focus_pane(first);

    for away in [View::side_focus as fn(&mut View), View::open_palette, View::open_settings] {
        pending(&mut rig);
        away(&mut rig.view);
        assert!(!rig.view.resizing && resized(&mut rig, conns[0]));
        rig.view.commands = None;
        rig.view.picker = None;
        rig.view.side_unfocus();
    }

    pending(&mut rig);
    let s = rig.view.shared.scale;
    let line = rig.view.arranged().borders[0].line;
    left_press(&mut rig, ((line.x as f64) / s, 200.0));
    assert!(!rig.view.resizing, "a border dragged");
}

#[test]
fn a_key_let_go_while_resizing_or_the_one_that_ended_it_is_not_sent() {
    let (mut rig, ..) = three_panes();
    let kitty = Modes { kitty: proto::kitty::EVENT_TYPES | proto::kitty::ALL_AS_ESCAPES, ..Modes::default() };
    rig.notice(Notice::Screen(screen(&["$ "], kitty)));
    rig.requests();
    start_resizing(&mut rig);
    press_key(&mut rig, Keysym::Right);
    rig.key_release(&Key { keysym: Keysym::Right, utf8: None });
    rig.key(&key('x'));
    assert!(!rig.view.resizing);
    rig.key_release(&key('x'));
    assert_eq!(rig.inputs(), Vec::<Vec<u8>>::new(), "neither let go is sent");
    rig.key(&key('y'));
    rig.key_release(&key('y'));
    assert_eq!(rig.inputs().len(), 2, "after it, pressed and let go");
}

#[test]
fn a_window_too_short_for_the_stack_shows_the_focused_pane_alone() {
    let (mut rig, [_, _, third], _) = three_panes();
    let fonts = &rig.view.shared.fonts;
    let (w, h) = rig.view.tree.least((fonts.cell_width, fonts.cell_height), rig.view.pad());
    let s = rig.view.shared.scale;
    assert!(w < 1600.0, "wide enough");
    rig.view.set_size((800, (h as f64 / s).round() as u32 + 2));
    assert!(!rig.view.alone());
    rig.view.set_size((800, (h as f64 / s).round() as u32 - 4));
    assert!(rig.view.narrow() && rig.view.alone(), "too short");
    assert_eq!(shown(&rig), [third]);
}

#[test]
fn a_key_and_the_pointer_bring_the_modifiers_held_with_them() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["hello world"], Modes { mouse: true, sgr_mouse: true, ..Modes::default() });
    let shift = Modifiers { shift: true, ..Modifiers::default() };
    rig.view.key(&key('V'), ctrl_shift());
    assert!(
        rig.view.effects().iter().any(|e| matches!(e, Effect::Paste(Selection::Clipboard))),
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

#[test]
fn where_the_system_has_no_primary_selection_the_view_keeps_it_and_pastes_it() {
    let kept = Kept::default();
    let able = || Abilities { primary: Primary::Kept(kept.clone()) };
    let mut rig = Rig::able(Start::New(None), config::Config::default(), able());
    rig.attached(&["hello world"], Modes::default());
    let (cw, ch) = (rig.view.shared.fonts.cell_width as f64 / 2.0, rig.view.shared.fonts.cell_height as f64 / 2.0);
    let origin = rig.view.layout().origin;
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
    let origin = rig.view.layout().origin;
    let at = |col: f64| (origin.0 as f64 / 2.0 + (col + 0.5) * cw, origin.1 as f64 / 2.0 + 0.5 * ch);
    rig.pointer(at(0.0), Pointer::Press(Some(mouse::Button::Left)));
    rig.pointer(at(4.0), Pointer::Motion);
    rig.pointer(at(4.0), Pointer::Release(Some(mouse::Button::Left)));
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Primary(text) if text == "hello")));
    assert_eq!(rig.view.probe_state().primary.as_deref(), Some("hello"));
    rig.pointer(at(8.0), Pointer::Press(Some(mouse::Button::Middle)));
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::Paste(Selection::Primary))));
    assert!(rig.inputs().is_empty(), "until the window brings the text");
}

/// One connection to the probe at `path`, which writes `line` when there is one, and the line
/// it is answered with.
fn probe_asked(path: &std::path::Path, line: Option<&str>) -> std::thread::JoinHandle<String> {
    use std::io::{BufRead, BufReader, Write};
    let (path, line) = (path.to_owned(), line.map(str::to_owned));
    std::thread::spawn(move || {
        let mut stream = proto::Stream::connect(&path).expect("the probe listens");
        if let Some(line) = line {
            writeln!(stream, "{line}").unwrap();
        }
        let mut answer = String::new();
        BufReader::new(stream).read_line(&mut answer).unwrap();
        answer
    })
}

#[test]
fn the_probe_answers_each_connection_with_a_line_the_state_or_a_png_of_the_frame() {
    use crate::window::probe;
    let dir = subline_terminal_testkit::Scratch::new("probe");
    let socket = dir.join("probe");
    let (asked, questions) = std::sync::mpsc::channel();
    probe::serve_at(socket.as_os_str(), move |question| drop(asked.send(question)));
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["hello"], Modes::default());
    let no_picture = |_: &mut View| Err("no frame here".to_owned());
    let wait = Duration::from_secs(10);

    for line in [Some("state"), None, Some("anything else")] {
        let client = probe_asked(&socket, line);
        questions.recv_timeout(wait).unwrap().answer(&mut rig.view, vec![(7, 2)], no_picture);
        let answer = client.join().unwrap();
        assert!(answer.ends_with('\n'), "one line: {answer:?}");
        let state: serde_json::Value = serde_json::from_str(&answer).unwrap();
        assert_eq!(state["lines"][0], "hello", "{line:?}");
        assert_eq!(state["textures"], serde_json::json!([[7, 2]]), "the textures are the window's to say");
    }

    let file = dir.join("frame.png");
    let size = rig.view.buffer_size();
    let client = probe_asked(&socket, Some(&format!("png {}", file.display())));
    questions.recv_timeout(wait).unwrap().answer(&mut rig.view, Vec::new(), |view| {
        let (w, h) = view.buffer_size();
        Ok([10, 20, 30, 255].repeat((w * h) as usize))
    });
    assert_eq!(client.join().unwrap(), "ok\n");
    let mut reader = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&file).unwrap())).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!((info.width, info.height, info.color_type), (size.0 as u32, size.1 as u32, png::ColorType::Rgba));
    assert_eq!(pixels[..4], [10, 20, 30, 255]);

    let client = probe_asked(&socket, Some("png /nowhere/at/all.png"));
    questions.recv_timeout(wait).unwrap().answer(&mut rig.view, Vec::new(), no_picture);
    assert_eq!(client.join().unwrap(), "no frame here\n", "why there is no picture, in place of ok");

    let client = probe_asked(&socket, None);
    questions.recv_timeout(wait).unwrap().refuse("no window");
    assert_eq!(client.join().unwrap(), "no window\n");
}

/// A window on a history of a hundred lines, and the point two fingers rest on.
fn pan_rig() -> (Rig, (f64, f64)) {
    let mut rig = Rig::new(Start::New(None));
    let mut screen = screen(&["line"; 10], Modes::default());
    screen.history = 100;
    rig.notice(Notice::Attached { name: "a".into() });
    rig.notice(Notice::Screen(screen));
    let origin = rig.view.layout().origin;
    (rig, (origin.0 as f64 / 2.0 + 100.0, origin.1 as f64 / 2.0 + 60.0))
}

#[test]
fn a_trackpads_two_fingers_move_the_page_as_a_finger_on_the_screen_does() {
    let (mut rig, at) = pan_rig();
    rig.view.pan_begin(at);
    rig.view.pan_by((0.0, 30.0), 10);
    rig.view.pan_by((0.0, 30.0), 20);
    let panned = rig.view.pane().scroller.px;
    assert!(panned > 0.0, "down with the fingers, into the history");

    let (mut touched, _) = pan_rig();
    touched.view.touch_down(1, at);
    touched.view.touch_motion(1, 10, (at.0, at.1 + 30.0));
    touched.view.touch_motion(1, 20, (at.0, at.1 + 60.0));
    assert_eq!(touched.view.pane().scroller.px, panned, "as far as a finger that went the same way");

    rig.view.pan_by((0.0, 0.0), 500);
    rig.view.pan_end(30);
    assert!(rig.view.moving(), "lifted it slides on, a move of nothing having told it nothing");
    assert!(rig.view.finger.is_none() && rig.view.menu.is_none() && rig.view.pane().selection.is_none(), "no tap, no hold");
}

#[test]
fn two_fingers_that_did_not_begin_or_began_while_two_zoom_move_nothing() {
    let (mut rig, at) = pan_rig();
    rig.view.pan_by((0.0, 30.0), 10);
    rig.view.pan_end(20);
    assert_eq!(rig.view.pane().scroller.px, 0.0, "not begun");
    assert!(!rig.view.moving());

    rig.view.magnify_begin(at);
    rig.view.pan_begin(at);
    rig.view.pan_by((0.0, 30.0), 30);
    assert!(rig.view.pinch.is_some() && rig.view.finger.is_none(), "the zoom goes on alone");
    rig.view.magnify_end();
    rig.view.pan_by((0.0, 30.0), 40);
    rig.view.pan_end(50);
    assert_eq!(rig.view.pane().scroller.px, 0.0, "nor once the zoom ended: a gesture does one thing");

    rig.view.pan_begin(at);
    rig.view.pan_by((0.0, 30.0), 60);
    let panned = rig.view.pane().scroller.px;
    assert!(panned > 0.0, "begun again they do");
    rig.view.magnify_begin(at);
    rig.view.pan_by((0.0, 30.0), 70);
    rig.view.pan_end(80);
    assert_eq!(rig.view.pane().scroller.px, panned, "and a zoom that begins ends them");
    assert!(rig.view.pinch.is_some(), "the lift of the two is not the zoom's end");
}

#[test]
fn what_the_daemon_refuses_a_window_that_shows_its_session_is_said_on_the_windows_line() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.notice(Notice::Error("no session gone".into()));
    assert!(!rig.view.exited(), "the session it shows stays");
    let told = rig.view.told.as_ref().expect("said where the window shows it");
    assert_eq!((told.words.as_str(), told.tone), ("no session gone", Tone::Alarm));

    let mut never = Rig::new(Start::Attach("gone".into()));
    never.notice(Notice::Error("no session gone".into()));
    assert!(never.view.exited(), "a window that never showed a session closes");
}

/// A window showing session `s` whose daemon went and takes `more` connections more.
fn daemon_gone(more: usize) -> Rig {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.requests();
    rig.view.effects();
    rig.takes.set(Some(rig.daemon.borrow().len() + more));
    rig.view.link_ended(rig.view.window.id());
    rig
}

fn listened(rig: &mut Rig) -> usize {
    rig.view.effects().iter().filter(|e| matches!(e, Effect::Listen(..))).count()
}

#[test]
fn a_daemon_still_starting_is_tried_again_at_each_tick_and_the_window_says_so() {
    let mut rig = daemon_gone(0);
    assert!(!rig.view.exited() && rig.view.reconnecting.is_some(), "it waits, the window's thread free");
    assert_eq!(rig.view.told.as_ref().map(|t| t.words.as_str()), Some(lang::t().reconnecting));
    assert_eq!(listened(&mut rig), 0);
    rig.view.tick();
    assert!(rig.view.reconnecting.is_some() && !rig.view.exited(), "still none");

    // The window's connection alone is not enough: nothing is kept of a try that failed.
    let held = rig.daemon.borrow().len();
    rig.takes.set(Some(held + 1));
    rig.view.tick();
    assert!(rig.view.reconnecting.is_some());
    assert_eq!(listened(&mut rig), 0, "nothing for the window to read");
    assert!(!rig.view.window.is(rig.view.window.id()), "the window's connection stays closed");

    rig.takes.set(None);
    rig.view.tick();
    assert!(rig.view.reconnecting.is_none() && rig.view.told.is_none(), "connected, and the line is cleared");
    assert_eq!(listened(&mut rig), 2, "the window's and the pane's");
    let count = rig.daemon.borrow().len();
    assert_eq!(rig.requests_on(count - 2), [Request::Subscribe]);
    assert!(rig.requests_on(count - 1).iter().any(|r| matches!(r, Request::Attach { name, .. } if name == "s")), "the pane's session again");
    rig.view.tick();
    assert_eq!(rig.daemon.borrow().len(), count, "and it is tried no more");
}

#[test]
fn a_daemon_that_does_not_come_back_in_time_closes_the_window() {
    let mut rig = daemon_gone(0);
    rig.view.tick();
    assert!(!rig.view.exited());
    rig.view.reconnecting = Some(Instant::now());
    rig.view.tick();
    assert!(rig.view.exited() && rig.view.reconnecting.is_none(), "given up at the limit");
    assert_eq!(rig.view.effects().iter().filter(|e| matches!(e, Effect::Close)).count(), 1);
    rig.view.tick();
    assert!(rig.view.effects().iter().all(|e| !matches!(e, Effect::Close | Effect::Listen(..))), "and left alone");
}
