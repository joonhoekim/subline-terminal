//! The words of a command line: those a command does not take, and an option given again.

use subline_terminal_testkit::output;

use crate::helpers::{Cli, sleeper, start, text};

#[test]
fn words_a_command_does_not_take_end_it_with_2_and_its_usage() {
    let daemon = start("usage");
    daemon.run(&["new", "-d", "s"]).unwrap();
    for bad in [
        &["frobnicate"][..],
        &["kill"],
        &["capture", "s", "--bogus"],
        &["capture", "s", "-n", "many"],
        &["wait", "s", "--json"],
        &["wait", "s", "--for", "asleep"],
        &["wait", "s", "--timeout", "soon"],
        &["send", "s", "--file"],
        &["send", "s"],
        &["status", "working"],
        &["status", "--of"],
        &["peers", "--all"],
        &["run", "--beside", "--side", "middle", "--", "true"],
        &["exec", "s", "--", "a\nb"],
    ] {
        let out = output(&mut daemon.cli(bad));
        assert_eq!(out.status.code(), Some(2), "{bad:?}: {out:?}");
        let said = text(&out.stderr);
        assert!(said.contains("usage: subline-terminal") || said.contains("no command"), "{bad:?}: {said}");
    }
}

#[test]
fn a_session_that_is_not_there_ends_a_command_with_1() {
    let daemon = start("usage-missing");
    for missing in [&["capture", "nothing"][..], &["send", "nothing", "x"], &["kill", "nothing"], &["status", "--of", "nothing"]] {
        assert_eq!(output(&mut daemon.cli(missing)).status.code(), Some(1), "{missing:?}");
    }
}

/// The warning is on stderr, once for each option.
#[test]
fn an_option_given_again_is_warned_about_and_the_first_kept() {
    let daemon = start("usage-again");
    let made = output(&mut daemon.cli(&[&["run", "-d", "--name", "kept", "--name", "other", "--detached", "--"], sleeper()].concat()));
    assert!(made.status.success());
    assert_eq!(text(&made.stdout), "kept\n");
    assert_eq!(text(&made.stderr), "subline-terminal: --name given again: the first is kept\nsubline-terminal: --detached given again: the first is kept\n");
    let listed = output(&mut daemon.cli(&["ls", "--json", "--json"]));
    assert!(listed.status.success() && text(&listed.stdout).contains("\"name\":\"kept\""), "{}", text(&listed.stdout));
    assert_eq!(text(&listed.stderr), "subline-terminal: --json given again: the first is kept\n");
}
