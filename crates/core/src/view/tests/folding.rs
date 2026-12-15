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

type Listed = (&'static str, u64, Option<u64>, u32);

const S: Listed = ("s", 1, None, 1);
const B: Listed = ("b", 2, Some(1), 2);
const TEST: Listed = ("test", 3, Some(1), 0);

/// A list of sessions (name, id, parent, panes attached) as the daemon tells it.
fn list(sessions: &[Listed]) -> Notice {
    let of = |&(name, id, parent, attached): &Listed| proto::SessionInfo { id: SessionId(id), parent: parent.map(SessionId), attached, ..info(name) };
    Notice::Sessions(sessions.iter().map(of).collect())
}

fn names(rig: &Rig) -> Vec<String> {
    rig.view.panes.tree.panes().iter().map(|p| rig.view.panes.all[p].name.clone()).collect()
}

fn following() -> (Rig, Vec<String>) {
    let words = line("restore even pane b follow s");
    let start = Start::from_words(&words.iter().map(String::as_str).collect::<Vec<_>>()).expect("read");
    (Rig::new(start), words)
}

/// A window that follows `s`, shown `b` and then `c`, a session the first window came to show.
fn following_c() -> Rig {
    let (mut rig, _) = following();
    rig.window(list(&[S, B, TEST]));
    rig.window(list(&[S, B, TEST, ("c", 4, Some(1), 0)]));
    rig.window(list(&[S, B, TEST, ("c", 4, Some(1), 1), ("x", 5, None, 1)]));
    rig
}

/// `following_c` with `c` closed here, and `d` opened under it.
fn closed_c() -> Rig {
    let mut rig = following_c();
    let c = rig.view.pane_showing("c").unwrap();
    rig.view.close_pane(c, None);
    rig.window(list(&[S, B, ("c", 4, Some(1), 1), ("d", 6, Some(4), 1)]));
    rig
}

#[test]
fn a_window_that_follows_shows_the_sessions_opened_beside_the_main_one_not_it_nor_one_no_window_shows() {
    let (mut rig, words) = following();
    rig.window(list(&[S, B, TEST]));
    assert_eq!(names(&rig), ["b"], "not the main one, nor one no window shows");
    assert_eq!(rig.view.reopen_args(), words, "handed on");
}

#[test]
fn a_window_that_follows_shows_one_the_first_window_came_to_show_and_not_another_trees() {
    let rig = following_c();
    assert_eq!(names(&rig), ["b", "c"], "one the first window came to show; not another tree's");
    assert_eq!(rig.view.pane().name, "b", "the keys stay");
}

#[test]
fn a_pane_closed_here_stays_closed_and_a_deeper_level_is_shown() {
    let rig = closed_c();
    assert_eq!(names(&rig), ["b", "d"], "one of a deeper level too");
}

#[test]
fn the_pane_closed_here_is_handed_on_and_stays_closed_in_the_window_started_from_it() {
    let rig = closed_c();
    let args = rig.view.reopen_args();
    assert_eq!(args[args.len() - 3..], line("follow s c"), "handed on, with the one closed");
    let start = Start::from_words(&args.iter().map(String::as_str).collect::<Vec<_>>()).expect("read");
    let mut again = Rig::new(start);
    // The first window has yet to show its sessions again.
    again.window(list(&[("s", 1, None, 0), B, ("c", 4, Some(1), 0), ("d", 6, Some(4), 0)]));
    again.window(list(&[S, B, ("c", 4, Some(1), 1), ("d", 6, Some(4), 1)]));
    assert_eq!(names(&again), ["b", "d"], "closed still");
}

#[test]
fn a_session_whose_pane_closed_in_the_first_window_goes_to_the_top_level_and_leaves_this_one() {
    let mut rig = closed_c();
    rig.window(list(&[S, B, ("c", 4, Some(1), 1), ("d", 6, None, 1)]));
    assert_eq!(names(&rig), ["b"]);
}

/// A window that follows `s` showing `b`, made too narrow for a second pane to have room.
fn following_narrow() -> Rig {
    let (mut rig, _) = following();
    rig.window(list(&[S, B, TEST]));
    rig.view.set_size((300, 200));
    rig
}

#[test]
fn a_session_opened_with_no_room_for_it_opens_all_the_same_and_the_panes_show_one_at_a_time_by_their_titles() {
    let mut rig = following_narrow();
    rig.window(list(&[S, B, ("e", 7, Some(1), 1)]));
    assert_eq!(names(&rig), ["b", "e"]);
    assert!(rig.view.narrow() && rig.view.titled().is_some());
}

#[test]
fn a_session_gone_from_the_list_leaves_the_window_that_follows() {
    let mut rig = following_narrow();
    rig.window(list(&[S, B, ("e", 7, Some(1), 1)]));
    rig.window(list(&[S, B]));
    assert_eq!(names(&rig), ["b"], "gone from the list");
}

#[test]
fn the_main_session_renamed_is_followed() {
    let (mut rig, _) = following();
    rig.window(list(&[S, B, TEST]));
    rig.window(list(&[("lead", 1, None, 1), B]));
    assert_eq!(rig.view.reopen_args(), line("restore even pane b follow lead"));
}

#[test]
fn the_main_session_gone_is_followed_by_nothing() {
    let (mut rig, _) = following();
    rig.window(list(&[S, B, TEST]));
    rig.window(list(&[("lead", 1, None, 1), B]));
    rig.window(list(&[B]));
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
    assert_eq!(sizes(&mut rig, conns[1]), [rig.view.grid_of(second)], "told once");
    let up = tile_of(&rig, third).rect;
    left_press(&mut rig, at(up.y - 1.0));
    rig.pointer(at(tile.y), Pointer::Motion);
    left_release(&mut rig, at(tile.y));
    assert_eq!((shut(&rig), rig.view.panes.focus), (vec![], second), "dragged back, it opens");
    assert!(rig.view.panes.all.contains_key(&first));
}

/// Three panes in a window too small for them, the second focused: the panes and their connections.
fn too_small() -> (Rig, [PaneId; 3], [usize; 3]) {
    let (mut rig, panes, conns) = three_panes();
    rig.view.focus_pane(panes[1]);
    rig.view.set_size((300, 300));
    rig.drain();
    (rig, panes, conns)
}

#[test]
fn a_window_too_small_for_its_panes_shows_the_focused_one_large_under_the_titles_of_all() {
    let (rig, [first, second, third], _) = too_small();
    let a = rig.view.arranged();
    let area = rig.view.area();
    let h = rig.view.shared.fonts.cell_height;
    assert_eq!(a.tiles.iter().map(|(id, t)| (*id, t.folded)).collect::<Vec<_>>(), [(first, true), (second, false), (third, true)]);
    assert_eq!(a.tiles.iter().map(|(_, t)| t.header.unwrap().y).collect::<Vec<_>>(), [area.y, area.y + h, area.y + 2.0 * h], "one under another");
    let body = a.tile(second).unwrap().rect;
    assert_eq!((body.y, body.w, body.bottom()), (area.y + 3.0 * h, area.w, area.bottom()), "the rest is the focused one's");
    let shown = rig.view.chrome(&rig.view.arrangement());
    assert!(["s", "t", "u"].iter().all(|name| shown.iter().any(|l| l.text == *name)));
}

#[test]
fn a_pane_hidden_by_the_titles_keeps_a_grid_of_its_own() {
    let (rig, [.., third], _) = too_small();
    let asleep = rig.view.grid_of(third);
    assert!(asleep.rows >= panes::MIN_ROWS, "one hidden keeps a grid of its own: {asleep:?}");
}

#[test]
fn a_title_pressed_twice_shows_its_pane_and_the_titles_stay_where_they_are() {
    let (mut rig, [.., third], conns) = too_small();
    let on = on_header(&rig, third, 0.3);
    for _ in 0..2 {
        left_press(&mut rig, on);
        left_release(&mut rig, on);
    }
    assert_eq!((rig.view.panes.focus, rig.view.panes.zoomed), (third, false), "a title pressed shows its pane");
    assert_eq!(on_header(&rig, third, 0.3), on, "the titles stay where they are");
    assert_eq!(sizes(&mut rig, conns[2]), [rig.view.grid_of(third)]);
    assert_eq!((sizes(&mut rig, conns[0]), sizes(&mut rig, conns[1])), (vec![], vec![]));
    let mut atlas = scene::Atlas::default();
    rig.view.frame(&mut atlas, &mut Nowhere);
}

#[test]
fn a_window_too_small_shows_the_focused_pane_alone_when_the_settings_say_so() {
    let (mut rig, [.., third], _) = too_small();
    rig.view.focus_pane(third);
    rig.view.shared.config.small = panes::Small::Alone;
    assert_eq!(shown_tiles(&rig), [third], "alone, when the settings say so");
}

#[test]
fn a_window_too_small_for_the_titles_shows_the_focused_pane_alone() {
    let (mut rig, [.., third], _) = too_small();
    rig.view.focus_pane(third);
    rig.view.set_size((300, 120));
    assert_eq!(shown_tiles(&rig), [third], "or when the titles would leave it too little");
    rig.view.set_size((800, 400));
    assert!(rig.view.titled().is_none());
}

fn shown_tiles(rig: &Rig) -> Vec<PaneId> {
    rig.view.arranged().tiles.into_iter().map(|(id, _)| id).collect()
}

#[test]
fn the_window_that_follows_closes_with_the_last_session_of_the_tree() {
    let words = line("restore even pane b follow s");
    let start = Start::from_words(&words.iter().map(String::as_str).collect::<Vec<_>>()).expect("read");
    let mut rig = Rig::new(start);
    let of = |name: &str, id, parent: Option<u64>| proto::SessionInfo { id: SessionId(id), parent: parent.map(SessionId), ..info(name) };
    rig.window(Notice::Sessions(vec![of("s", 1, None), of("b", 2, Some(1)), of("other", 3, None)]));
    rig.notice(Notice::Attached { name: "b".into() });
    rig.notice(Notice::Exited(proto::Exit { code: Some(0) }));
    rig.window(Notice::Sessions(vec![of("s", 1, None), of("other", 3, None)]));
    assert!(rig.view.exited(), "not on to another session");
    assert!(!rig.view.shows("other"));
}

#[test]
fn a_press_below_the_folded_panes_goes_to_no_program() {
    let (mut rig, [first, _, third], _) = three_panes();
    rig.view.perform(bindings::Action::FoldPanes);
    let s = rig.view.shared.scale;
    let tile = tile_of(&rig, third).rect;
    let at = ((tile.x + tile.w / 2.0) as f64 / s, (tile.bottom() + 40.0) as f64 / s);
    rig.drain();
    assert!(matches!(rig.view.press_to(at, By::Pointer, true), press::PressTo::Nothing));
    left_press(&mut rig, at);
    left_release(&mut rig, at);
    assert!(rig.view.pointer.grab.is_none() && rig.view.panes.all[&first].selection.is_none());
    assert_eq!(rig.view.panes.focus, first);
}

#[test]
fn a_view_of_which_one_session_is_left_folds_nothing() {
    let words = line("restore master-stack row 2 500 pane a 500 pane b fold 1 b");
    let start = Start::from_words(&words.iter().map(String::as_str).collect::<Vec<_>>()).expect("read");
    let mut rig = Rig::new(start);
    rig.window(Notice::Sessions(vec![info("b")]));
    assert!(rig.view.panes.tree.folded().is_empty());
}

#[test]
fn a_folded_pane_opens_by_its_bottom_border_and_by_the_arrows() {
    let (mut rig, [_, second, third], _) = three_panes();
    let fold = |rig: &mut Rig| {
        rig.view.focus_pane(third);
        let tree = rig.view.tree_mut();
        tree.unfold(&[third]);
        tree.fold(&[second]);
        rig.view.fit();
        assert_eq!(shut(rig), [second]);
    };
    fold(&mut rig);
    let s = rig.view.shared.scale;
    let tile = tile_of(&rig, second).rect;
    let at = |y: f32| ((tile.x + tile.w / 2.0) as f64 / s, y as f64 / s);
    assert!(rig.view.border_at(at(tile.y + 4.0), By::Pointer).is_none(), "the header elsewhere");
    let to = tile.bottom() + tile_of(&rig, third).rect.h / 2.0;
    left_press(&mut rig, at(tile.bottom() - 1.0));
    assert!(matches!(rig.view.pointer.grab, Some(Grab::Border { .. })));
    rig.pointer(at(to), Pointer::Motion);
    left_release(&mut rig, at(to));
    assert_eq!(shut(&rig), []);

    fold(&mut rig);
    rig.view.perform(bindings::Action::ResizePanes);
    press_key(&mut rig, Keysym::Down);
    assert_eq!(shut(&rig), []);
}

#[test]
fn the_main_pane_closed_leaves_another_open() {
    let (mut rig, [first, second, third], _) = three_panes();
    rig.view.perform(bindings::Action::FoldPanes);
    rig.view.close_pane(first, None);
    rig.view.focus_pane(third);
    assert_eq!(shut(&rig), [], "the new master, open, and the one with the keys");
    rig.view.focus_pane(second);
    assert_eq!(shut(&rig), [third]);
}
