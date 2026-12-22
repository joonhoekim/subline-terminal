//! Where a pane is told that new output begins, once the user is back at a session.

use super::helpers::*;
use subline_terminal_proto::{Notice, Presence, Request, Size};

/// A pane that has the keys, showing a new session `name`.
fn pane(daemon: &Daemon, name: &str) -> Client {
    let mut client = attached(daemon, name);
    client.send(Request::Notifies);
    client.send(Request::Focus(true));
    client
}

fn told(client: &mut Client) -> Option<usize> {
    client.until("where the new begins", |n| if let Notice::New { up } = n { Some(*up) } else { None })
}

/// The row the text is on, up from the bottom.
fn up_of(client: &Client, text: &str) -> usize {
    let rows = client.screen.as_ref().unwrap().text();
    rows.len() - 1 - rows.iter().position(|l| l == text).unwrap_or_else(|| panic!("no {text} in {rows:?}"))
}

/// Types a line that prints `done` after a while, on a line of its own, `leave` done before.
fn works(daemon: &Daemon, client: &mut Client, leave: impl FnOnce(&mut Client)) {
    let go = daemon.dir.join("go");
    let wait = format!("while [ ! -e {0} ]; do sleep 0.05; done; rm {0}; echo first; echo done", go.display());
    client.send(Request::Input(line(&wait, "unused")));
    client.until_text("echo done");
    leave(client);
    client.sessions();
    std::fs::write(&go, "").unwrap();
    client.until_line("done");
}

/// The same, in a window that cannot be seen meanwhile.
fn leave_working(daemon: &Daemon, client: &mut Client) {
    works(daemon, client, |c| c.send(Request::Visible(false)));
}

/// A window's own connection.
fn window(daemon: &Daemon) -> Client {
    let mut window = daemon.client();
    window.send(Request::Notifies);
    window.send(Request::Subscribe);
    window
}

/// Whether anything was told to be new by now.
fn told_any(client: &mut Client) -> bool {
    client.sessions();
    client.notices.iter().any(|n| matches!(n, Notice::New { up: Some(_) }))
}

#[test]
fn what_comes_to_a_window_in_sight_without_the_focus_is_not_new() {
    let daemon = start("new-seen");
    let (mut a, mut own) = (pane(&daemon, "a"), window(&daemon));
    own.send(Request::Present(Presence::Here));
    works(&daemon, &mut a, |a| {
        own.send(Request::Present(Presence::Elsewhere));
        own.sessions();
        a.send(Request::Focus(false));
    });
    a.send(Request::Focus(true));
    own.send(Request::Present(Presence::Here));
    own.sessions();
    assert!(!told_any(&mut a));
}

#[test]
fn what_comes_to_a_window_out_of_sight_is_not_new_while_another_shows_the_session() {
    let daemon = start("new-two");
    let (mut a, mut b) = (pane(&daemon, "a"), daemon.client());
    b.send(Request::Attach { name: "a".into(), size: SIZE });
    b.until_text("$");
    leave_working(&daemon, &mut a);
    a.send(Request::Visible(true));
    assert!(!told_any(&mut a));
}

#[test]
fn what_came_to_a_window_in_sight_while_the_user_was_away_is_told() {
    let daemon = start("new-away");
    let (mut a, mut own) = (pane(&daemon, "a"), window(&daemon));
    own.send(Request::Present(Presence::Here));
    works(&daemon, &mut a, |_| {
        own.send(Request::Present(Presence::Unused));
        own.sessions();
    });
    assert!(!told_any(&mut a), "not before they are back");
    own.send(Request::Present(Presence::Here));
    assert_eq!(told(&mut a), Some(up_of(&a, "first")));
}

#[test]
fn what_came_while_the_session_was_out_of_sight_is_told_until_they_type() {
    let daemon = start("new-output");
    let mut a = pane(&daemon, "a");
    leave_working(&daemon, &mut a);
    a.send(Request::Visible(true));
    assert_eq!(told(&mut a), Some(up_of(&a, "first")));
    a.send(Request::Input(b"x".to_vec()));
    assert_eq!(told(&mut a), None, "read, once the user goes on");
    a.until_text("$ x"); // Seen before they turn away, or it is new itself.
    a.send(Request::Visible(false));
    a.send(Request::Visible(true));
    a.send(Request::Input(b"y".to_vec()));
    a.until_text("xy");
    let news = a.notices.iter().filter(|n| matches!(n, Notice::New { .. })).count();
    assert_eq!(news, 2, "nothing came the second time");
}

#[test]
fn the_place_stays_on_its_line_through_another_width_and_another_pane() {
    let daemon = start("new-output-width");
    let mut a = pane(&daemon, "a");
    leave_working(&daemon, &mut a);
    a.send(Request::Detach);
    let mut b = daemon.client();
    b.send(Request::Notifies);
    b.send(Request::Focus(true));
    b.send(Request::Attach { name: "a".into(), size: Size { cols: 31, ..SIZE } });
    let up = told(&mut b);
    b.until("the screen", |n| matches!(n, Notice::Screen(s) if s.cols == 31).then_some(()));
    assert_eq!(up, Some(up_of(&b, "first")));
}
