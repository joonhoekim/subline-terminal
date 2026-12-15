//! `wait`: until a session comes to a state asked for, one of several or all of them, what it
//! tells of a program that ended or was replaced, and a wait from the mark of a `send`.

use std::process::Stdio;

#[cfg(target_os = "linux")]
use subline_terminal_proto::{Act, Request, SessionId};
use subline_terminal_testkit::{daemon::Daemon, wait};

use crate::helpers::{Cli, finish, id, listed, start, text};

/// How a wait ends whose time ran out, as `timeout(1)` does.
const TIMED_OUT: (String, Option<i32>) = (String::new(), Some(124));

/// A shell `s`.
fn shell(name: &str) -> Daemon {
    let daemon = start(name);
    daemon.run(&["new", "-d", "s"]).unwrap();
    daemon
}

#[test]
fn wait_ends_at_once_when_the_session_is_at_a_state_asked_for() {
    let daemon = shell("wait");
    assert_eq!(daemon.ended(&["wait", "s", "--for", "idle,ended"]), ("s\tidle\t\n".into(), Some(0)), "the shell at its prompt");
}

#[test]
fn wait_ends_with_124_when_the_time_runs_out() {
    let daemon = shell("wait-timeout");
    assert_eq!(daemon.ended(&["wait", "s", "--for", "waiting", "--timeout", "1"]), TIMED_OUT);
}

#[test]
fn wait_next_does_not_end_at_the_state_the_session_was_at_already() {
    let daemon = shell("wait-next-not");
    daemon.run_in(id(&daemon, "s"), &["status", "done"]).unwrap();
    assert_eq!(daemon.ended(&["wait", "s", "--for", "done", "--next", "--timeout", "1"]), TIMED_OUT);
}

#[test]
fn wait_next_ends_at_the_same_state_told_again() {
    let daemon = shell("wait-next");
    let own = id(&daemon, "s");
    let mut waiting = daemon.cli(&["wait", "s", "--for", "done", "--next", "--timeout", "30"]).stdout(Stdio::piped()).spawn().unwrap();
    // When the waiter began cannot be seen: the session is told done again until the waiter
    // has seen one told since.
    wait("the waiter to end", || {
        daemon.run_in(own, &["status", "done"]).unwrap();
        waiting.try_wait().unwrap()
    });
    let out = finish(waiting);
    assert_eq!((text(&out.stdout).as_str(), out.status.code()), ("s\tdone\t\n", Some(0)));
}

#[test]
fn wait_on_a_session_that_is_not_there_fails_at_once() {
    let daemon = shell("wait-missing");
    for names in [&["nothing"][..], &["s", "nothing"]] {
        let args = [&["wait"], names, &["--for", "done"]].concat();
        assert!(daemon.run(&args).unwrap_err().contains("no session nothing"), "{names:?}");
    }
    daemon.run(&["kill", "s"]).unwrap();
    assert_eq!(daemon.ended(&["wait", "s", "--for", "ended"]).1, Some(1), "a session that is gone was never seen");
}

#[test]
fn wait_tells_the_exit_code_of_a_program_that_ended_and_ends_with_it_when_asked() {
    let daemon = start("wait-exit-code");
    daemon.run(&["run", "-d", "--name", "e", "--", "sh", "-c", "exit 3"]).unwrap();
    wait("it to end", || (listed(&daemon, "e")["exit_code"] == 3).then_some(()));
    assert_eq!(daemon.ended(&["wait", "e", "--for", "ended"]), ("e\tended\t3\n".into(), Some(0)));
    assert_eq!(daemon.ended(&["wait", "e", "--for", "ended", "--exit-code"]), ("e\tended\t3\n".into(), Some(3)));
    assert_eq!(daemon.ended(&["status", "--of", "e"]).0, "e\tended\t3\n", "status --of prints the same line");
}

#[test]
fn wait_for_an_exit_code_ends_with_124_when_the_time_runs_out() {
    let daemon = start("wait-code-timeout");
    daemon.run(&["run", "-d", "--name", "slow", "--", "sleep", "30"]).unwrap();
    assert_eq!(daemon.ended(&["wait", "slow", "--for", "ended", "--exit-code", "--timeout", "1"]), TIMED_OUT);
}

/// Whether process `pid` has a socket open: on Linux, the command has connected to the daemon.
#[cfg(target_os = "linux")]
fn connected(pid: u32) -> bool {
    let fds = std::fs::read_dir(format!("/proc/{pid}/fd")).into_iter().flatten().flatten();
    fds.filter_map(|fd| std::fs::read_link(fd.path()).ok()).any(|to| to.to_string_lossy().starts_with("socket:"))
}

#[cfg(target_os = "linux")]
#[test]
fn a_wait_on_a_session_whose_program_is_replaced_ends_as_ended_and_not_at_the_new_programs_status() {
    let daemon = start("wait-respawned");
    daemon.run(&["run", "-d", "--name", "r", "--", "sleep", "30"]).unwrap();
    let id = SessionId(id(&daemon, "r"));
    let mut waiting = daemon.cli(&["wait", "r", "--for", "done,ended", "--timeout", "20"]).stdout(Stdio::piped()).spawn().unwrap();
    wait("the wait to connect", || connected(waiting.id()).then_some(()));
    // A round trip of the daemon's: the wait has had the list by now.
    daemon.run(&["ls"]).unwrap();
    let tells = r#"while :; do "$SUBLINE_TERMINAL_BIN" status done replaced; sleep 0.2; done"#;
    let mut c = daemon.client();
    c.send(Request::numbered(id, Act::Respawn { command: vec!["sh".into(), "-c".into(), tells.into()], cwd: None }));
    wait("the wait to end", || waiting.try_wait().unwrap());
    let out = finish(waiting);
    assert_eq!((text(&out.stdout).as_str(), out.status.code()), ("r\tended\t\n", Some(0)));
    wait("the new program to tell", || (listed(&daemon, "r")["status"]["note"] == "replaced").then_some(()));
    assert_eq!(daemon.ended(&["wait", "r", "--for", "done,ended"]).0, "r\tdone\treplaced\n", "a wait begun after it waits on the new one");
}

/// A program for a session that stands in for an agent: it tells `idle`, and for each line it
/// reads tells `done` with the line as its note, without a `busy` between that a waiter could
/// see. It prints nothing but the terminal's echo of what is typed.
fn worker(daemon: &Daemon, name: &str) {
    let script = r#""$SUBLINE_TERMINAL_BIN" status idle; while read -r work; do "$SUBLINE_TERMINAL_BIN" status done "did $work"; done"#;
    daemon.run(&["run", "-d", "--name", name, "--", "sh", "-c", script]).unwrap();
    // The idle it told, not the one guessed of a program that has written nothing yet.
    wait("the worker to tell that it rests", || listed(daemon, name)["activity_told"].as_bool().filter(|told| *told));
}

/// Gives `name` `work`: the mark of it.
fn given(daemon: &Daemon, name: &str, work: &str) -> String {
    daemon.run(&["send", name, work, "--enter", "--mark"]).unwrap().trim().to_owned()
}

/// Waits for `name` to have done `work`.
fn did(daemon: &Daemon, name: &str, work: &str) {
    let line = format!("{name}\tdone\tdid {work}\n");
    wait(&line, || (daemon.run(&["status", "--of", name]).unwrap() == line).then_some(()));
}

/// How a wait for `w` from `mark` ends within `time`.
fn since(daemon: &Daemon, mark: &str, time: &str) -> (String, Option<i32>) {
    daemon.ended(&["wait", "w", "--for", "idle,done,error", "--since", mark, "--timeout", time])
}

/// However long after it finished the wait begins: no busy was there to see.
#[test]
fn a_wait_from_the_mark_of_a_send_ends_at_the_work_done_before_the_wait_began() {
    let daemon = start("since");
    worker(&daemon, "w");
    let mark = given(&daemon, "w", "one");
    did(&daemon, "w", "one");
    assert_eq!(since(&daemon, &mark, "10"), ("w\tdone\tdid one\n".into(), Some(0)));
}

#[test]
fn a_wait_from_a_mark_does_not_end_at_the_work_done_before_it() {
    let daemon = start("since-later");
    worker(&daemon, "w");
    let first = given(&daemon, "w", "one");
    did(&daemon, "w", "one");
    let later = daemon.run(&["send", "w", "", "--mark"]).unwrap().trim().to_owned();
    assert_eq!(since(&daemon, &later, "1"), TIMED_OUT, "nothing was done since");
    let second = given(&daemon, "w", "two");
    assert!(second.parse::<u64>().unwrap() >= later.parse::<u64>().unwrap(), "a mark is a time: {later} then {second}");
    assert_eq!(since(&daemon, &second, "10"), ("w\tdone\tdid two\n".into(), Some(0)), "the done of the second work, not of the first");
    assert_eq!(since(&daemon, &first, "10").0, "w\tdone\tdid two\n", "and asked again from an earlier mark, what it is at now");
}

/// It does nothing more.
#[test]
fn a_session_that_ended_counts_whenever_it_ended() {
    let daemon = start("since-ended");
    worker(&daemon, "w");
    let mark = daemon.run(&["send", "w", "\u{4}", "--mark"]).unwrap();
    daemon.run(&["wait", "w", "--for", "ended", "--timeout", "10"]).unwrap();
    let mark = (mark.trim().parse::<u64>().unwrap() + 600_000).to_string();
    assert_eq!(since(&daemon, &mark, "1").1, Some(124), "ended was not asked for");
    let out = daemon.run(&["wait", "w", "--for", "done,ended", "--since", &mark, "--timeout", "10"]).unwrap();
    assert_eq!(out, "w\tended\t0\n", "with its exit code");
}

#[test]
fn a_wait_for_several_sessions_prints_the_one_that_came_to_a_state() {
    let daemon = start("several");
    for name in ["a", "b", "c d"] {
        worker(&daemon, name);
    }
    let all = ["wait", "a", "b", "c d", "--for", "done,ended", "--timeout"];
    assert_eq!(daemon.ended(&[&all[..], &["1"]].concat()).1, Some(124), "none is done");
    let mark = given(&daemon, "b", "second");
    assert_eq!(daemon.run(&[&all[..], &["10"]].concat()).unwrap(), "b\tdone\tdid second\n", "the one that finished, not the one named first");
    given(&daemon, "c d", "third");
    let rest = ["wait", "a", "c d", "--for", "done,ended", "--since", &mark, "--timeout", "10"];
    assert_eq!(daemon.run(&rest).unwrap(), "c d\tdone\tdid third\n", "a name with a space is one field");
}

/// `a`, which rests, and `b` and `c d`, which are done with `second` and `third`; the wait for
/// one of them.
const SEVERAL: [&str; 8] = ["wait", "a", "b", "c d", "--for", "done,ended", "--timeout", "10"];

fn two_of_three_done(name: &str) -> Daemon {
    let daemon = start(name);
    for name in ["a", "b", "c d"] {
        worker(&daemon, name);
    }
    for (name, work) in [("b", "second"), ("c d", "third")] {
        given(&daemon, name, work);
        did(&daemon, name, work);
    }
    daemon
}

#[test]
fn a_wait_for_several_sessions_prints_a_line_for_each_that_is_at_a_state() {
    let daemon = two_of_three_done("several-lines");
    assert_eq!(daemon.run(&SEVERAL).unwrap(), "b\tdone\tdid second\nc d\tdone\tdid third\n", "in the order named");
    daemon.run(&["kill", "a"]).unwrap();
    assert!(daemon.run(&["wait", "a", "b", "--for", "ended"]).unwrap_err().contains("no session a"), "one that is gone was never seen");
}

/// One that reads the first line and goes, or none.
#[test]
fn a_wait_whose_reader_closed_the_pipe_is_no_failure() {
    let daemon = two_of_three_done("several-closed");
    let mut closed = daemon.cli(&SEVERAL).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    drop(closed.stdout.take());
    let out = finish(closed);
    assert_eq!((text(&out.stderr).as_str(), out.status.code()), ("", Some(0)));
}

/// Workers `a` and `b`, and how a wait for all of them ends.
fn two_workers(name: &str) -> Daemon {
    let daemon = start(name);
    for name in ["a", "b"] {
        worker(&daemon, name);
    }
    daemon
}

fn all(daemon: &Daemon, args: &[&str]) -> (String, Option<i32>) {
    daemon.ended(&[&["wait", "a", "b", "--all"], args].concat())
}

#[test]
fn a_wait_for_all_ends_when_every_session_is_at_rest() {
    let daemon = two_workers("all");
    assert_eq!(all(&daemon, &["--timeout", "10"]), ("a\tidle\t\nb\tidle\t\n".into(), Some(0)));
    let mark = given(&daemon, "b", "one");
    did(&daemon, "b", "one");
    let since = |time| all(&daemon, &["--since", &mark, "--timeout", time]);
    assert_eq!(since("1"), ("a\tidle\t\nb\tdone\tdid one\n".into(), Some(124)), "a did nothing since: what is there when the time runs out");
    given(&daemon, "a", "two");
    assert_eq!(since("10"), ("a\tdone\tdid two\nb\tdone\tdid one\n".into(), Some(0)));
}

#[test]
fn a_wait_for_all_ends_at_once_when_one_ends() {
    let daemon = two_workers("all-ended");
    daemon.run(&["send", "a", "\u{4}"]).unwrap();
    daemon.run(&["wait", "a", "--for", "ended", "--timeout", "10"]).unwrap();
    assert_eq!(all(&daemon, &["--next", "--timeout", "10"]), ("a\tended\t0\nb\tidle\t\n".into(), Some(0)), "b is not waited for");
}
