//! Sessions made, listed, renamed and ended: `new -d`, `run -d`, `ls`, `names`, `rename` and
//! `kill`.

use std::path::PathBuf;

use subline_terminal_testkit::{daemon::Daemon, has_bash, output, wait};

use crate::helpers::{Cli, id, listed, names, repository, sleeper, start};

#[test]
fn new_makes_a_session_without_a_window_and_numbers_a_name_taken() {
    let daemon = start("new");
    assert_eq!(daemon.run(&["new", "-d", "keep"]), Ok("keep\n".into()));
    assert_eq!(daemon.run(&["new", "--detached", "keep"]), Ok("keep-1\n".into()), "names stay unique");
}

#[test]
fn run_makes_a_session_without_a_window_named_after_its_program() {
    let daemon = start("run");
    daemon.run(&["new", "-d", "shell"]).unwrap();
    let program = sleeper()[0];
    assert_eq!(daemon.run(&[&["run", "-d", "--"], sleeper()].concat()), Ok(format!("{program}\n")));
    let list = daemon.run(&["ls"]).unwrap();
    let states: Vec<(&str, &str)> = list.lines().filter_map(|l| l.split('\t').next().zip(l.split('\t').nth(1))).collect();
    assert_eq!(states, [("shell", "detached"), (program, "detached")]);
}

#[test]
fn a_session_runs_in_the_folder_it_was_made_from() {
    let daemon = start("new-folder");
    daemon.run(&["new", "-d", "s"]).unwrap();
    daemon.run(&["send", "s", if cfg!(windows) { "cd > here\r" } else { "pwd > here\n" }]).unwrap();
    let here = daemon.dir.join("here");
    let shown = wait("the shell", || std::fs::read_to_string(&here).ok().filter(|s| s.ends_with('\n')));
    assert_eq!(PathBuf::from(shown.trim()).canonicalize().unwrap(), daemon.dir.canonicalize().unwrap());
}

#[test]
fn kill_ends_a_session_and_takes_it_off_the_list() {
    let daemon = start("kill");
    for name in ["keep", "keep-1"] {
        daemon.run(&["new", "-d", name]).unwrap();
    }
    daemon.run(&["kill", "keep-1"]).unwrap();
    assert_eq!(names(&daemon), ["keep"]);
}

/// From anywhere in the tree, and with them a session elsewhere whose program said that it works
/// in the tree, as an agent that went into a worktree does.
#[test]
fn kill_tree_ends_the_sessions_of_one_work_tree() {
    if !has_bash() {
        return;
    }
    let daemon = start("kill-tree");
    let repo = repository(&daemon, "repo");
    for (name, dir) in [("in", &repo), ("deeper", &repo.join("src")), ("out", &daemon.dir), ("moved", &daemon.dir)] {
        daemon.bash_session(name, Some(dir));
    }
    assert_eq!(listed(&daemon, "deeper")["tree"], repo.canonicalize().unwrap().to_string_lossy().as_ref());
    daemon.run_in(id(&daemon, "moved"), &["status", "busy", "--dir", repo.to_str().unwrap()]).unwrap();
    let ended = daemon.run(&["kill", "--tree", repo.join("src").to_str().unwrap()]).unwrap();
    let mut ended: Vec<&str> = ended.lines().collect();
    ended.sort();
    assert_eq!(ended, ["deeper", "in", "moved"]);
    assert_eq!(names(&daemon), ["out"], "the session outside the tree is left");
    assert_eq!(daemon.run(&["kill", "--tree", repo.to_str().unwrap()]), Ok(String::new()), "none left there");
}

#[test]
fn kill_tree_of_a_path_in_no_work_tree_is_refused() {
    let daemon = start("kill-no-tree");
    daemon.run(&["new", "-d", "kept"]).unwrap();
    assert!(daemon.run(&["kill", "--tree", daemon.dir.to_str().unwrap()]).unwrap_err().contains("no git work tree"));
    assert_eq!(names(&daemon), ["kept"]);
}

/// The session keeps its number under the new name, and a name another session has is refused
/// rather than numbered.
#[test]
fn rename_names_a_session_and_refuses_a_name_taken() {
    let daemon = start("rename");
    for name in ["a", "b"] {
        daemon.run(&["new", "-d", name]).unwrap();
    }
    let number = id(&daemon, "a");
    assert_eq!(daemon.run(&["rename", "a", "knuth"]), Ok(String::new()));
    assert_eq!(id(&daemon, "knuth"), number, "the same session");
    assert!(daemon.run(&["rename", "knuth", "b"]).unwrap_err().contains("taken"));
    assert!(daemon.run(&["rename", "nothing", "c"]).unwrap_err().contains("nothing"));
    assert_eq!(names(&daemon), ["knuth", "b"], "still knuth");
}

/// What `names COUNT` prints.
fn free(daemon: &Daemon, count: &str) -> Result<Vec<String>, String> {
    daemon.run(&["names", count]).map(|out| out.lines().map(str::to_owned).collect())
}

/// How many names are free, as `names` tells when it is asked for more.
fn how_many_are_free(daemon: &Daemon) -> String {
    let why = free(daemon, "10000").unwrap_err();
    why.split_whitespace().find(|w| w.parse::<usize>().is_ok()).unwrap_or_else(|| panic!("{why}")).to_owned()
}

#[test]
fn names_are_those_no_session_has() {
    let daemon = start("names");
    let one = daemon.run(&["names"]).unwrap();
    assert_eq!(one.lines().count(), 1, "{one}");
    let one = one.trim();
    daemon.run(&["new", "-d", one]).unwrap();
    let left = how_many_are_free(&daemon);
    let rest = free(&daemon, &left).unwrap();
    assert_eq!(rest.len().to_string(), left);
    assert!(!rest.iter().any(|name| name == one), "{one} is taken");
}

#[test]
fn a_session_that_ended_keeps_its_name_until_it_is_taken_off_the_list() {
    let daemon = start("names-ended");
    let left = how_many_are_free(&daemon);
    let ended = free(&daemon, "1").unwrap().remove(0);
    daemon.run(&["run", "-d", "--name", &ended, "--", env!("CARGO_BIN_EXE_subline-terminal"), "--version"]).unwrap();
    daemon.run(&["wait", &ended, "--for", "ended", "--timeout", "10s"]).unwrap();
    assert!(free(&daemon, &left).unwrap_err().contains("names are free"));
    daemon.run(&["kill", &ended]).unwrap();
    assert!(free(&daemon, &left).unwrap().contains(&ended));
}

#[test]
fn names_of_a_count_that_is_none_prints_its_usage() {
    let daemon = start("names-wrong");
    for wrong in ["0", "-1", "two"] {
        assert!(free(&daemon, wrong).unwrap_err().starts_with("usage: subline-terminal names"), "{wrong}");
    }
}

#[test]
fn names_starts_no_daemon() {
    let daemon = start("names-alone");
    let socket = daemon.dir.join("none");
    let alone = output(daemon.cli(&["names", "2"]).env("SUBLINE_TERMINAL_SOCKET", &socket));
    assert!(alone.status.success() && alone.stdout.iter().filter(|b| **b == b'\n').count() == 2, "{alone:?}");
    assert!(!socket.exists());
}

#[test]
fn ls_prints_a_session_under_its_parent_and_the_json_names_the_parent() {
    let daemon = start("ls-tree");
    for name in ["lead", "other", "worker"] {
        daemon.run(&["new", "-d", name]).unwrap();
    }
    let lead = id(&daemon, "lead");
    // Called beside the lead from inside it: no window shows the lead, and it is under it all the same.
    daemon.run_in(lead, &["attach", "--beside", "worker"]).unwrap();
    let list = daemon.run(&["ls"]).unwrap();
    let names: Vec<&str> = list.lines().filter_map(|l| l.split('\t').next()).collect();
    assert_eq!(names, ["lead", "  worker", "other"], "{list}");
    assert_eq!(listed(&daemon, "worker")["parent"].as_u64(), Some(lead));
    assert_eq!(listed(&daemon, "other")["parent"], serde_json::Value::Null);
}

#[test]
fn ls_reports_for_dot_shows_the_childs_status_and_what_it_said() {
    let daemon = start("ls-reports");
    daemon.run(&["new", "-d", "lead"]).unwrap();
    daemon.run(&["new", "-d", "--parent", "lead", "child"]).unwrap();
    let child = id(&daemon, "child");
    daemon.run_in(child, &["status", "busy", "testing"]).unwrap();
    daemon.run_in(child, &["say", "checking"]).unwrap();
    let reports: serde_json::Value = serde_json::from_str(&daemon.run_in(id(&daemon, "lead"), &["ls", "--reports", "."]).unwrap()).unwrap();
    let full = listed(&daemon, "child");
    assert_eq!(reports[1]["status"]["note"], "testing");
    assert_eq!(reports[1]["tail"], serde_json::json!(["checking"]));
    for key in ["id", "parent", "name", "state", "exit_code", "activity", "activity_told", "status", "said_ms", "tail"] {
        assert_eq!(reports[1].get(key), full.get(key), "{key}");
    }
}

#[test]
fn ls_reports_starts_no_daemon_for_a_missing_root() {
    let dir = subline_terminal_testkit::Scratch::new("reports-none");
    let socket = dir.join("sock");
    let out = output(crate::helpers::terminal().args(["ls", "--reports", "missing"]).env("SUBLINE_TERMINAL_SOCKET", &socket));
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty() && crate::helpers::text(&out.stderr).contains("no session missing"), "{out:?}");
    assert!(!socket.exists());
}
