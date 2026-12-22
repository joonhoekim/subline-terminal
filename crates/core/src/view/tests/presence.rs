//! What the daemon is told of somebody being at the window, and of what can be seen of it.

use super::*;
use subline_terminal_proto::Presence::{self, Elsewhere, Here, Unused};

fn told(rig: &mut Rig) -> Vec<Presence> {
    let sent = rig.sent_on(0).into_iter();
    sent.filter_map(|r| if let Request::Present(here) = r { Some(here) } else { None }).collect()
}

#[test]
fn a_focused_window_not_used_for_a_while_has_nobody_at_it_until_it_is_used_again() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.tick();
    rig.pointer((100.0, 100.0), Pointer::Motion);
    assert!(told(&mut rig).is_empty(), "the pointer passes over it, another window has the focus");
    rig.view.focus(true);
    for _ in 0..3 {
        rig.key(&key('a'));
        rig.view.tick();
    }
    assert_eq!(told(&mut rig), [Here], "once, not for each key");
    let limit = Duration::from_secs(180);
    rig.view.unused_for(limit - Duration::from_secs(60));
    rig.view.tick();
    assert!(told(&mut rig).is_empty());
    for back in [
        (|rig: &mut Rig| rig.key(&key('a'))) as fn(&mut Rig),
        |rig| rig.pointer((100.0, 100.0), Pointer::Motion),
        |rig| rig.view.touch_down(1, (100.0, 100.0)),
        |rig| rig.view.input_method("ㅎ".into(), None),
        |rig| rig.view.used(),
    ] {
        rig.view.unused_for(limit);
        rig.view.tick();
        rig.view.tick();
        rig.pointer((100.0, 100.0), Pointer::Leave);
        rig.view.input_method(String::new(), None);
        assert_eq!(told(&mut rig), [Unused], "once, and what is nobody's doing does not count");
        back(&mut rig);
        assert_eq!(told(&mut rig), [Here]);
    }
    rig.view.focus(false);
    assert_eq!(told(&mut rig), [Elsewhere]);
}

#[test]
fn a_daemon_connected_to_anew_is_told_that_somebody_is_there() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.focus(true);
    rig.view.conn_ended(rig.view.conns.window.id());
    assert!(rig.sent_on(2).contains(&Request::Present(Here)));
}

/// What is told of being seen on connection `i` since the last look.
fn seen(rig: &mut Rig, i: usize) -> Vec<bool> {
    rig.sent_on(i).into_iter().filter_map(|r| if let Request::Visible(on) = r { Some(on) } else { None }).collect()
}

#[test]
fn a_pane_out_of_sight_with_its_window_or_behind_a_zoomed_one_is_told_so() {
    let mut rig = panes_rig(false);
    split_by_key(&mut rig, "b");
    let conns = rig.daemon.borrow().len();
    let all = |rig: &mut Rig| (0..conns).flat_map(|i| seen(rig, i)).collect::<Vec<_>>();
    rig.view.tick();
    assert!(all(&mut rig).is_empty(), "taken to be seen until told");
    rig.view.focus(false);
    rig.view.tick();
    assert!(all(&mut rig).is_empty(), "the focus says nothing of it");
    rig.view.visible(false);
    rig.view.tick();
    assert_eq!(all(&mut rig), [false, false]);
    rig.view.visible(true);
    assert_eq!(all(&mut rig), [true, true]);
    rig.view.perform(bindings::Action::ZoomPane);
    rig.view.tick();
    assert_eq!(all(&mut rig), [false], "the one behind");
    rig.view.perform(bindings::Action::ZoomPane);
    rig.view.tick();
    assert_eq!(all(&mut rig), [true]);
}
