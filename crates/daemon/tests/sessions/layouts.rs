//! The layouts of closed windows, kept by the daemon for the windows that open next.

use subline_terminal_proto::{self as proto, Act, Request};

use super::helpers::*;

#[test]
fn layouts_kept_are_taken_once_by_one_window_the_newest_first() {
    let daemon = start("layouts");
    let mut a = daemon.client();
    made(&mut a, &["a", "b", "c"]);
    a.send(Request::KeepLayouts(vec![layout(&["a", "b"], 1)]));
    a.send(Request::KeepLayouts(vec![layout(&["c", "a"], 0), layout(&["b", "c"], 0)]));
    // Kept by the time the list comes.
    a.sessions();
    let mut b = daemon.client();
    assert_eq!(take_layouts(&mut b), [layout(&["c", "a"], 0), layout(&["b", "c"], 0)], "the newest batch, as it was kept");
    assert_eq!(take_layouts(&mut a), [layout(&["a", "b"], 1)], "the one before, to another window");
    assert!(take_layouts(&mut b).is_empty(), "each taken once");
}

#[test]
fn kept_layouts_follow_sessions_renamed_and_removed() {
    let daemon = start("layouts-follow");
    let mut a = daemon.client();
    made(&mut a, &["a", "b", "c"]);
    a.send(Request::KeepLayouts(vec![layout(&["a", "b", "c"], 2), layout(&["b", "gone"], 0)]));
    a.send(Request::KeepLayouts(vec![layout(&["c", "b"], 0)]));
    a.send(Request::named("a", Act::Rename { to: "renamed".into(), numbered: false }));
    a.send(Request::named("c", Act::Kill));
    let batch = take_layouts(&mut a);
    assert_eq!(batch.iter().map(proto::SavedLayout::names).collect::<Vec<_>>(), [["b"]], "c's pane gone");
    let batch = take_layouts(&mut a);
    assert_eq!(
        batch.iter().map(proto::SavedLayout::names).collect::<Vec<_>>(),
        [vec!["renamed", "b"], vec!["b"]],
        "renamed; of a session never there, kept without"
    );
    assert_eq!(batch[0].focus, 1, "the focused pane gone: the nearest");
    a.send(Request::KeepLayouts(vec![layout(&["renamed", "b"], 0)]));
    a.send(Request::named("renamed", Act::Kill));
    a.send(Request::named("b", Act::Kill));
    assert!(take_layouts(&mut a).is_empty(), "a batch left without panes goes");
}
