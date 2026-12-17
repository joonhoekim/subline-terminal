//! The views a window keeps, one for each tree: going to a session, leaving and coming back to a
//! view, and the views left following the list.

use super::*;

/// Session `s` (id 1) beside the list, `b` (2) and `c` (3) under it, and `x` (4) alone; with
/// `attached` for `b`.
fn tree(b_attached: u32) -> Rig {
    let mut rig = Rig::sided(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.window(Notice::Sessions(tree_list("b", b_attached, &[])));
    rig.drain();
    rig
}

/// The place of the connection the focused pane has, in the order opened.
fn focused_conn(rig: &Rig) -> usize {
    rig.daemon.borrow().len() - 1
}

fn names(rig: &Rig) -> Vec<Vec<String>> {
    rig.view.views.iter().map(|v| v.layout.names().into_iter().map(str::to_owned).collect()).collect()
}

#[test]
fn a_session_of_the_tree_opens_beside_and_one_of_another_tree_switches_the_view_and_back() {
    let mut rig = tree(0);
    let first = rig.view.panes.focus;
    rig.view.choose(picker::Choice::Attach("b".into()));
    let b = rig.view.panes.focus;
    assert_ne!(b, first, "a new pane, which takes the keys");
    let b_conn = focused_conn(&rig);
    assert_eq!(attach_asked(&rig.requests_on(b_conn)).as_deref(), Some("b"));
    rig.notice(Notice::Attached { name: "b".into() });
    assert!(rig.view.views.is_empty(), "the view stays");

    rig.view.choose(picker::Choice::Attach("s".into()));
    assert_eq!((rig.view.panes.focus, rig.view.panes.all.len()), (first, 2), "to the pane that shows it");
    assert_eq!(attach_asked(&rig.requests()), None, "no session switched");
    rig.view.perform(bindings::Action::LastSession);
    assert_eq!(rig.view.panes.focus, b, "the session before, remembered by the window");
    rig.view.choose(picker::Choice::Attach("s".into()));

    rig.view.choose(picker::Choice::Attach("x".into()));
    assert_eq!(rig.view.panes.all.len(), 1, "a view of x alone");
    assert!(rig.requests_on(b_conn).contains(&Request::Detach), "b's pane detached");
    assert!(closed(&rig, b_conn));
    assert_eq!(attach_asked(&rig.requests_on(1)).as_deref(), Some("x"), "on the focused pane's connection");
    rig.notice(Notice::Attached { name: "x".into() });
    assert_eq!(names(&rig), [["s", "b"]], "the view left kept as its layout");

    rig.view.choose(picker::Choice::Attach("c".into()));
    assert_eq!(names(&rig), [["x"]], "back to s's tree: x's view left");
    assert_eq!(rig.view.panes.all.len(), 3, "s and b again, c beside them");
    assert_eq!(attach_asked(&rig.requests_on(1)).as_deref(), Some("s"), "the focused pane takes the first");
    let c = rig.view.panes.focus;
    assert_eq!(rig.view.panes.all[&c].name, "c");
    let asked: Vec<Option<String>> = (b_conn + 1..=focused_conn(&rig)).map(|i| attach_asked(&rig.requests_on(i))).collect();
    assert_eq!(asked, [Some("b".into()), Some("c".into())]);
}

#[test]
fn a_session_of_the_tree_that_another_window_shows_is_asked_of_that_window() {
    let mut rig = tree(1);
    rig.view.choose(picker::Choice::Attach("b".into()));
    let effects = rig.view.effects();
    assert!(effects.iter().any(|e| matches!(e, Effect::Raise(n) if n == "b")), "{effects:?}");
    assert_eq!(rig.view.panes.all.len(), 1, "no pane opened here");
    assert!(rig.requests().is_empty());

    assert!(rig.view.reveal("s"), "this window shows s");
    assert!(!rig.view.reveal("b"));
    rig.view.open_in_this_window("b".into());
    assert_eq!(attach_asked(&rig.requests_on(focused_conn(&rig))).as_deref(), Some("b"));
    assert_eq!(rig.view.pane().name, "b");
}

#[test]
fn a_new_session_is_a_new_view_and_show_here_keeps_the_view() {
    let mut rig = tree(0);
    rig.view.choose(picker::Choice::Attach("b".into()));
    let b_conn = focused_conn(&rig);
    rig.notice(Notice::Attached { name: "b".into() });
    rig.requests();
    rig.view.menu_do(Some(context_menu::Item::ShowHere("x".into())));
    assert_eq!(attach_asked(&rig.requests_on(b_conn)).as_deref(), Some("x"), "in the focused pane");
    assert_eq!(rig.view.panes.all.len(), 2);
    assert!(rig.view.views.is_empty());
    rig.notice(Notice::Attached { name: "x".into() });

    rig.hold(ctrl_shift());
    rig.key(&key('T'));
    rig.hold(Modifiers::default());
    assert_eq!(rig.view.panes.all.len(), 1);
    assert_eq!(names(&rig), [["s", "x"]]);
    assert!(rig.requests().iter().any(|r| matches!(r, Request::New { name: None, .. })));
}

#[test]
fn the_views_left_follow_a_rename_and_lose_the_sessions_taken_off() {
    let mut rig = tree(0);
    rig.view.choose(picker::Choice::Attach("b".into()));
    rig.notice(Notice::Attached { name: "b".into() });
    rig.view.choose(picker::Choice::Attach("x".into()));
    rig.notice(Notice::Attached { name: "x".into() });
    assert_eq!(names(&rig), [["s", "b"]]);
    rig.window(Notice::Sessions(tree_list("b2", 0, &[])));
    assert_eq!(names(&rig), [["s", "b2"]], "renamed");
    let mut list = tree_list("b2", 0, &[]);
    list.retain(|s| s.name != "b2");
    rig.window(Notice::Sessions(list.clone()));
    assert_eq!(names(&rig), [["s"]], "taken off");
    list.retain(|s| s.name != "s");
    rig.window(Notice::Sessions(list));
    assert!(rig.view.views.is_empty(), "a view with no pane left goes");
}

#[test]
fn a_session_renamed_to_the_name_of_one_taken_off_keeps_its_pane_in_the_views_left() {
    let mut rig = tree(0);
    rig.view.choose(picker::Choice::Attach("b".into()));
    rig.notice(Notice::Attached { name: "b".into() });
    rig.view.choose(picker::Choice::Attach("x".into()));
    rig.notice(Notice::Attached { name: "x".into() });
    assert_eq!(names(&rig), [["s", "b"]]);
    // `b` is before `c` in the list it was: `c` goes and `b` takes its name in one list.
    let mut list = tree_list("c", 0, &[]);
    list.retain(|s| s.id != SessionId(3));
    rig.window(Notice::Sessions(list));
    assert_eq!(names(&rig), [["s", "c"]], "renamed, not taken off with the one gone");
}

#[test]
fn a_hot_restart_hands_on_the_views_left() {
    let mut rig = tree(0);
    rig.view.choose(picker::Choice::Attach("b".into()));
    rig.notice(Notice::Attached { name: "b".into() });
    rig.view.choose(picker::Choice::Attach("x".into()));
    rig.notice(Notice::Attached { name: "x".into() });
    let args = rig.view.reopen_args();
    assert_eq!(args.join(" "), "restore auto pane x view auto row 2 556 pane s 444 pane b focus 1");

    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut again = Rig::sided(Start::from_words(&words).unwrap());
    let mut list = tree_list("b", 0, &[]);
    list.retain(|s| s.name != "b");
    again.window(Notice::Sessions(list));
    assert_eq!(attach_asked(&again.requests()).as_deref(), Some("x"));
    assert_eq!(names(&again), [["s"]], "without the session gone");
}

#[test]
fn a_session_split_off_is_put_under_the_panes_group() {
    let mut rig = tree(0);
    rig.view.state_file = config::path().with_file_name("state-views.toml");
    std::fs::write(&rig.view.state_file, "split_hint = true\n").unwrap();
    split_by_key(&mut rig, "t");
    assert!(rig.requests_on(0).contains(&Request::named("t", Act::SetParent(Some(SessionId(1))))), "under s once its name is known");
}
