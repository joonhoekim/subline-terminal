//! The panes' layout handed on and kept as windows close.

use super::*;

#[test]
fn three_panes_handed_on_come_back_as_they_were() {
    let mut rig = panes_rig(false);
    rig.notice(Notice::Attached { name: "a".into() });
    split_by_key(&mut rig, "b");
    split_by_key(&mut rig, "--c");
    let focus = rig.view.panes.tree.panes().iter().position(|p| *p == rig.view.panes.focus).unwrap();
    let args = rig.view.reopen_args();
    assert_eq!(args[0], "restore");
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let Some(start @ Start::Restore(..)) = Start::from_words(&words) else { panic!("{args:?}") };
    let mut back = Rig::new(start);
    back.view.set_size((800, 400));
    assert_eq!(attach_asked(&back.requests()), None, "not before the list comes");
    back.window(Notice::Sessions(["a", "b", "--c"].iter().enumerate().map(|(i, n)| proto::SessionInfo { id: SessionId(i as u64), ..info(n) }).collect()));
    let names: Vec<String> = back.view.panes.tree.panes().iter().map(|p| back.view.panes.all[p].name.clone()).collect();
    assert_eq!(names, ["a", "b", "--c"]);
    assert_eq!(back.view.panes.tree.panes().iter().position(|p| *p == back.view.panes.focus), Some(focus));
    assert_eq!(back.view.panes.tree.mode(), panes::Mode::MasterStack);
    let attached: Vec<String> = (1..4).filter_map(|i| attach_asked(&back.requests_on(i))).collect();
    assert_eq!(attached, ["a", "b", "--c"], "each on its own connection");
    assert_eq!(back.view.reopen_args(), args);
    // Of those gone, the panes left out; none left: the session used last, as `last`.
    let mut gone = Rig::new(start_of(&words));
    gone.view.set_size((800, 400));
    gone.window(Notice::Sessions(vec![proto::SessionInfo { id: SessionId(1), ..info("b") }, proto::SessionInfo { id: SessionId(5), ..info("x") }]));
    assert_eq!(gone.view.panes.all.len(), 1);
    assert_eq!(attach_asked(&gone.requests()).as_deref(), Some("b"));
    let mut none = Rig::new(start_of(&words));
    none.view.set_size((800, 400));
    none.window(Notice::Sessions(vec![proto::SessionInfo { id: SessionId(5), ..info("x") }]));
    assert_eq!(attach_asked(&none.requests()).as_deref(), Some("x"));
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
    assert_eq!(batch.iter().map(proto::SavedLayout::names).collect::<Vec<_>>(), [vec!["c"], vec!["a", "b"]], "not the one already closed");
    assert!(kept(&split.requests()).is_empty() && kept(&closing.requests()).is_empty(), "one batch, on the first window's connection");
    let closes = |rig: &mut Rig| rig.view.effects().iter().filter(|e| matches!(e, Effect::Close)).count();
    assert_eq!((closes(&mut one), closes(&mut closing), closes(&mut split)), (1, 0, 1), "each told to close once");
}

fn start_of(words: &[&str]) -> Start {
    Start::from_words(words).unwrap()
}
