//! The connections to the daemon: whose notices are whose, a daemon that goes and comes back.

use super::*;

#[test]
fn a_key_typed_as_the_daemon_goes_does_not_close_the_window() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.daemon.borrow_mut().clear();
    for c in "typed".chars() {
        rig.key(&key(c));
    }
    assert!(!rig.view.exited(), "it connects again once the reader tells");
}

#[test]
fn each_windows_connections_are_opened_with_its_own_settings_shell() {
    let config = |shell: &str| config::Config { shell: shell.into(), ssh_integration: shell == "fish", ..alone() };
    let mut zsh = Rig::with(Start::New(None), config("zsh"));
    let fish = Rig::with(Start::New(None), config("fish"));
    let opened = |rig: &Rig, shell: &str, ssh: bool, times: usize| {
        let envs = rig.envs.borrow();
        envs.len() == times && envs.iter().all(|e| (e.shell.as_str(), e.ssh, &e.given) == (shell, ssh, &None))
    };
    assert!(opened(&zsh, "zsh", false, 2), "the window's connection and its pane's: {:?}", zsh.envs);
    assert!(opened(&fish, "fish", true, 2), "another window in the same process: {:?}", fish.envs);
    zsh.attached(&["$ "], Modes::default());
    zsh.view.conn_ended(zsh.view.pane().conn.id());
    assert!(opened(&zsh, "zsh", false, 4), "opened again with its own, not the last window's: {:?}", zsh.envs);
}

#[test]
fn a_connection_that_ends_takes_the_window_to_the_daemon_again_and_the_pane_back_to_its_session() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.focus(true);
    rig.view.set_env(vec![b"HOME=/h".to_vec()]);
    rig.requests();
    let (window, pane) = (rig.view.conns.window.id(), rig.view.pane().conn.id());
    rig.view.conn_ended(pane);
    assert!(!rig.view.exited());
    let listened: Vec<ConnId> = rig.view.effects().into_iter().filter_map(|e| if let Effect::Listen(id, _) = e { Some(id) } else { None }).collect();
    assert_eq!(listened, [rig.view.conns.window.id(), rig.view.pane().conn.id()], "both connections anew");
    assert!(!listened.contains(&window) && !listened.contains(&pane), "under new ids");
    assert_eq!(rig.requests_on(2), [Request::Subscribe], "the window's own first");
    let again = rig.requests_on(3);
    assert_eq!(rig.envs.borrow()[3].given, Some(vec![b"HOME=/h".to_vec()]), "opened with the environment the window was told");
    assert!(matches!(again.first(), Some(Request::Attach { name, .. }) if name == "s"), "the pane's session again: {again:?}");
    assert!(again.contains(&Request::Focus(true)), "{again:?}");

    // The other connection's end, and what the old ones said late, are of connections gone.
    rig.view.conn_ended(window);
    assert_eq!(rig.daemon.borrow().len(), 4, "not connected again");
    rig.view.notice(pane, Notice::Screen(screen(&["old"], Modes::default())));
    rig.view.notice(window, Notice::Sessions(vec![info("old")]));
    assert!(rig.view.sidebar.list.sessions.is_empty());
    rig.notice(Notice::Screen(screen(&["new"], Modes::default())));
    assert_eq!(rig.view.pane().screen.as_ref().map(|s| s.text()[0].clone()).as_deref(), Some("new"));
}

#[test]
fn notices_are_of_the_connection_they_came_on() {
    let mut rig = Rig::sided(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.notice(Notice::Sessions(vec![info("s"), info("other")]));
    assert!(rig.view.sidebar.list.sessions.is_empty(), "the list is the window's own connection's");
    rig.window(Notice::Sessions(vec![info("s"), info("other")]));
    assert_eq!(rig.view.sidebar.list.sessions.len(), 2);
    rig.hold(ctrl_shift());
    rig.key(&key('L'));
    rig.hold(Modifiers::default());
    press_key(&mut rig, Keysym::Down);
    assert!(
        rig.requests_on(0).iter().any(|r| matches!(r, Request::Session(proto::Target::Name(name), Act::Peek { .. }) if name == "other")),
        "looked at on the window's"
    );
    rig.notice(Notice::Peek { name: "other".into(), screen: Some(screen(&["looked at"], Modes::default())) });
    assert!(rig.view.sidebar.browse.as_ref().is_some_and(|(_, s)| s.is_none()), "not an answer on the pane's");
    rig.window(Notice::Peek { name: "other".into(), screen: Some(screen(&["looked at"], Modes::default())) });
    assert!(rig.view.sidebar.browse.as_ref().is_some_and(|(_, s)| s.is_some()));
}

/// A window showing session `s` whose daemon went and takes `more` connections more.
fn daemon_gone(more: usize) -> Rig {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.drain();
    rig.takes.set(Some(rig.daemon.borrow().len() + more));
    rig.view.conn_ended(rig.view.conns.window.id());
    rig
}

#[test]
fn a_daemon_still_starting_is_tried_again_at_each_tick_and_the_window_says_so() {
    let mut rig = daemon_gone(0);
    assert!(!rig.view.exited() && rig.view.conns.reconnecting.is_some(), "it waits, the window's thread free");
    assert_eq!(rig.view.shared.told.as_ref().map(|t| t.words.as_str()), Some(lang::t().reconnecting));
    assert_eq!(listened(&mut rig), 0);
    rig.view.tick();
    assert!(rig.view.conns.reconnecting.is_some() && !rig.view.exited(), "still none");

    // The window's connection alone is not enough: nothing is kept of a try that failed.
    let held = rig.daemon.borrow().len();
    rig.takes.set(Some(held + 1));
    rig.view.tick();
    assert!(rig.view.conns.reconnecting.is_some());
    assert_eq!(listened(&mut rig), 0, "nothing for the window to read");
    assert!(!rig.view.conns.window.is(rig.view.conns.window.id()), "the window's connection stays closed");

    rig.takes.set(None);
    rig.view.tick();
    assert!(rig.view.conns.reconnecting.is_none() && rig.view.shared.told.is_none(), "connected, and the line is cleared");
    assert_eq!(listened(&mut rig), 2, "the window's and the pane's");
    let count = rig.daemon.borrow().len();
    assert_eq!(rig.requests_on(count - 2), [Request::Subscribe]);
    assert!(rig.requests_on(count - 1).iter().any(|r| matches!(r, Request::Attach { name, .. } if name == "s")), "the pane's session again");
    rig.view.tick();
    assert_eq!(rig.daemon.borrow().len(), count, "and it is tried no more");
}

#[test]
fn a_daemon_that_does_not_come_back_in_time_closes_the_window() {
    let mut rig = daemon_gone(0);
    rig.view.tick();
    assert!(!rig.view.exited());
    rig.view.conns.reconnecting = Some(Instant::now());
    rig.view.tick();
    assert!(rig.view.exited() && rig.view.conns.reconnecting.is_none(), "given up at the limit");
    assert_eq!(rig.view.effects().iter().filter(|e| matches!(e, Effect::Close)).count(), 1);
    rig.view.tick();
    assert!(rig.view.effects().iter().all(|e| !matches!(e, Effect::Close | Effect::Listen(..))), "and left alone");
}

#[test]
fn every_connection_is_told_to_be_a_windows_but_those_of_a_view_inside_another_window() {
    let mut rig = Rig::new(Start::New(None));
    rig.view.set_size((800, 400));
    for i in 0..2 {
        assert!(rig.sent_on(i).contains(&Request::Notifies), "connection {i}");
    }
    let mut inside = Rig::not_scaled(Start::New(None), alone(), Abilities::default());
    inside.view.embed();
    inside.view.set_size((800, 400));
    for i in 0..2 {
        assert!(!inside.sent_on(i).contains(&Request::Notifies), "connection {i}");
    }
}
