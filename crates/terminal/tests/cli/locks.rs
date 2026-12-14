//! `lock` and `locks`: a command run holding a lock, those after it waiting their turn, and
//! the locks as `locks` and `ls --json` show them.

use std::{path::Path, process::Stdio};

use subline_terminal_testkit::{output, poll, wait};

use super::helpers::*;

/// A shell line that marks it has begun, by the file `begun`, and ends once the file `go` is
/// there.
fn held_until(begun: &Path, go: &Path) -> String {
    format!("touch '{}'; while [ ! -e '{}' ]; do sleep 0.05; done", begun.display(), go.display())
}

fn locks(daemon: &subline_terminal_testkit::daemon::Daemon) -> serde_json::Value {
    serde_json::from_str(&daemon.run(&["locks", "--json"]).unwrap()).unwrap()
}

#[test]
fn lock_runs_its_command_holding_the_lock_and_those_after_wait_their_turn() {
    let daemon = start("lock_turns");
    let code = |args: &[&str]| output(&mut daemon.cli(args)).status.code();
    assert_eq!(code(&["lock", "bench", "--", "sh", "-c", "exit 3"]), Some(3), "it ends as its command did");
    assert_eq!(code(&["lock", "bench", "--", "no-such-program-here"]), Some(127));
    assert_eq!(locks(&daemon), serde_json::json!([]), "nothing is left held");

    let (begun, go, second) = (daemon.dir.join("begun"), daemon.dir.join("go"), daemon.dir.join("second"));
    let mut first = daemon.cli(&["lock", "bench", "--", "sh", "-c", &held_until(&begun, &go)]).spawn().unwrap();
    wait("the first to run", || begun.exists().then_some(()));
    let listed = locks(&daemon);
    assert_eq!(listed[0]["name"], "bench");
    assert_eq!(listed[0]["holder"]["pid"], first.id());
    assert_eq!(listed[0]["holder"]["session"], serde_json::Value::Null, "it runs outside the sessions");

    let touch = format!("touch '{}'", second.display());
    let mut after = daemon.cli(&["lock", "bench", "--", "sh", "-c", &touch]).stderr(Stdio::piped()).spawn().unwrap();
    poll("the second waiting", || {
        let l = locks(&daemon);
        if l[0]["waiters"].as_array().is_some_and(|w| w.len() == 1) { Ok(()) } else { Err(l.to_string()) }
    });
    let out = output(&mut daemon.cli(&["lock", "bench", "--timeout", "1", "--", "true"]));
    assert_eq!(out.status.code(), Some(124), "not taken in time");
    assert!(String::from_utf8_lossy(&out.stderr).contains("waiting for bench, held by a process outside the sessions"), "{out:?}");
    let text = daemon.run(&["locks"]).unwrap();
    assert!(text.starts_with("bench  held by a process outside the sessions") && text.contains("\n  waiting: "), "{text}");
    assert!(!second.exists(), "the second waits");

    std::fs::write(&go, "").unwrap();
    assert!(first.wait().unwrap().success());
    assert!(after.wait().unwrap().success());
    assert!(second.exists(), "the second ran once the first let go");
}

#[test]
fn a_lock_shows_on_the_session_it_runs_in_and_goes_when_its_command_is_killed() {
    let daemon = start("lock_session");
    daemon.bash_session("s", None);
    let id = listed(&daemon, "s")["id"].as_u64().unwrap().to_string();
    let (begun, go) = (daemon.dir.join("begun"), daemon.dir.join("go"));
    let mut held = daemon.cli(&["lock", "bench", "--", "sh", "-c", &held_until(&begun, &go)]).env("SUBLINE_TERMINAL_ID", &id).spawn().unwrap();
    wait("it to run", || begun.exists().then_some(()));
    let session = listed(&daemon, "s");
    assert_eq!(session["locks"][0]["name"], "bench");
    assert_eq!(session["locks"][0]["held"], true);
    assert!(daemon.run(&["locks"]).unwrap().starts_with("bench  held by s [id "));

    held.kill().unwrap();
    held.wait().unwrap();
    poll("the lock let go", || {
        let l = locks(&daemon);
        if l == serde_json::json!([]) { Ok(()) } else { Err(l.to_string()) }
    });
    assert_eq!(listed(&daemon, "s")["locks"], serde_json::json!([]));
    std::fs::write(&go, "").unwrap();
}

#[test]
fn a_lock_held_and_a_place_waited_in_go_on_through_a_hot_restart() {
    let daemon = start("lock_hot_restart");
    let (begun, go, second) = (daemon.dir.join("begun"), daemon.dir.join("go"), daemon.dir.join("second"));
    let first = daemon.cli(&["lock", "bench", "--", "sh", "-c", &held_until(&begun, &go)]).stderr(Stdio::piped()).spawn().unwrap();
    wait("the first to run", || begun.exists().then_some(()));
    let touch = format!("touch '{}'", second.display());
    let after = daemon.cli(&["lock", "bench", "--", "sh", "-c", &touch]).stderr(Stdio::piped()).spawn().unwrap();
    poll("the second waiting", || {
        let l = locks(&daemon);
        if l[0]["waiters"].as_array().is_some_and(|w| w.len() == 1) { Ok(()) } else { Err(l.to_string()) }
    });

    let program = daemon.dir.join("subline-terminald");
    subline_terminal_testkit::reinstall(&daemon.program, &program);
    assert!(output(daemon.cli(&["daemon", "restart"]).env("SUBLINE_TERMINALD", &program)).status.success());
    let mut stranger = daemon.cli(&["lock", "bench", "--", "true"]).stderr(Stdio::null()).spawn().unwrap();
    poll("both back in their places, the newcomer after them", || {
        let l = locks(&daemon);
        let pids: Vec<_> = l[0]["waiters"].as_array().into_iter().flatten().map(|w| w["pid"].clone()).collect();
        let back = l[0]["holder"]["pid"] == first.id() && pids == [after.id(), stranger.id()];
        if back && l[0]["waiters"][0]["since_ms"].as_u64().is_some() { Ok(()) } else { Err(l.to_string()) }
    });
    assert!(!second.exists());
    std::fs::write(&go, "").unwrap();
    let (first, after) = (first.wait_with_output().unwrap(), after.wait_with_output().unwrap());
    assert!(first.status.success() && after.status.success());
    assert!(!String::from_utf8_lossy(&first.stderr).contains("lost"), "the holder took its lock back: {first:?}");
    assert!(!String::from_utf8_lossy(&after.stderr).contains("lost"), "{after:?}");
    assert!(second.exists());
    assert!(stranger.wait().unwrap().success());
}
