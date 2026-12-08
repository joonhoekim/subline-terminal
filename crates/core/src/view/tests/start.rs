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
