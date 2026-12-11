//! Panes folded to their headers: with the keys, as their sessions are viewed in a new window,
//! by a border, and the window that follows another's sessions.

use super::*;

fn line(words: &str) -> Vec<String> {
    words.split(' ').map(str::to_owned).collect()
}

/// The panes that show their headers alone, in front order.
fn shut(rig: &Rig) -> Vec<PaneId> {
    rig.view.arranged().tiles.into_iter().filter(|(_, t)| t.folded).map(|(id, _)| id).collect()
}

#[test]
fn the_other_panes_fold_and_open_again_and_a_folded_pane_shows_while_it_has_the_keys() {
    let (mut rig, [first, second, third], conns) = three_panes();
    let before = [first, second, third].map(|id| rig.view.grid_of(id));
    rig.view.perform(bindings::Action::FoldPanes);
    assert_eq!((rig.view.panes.focus, shut(&rig)), (first, vec![second, third]), "the keys to the master, which stays");
    assert_eq!(sizes(&mut rig, conns[0]), [rig.view.grid_of(first)], "wider");
    assert!(rig.view.grid_of(first).cols > before[0].cols);
    assert_eq!((sizes(&mut rig, conns[1]), sizes(&mut rig, conns[2])), (vec![], vec![]), "the folded keep their sessions' sizes");
    let mut atlas = scene::Atlas::default();
    rig.view.frame(&mut atlas, &mut Nowhere);
    let a = rig.view.arrangement();
    let headers = rig.view.chrome(&a);
    assert!(["t", "u"].iter().all(|name| headers.iter().any(|l| l.text == *name)), "their names show");
    let folded: Vec<bool> = rig.view.probe_state().panes.iter().map(|p| p.folded).collect();
    assert_eq!(folded, [false, true, true]);

    let on = on_header(&rig, third, 0.3);
    left_press(&mut rig, on);
    left_release(&mut rig, on);
    assert_eq!((rig.view.panes.focus, shut(&rig)), (third, vec![second]), "pressed, it shows");
    assert_eq!(sizes(&mut rig, conns[2]), [rig.view.grid_of(third)], "at the size it has so");
    rig.view.focus_pane(first);
    assert_eq!(shut(&rig), [second, third], "and folds again once another has the keys");

    rig.view.perform(bindings::Action::FoldPanes);
    assert_eq!(shut(&rig), []);
    assert_eq!([first, second, third].map(|id| rig.view.grid_of(id)), before);
    assert_eq!(sizes(&mut rig, conns[2]), [before[2]]);
}

#[test]
fn one_pane_folds_giving_the_keys_to_another_and_one_always_stays_open() {
    let (mut rig, [first, second, third], _) = three_panes();
    assert_eq!(rig.view.panes.focus, third);
    rig.view.perform(bindings::Action::FoldPane);
    assert_eq!((rig.view.panes.focus, shut(&rig)), (second, vec![third]), "the one that had the keys before");
    rig.view.perform(bindings::Action::FoldPane);
    assert_eq!((rig.view.panes.focus, shut(&rig)), (first, vec![second, third]));
    rig.view.perform(bindings::Action::FoldPane);
    assert_eq!((rig.view.panes.focus, shut(&rig)), (first, vec![second, third]), "the last open stays");
    rig.view.focus_pane(second);
    rig.view.perform(bindings::Action::FoldPane);
    rig.view.focus_pane(first);
    assert_eq!(shut(&rig), [third], "done on a folded one, it stays open");
}

#[test]
fn folding_is_handed_on_and_kept_with_a_view_left() {
    let (mut rig, _, _) = three_panes();
    rig.view.perform(bindings::Action::FoldPanes);
    let args = rig.view.reopen_args();
    assert_eq!(args[args.len() - 4..], line("fold 2 t u"));
    let start = Start::from_words(&args.iter().map(String::as_str).collect::<Vec<_>>()).expect("read");
    let mut again = Rig::new(start);
    let of = |name: &str, id, parent: Option<u64>| proto::SessionInfo { id: SessionId(id), parent: parent.map(SessionId), ..info(name) };
    again.window(Notice::Sessions(vec![of("s", 1, None), of("t", 2, Some(1)), of("u", 3, Some(1)), of("other", 4, None)]));
    assert_eq!(shut(&again).len(), 2);
    assert_eq!(again.view.reopen_args(), args);
    let asked = again.requests_on(2);
    assert!(
        asked.iter().any(|r| matches!(r, Request::Attach { name, size } if name == "t" && size.rows > 2)),
        "attached at the size it has with the keys, not a header's: {asked:?}"
    );

    again.view.choose(picker::Choice::Attach("other".into()));
    assert_eq!(again.view.panes.all.len(), 1);
    again.notice(Notice::Attached { name: "other".into() });
    again.view.choose(picker::Choice::Attach("s".into()));
    assert_eq!(shut(&again).len(), 2, "back, folded as they were left");
}

#[test]
fn sessions_viewed_in_a_new_window_fold_here_unless_the_settings_say_not() {
    let (mut rig, [first, second, third], _) = three_panes();
    rig.view.menu_do(Some(context_menu::Item::OpenMarked(vec!["t".into(), "u".into()])));
    assert_eq!(windows_opened(&mut rig).len(), 1);
    assert_eq!((rig.view.panes.focus, shut(&rig)), (first, vec![second, third]));
    rig.view.perform(bindings::Action::FoldPanes);
    rig.view.choose(picker::Choice::Open("t".into()));
    assert_eq!(shut(&rig), [second], "one too");
    rig.view.perform(bindings::Action::FoldPanes);
    rig.view.perform(bindings::Action::FoldPanes);
    assert_eq!(shut(&rig), []);

    rig.view.shared.config.fold_viewed = false;
    rig.view.choose(picker::Choice::OpenAll(vec!["t".into(), "u".into()]));
    assert_eq!(shut(&rig), []);
    rig.view.shared.config.fold_viewed = true;
    rig.view.choose(picker::Choice::OpenAll(vec!["s".into(), "t".into(), "u".into()]));
    assert_eq!((rig.view.panes.focus, shut(&rig)), (first, vec![second, third]), "all: the master stays open");
}

#[test]
fn view_panes_folds_the_others_into_a_window_that_follows_and_folds_those_to_come() {
    let (mut rig, [first, second, third], _) = three_panes();
    rig.drain();
    rig.hold(ctrl_shift());
    rig.key(&key('I'));
    rig.hold(Modifiers::default());
    let opened = windows_opened(&mut rig);
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].iter().filter(|w| *w == "pane").count(), 2, "{opened:?}");
    assert_eq!(opened[0][opened[0].len() - 3..], line("retile follow s"), "{opened:?}");
    assert_eq!((rig.view.panes.focus, shut(&rig)), (first, vec![second, third]));

    rig.view.show_beside(first, "v".into(), false, Ticket(1), None);
    let new = rig.view.pane_showing("v").expect("a pane");
    assert_eq!(shut(&rig), [second, third, new], "a pane opened later folds too");
    assert!(rig.view.reopen_args().contains(&"fold-new".to_owned()));

    rig.view.perform(bindings::Action::ViewPanes);
    assert_eq!(shut(&rig), [], "again: every pane");
    assert!(windows_opened(&mut rig).is_empty());
    rig.view.show_beside(first, "w".into(), false, Ticket(1), None);
    assert_eq!(shut(&rig), []);
}

#[test]
fn with_one_pane_the_keys_are_the_programs() {
    let mut rig = panes_rig(false);
    for action in [bindings::Action::FoldPane, bindings::Action::FoldPanes, bindings::Action::ViewPanes] {
        assert!(!rig.view.perform(action));
    }
}

#[test]
fn a_window_that_follows_shows_the_sessions_opened_beside_the_main_one_and_drops_those_that_leave() {
    let words = line("restore even pane b follow s");
    let start = Start::from_words(&words.iter().map(String::as_str).collect::<Vec<_>>()).expect("read");
    let mut rig = Rig::new(start);
    let list = |sessions: &[(&str, u64, Option<u64>, u32)]| {
        let of = |&(name, id, parent, attached): &(&str, u64, Option<u64>, u32)| proto::SessionInfo {
            id: SessionId(id),
            parent: parent.map(SessionId),
            attached,
            ..info(name)
        };
        Notice::Sessions(sessions.iter().map(of).collect())
    };
    let (s, b) = (("s", 1, None, 1), ("b", 2, Some(1), 2));
    let names = |rig: &Rig| -> Vec<String> { rig.view.panes.tree.panes().iter().map(|p| rig.view.panes.all[p].name.clone()).collect() };
    rig.window(list(&[s, b, ("test", 3, Some(1), 0)]));
    assert_eq!(names(&rig), ["b"], "not the main one, nor one no window shows");
    assert_eq!(rig.view.reopen_args(), words, "handed on");

    rig.window(list(&[s, b, ("test", 3, Some(1), 0), ("c", 4, Some(1), 0)]));
    rig.window(list(&[s, b, ("test", 3, Some(1), 0), ("c", 4, Some(1), 1), ("x", 5, None, 1)]));
    assert_eq!(names(&rig), ["b", "c"], "one the first window came to show; not another tree's");
    assert_eq!(rig.view.pane().name, "b", "the keys stay");

    // Closed here, it stays closed.
    let c = rig.view.pane_showing("c").unwrap();
    rig.view.close_pane(c, None);
    rig.window(list(&[s, b, ("c", 4, Some(1), 1), ("d", 6, Some(4), 1)]));
    assert_eq!(names(&rig), ["b", "d"], "one of a deeper level too");

    // The first window's pane closed: its session goes to the top level.
    rig.window(list(&[s, b, ("c", 4, Some(1), 1), ("d", 6, None, 1)]));
    assert_eq!(names(&rig), ["b"]);
    // One there is no room for opens once there is.
    rig.view.set_size((300, 120));
    let e = ("e", 7, Some(1), 1);
    rig.window(list(&[s, b, e]));
    assert_eq!(names(&rig), ["b"]);
    assert!(rig.view.shared.told.take().is_some(), "it says so");
    rig.window(list(&[s, b, e]));
    assert!(rig.view.shared.told.is_none(), "once");
    rig.view.set_size((800, 400));
    rig.window(list(&[s, b, e]));
    assert_eq!(names(&rig), ["b", "e"]);
    rig.window(list(&[s, b]));
    assert_eq!(names(&rig), ["b"], "gone from the list");
    // The main one renamed is followed; gone, nothing is.
    rig.window(list(&[("lead", 1, None, 1), b]));
    assert_eq!(rig.view.reopen_args(), line("restore even pane b follow lead"));
    rig.window(list(&[b]));
    assert_eq!(rig.view.reopen_args(), line("restore even pane b"));
}

#[test]
fn a_border_dragged_small_folds_the_focused_pane_and_the_keys_go_to_another() {
    let (mut rig, [first, second, third], conns) = three_panes();
    let s = rig.view.shared.scale;
    let tile = tile_of(&rig, third).rect;
    let at = |y: f32| ((tile.x + tile.w / 2.0) as f64 / s, y as f64 / s);
    left_press(&mut rig, at(tile.y - 1.0));
    assert!(matches!(rig.view.pointer.grab, Some(Grab::Border { .. })));
    rig.pointer(at(tile.bottom() - 2.0), Pointer::Motion);
    assert_eq!((shut(&rig), rig.view.panes.focus), (vec![third], second), "the one that had the keys last");
    left_release(&mut rig, at(tile.bottom() - 2.0));
    assert!(rig.view.pointer.grab.is_none());
    assert_eq!(sizes(&mut rig, conns[2]), []);
    let up = tile_of(&rig, third).rect;
    left_press(&mut rig, at(up.y - 1.0));
    rig.pointer(at(tile.y), Pointer::Motion);
    left_release(&mut rig, at(tile.y));
    assert_eq!((shut(&rig), rig.view.panes.focus), (vec![], second), "dragged back, it opens");
    assert!(rig.view.panes.all.contains_key(&first));
}
