//! How a window starts: the first size, the session it opens on, the layouts taken back.

use super::*;

#[test]
fn the_first_size_starts_the_session_and_later_ones_resize_it() {
    let mut rig = Rig::new(Start::New(Some("a".into())));
    let listened: Vec<ConnId> = rig.view.effects().into_iter().filter_map(|e| if let Effect::Listen(id, _) = e { Some(id) } else { None }).collect();
    assert_eq!(listened, [rig.view.conns.window.id(), rig.view.pane().conn.id()], "the window reads both connections");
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
    rig.view.panes.tree.panes().iter().map(|p| rig.view.panes.all[p].name.clone()).collect()
}

#[test]
fn a_window_opened_as_recent_takes_back_the_layout_kept_last() {
    let mut rig = panes_rig(false);
    rig.notice(Notice::Attached { name: "a".into() });
    split_by_key(&mut rig, "b");
    split_by_key(&mut rig, "c");
    rig.view.rearrange(|tree, _, room, master| tree.set_mode(panes::Mode::Bsp, room, master));
    let focus = rig.view.panes.tree.panes().iter().position(|p| *p == rig.view.panes.focus);
    let args = rig.view.reopen_args();
    rig.requests();
    rig.view.close();
    let batch = kept(&rig.requests_on(0));

    let mut back = recent(["a", "b", "c"].map(info).to_vec(), batch);
    assert_eq!(names_of(&back), ["a", "b", "c"]);
    assert_eq!(back.view.panes.tree.mode(), panes::Mode::Bsp);
    assert_eq!(back.view.panes.tree.panes().iter().position(|p| *p == back.view.panes.focus), focus);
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

#[test]
fn a_window_of_one_pane_is_opened_again_by_its_sessions_name() {
    let mut rig = panes_rig(false);
    assert_eq!(rig.view.reopen_args(), ["attach", "s"]);
    rig.notice(Notice::Attached { name: "--odd".into() });
    assert_eq!(rig.view.reopen_args(), ["restore", "master-stack", "pane", "--odd"]);
}

/// A layout of sessions side by side, the first with the keys.
fn row_of(names: &[&str]) -> proto::Layout {
    use proto::layout::{Dir, Node};
    let share = 1000 / names.len() as u16;
    let children = names.iter().map(|n| (share, Node::Pane((*n).to_owned()))).collect();
    proto::Layout { mode: panes::Mode::MasterStack, root: Node::Split { dir: Dir::Row, children }, focus: 0, zoom: false }
}

/// Sessions by these names as the daemon lists them, each with an id of its own.
fn listed(names: &[&str]) -> Vec<proto::SessionInfo> {
    names.iter().zip(0..).map(|(name, id)| proto::SessionInfo { id, ..info(name) }).collect()
}

/// A window that has not been given a size or a scale yet.
fn not_sized(start: Start) -> Rig {
    let (daemon, takes) = (Rc::new(RefCell::new(Vec::new())), Rc::new(Cell::new(None)));
    let view = View::new(start, alone(), Box::new(Pairs { daemon: daemon.clone(), takes: takes.clone() }), Abilities::default(), (800, 400)).unwrap();
    Rig { view, daemon, takes, held: Modifiers::default() }
}

/// Whether any of `requests` asks for a session to show or for the layouts kept.
fn asks_for_a_session(requests: &[Request]) -> bool {
    requests.iter().any(|r| matches!(r, Request::New { .. } | Request::Attach { .. } | Request::Run { .. } | Request::TakeLayouts))
}

fn windows_opened(rig: &mut Rig) -> usize {
    rig.view.effects().iter().filter(|e| matches!(e, Effect::NewWindow { .. })).count()
}

/// The daemon went and another answers: where the window's new connection is among those opened,
/// its first pane's right after.
fn daemon_back(rig: &mut Rig) -> usize {
    rig.requests();
    let at = rig.daemon.borrow().len();
    rig.view.conn_ended(rig.view.conns.window.id());
    at
}

#[test]
fn a_session_named_is_asked_for_at_the_first_size_whatever_the_daemon_has() {
    let named = [Start::New(Some("n".into())), Start::Attach("a".into()), Start::Run { name: Some("r".into()), command: vec!["top".into()] }];
    for start in named {
        let said = format!("{start:?}");
        let mut rig = not_sized(start);
        assert!(rig.requests().is_empty(), "{said}: nothing before the first size");
        rig.view.set_size((800, 400));
        assert_eq!(rig.requests_on(0), [Request::Subscribe], "{said}");
        let first = rig.requests_on(1);
        let asked = match first.first() {
            Some(Request::New { name, .. }) => format!("New({name:?})"),
            Some(Request::Attach { name, .. }) => format!("Attach({name:?})"),
            Some(Request::Run { name, command, .. }) => format!("Run {{ name: {name:?}, command: {command:?} }}"),
            other => panic!("{said}: {other:?}"),
        };
        assert_eq!(asked, said, "on the pane's connection, first");
        // The sessions there are and a layout kept are not this window's to take.
        rig.window(Notice::Sessions(vec![info("free"), info("other")]));
        rig.window(Notice::Layouts(vec![row_of(&["free", "other"])]));
        assert!(!asks_for_a_session(&rig.requests()), "{said}");
        assert_eq!((rig.view.panes.all.len(), windows_opened(&mut rig)), (1, 0), "{said}");
    }
}

#[test]
fn a_window_that_picks_takes_no_layout_and_with_no_session_at_all_starts_one() {
    let mut rig = Rig::new(Start::Pick);
    rig.view.set_size((800, 400));
    rig.requests();
    rig.window(Notice::Layouts(vec![row_of(&["a", "b"])]));
    assert!(rig.requests().is_empty(), "a layout it did not ask for, before the sessions");
    rig.window(Notice::Sessions(Vec::new()));
    let asked = rig.requests_on(1);
    assert!(matches!(asked.first(), Some(Request::New { name: None, .. })), "{asked:?}");

    let mut rig = Rig::new(Start::Pick);
    rig.view.set_size((800, 400));
    rig.window(Notice::Sessions(vec![proto::SessionInfo { used_ms: 2, ..info("a") }, info("b")]));
    assert_eq!(attach_asked(&rig.requests()).as_deref(), Some("a"));
    rig.window(Notice::Layouts(vec![row_of(&["a", "b"])]));
    assert!(!asks_for_a_session(&rig.requests()), "nor after them");
    assert_eq!((rig.view.panes.all.len(), windows_opened(&mut rig)), (1, 0));
}

#[test]
fn a_window_opened_as_recent_with_nothing_kept_and_no_session_starts_one_and_takes_layouts_once() {
    let mut rig = recent(Vec::new(), Vec::new());
    let asked = rig.requests_on(1);
    assert!(matches!(asked.first(), Some(Request::New { name: None, .. })), "{asked:?}");
    rig.requests();
    rig.window(Notice::Sessions(listed(&["a", "b"])));
    rig.window(Notice::Layouts(vec![row_of(&["a", "b"])]));
    assert!(!asks_for_a_session(&rig.requests()), "the layouts were answered once");
    assert_eq!((rig.view.panes.all.len(), windows_opened(&mut rig)), (1, 0));

    let mut back = recent(vec![info("a"), info("b")], vec![row_of(&["a", "b"])]);
    assert_eq!(names_of(&back), ["a", "b"]);
    back.requests();
    back.window(Notice::Layouts(vec![row_of(&["b", "a"])]));
    back.window(Notice::Sessions(listed(&["a", "b", "c"])));
    assert!(!asks_for_a_session(&back.requests()), "nor is another layout taken, or a session picked");
    assert_eq!((names_of(&back), windows_opened(&mut back)), (vec!["a".to_owned(), "b".to_owned()], 0));
}

#[test]
fn a_window_restored_with_no_session_left_at_all_starts_one_and_restores_once() {
    let mut rig = Rig::new(Start::Restore(row_of(&["a", "b"])));
    rig.view.set_size((800, 400));
    assert_eq!(rig.requests_on(0), [Request::Subscribe]);
    assert!(!asks_for_a_session(&rig.requests()), "nothing of the panes before the sessions are known");
    rig.window(Notice::Layouts(vec![row_of(&["a", "b"])]));
    assert!(rig.requests().is_empty(), "a layout it did not ask for");
    rig.window(Notice::Sessions(Vec::new()));
    let asked = rig.requests_on(1);
    assert!(matches!(asked.first(), Some(Request::New { name: None, .. })), "{asked:?}");
    rig.requests();
    rig.window(Notice::Sessions(listed(&["a", "b"])));
    assert!(!asks_for_a_session(&rig.requests()), "only with the first sessions");
    assert_eq!(rig.view.panes.all.len(), 1);
}

#[test]
fn a_daemon_lost_while_the_window_waits_to_start_is_asked_again_for_what_it_had_not_answered() {
    let mut pick = Rig::new(Start::Pick);
    pick.view.set_size((800, 400));
    let at = daemon_back(&mut pick);
    assert_eq!(pick.requests_on(at), [Request::Subscribe]);
    assert!(pick.requests_on(at + 1).is_empty(), "no session to show again yet");
    pick.window(Notice::Sessions(vec![info("a")]));
    assert_eq!(attach_asked(&pick.requests_on(at + 1)).as_deref(), Some("a"), "picked on the new connection");

    let mut recent = Rig::new(Start::Recent);
    recent.view.set_size((800, 400));
    let at = daemon_back(&mut recent);
    assert_eq!(recent.requests_on(at), [Request::Subscribe, Request::TakeLayouts], "its answer went with the daemon");
    recent.window(Notice::Sessions(listed(&["a", "b"])));
    recent.window(Notice::Layouts(vec![row_of(&["a", "b"])]));
    assert_eq!(names_of(&recent), ["a", "b"]);
    let at = daemon_back(&mut recent);
    assert_eq!(recent.requests_on(at), [Request::Subscribe], "answered, the layouts are not asked for again");
    let again: Vec<String> = (1..3).filter_map(|i| attach_asked(&recent.requests_on(at + i))).collect();
    assert_eq!(again.len(), 2, "each pane's session again: {again:?}");

    let mut restore = Rig::new(Start::Restore(row_of(&["a", "b"])));
    restore.view.set_size((800, 400));
    let at = daemon_back(&mut restore);
    assert_eq!(restore.requests_on(at), [Request::Subscribe]);
    restore.window(Notice::Sessions(listed(&["a", "b"])));
    assert_eq!(names_of(&restore), ["a", "b"], "restored with the sessions the new daemon tells");
}

#[test]
fn a_daemon_lost_before_the_first_size_does_not_keep_the_window_from_starting() {
    let mut rig = not_sized(Start::Attach("a".into()));
    let at = daemon_back(&mut rig);
    assert!(rig.requests_on(at + 1).is_empty(), "nothing asked before the first size");
    rig.view.set_size((800, 400));
    assert!(rig.requests_on(at).contains(&Request::Subscribe));
    assert_eq!(attach_asked(&rig.requests_on(at + 1)).as_deref(), Some("a"));

    let mut rig = not_sized(Start::Recent);
    let at = daemon_back(&mut rig);
    rig.view.set_size((800, 400));
    let asked = rig.requests_on(at);
    assert_eq!(asked.iter().filter(|r| **r == Request::TakeLayouts).count(), 1, "{asked:?}");
}

// TODO(미결): the request went with the daemon and the session's name never came, so the pane
// shows nothing until a session is chosen from the list.
#[test]
fn a_daemon_lost_before_a_named_session_attached_is_not_asked_for_it_again() {
    let mut rig = Rig::new(Start::Attach("a".into()));
    rig.view.set_size((800, 400));
    let at = daemon_back(&mut rig);
    assert_eq!(rig.requests_on(at), [Request::Subscribe]);
    assert!(rig.requests_on(at + 1).is_empty());
}

#[test]
fn a_window_opened_with_no_word_of_what_to_show_starts_as_the_settings_say() {
    let mut rig = Rig::new(Start::Chosen);
    rig.view.set_size((800, 400));
    assert_eq!(rig.requests_on(0), [Request::Subscribe, Request::TakeLayouts], "recent, the settings' own");
    assert!(!asks_for_a_session(&rig.requests_on(1)));

    let mut rig = Rig::with(Start::Chosen, config::Config { start: crate::start::StartOn::New, ..alone() });
    rig.view.set_size((800, 400));
    assert_eq!(rig.requests_on(0), [Request::Subscribe]);
    let asked = rig.requests_on(1);
    assert!(matches!(asked.first(), Some(Request::New { name: None, .. })), "{asked:?}");
}
