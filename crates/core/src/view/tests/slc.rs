//! The local window's slc button and the session it keeps.

use super::super::slc::Slc;
use super::*;

#[test]
fn slc_identity_follows_the_number_and_never_adopts_a_reused_name() {
    let (mut first, name) = launch("slc");
    let (mut second, other) = launch("slc");
    assert!(name.starts_with("slc-view-"));
    assert_ne!(name, other);
    let host = |id, name| proto::SessionInfo { id: SessionId(id), ..info(name) };
    let list = [host(1, &name), host(2, &other)];
    first.listed(&list);
    second.listed(&list);
    let list = [host(1, "renamed"), host(3, &name), host(4, &other)];
    first.listed(&list);
    second.listed(&list);
    assert_eq!(first.name(), Some("renamed"));
    assert_eq!(second.name(), None);
    first.listed(&[]);
    first.listed(&list);
    assert_eq!(first.name(), None);
}

fn launch(program: &str) -> (Slc, String) {
    let mut slc = Slc::default();
    slc.program = Some(program.into());
    let size = Size { cols: 80, rows: 24, cell_width: 9, cell_height: 16 };
    let Request::New { name: Some(name), command, cwd, .. } = slc.start(&[], ConnId::numbered(1), size) else { panic!() };
    assert_eq!(command, [program, "--window"]);
    assert!(cwd.is_none());
    (slc, name)
}

#[test]
fn slc_launch_keeps_the_program_as_one_argument_and_accepts_the_daemons_numbered_name() {
    let (mut slc, name) = launch("tools with spaces/slc");
    let numbered = format!("{name}-1");
    let sessions = [info(&name), proto::SessionInfo { id: SessionId(2), ..info(&numbered) }];
    slc.listed(&sessions);
    slc.attached(ConnId::numbered(1), &numbered, &sessions);
    slc.listed(&sessions[1..]);
    assert_eq!(slc.name(), Some(numbered.as_str()));
}

#[test]
fn slc_discovery_uses_the_windows_path_or_one_absolute_program() {
    let dir = subline_terminal_testkit::Scratch::new("slc discovery");
    let file = dir.join(if cfg!(windows) { "slc.exe" } else { "slc" });
    let path = format!("PATH={}", dir.display()).into_bytes();
    let mut slc = Slc::default();
    slc.set_env(std::slice::from_ref(&path));
    assert_eq!(slc.program, None);
    std::fs::write(&file, b"").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        slc.set_env(std::slice::from_ref(&path));
        assert_eq!(slc.program, None);
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    slc.set_env(std::slice::from_ref(&path));
    let program = file.to_str().unwrap();
    assert_eq!(slc.program.as_deref(), Some(if cfg!(windows) { program } else { "slc" }));
    slc.set_env(&[format!("SLC_BIN={program}").into_bytes()]);
    assert_eq!(slc.program.as_deref(), Some(program));
    slc.set_env(&[path, b"SLC_BIN=./slc".to_vec()]);
    assert_eq!(slc.program, None);
}

fn local() -> Rig {
    let mut rig = Rig::with(Start::New(None), config::Config { sidebar: false, ..Default::default() });
    rig.attached(&["$ "], Modes::default());
    rig.window(Notice::Sessions(tree_list("b", 0, &[])));
    rig.view.slc.program = Some("slc".into());
    rig.drain();
    rig
}

fn click(rig: &mut Rig) {
    let bar = rig.view.topbar().unwrap();
    let at = middle(rig, bar.buttons.iter().find(|(b, _)| *b == TopButton::Slc).unwrap().1.rect);
    left_press(rig, at);
    left_release(rig, at);
}

fn start(rig: &mut Rig) -> String {
    click(rig);
    let requests = rig.requests();
    let Some(Request::New { name: Some(name), cwd, command, .. }) = requests.iter().find(|r| matches!(r, Request::New { .. })) else { panic!("{requests:?}") };
    assert_eq!(command, &["slc", "--window"]);
    assert!(cwd.is_none());
    assert!(name.starts_with("slc-view-"));
    name.clone()
}

#[test]
fn slc_restores_a_split_and_its_focus_then_reuses_its_session_from_another_terminal() {
    let mut rig = local();
    rig.view.set_cwd("elsewhere".into());
    rig.view.go_to("b".into());
    rig.notice(Notice::Attached { name: "b".into() });
    let before = rig.view.kept();
    assert_eq!(before.layout.names(), ["s", "b"]);
    let name = start(&mut rig);
    click(&mut rig);
    assert!(!rig.requests().iter().any(|r| matches!(r, Request::New { .. } | Request::Attach { .. })));
    rig.notice(Notice::Attached { name: name.clone() });
    let mut list = tree_list("b", 0, &[]);
    list.push(proto::SessionInfo { id: SessionId(5), ..info(&name) });
    rig.window(Notice::Sessions(list));
    assert!(rig.view.showing_slc());
    click(&mut rig);
    assert_eq!(rig.view.kept(), before);
    assert_eq!(rig.view.pane().name, "b");
    for (conn, name) in rig.view.panes.all.values().map(|p| (p.conn.id(), p.name.clone())).collect::<Vec<_>>() {
        rig.view.notice(conn, Notice::Attached { name });
    }
    rig.view.go_to("x".into());
    rig.notice(Notice::Attached { name: "x".into() });
    rig.drain();
    click(&mut rig);
    assert_eq!(attach_asked(&rig.requests()), Some(name.clone()));
    rig.notice(Notice::Attached { name });
    click(&mut rig);
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("x"));
    assert!(!rig.view.effects().iter().any(|e| matches!(e, Effect::Raise(_) | Effect::NewWindow { .. })));
}

#[test]
fn slc_in_another_window_and_a_session_reusing_the_name_are_left_alone() {
    let mut one = local();
    let mut two = local();
    let name = start(&mut one);
    let mut list = tree_list("b", 0, &[]);
    list.push(proto::SessionInfo { id: SessionId(5), ..info(&name) });
    one.window(Notice::Sessions(list.clone()));
    two.window(Notice::Sessions(list.clone()));
    one.notice(Notice::Attached { name: name.clone() });
    assert_ne!(start(&mut two), name);
    click(&mut one);
    one.notice(Notice::Attached { name: "s".into() });
    list.last_mut().unwrap().id = SessionId(6);
    one.window(Notice::Sessions(list));
    one.drain();
    assert_ne!(start(&mut one), name);
}

#[test]
fn slc_exiting_before_the_first_listing_returns_to_the_terminal() {
    let mut rig = local();
    let name = start(&mut rig);
    rig.notice(Notice::Attached { name: name.clone() });
    rig.notice(Notice::Exited(Exit { code: Some(1) }));
    rig.window(Notice::Sessions(tree_list("b", 0, &[])));
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("s"));
    rig.notice(Notice::Attached { name: "s".into() });
    assert_ne!(start(&mut rig), name);
}

#[test]
fn a_refused_slc_launch_restores_the_terminal_and_allows_a_retry() {
    let mut rig = local();
    let name = start(&mut rig);
    rig.notice(Notice::Error("could not start slc".into()));
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("s"));
    assert!(!rig.view.exit);
    rig.notice(Notice::Attached { name: "s".into() });
    assert_ne!(start(&mut rig), name);
}

#[test]
fn the_slc_button_fits_a_narrow_local_window_and_needs_a_program() {
    let mut rig = local();
    rig.view.set_title_lead(Some(78.0));
    rig.view.set_size((240, 400));
    let mut buttons = rig.view.topbar().unwrap().buttons;
    buttons.sort_by(|a, b| a.1.rect.x.total_cmp(&b.1.rect.x));
    assert_eq!(buttons[2].0, TopButton::Slc);
    assert!(buttons.windows(2).all(|p| p[0].1.rect.right() <= p[1].1.rect.x));
    assert!(buttons.iter().all(|(_, l)| l.rect.w > 0.0));
    rig.view.slc.program = None;
    assert!(rig.view.topbar().unwrap().buttons.iter().all(|(b, _)| *b != TopButton::Slc));
    let mut remote = Rig::on_machine("box", Start::New(None));
    remote.view.slc.program = Some("slc".into());
    assert!(!remote.view.offers_slc());
    rig.view.slc.program = Some("slc".into());
    rig.view.embed();
    assert!(!rig.view.offers_slc());
}

#[test]
fn slc_hides_the_session_list_until_returning_to_the_terminal() {
    let mut rig = local();
    rig.view.set_size((1400, 800));
    rig.view.sidebar.expanded = true;
    assert!(rig.view.docked_width() > 0.0);
    let name = start(&mut rig);
    assert_eq!(rig.view.docked_width(), 0.0);
    rig.notice(Notice::Attached { name });
    assert_eq!(rig.view.docked_width(), 0.0);
    rig.view.act(bindings::Action::Sidebar);
    rig.view.act(bindings::Action::Sessions);
    assert!(!rig.view.list_has_keys());
    assert_eq!(rig.view.docked_width(), 0.0);
    click(&mut rig);
    rig.notice(Notice::Attached { name: "s".into() });
    assert!(rig.view.docked_width() > 0.0);
}

#[test]
fn slc_keeps_only_the_return_and_window_buttons_and_has_no_split_menu() {
    let mut rig = local();
    let name = start(&mut rig);
    rig.notice(Notice::Attached { name });
    assert_eq!(rig.view.window_title, "slc");
    let bar = rig.view.topbar().unwrap();
    assert!(bar.buttons.iter().any(|(b, _)| *b == TopButton::Slc));
    assert!(bar.buttons.iter().all(|(b, _)| matches!(b, TopButton::Slc | TopButton::Close)));
    assert!(bar.words.iter().all(|l| l.text.is_empty()));
    rig.view.show_menu((100.0, 150.0), None);
    let menu = rig.view.pointer.menu.as_ref().unwrap();
    assert!(menu.items.iter().all(|(i, _)| matches!(i, context_menu::Item::Paste | context_menu::Item::NewWindow)));
}

#[test]
fn the_terminal_settings_and_help_keys_open_pages_over_slc() {
    let mut rig = local();
    let name = start(&mut rig);
    rig.notice(Notice::Attached { name: name.clone() });
    rig.notice(Notice::Screen(screen(&["workspace"], Modes::default())));
    rig.drain();
    for (sym, tab) in [(Keysym::less, picker::Tab::Settings), (Keysym::question, picker::Tab::Help)] {
        assert!(rig.view.takes_key(sym, &ctrl_shift()));
        rig.hold(ctrl_shift());
        press_key(&mut rig, sym);
        assert_eq!(rig.view.page.as_ref().map(|p| p.tab), Some(tab));
        rig.hold(Modifiers::default());
        press_key(&mut rig, Keysym::Escape);
        assert!(rig.view.page.is_none());
        assert_eq!(rig.view.pane().name, name);
    }
    assert!(!rig.requests().iter().any(|r| matches!(r, Request::Input(_))));
}

#[test]
fn leaving_settings_for_sessions_returns_to_slc_without_opening_the_sidebar() {
    let mut rig = local();
    let name = start(&mut rig);
    rig.notice(Notice::Attached { name });
    rig.view.act(bindings::Action::OpenConfig);
    assert!(rig.view.page.is_some());
    rig.hold(Modifiers { ctrl: true, ..Modifiers::default() });
    press_key(&mut rig, Keysym::Tab);
    assert!(rig.view.page.is_none());
    assert!(!rig.view.list_has_keys());
    assert!(rig.view.showing_slc());
}

#[test]
fn slc_receives_the_split_key_and_keeps_its_session() {
    use bindings::Action;
    let mut rig = local();
    let name = start(&mut rig);
    rig.notice(Notice::Attached { name: name.clone() });
    rig.notice(Notice::Screen(screen(&["workspace"], Modes::default())));
    rig.drain();
    for action in [Action::NewSession, Action::LastSession, Action::NextSession, Action::GoTo(1), Action::Palette, Action::SplitDown, Action::EndSession] {
        rig.view.act(action);
    }
    assert!(rig.view.palette.is_none());
    assert!(rig.requests().is_empty());
    assert!(rig.view.takes(Action::Paste));
    assert!(rig.view.takes(Action::CloseWindow));
    rig.hold(ctrl_shift());
    rig.key(&key('D'));
    let sent = rig.requests();
    assert!(sent.iter().any(|r| matches!(r, Request::Input(_))));
    assert!(!sent.contains(&Request::Cwd));
    assert_eq!(rig.view.pane().name, name);
}

#[test]
fn slc_refuses_a_request_to_add_a_terminal_pane_beside_it() {
    let mut rig = local();
    let name = start(&mut rig);
    rig.notice(Notice::Attached { name });
    rig.drain();
    rig.notice(Notice::ShowBeside { name: "b".into(), focus: true, ticket: Ticket(8), place: None });
    assert!(matches!(rig.requests().last(), Some(Request::Shown { ticket: Ticket(8), result: Err(_) })));
    assert_eq!(rig.view.panes.all.len(), 1);
}

#[test]
fn shift_enter_reaches_the_workbench_as_a_key_for_the_inner_program() {
    let mut rig = local();
    let name = start(&mut rig);
    rig.notice(Notice::Attached { name });
    rig.notice(Notice::Screen(screen(&["workspace"], Modes { alt_screen: true, bracketed_paste: true, ..Modes::default() })));
    rig.drain();
    rig.hold(Modifiers { shift: true, ..Modifiers::default() });
    let enter = Key { keysym: Keysym::Return, utf8: Some("\r".into()) };
    rig.key(&enter);
    assert_eq!(rig.inputs(), [b"\x1b[13;2u".to_vec()]);
    rig.view.shared.config.shift_enter_newline = false;
    rig.key(&enter);
    assert_eq!(rig.inputs(), [b"\r".to_vec()]);
}

#[test]
fn the_wrap_key_reaches_the_workbench_without_changing_the_terminal() {
    let mut rig = local();
    let name = start(&mut rig);
    rig.notice(Notice::Attached { name });
    rig.notice(Notice::Screen(screen(&["workspace"], Modes::default())));
    rig.drain();
    assert!(rig.view.takes_key(Keysym::G, &ctrl_shift()));
    rig.hold(ctrl_shift());
    rig.key(&key('G'));
    assert_eq!(rig.inputs(), [b"\x1b[103;6u".to_vec()]);
    assert!(!rig.view.pane().unwrap);
}

#[test]
fn a_shell_keeps_the_terminals_wrap_key_until_it_runs_slc() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["body"], Modes::default());
    rig.hold(ctrl_shift());
    rig.key(&key('G'));
    assert!(rig.requests().contains(&Request::Unwrap(true)));
    rig.window(Notice::Sessions(vec![proto::SessionInfo { program: Some("/bin/slc".into()), ..info("s") }]));
    rig.key(&key('G'));
    assert_eq!(rig.inputs(), [b"\x1b[103;6u".to_vec()]);
    assert!(rig.view.pane().unwrap);
}

#[test]
fn sideways_gestures_and_shift_wheel_reach_the_workbench_on_their_own_axis() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["tabs", "body"], Modes { mouse: true, sgr_mouse: true, ..Modes::default() });
    let at = (100.0, 28.0);
    let left = Pointer::Axis { horizontal: 0.0, vertical: 0.0, discrete: -1 };
    rig.hold(Modifiers { shift: true, ..Modifiers::default() });
    rig.pointer(at, left);
    assert!(rig.inputs().is_empty());
    rig.window(Notice::Sessions(vec![proto::SessionInfo { program: Some("subline-code".into()), ..info("s") }]));
    rig.pointer(at, left);
    let inputs = rig.inputs();
    assert_eq!(inputs.len(), 3);
    assert!(inputs.iter().all(|bytes| bytes.starts_with(b"\x1b[<68;")));
    rig.hold(Modifiers::default());
    let half = rig.view.shared.fonts.cell_height as f64 / rig.view.shared.scale / 2.0;
    let right = Pointer::Axis { horizontal: half, vertical: 0.0, discrete: 0 };
    rig.pointer(at, right);
    rig.pointer(at, Pointer::Axis { horizontal: 0.0, vertical: half, discrete: 0 });
    assert!(rig.inputs().is_empty());
    rig.pointer(at, right);
    assert!(rig.inputs()[0].starts_with(b"\x1b[<69;"));
    rig.pointer(at, Pointer::Axis { horizontal: 0.0, vertical: half, discrete: 0 });
    assert!(rig.inputs()[0].starts_with(b"\x1b[<65;"));
}

#[test]
fn shift_click_reaches_only_the_workbench_tab_row() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["tabs", "body"], Modes { mouse: true, sgr_mouse: true, ..Modes::default() });
    let id = rig.view.panes.focus;
    rig.view.modifiers = Modifiers { shift: true, ..Modifiers::default() };
    let top = (100.0, 5.0);
    assert!(!rig.view.report(id, mouse::Button::Left, mouse::Event::Press, top));
    rig.window(Notice::Sessions(vec![proto::SessionInfo { program: Some("subline-code".into()), ..info("s") }]));
    assert!(!rig.view.report(id, mouse::Button::Left, mouse::Event::Press, (100.0, 28.0)));
    assert!(!rig.view.report(id, mouse::Button::Right, mouse::Event::Press, top));
    assert!(rig.view.report(id, mouse::Button::Left, mouse::Event::Press, top));
    assert!(rig.view.report(id, mouse::Button::Left, mouse::Event::Release, top));
    let inputs = rig.inputs();
    assert_eq!(inputs.len(), 2);
    assert!(inputs.iter().all(|bytes| bytes.starts_with(b"\x1b[<4;")));
}

#[test]
fn a_workbench_behind_a_launcher_keeps_shift_wheel_and_trackpad_input() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["tabs", "body"], Modes { mouse: true, sgr_mouse: true, ..Modes::default() });
    let name = "slc-view-reading";
    rig.view.panes.all.get_mut(&rig.view.panes.focus).unwrap().name = name.into();
    rig.window(Notice::Sessions(vec![proto::SessionInfo { program: Some("env".into()), ..info(name) }]));
    let at = (100.0, 28.0);
    rig.hold(Modifiers { shift: true, ..Modifiers::default() });
    rig.pointer(at, Pointer::Axis { horizontal: 0.0, vertical: 0.0, discrete: 1 });
    let reports = rig.inputs();
    assert_eq!(reports.len(), 3);
    assert!(reports.iter().all(|b| b.starts_with(b"\x1b[<69;")));
    rig.hold(Modifiers::default());
    rig.view.pan_begin(at);
    rig.view.pan_by((60.0, -1.0), 10);
    rig.view.pan_end(20);
    assert!(rig.inputs()[0].starts_with(b"\x1b[<68;"));
}
