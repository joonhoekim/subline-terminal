//! `lock` and `locks`: a command run holding a lock, those after it waiting their turn, and
//! the locks as `locks` and `ls --json` show them.

use std::{
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Output, Stdio},
};

use subline_terminal_testkit::{daemon::Daemon, output, poll, wait};

use crate::helpers::{Cli, finish, hot_restart, id, listed, start, text};

/// A shell line that marks it has begun, by the file `begun`, and ends once the file `go` is
/// there, or once their folder is gone (the test ended without making `go`).
fn held_until(begun: &Path, go: &Path) -> String {
    let dir = go.parent().expect("a folder").display();
    format!("touch '{}'; while [ ! -e '{}' ] && [ -d '{dir}' ]; do sleep 0.05; done", begun.display(), go.display())
}

/// A `lock` a test started, ended with the test however it ends: `go` is made, so that a
/// command held by [`held_until`] ends, and the process is killed and waited for.
struct Started {
    child: Option<Child>,
    go: PathBuf,
}

impl Started {
    fn spawn(command: &mut Command, go: &Path) -> Self {
        Self { child: Some(command.spawn().unwrap()), go: go.to_owned() }
    }

    fn id(&self) -> u32 {
        self.child.as_ref().expect("running").id()
    }

    fn wait(&mut self) -> ExitStatus {
        self.output().status
    }

    fn output(&mut self) -> Output {
        finish(self.child.take().expect("running"))
    }

    fn kill(&mut self) {
        let mut child = self.child.take().expect("running");
        child.kill().unwrap();
        child.wait().unwrap();
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        let _ = std::fs::write(&self.go, "");
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn locks(daemon: &Daemon) -> serde_json::Value {
    serde_json::from_str(&daemon.run(&["locks", "--json"]).unwrap()).unwrap()
}

/// `lock bench -- sh -c LINE`.
fn bench(daemon: &Daemon, line: &str) -> Command {
    daemon.cli(&["lock", "bench", "--", "sh", "-c", line])
}

/// The lock `bench` held, and the next in turn waiting: its command makes the file `second`.
struct Queue {
    first: Started,
    after: Started,
    go: PathBuf,
    second: PathBuf,
}

impl Queue {
    fn start(daemon: &Daemon) -> Self {
        let (begun, go, second) = (daemon.dir.join("begun"), daemon.dir.join("go"), daemon.dir.join("second"));
        let first = Started::spawn(bench(daemon, &held_until(&begun, &go)).stderr(Stdio::piped()), &go);
        wait("the first to run", || begun.exists().then_some(()));
        let after = Started::spawn(bench(daemon, &format!("touch '{}'", second.display())).stderr(Stdio::piped()), &go);
        poll("the second waiting", || {
            let l = locks(daemon);
            if l[0]["waiters"].as_array().is_some_and(|w| w.len() == 1) { Ok(()) } else { Err(l.to_string()) }
        });
        Self { first, after, go, second }
    }
}

#[test]
fn lock_ends_as_its_command_did_and_leaves_nothing_held() {
    let daemon = start("lock");
    let code = |args: &[&str]| daemon.ended(args).1;
    assert_eq!(code(&["lock", "bench", "--", "sh", "-c", "exit 3"]), Some(3));
    assert_eq!(code(&["lock", "bench", "--", "no-such-program-here"]), Some(127));
    assert_eq!(locks(&daemon), serde_json::json!([]));
}

#[test]
fn a_lock_is_taken_by_the_next_in_turn_once_the_first_lets_go() {
    let daemon = start("lock_turns");
    let mut queue = Queue::start(&daemon);
    assert!(!queue.second.exists(), "the second waits");
    std::fs::write(&queue.go, "").unwrap();
    assert!(queue.first.wait().success());
    assert!(queue.after.wait().success());
    assert!(queue.second.exists());
}

#[test]
fn a_lock_not_taken_in_time_ends_with_124_and_says_who_holds_it() {
    let daemon = start("lock_timeout");
    let _queue = Queue::start(&daemon);
    let out = output(&mut daemon.cli(&["lock", "bench", "--timeout", "200ms", "--", "true"]));
    assert_eq!(out.status.code(), Some(124));
    assert!(text(&out.stderr).contains("waiting for bench, held by a process outside the sessions"), "{out:?}");
}

#[test]
fn locks_lists_a_lock_with_its_holder_and_who_waits() {
    let daemon = start("lock_list");
    let queue = Queue::start(&daemon);
    let listed = locks(&daemon);
    assert_eq!(listed[0]["name"], "bench");
    assert_eq!(listed[0]["holder"]["pid"], queue.first.id());
    assert_eq!(listed[0]["holder"]["session"], serde_json::Value::Null, "it runs outside the sessions");
    let text = daemon.run(&["locks"]).unwrap();
    assert!(text.starts_with("bench  held by a process outside the sessions") && text.contains("\n  waiting: "), "{text}");
}

#[test]
fn a_lock_shows_on_the_session_it_runs_in_and_goes_when_its_command_is_killed() {
    let daemon = start("lock_session");
    daemon.run(&["new", "-d", "s"]).unwrap();
    let (begun, go) = (daemon.dir.join("begun"), daemon.dir.join("go"));
    let mut held = Started::spawn(bench(&daemon, &held_until(&begun, &go)).env("SUBLINE_TERMINAL_ID", id(&daemon, "s").to_string()), &go);
    wait("it to run", || begun.exists().then_some(()));
    let session = listed(&daemon, "s");
    assert_eq!(session["locks"][0]["name"], "bench");
    assert_eq!(session["locks"][0]["held"], true);
    assert!(daemon.run(&["locks"]).unwrap().starts_with("bench  held by s [id "));

    held.kill();
    poll("the lock let go", || {
        let l = locks(&daemon);
        if l == serde_json::json!([]) { Ok(()) } else { Err(l.to_string()) }
    });
    assert_eq!(listed(&daemon, "s")["locks"], serde_json::json!([]));
}

fn terminate(held: &Started) {
    // Safety: the process is this test's child, not waited for yet.
    assert_eq!(unsafe { libc::kill(held.id() as i32, libc::SIGTERM) }, 0);
}

/// The command traps SIGTERM and takes its time to end: the lock is held until it has.
#[test]
fn a_lock_asked_to_end_passes_it_to_its_command_and_lets_go_once_that_ended() {
    let daemon = start("lock_term");
    let (begun, go, told) = (daemon.dir.join("begun"), daemon.dir.join("go"), daemon.dir.join("told"));
    let line = format!("trap \"touch '{}'\" TERM; {}; exit 7", told.display(), held_until(&begun, &go));
    let mut held = Started::spawn(&mut bench(&daemon, &line), &go);
    wait("it to run", || begun.exists().then_some(()));
    terminate(&held);
    wait("the command to be told", || told.exists().then_some(()));
    assert_eq!(locks(&daemon)[0]["holder"]["pid"], held.id(), "held while the command cleans up");
    std::fs::write(&go, "").unwrap();
    assert_eq!(held.wait().code(), Some(7));
    assert_eq!(locks(&daemon), serde_json::json!([]));
}

#[test]
fn a_lock_whose_command_a_signal_ended_ends_as_that_did() {
    let daemon = start("lock_signal");
    let (begun, go) = (daemon.dir.join("begun"), daemon.dir.join("go"));
    let mut held = Started::spawn(&mut bench(&daemon, &held_until(&begun, &go)), &go);
    wait("it to run", || begun.exists().then_some(()));
    terminate(&held);
    assert_eq!(held.wait().code(), Some(128 + libc::SIGTERM));
}

#[test]
fn a_lock_held_and_a_place_waited_in_go_on_through_a_hot_restart() {
    let daemon = start("lock_hot_restart");
    let Queue { mut first, mut after, go, second } = Queue::start(&daemon);
    hot_restart(&daemon);
    let mut stranger = Started::spawn(daemon.cli(&["lock", "bench", "--", "true"]).stderr(Stdio::null()), &go);
    poll("both back in their places, the newcomer after them", || {
        let l = locks(&daemon);
        let pids: Vec<_> = l[0]["waiters"].as_array().into_iter().flatten().map(|w| w["pid"].clone()).collect();
        let back = l[0]["holder"]["pid"] == first.id() && pids == [after.id(), stranger.id()];
        if back && l[0]["waiters"][0]["since_ms"].as_u64().is_some() { Ok(()) } else { Err(l.to_string()) }
    });
    assert!(!second.exists());
    std::fs::write(&go, "").unwrap();
    let (first, after) = (first.output(), after.output());
    assert!(first.status.success() && after.status.success());
    assert!(!text(&first.stderr).contains("lost"), "the holder took its lock back: {first:?}");
    assert!(!text(&after.stderr).contains("lost"), "{after:?}");
    assert!(second.exists());
    assert!(stranger.wait().success());
}
