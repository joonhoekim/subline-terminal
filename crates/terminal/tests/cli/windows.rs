//! `windows`, which lists the windows and brings one to the front, and `mute`.

use subline_terminal_proto::{Notice, Request};
use subline_terminal_testkit::output;

use crate::helpers::{Cli, listed, start, window_on};

#[test]
fn the_windows_are_listed_with_what_they_show_and_one_is_brought_to_the_front() {
    let daemon = start("windows");
    assert_eq!(daemon.run(&["windows"]), Ok(String::new()));
    daemon.run(&["new", "-d", "left"]).unwrap();
    daemon.run(&["new", "-d", "right"]).unwrap();
    let (mut left, mut right) = (window_on(&daemon, "left"), window_on(&daemon, "right"));
    left.send(Request::Window(70));
    left.sessions();
    right.send(Request::Window(80));
    right.send(Request::Focus(true));
    right.sessions();
    assert_eq!(daemon.run(&["windows"]), Ok("1\t-\tleft\n2\tfocused\tright\n".into()));
    let json: serde_json::Value = serde_json::from_str(&daemon.run(&["windows", "--json"]).unwrap()).unwrap();
    assert_eq!((&json[1]["number"], &json[1]["focused"], &json[1]["sessions"][0]), (&2.into(), &true.into(), &"right".into()));

    let refused = daemon.run(&["windows", "front", "1"]).unwrap_err();
    assert!(refused.contains("has not given it the keys"), "{refused}");
    left.until("the raise", |n| matches!(n, Notice::Raise { token: None }).then_some(()));
    let mut asking = daemon.cli(&["windows", "front", "1"]);
    let asking = std::thread::spawn(move || output(asking.env("XDG_ACTIVATION_TOKEN", "leave")));
    left.until("the raise", |n| matches!(n, Notice::Raise { token: Some(t) } if t == "leave").then_some(()));
    left.send(Request::Focus(true));
    let raised = asking.join().unwrap();
    assert!(raised.status.success(), "{raised:?}");
    assert!(daemon.run(&["windows", "front", "9"]).unwrap_err().contains("no window 9"));
    assert_eq!(output(&mut daemon.cli(&["windows", "front", "left"])).status.code(), Some(2), "a window goes by number");
}

#[test]
fn a_session_is_muted_and_unmuted() {
    let daemon = start("mute");
    daemon.run(&["new", "-d", "loud"]).unwrap();
    assert_eq!(listed(&daemon, "loud")["muted"], false);
    daemon.run(&["mute", "loud"]).unwrap();
    assert_eq!(listed(&daemon, "loud")["muted"], true);
    daemon.run(&["unmute", "loud"]).unwrap();
    assert_eq!(listed(&daemon, "loud")["muted"], false);
}
