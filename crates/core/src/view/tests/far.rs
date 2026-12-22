//! What a window on another machine does with that machine's files and ports.

use subline_terminal_proto::remote::{
    files::{Folders, Found, Miss},
    ports::{Forward, Listening, Ports},
};

use super::*;
use crate::view::{
    conn::{FarAsk, FarCame},
    context::Line,
};

/// A window on machine `box`, its session `s` in `/r` showing `text`; what it asks of the
/// machine comes to `comes`.
fn on_box(text: &[&str], comes: impl IntoIterator<Item = FarCame>) -> Rig {
    let mut rig = Rig::on_machine("box", Start::New(None));
    rig.attached(text, Modes::default());
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, cwd: Some("/r".into()), ..info("s") }]));
    rig.drain();
    rig.far.borrow_mut().comes.extend(comes);
    rig
}

fn set(rig: &mut Rig, change: impl FnOnce(&mut config::Config)) {
    change(&mut rig.view.shared.config);
}

/// Ctrl+click on cell `col` of the last row.
fn open_at(rig: &mut Rig, col: usize) {
    let id = rig.view.panes.focus;
    let link = links::at(rig.view.pane().screen.as_ref().unwrap(), (0, col), &rig.view.ground(id), &|_| panic!("no path of this machine is looked at"));
    rig.view.open_link(&link.expect("a link"));
}

fn asked(rig: &Rig) -> Vec<FarAsk> {
    std::mem::take(&mut rig.far.borrow_mut().asked)
}

fn file(path: &str, copy: Option<&str>) -> FarCame {
    FarCame::Found(Ok(Found::File { at: 0, path: path.into(), copy: copy.map(Into::into) }))
}

/// A file fetched, holding `text`: the folder it goes with, and its path.
fn fetched(name: &str, text: &str) -> (subline_terminal_testkit::Scratch, String) {
    let dir = subline_terminal_testkit::Scratch::new("fetched");
    let copy = dir.join(name);
    std::fs::write(&copy, text).unwrap();
    let copy = copy.to_str().unwrap().to_owned();
    (dir, copy)
}

/// The next work's end heard, its effects left for `then` to look at.
fn work_ends_and(rig: &mut Rig, then: impl FnOnce(&mut Rig)) {
    work_ends(rig);
    then(rig);
}

/// What the window opens or runs, in order.
fn opened(rig: &mut Rig) -> Vec<String> {
    let said = |e| match e {
        Effect::Open(what) => Some(what),
        Effect::Run { setting, words } => Some(format!("{setting}: {}", words.join(" "))),
        _ => None,
    };
    rig.view.effects().into_iter().filter_map(said).collect()
}

fn line(rig: &Rig) -> String {
    rig.view.probe_state().context.map(|c| c.0).unwrap_or_default()
}

fn listening(port: u16, session: &str) -> Listening {
    Listening { port, session: session.into(), picked: port >= 32768 }
}

fn ports(rig: &mut Rig, listening: &[Listening], forwards: &[(u16, u16)]) {
    let forwards = forwards.iter().map(|&(port, local)| Forward { port, local, up: true }).collect();
    rig.far.borrow_mut().ports = Some(Ports { told: true, listening: listening.to_vec(), forwards });
    rig.view.tick();
}

#[test]
fn a_path_of_the_other_machine_is_fetched_from_there_and_opened_here() {
    let mut rig = on_box(&["src/a.rs:3 bad"], [file("/r/src/a.rs", Some("/tmp/x/a.rs"))]);
    open_at(&mut rig, 5);
    assert!(line(&rig).contains("src/a.rs") && line(&rig).contains("0%"), "{}", line(&rig));
    let [FarAsk::Find { cwd, tries, limit }] = &asked(&rig)[..] else { panic!("one question") };
    assert_eq!((cwd.as_deref(), tries[0].as_str(), *limit), (Some("/r"), "src/a.rs", Some(20 << 20)));
    assert_eq!(opened(&mut rig), [""; 0]);
}

#[test]
fn a_file_fetched_is_opened_as_the_settings_say() {
    let mut rig = on_box(&["src/a.rs:3 bad"], [file("/r/src/a.rs", Some("/tmp/x/a.rs"))]);
    set(&mut rig, |c| c.open_file = "edit {}:{line}".into());
    open_at(&mut rig, 5);
    work_ends_and(&mut rig, |rig| assert_eq!(opened(rig), ["open.file: edit /tmp/x/a.rs:3"]));
    let (_dir, copy) = fetched("a.rs", "fn a() {}");
    let mut rig = on_box(&["src/a.rs:3 bad"], [file("/r/src/a.rs", Some(&copy))]);
    open_at(&mut rig, 5);
    work_ends_and(&mut rig, |rig| assert_eq!(opened(rig), [copy], "the desktop's"));
}

#[test]
fn a_file_that_may_run_is_asked_about_before_it_is_fetched() {
    let mut rig = on_box(&["get app.desktop now"], [file("/r/app.desktop", Some("/tmp/x/app.desktop"))]);
    open_at(&mut rig, 6);
    assert_eq!(rig.view.window_line(), Some(Line::FarAsk));
    assert!(asked(&rig).is_empty(), "nothing is fetched yet");
    rig.key(&key('x'));
    assert_eq!((rig.view.window_line(), rig.inputs().len()), (None, 0), "let go, and nothing is typed");
    open_at(&mut rig, 6);
    press_key(&mut rig, Keysym::Return);
    work_ends_and(&mut rig, |rig| assert_eq!(opened(rig), ["/tmp/x/app.desktop"]));
}

#[test]
fn a_file_that_turns_out_to_be_of_another_kind_opens_by_a_press_and_by_no_key() {
    let (_dir, copy) = fetched("a.md", "<html><script>1</script>");
    for typed in [true, false] {
        let mut rig = on_box(&["src/a.md"], [file("/r/src/a.md", Some(&copy))]);
        open_at(&mut rig, 5);
        work_ends_and(&mut rig, |rig| assert!(opened(rig).is_empty()));
        assert_eq!(rig.view.window_line(), Some(Line::FarAsk));
        if typed {
            // The machine chose the moment: this Enter was meant for the session.
            press_key(&mut rig, Keysym::Return);
            assert_eq!((rig.inputs().len(), rig.view.window_line()), (1, None));
            assert!(opened(&mut rig).is_empty());
        } else {
            rig.view.far_answered(true);
            assert_eq!(opened(&mut rig), std::slice::from_ref(&copy));
        }
    }
}

#[test]
fn yes_to_one_file_is_not_yes_to_another() {
    let mut rig = on_box(&["x/app.desktop에"], [FarCame::Found(Ok(Found::File { at: 0, path: "/r/x/app.desktop에".into(), copy: Some("/tmp/x/b".into()) }))]);
    open_at(&mut rig, 3);
    assert!(line(&rig).contains("app.desktop"), "{}", line(&rig));
    press_key(&mut rig, Keysym::Return);
    work_ends_and(&mut rig, |rig| assert!(opened(rig).is_empty()));
    assert_eq!(rig.view.window_line(), Some(Line::FarAsk), "the word with the particle is what was there");
}

#[test]
fn an_offer_is_not_changed_under_the_press_and_servers_without_end_are_offered_no_more() {
    let mut rig = on_box(&["$ "], []);
    ports(&mut rig, &[], &[]);
    ports(&mut rig, &[listening(5001, "s")], &[]);
    ports(&mut rig, &[listening(5001, "s"), listening(5002, "s")], &[]);
    assert!(line(&rig).contains("5001"), "{}", line(&rig));
    let mut offered = 0;
    for port in 5003..5010 {
        ports(&mut rig, &[], &[]);
        assert_eq!(rig.view.window_line(), None, "it listens no more");
        ports(&mut rig, &[listening(port, "s")], &[]);
        offered += u32::from(rig.view.window_line() == Some(Line::Offer));
    }
    assert_eq!(offered, 2, "three with the first");
    rig.view.forward_port(5009, None);
    ports(&mut rig, &[listening(6000, "s")], &[]);
    assert_eq!(rig.view.window_line(), Some(Line::Offer), "the user does open ports");
}

#[test]
fn a_port_whose_forward_is_down_is_not_visited() {
    let mut rig = on_box(&["$ "], []);
    ports(&mut rig, &[], &[(5173, 5174)]);
    rig.view.visit_port(5174);
    assert_eq!(opened(&mut rig), ["http://localhost:5174/"]);
    rig.view.far.ports.forwards[0].up = false;
    rig.view.visit_port(5174);
    assert!(opened(&mut rig).is_empty(), "another program may have the number now");
}

#[test]
fn an_editors_remote_mode_opens_the_file_there_and_no_copy_is_made() {
    let mut rig = on_box(&["x src/a.rs:3:7"], [file("/r/src/a.rs", None)]);
    set(&mut rig, |c| c.open_remote_file = "code --remote ssh-remote+{host} --goto {}:{line}:{col}".into());
    open_at(&mut rig, 5);
    assert!(matches!(&asked(&rig)[..], [FarAsk::Find { limit: None, .. }]));
    work_ends_and(&mut rig, |rig| assert_eq!(opened(rig), ["open.remote_file: code --remote ssh-remote+box --goto /r/src/a.rs:3:7"]));
}

#[test]
fn a_file_not_there_or_too_large_is_said_and_esc_stops_one_on_its_way() {
    for (miss, word) in [(Miss::Missing, "src/a.rs"), (Miss::Large("/r/src/a.rs".into()), "20 MB")] {
        let mut rig = on_box(&["src/a.rs"], [FarCame::Found(Err(miss))]);
        open_at(&mut rig, 5);
        work_ends_and(&mut rig, |rig| assert!(opened(rig).is_empty()));
        assert!(line(&rig).contains(word), "{}", line(&rig));
    }
    let mut rig = on_box(&["src/a.rs"], [file("/r/src/a.rs", Some("/tmp/x/a.rs"))]);
    open_at(&mut rig, 5);
    press_key(&mut rig, Keysym::Escape);
    assert!(rig.view.window_line().is_none() && rig.inputs().is_empty(), "Esc is not typed");
    work_ends_and(&mut rig, |rig| assert!(opened(rig).is_empty()));
}

#[test]
fn the_sessions_folder_is_opened_in_the_editor_of_the_settings() {
    let mut rig = on_box(&["$ "], [FarCame::Top(Ok("/r/top".into()))]);
    rig.view.open_in_editor();
    assert!(rig.view.page.is_some() && asked(&rig).is_empty(), "with none, its setting");
    rig.view.page = None;
    set(&mut rig, |c| c.open_remote_folder = "code --remote ssh-remote+{host}".into());
    rig.view.open_in_editor();
    assert_eq!(asked(&rig), [FarAsk::Top { cwd: Some("/r".into()) }]);
    work_ends_and(&mut rig, |rig| assert_eq!(opened(rig), ["open.remote_folder: code --remote ssh-remote+box /r/top"]));
}

#[test]
fn a_folder_is_chosen_there_and_a_session_started_in_it() {
    let listed =
        |path: &str, names: &[&str]| FarCame::Folders(Ok(Folders { path: path.into(), names: names.iter().map(|n| n.to_string()).collect(), more: false }));
    let mut rig = on_box(&["$ "], [listed("/r", &["app", "docs"]), listed("/r/app", &[])]);
    rig.view.open_folders();
    assert_eq!(asked(&rig), [FarAsk::Folders("/r/".into())]);
    work_ends(&mut rig);
    rig.key(&key('a'));
    press_key(&mut rig, Keysym::Return);
    assert_eq!(asked(&rig), [FarAsk::Folders("/r/app/".into())]);
    work_ends(&mut rig);
    rig.drain();
    press_key(&mut rig, Keysym::Return);
    let cwds: Vec<_> = rig.requests().into_iter().filter_map(|r| if let Request::New { cwd, .. } = r { cwd } else { None }).collect();
    assert_eq!(cwds, [std::path::PathBuf::from("/r/app")]);
    assert!(rig.view.palette.is_none());
}

#[test]
fn a_port_a_session_shown_starts_to_listen_on_is_offered_and_opened_only_when_chosen() {
    let mut rig = on_box(&["$ "], [FarCame::Forwarded(Ok(5174))]);
    ports(&mut rig, &[listening(3000, "s")], &[]);
    assert_eq!(rig.view.window_line(), None, "one that was there before the window looked");
    ports(&mut rig, &[listening(3000, "s"), listening(8000, "other"), listening(40000, "s")], &[]);
    assert_eq!(rig.view.window_line(), None, "a session not shown, and a number the system picked");
    ports(&mut rig, &[listening(3000, "s"), listening(5173, "s")], &[]);
    assert_eq!(rig.view.window_line(), Some(Line::Offer));
    assert!(line(&rig).contains("5173") && line(&rig).contains("box"), "{}", line(&rig));
    press_key(&mut rig, Keysym::Return);
    assert_eq!((rig.inputs().len(), asked(&rig).len()), (1, 0), "the keys are the session's");
    rig.view.take_offer();
    assert_eq!(asked(&rig), [FarAsk::Forward { port: 5173, local: 5173 }]);
    work_ends_and(&mut rig, |rig| assert!(opened(rig).is_empty()));
    assert!(line(&rig).contains("localhost:5174"), "{}", line(&rig));
    let mut rig = on_box(&["$ "], []);
    set(&mut rig, |c| c.offer_ports = false);
    ports(&mut rig, &[], &[]);
    ports(&mut rig, &[listening(5173, "s")], &[]);
    assert_eq!(rig.view.window_line(), None, "turned off");
}

#[test]
fn a_link_to_a_server_there_opens_at_the_port_here_once_it_is_forwarded() {
    let mut rig = on_box(&["http://localhost:5/x"], [FarCame::Forwarded(Ok(5174))]);
    open_at(&mut rig, 3);
    assert_eq!(asked(&rig), [FarAsk::Forward { port: 5, local: 5 }]);
    work_ends_and(&mut rig, |rig| assert_eq!(opened(rig), ["http://localhost:5174/x"]));
    ports(&mut rig, &[], &[(5, 5174)]);
    open_at(&mut rig, 3);
    assert_eq!((opened(&mut rig), asked(&rig)), (vec!["http://localhost:5174/x".to_owned()], Vec::new()));
}

#[test]
fn a_link_whose_words_say_something_else_is_asked_about_before_a_port_is_opened() {
    let mut rig = on_box(&["click"], [FarCame::Forwarded(Ok(5173))]);
    let mut marked = screen(&["click"], Modes::default());
    marked.links = vec!["http://localhost:5173/".into()];
    marked.cells[..5].iter_mut().for_each(|c| c.link = Some(0));
    rig.notice(Notice::Screen(marked));
    open_at(&mut rig, 2);
    assert_eq!((rig.view.window_line(), asked(&rig).len()), (Some(Line::FarAsk), 0));
    assert!(line(&rig).contains("http://localhost:5173/"), "{}", line(&rig));
    press_key(&mut rig, Keysym::Return);
    assert_eq!(asked(&rig), [FarAsk::Forward { port: 5173, local: 5173 }]);
}

#[test]
fn the_ports_open_here_are_listed_stopped_and_opened_again_after_the_connection_was_lost() {
    let mut rig = on_box(&["$ "], [FarCame::Forwarded(Ok(5174)), FarCame::Forwarded(Ok(5174)), FarCame::Stopped(Ok(()))]);
    rig.view.forward_port(5173, None);
    work_ends(&mut rig);
    ports(&mut rig, &[listening(5173, "s")], &[(5173, 5174)]);
    rig.view.open_remote();
    let entries: Vec<_> = rig.view.palette.as_ref().unwrap().found().into_iter().map(|(i, _)| i.entry).collect();
    use crate::command_palette::Entry;
    assert_eq!(entries[2..5], [Entry::OpenPort(5174), Entry::Unforward(5173), Entry::Editor]);
    rig.view.palette = None;
    asked(&rig);
    rig.view.lose();
    rig.view.tick();
    // The relay ended with its connections, and what it had is gone.
    rig.far.borrow_mut().ports = Some(Ports::default());
    rig.view.tick();
    rig.view.effects();
    rig.view.link.lost = None;
    rig.view.tick();
    assert!(asked(&rig).contains(&FarAsk::Forward { port: 5173, local: 5174 }), "the same port here, when it is free");
    work_ends(&mut rig);
    rig.view.stop_port(5173);
    assert_eq!(asked(&rig), [FarAsk::Stop(5173)]);
}

#[test]
fn a_plain_click_on_what_looks_like_a_path_there_asks_for_nothing() {
    let mut rig = on_box(&["and/or http://x.org"], []);
    set(&mut rig, |c| c.link_click = config::LinkClick::Plain);
    let id = rig.view.panes.focus;
    let grid = rig.view.pane_cell_grid_in(&rig.view.arrangement(), id);
    let scale = rig.view.shared.scale;
    let along = |origin: f64, cell: f64, n: f64| (origin + cell * n) / scale;
    let at = |col: f64| (along(grid.origin.0 as f64, grid.cell.0 as f64, col + 0.5), along(grid.origin.1 as f64, grid.cell.1 as f64, 0.5));
    for col in [2.0, 10.0] {
        left_press(&mut rig, at(col));
        left_release(&mut rig, at(col));
    }
    assert!(asked(&rig).is_empty());
    assert_eq!(opened(&mut rig), ["http://x.org"]);
}
