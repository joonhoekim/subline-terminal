//! `exec`: a line run at a session's prompt, its output printed and its status taken.

use crate::helpers::{Cli, start};
#[cfg(unix)]
use crate::helpers::{text, wait_err};
#[cfg(unix)]
use subline_terminal_testkit::{daemon::Daemon, has_bash, output};

/// `exec s -- LINE`: what it printed, and how it ended.
#[cfg(unix)]
fn exec(daemon: &Daemon, line: &str) -> (String, Option<i32>) {
    let out = output(&mut daemon.cli(&["exec", "s", "--", line]));
    assert!(out.stderr.is_empty(), "{}", text(&out.stderr));
    (text(&out.stdout), out.status.code())
}

#[cfg(unix)]
#[test]
fn exec_prints_what_a_line_wrote_and_ends_as_it_did() {
    if !has_bash() {
        return;
    }
    let daemon = start("exec");
    daemon.bash_session("s", None);
    assert_eq!(exec(&daemon, "echo one; echo two"), ("one\ntwo\n".into(), Some(0)));
    assert_eq!(exec(&daemon, "echo out; false"), ("out\n".into(), Some(1)), "its status, not the last echo's");
    assert_eq!(exec(&daemon, "true"), (String::new(), Some(0)), "no output of its own, not the one before");
}

#[cfg(unix)]
#[test]
fn exec_keeps_the_jamo_of_a_decomposed_syllable_together() {
    if !has_bash() {
        return;
    }
    let daemon = start("exec-jamo");
    daemon.bash_session("s", None);
    assert_eq!(exec(&daemon, "printf '\\341\\204\\200\\341\\205\\241\\n'"), ("\u{1100}\u{1161}\n".into(), Some(0)));
    assert!(daemon.run(&["capture", "s", "-n", "2"]).unwrap().contains("\u{1100}\u{1161}"));
}

/// Old prompts go from a full history as new ones come: the prompts are told apart by more than
/// how many there are.
#[cfg(unix)]
#[test]
fn exec_finds_its_line_in_a_full_history_and_when_it_is_the_same_as_the_one_before() {
    if !has_bash() {
        return;
    }
    let daemon = start("exec-full");
    daemon.bash_session("s", None);
    for line in ["true", "true", "true"] {
        exec(&daemon, line);
    }
    let typed = || daemon.run(&["history", "s"]).unwrap().lines().count();
    let before = typed();
    let (out, status) = exec(&daemon, "seq 1 10020");
    assert_eq!((out.lines().last(), status), (Some("10020"), Some(0)));
    assert!(typed() <= before, "the first prompts went with the rows");
    for _ in 0..2 {
        assert_eq!(exec(&daemon, "echo same"), ("same\n".into(), Some(0)));
    }
}

#[cfg(unix)]
#[test]
fn exec_of_a_line_that_runs_nothing_fails_as_there_is_no_status() {
    if !has_bash() {
        return;
    }
    let daemon = start("exec-nothing");
    daemon.bash_session("s", None);
    let nothing = daemon.run(&["exec", "s", "--", "# a comment"]).unwrap_err();
    assert!(nothing.contains("did not tell how the line ended"), "{nothing}");
}

/// As starship's prompt: many lines, the first of them empty.
#[cfg(unix)]
#[test]
fn exec_works_at_a_prompt_of_many_lines_that_starts_with_a_line_break() {
    if !has_bash() {
        return;
    }
    let daemon = start("exec-prompt");
    daemon.bash_session("s", None);
    assert_eq!(exec(&daemon, "PS1='\\nrepo on main\\n> '"), (String::new(), Some(0)));
    assert_eq!(exec(&daemon, "echo many; false"), ("many\n".into(), Some(1)));
    assert!(daemon.run(&["history", "s"]).unwrap().lines().last().unwrap().ends_with("\techo many; false"));
}

#[cfg(unix)]
#[test]
fn exec_does_not_type_into_a_full_screen_program() {
    let daemon = start("exec-full-screen");
    daemon.run(&["run", "-d", "--name", "s", "--", "sh", "-c", "printf '\\033[?1049h'; sleep 30"]).unwrap();
    let full = wait_err(&daemon, &["exec", "s", "--", "true"], "full-screen");
    assert!(full.contains("full-screen program"), "{full}");
}

#[cfg(unix)]
#[test]
fn exec_in_a_session_that_ended_says_so() {
    let daemon = start("exec-ended");
    daemon.run(&["run", "-d", "--name", "s", "--", "sh", "-c", "exit 3"]).unwrap();
    daemon.run(&["wait", "s", "--for", "ended", "--timeout", "10"]).unwrap();
    let ended = daemon.run(&["exec", "s", "--", "true"]).unwrap_err();
    assert!(ended.contains("s has ended"), "{ended}");
}

#[test]
fn exec_tells_a_shell_without_the_integration_apart() {
    let daemon = start("exec-sh");
    daemon.run(&["new", "-d", "plain"]).unwrap();
    let err = daemon.run(&["exec", "plain", "--", "true"]).unwrap_err();
    assert!(err.contains("shows no prompts"), "{err}");
}
