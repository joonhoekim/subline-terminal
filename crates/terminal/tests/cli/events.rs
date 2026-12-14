//! `events`, and what `wait` tells of a program that ended or was replaced.

use std::{
    io::BufRead,
    process::{Child, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

use serde_json::Value;
#[cfg(target_os = "linux")]
use subline_terminal_proto::{Act, Request, SessionId};
use subline_terminal_testkit::{daemon::Daemon, output, reinstall, wait};

use super::helpers::*;

/// `subline-terminal ARGS`: its output and its exit code.
fn ended(daemon: &Daemon, args: &[&str]) -> (String, Option<i32>) {
    let out = output(&mut daemon.cli(args));
    (String::from_utf8_lossy(&out.stdout).into_owned(), out.status.code())
}

#[test]
fn wait_tells_the_exit_code_of_a_program_that_ended_and_ends_with_it_when_asked() {
    let daemon = start("wait-exit-code");
    daemon.run(&["run", "-d", "--name", "e", "--", "sh", "-c", "exit 3"]).unwrap();
    wait("it to end", || (listed(&daemon, "e")["exit_code"] == 3).then_some(()));
    assert_eq!(ended(&daemon, &["wait", "e", "--for", "ended"]), ("e\tended\t3\n".into(), Some(0)));
    assert_eq!(ended(&daemon, &["wait", "e", "--for", "ended", "--exit-code"]), ("e\tended\t3\n".into(), Some(3)));
    assert_eq!(ended(&daemon, &["status", "--of", "e"]).0, "e\tended\t3\n", "status --of prints the same line");
    daemon.run(&["run", "-d", "--name", "slow", "--", "sleep", "30"]).unwrap();
    assert_eq!(ended(&daemon, &["wait", "slow", "--for", "ended", "--exit-code", "--timeout", "1"]), (String::new(), Some(124)), "as timeout ends");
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
    let id = SessionId(listed(&daemon, "r")["id"].as_u64().unwrap());
    let mut waiting = daemon.cli(&["wait", "r", "--for", "done,ended", "--timeout", "20"]).stdout(Stdio::piped()).spawn().unwrap();
    wait("the wait to connect", || connected(waiting.id()).then_some(()));
    // A round trip of the daemon's: the wait has had the list by now.
    daemon.run(&["ls"]).unwrap();
    let tells = r#"while :; do "$SUBLINE_TERMINAL_BIN" status done replaced; sleep 0.2; done"#;
    let mut c = daemon.client();
    c.send(Request::numbered(id, Act::Respawn { command: vec!["sh".into(), "-c".into(), tells.into()], cwd: None }));
    wait("the wait to end", || waiting.try_wait().unwrap());
    let out = waiting.wait_with_output().unwrap();
    assert_eq!((String::from_utf8_lossy(&out.stdout).as_ref(), out.status.code()), ("r\tended\t\n", Some(0)));
    wait("the new program to tell", || (listed(&daemon, "r")["status"]["note"] == "replaced").then_some(()));
    assert_eq!(ended(&daemon, &["wait", "r", "--for", "done,ended"]).0, "r\tdone\treplaced\n", "a wait begun after it waits on the new one");
}

/// `events` run on a daemon, its lines read as they come.
struct Events {
    child: Child,
    lines: mpsc::Receiver<Value>,
}

impl Events {
    fn start(daemon: &Daemon) -> Self {
        let mut child = daemon.cli(&["events"]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let out = std::io::BufReader::new(child.stdout.take().unwrap());
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in out.lines().map_while(Result::ok) {
                let _ = tx.send(serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}")));
            }
        });
        Events { child, lines }
    }

    /// The lines up to the first that `f` finds, for up to 10 s; the last is that one.
    fn until(&self, what: &str, f: impl Fn(&Value) -> bool) -> Vec<Value> {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut read = Vec::new();
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            let Ok(line) = self.lines.recv_timeout(left) else { break };
            let found = f(&line);
            read.push(line);
            if found {
                return read;
            }
        }
        panic!("no line for {what} in {read:?}");
    }
}

impl Drop for Events {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn is(event: &str, name: &str) -> impl Fn(&Value) -> bool {
    move |v| v["event"] == event && v["name"] == name
}

#[test]
fn events_prints_a_line_for_each_session_made_renamed_ended_and_gone_and_each_message() {
    let daemon = start("events");
    daemon.run(&["run", "-d", "--name", "a", "--", "sleep", "60"]).unwrap();
    let events = Events::start(&daemon);
    // What there was when it began is not told: renamed until it has the list and tells one.
    let mut names = ["a", "b"].into_iter().cycle();
    let first = wait("events to have the sessions", || {
        let (from, to) = (names.next().unwrap(), names.clone().next().unwrap());
        daemon.run(&["rename", from, to]).unwrap();
        let deadline = Instant::now() + Duration::from_millis(500);
        std::iter::from_fn(|| events.lines.recv_timeout(deadline.saturating_duration_since(Instant::now())).ok()).find(|v| v["event"] == "renamed")
    });
    assert_eq!(first["event"], "renamed", "{first}");
    let a = first["name"].as_str().unwrap().to_owned();
    assert_eq!(first["from"], if a == "a" { "b" } else { "a" });

    daemon.run(&["run", "-d", "--name", "e", "--", "sh", "-c", "read line; exit 3"]).unwrap();
    let made = events.until("made", is("made", "e"));
    assert_eq!(made.last().unwrap()["program"], "sh");
    let (from, to) = (listed(&daemon, &a)["id"].as_u64().unwrap(), listed(&daemon, "e")["id"].as_u64().unwrap());
    let sent = output(daemon.cli(&["send", "e", "go", "--enter"]).env("SUBLINE_TERMINAL_ID", from.to_string()));
    assert!(sent.status.success(), "{}", String::from_utf8_lossy(&sent.stderr));
    let message = events.until("the message", |v| v["event"] == "message");
    let message = message.last().unwrap();
    assert_eq!(
        (&message["kind"], &message["from"], &message["from_id"], &message["to"], &message["to_id"]),
        (&"typed".into(), &a.as_str().into(), &from.into(), &"e".into(), &to.into())
    );
    assert!(message.get("text").is_none() && !message.to_string().contains("go"), "never what was sent: {message}");
    let ended = events.until("ended", is("ended", "e"));
    assert_eq!(ended.last().unwrap()["exit_code"], 3);
    daemon.run(&["kill", "e"]).unwrap();
    events.until("gone", is("gone", "e"));
    daemon.run(&["kill", &a]).unwrap();
    let killed = events.until("gone", is("gone", &a));
    assert!(killed.iter().any(is("ended", &a)), "killed while it ran: {killed:?}");
}

#[test]
fn events_goes_on_through_a_hot_restart_and_ends_once_no_daemon_answers() {
    let mut daemon = start("events-restart");
    daemon.run(&["run", "-d", "--name", "a", "--", "sleep", "60"]).unwrap();
    let mut events = Events::start(&daemon);
    let mut names = ["a", "b"].into_iter().cycle();
    wait("events to have the sessions", || {
        let (from, to) = (names.next().unwrap(), names.clone().next().unwrap());
        daemon.run(&["rename", from, to]).unwrap();
        events.lines.recv_timeout(Duration::from_millis(500)).ok()
    });
    let program = daemon.dir.join("subline-terminald-new");
    reinstall(&daemon.program, &program);
    let restarted = output(daemon.cli(&["daemon", "restart"]).env("SUBLINE_TERMINALD", &program));
    assert!(restarted.status.success(), "{}", String::from_utf8_lossy(&restarted.stderr));
    daemon.run(&["run", "-d", "--name", "after", "--", "sleep", "60"]).unwrap();
    let made = events.until("made after the restart", |v| v["event"] == "made");
    assert_eq!(made.last().unwrap()["name"], "after", "nothing else made by the restart: {made:?}");

    let _ = daemon.child.kill();
    let _ = daemon.child.wait();
    let ended = wait("events to end", || events.child.try_wait().unwrap());
    assert_eq!(ended.code(), Some(1));
    let mut said = String::new();
    std::io::Read::read_to_string(&mut events.child.stderr.take().unwrap(), &mut said).unwrap();
    assert!(said.contains("no daemon"), "{said}");
}
