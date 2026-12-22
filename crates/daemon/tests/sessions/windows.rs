//! The windows as a command lists them, and one brought to the front.

use super::helpers::*;
use subline_terminal_proto::{Notice, Request, WindowInfo};

fn windows(client: &mut Client) -> Vec<WindowInfo> {
    client.send(Request::Windows);
    client.until("the windows", |n| if let Notice::Windows(w) = n { Some(w.clone()) } else { None })
}

#[test]
fn the_connections_of_a_window_are_one_and_it_goes_with_the_last() {
    let daemon = start("windows");
    let mut asks = daemon.client();
    assert_eq!(windows(&mut asks), []);
    let (mut a, mut b, mut c) = (attached(&daemon, "a"), attached(&daemon, "b"), attached(&daemon, "c"));
    for (pane, window) in [(&mut a, 700), (&mut b, 700), (&mut c, 900)] {
        pane.send(Request::Window(window));
        pane.sessions();
    }
    b.send(Request::Focus(true));
    b.sessions();
    let id = |list: &[_], name| info_of(list, name).id;
    let list = asks.sessions();
    let found = windows(&mut asks);
    assert_eq!(found.iter().map(|w| (w.number, w.focused)).collect::<Vec<_>>(), [(1, true), (2, false)]);
    assert_eq!(found[0].sessions, [id(&list, "b"), id(&list, "a")], "the one used last first");
    assert_eq!(found[1].sessions, [id(&list, "c")]);

    asks.send(Request::RaiseWindow { number: 2, token: Some("leave".into()) });
    c.until("the raise", |n| matches!(n, Notice::Raise { token: Some(t) } if t == "leave").then_some(()));
    asks.send(Request::RaiseWindow { number: 7, token: None });
    asks.until("the refusal", |n| matches!(n, Notice::Error(why) if why == "no window 7").then_some(()));

    drop(a);
    subline_terminal_testkit::wait("the pane gone", || (windows(&mut asks)[0].sessions.len() == 1).then_some(()));
    drop(b);
    subline_terminal_testkit::wait("the window gone", || (windows(&mut asks).len() == 1).then_some(()));
    assert_eq!(windows(&mut asks)[0].number, 2, "the other keeps its number");
}
