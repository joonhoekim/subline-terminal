//! The words that name a session: `.` is the one a command runs in and `#N` the one numbered N,
//! whatever it is named now; a bare number is a name.

use subline_terminal_testkit::{daemon::Daemon, output};

use crate::helpers::{Cli, id, listed, names, start, text};

/// Session `manager`, whose first name another session has now, and a session named as its
/// number: that number.
fn renamed(daemon: &Daemon) -> u64 {
    daemon.run(&["new", "-d", "first"]).unwrap();
    let number = id(daemon, "first");
    daemon.run(&["rename", "first", "manager"]).unwrap();
    daemon.run(&["new", "-d", "first"]).unwrap();
    daemon.run(&["new", "-d", &number.to_string()]).unwrap();
    number
}

#[test]
fn a_dot_and_a_number_name_the_session_whatever_it_is_named_now() {
    let daemon = start("targets");
    let own = renamed(&daemon);
    daemon.run_in(own, &["status", "idle"]).unwrap();
    let (numbered, number) = (format!("#{own}"), own.to_string());
    let named = daemon.run_in(own, &["status", "--of", ".", &numbered, &number]).unwrap();
    assert!(named.lines().map(|l| l.split('\t').next().unwrap()).eq(["manager", "manager", number.as_str()]), "{named}");
    for args in
        [&["capture", "."][..], &["capture", &numbered], &["history", "."], &["status", "--of", "."], &["wait", &numbered, "--for", "idle,done,waiting"]]
    {
        daemon.run_in(own, args).unwrap_or_else(|e| panic!("{args:?}: {e}"));
    }
}

#[test]
fn a_session_is_renamed_given_children_and_ended_by_dot_and_number() {
    let daemon = start("targets-acts");
    let own = renamed(&daemon);
    let numbered = format!("#{own}");
    assert_eq!(daemon.run(&["new", "-d", "--parent", &numbered, "child"]), Ok("child\n".into()));
    assert_eq!(listed(&daemon, "child")["parent"].as_u64(), Some(own), "under the one numbered");
    daemon.run_in(own, &["rename", ".", "lead"]).unwrap();
    assert_eq!(id(&daemon, "lead"), own);
    daemon.run_in(own, &["kill", &numbered]).unwrap();
    let left = names(&daemon);
    assert!(!left.contains(&"lead".to_owned()), "{left:?}");
}

#[test]
fn a_dot_outside_a_session_and_a_number_no_session_has_end_a_command_with_1() {
    let daemon = start("targets-none");
    for (args, why) in [(["capture", "."], "not run in a subline-terminal session"), (["capture", "#999"], "no session")] {
        let out = output(&mut daemon.cli(&args));
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(text(&out.stderr).contains(why), "{out:?}");
    }
}
