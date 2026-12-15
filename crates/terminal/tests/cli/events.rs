//! `events`: a line for each thing that happens to the sessions.

use std::{
    io::BufRead,
    process::{Child, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

use serde_json::Value;
use subline_terminal_testkit::{WITHIN, daemon::Daemon, wait};

use crate::helpers::{Cli, hot_restart, id, start};

/// `events` run on a daemon, its lines read as they come.
struct Events {
    child: Child,
    lines: mpsc::Receiver<Value>,
}

impl Events {
    /// On a daemon with session `a`, once it has the list: what there was when it began is not
    /// told, so `a` is renamed, to `b` and back, until it tells one of those.
    fn start(daemon: &Daemon) -> Self {
        daemon.run(&["run", "-d", "--name", "a", "--", "sleep", "60"]).unwrap();
        let events = Self::spawn(daemon);
        wait("events to have the sessions", || {
            for (from, to) in [("a", "b"), ("b", "a")] {
                daemon.run(&["rename", from, to]).unwrap();
            }
            events.lines.recv_timeout(Duration::from_millis(500)).ok()
        });
        // After all the renames there were.
        daemon.run(&["rename", "a", "lead"]).unwrap();
        events.until("the last rename", |v| v["event"] == "renamed" && v["name"] == "lead");
        events
    }

    fn spawn(daemon: &Daemon) -> Self {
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
        let deadline = Instant::now() + WITHIN;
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
fn events_tells_a_session_renamed_with_the_name_it_had() {
    let daemon = start("events-renamed");
    let events = Events::start(&daemon);
    daemon.run(&["rename", "lead", "other"]).unwrap();
    let renamed = events.until("renamed", is("renamed", "other"));
    assert_eq!(renamed.last().unwrap()["from"], "lead");
}

#[test]
fn events_tells_a_session_made_with_its_program_then_ended_with_its_exit_code_then_gone() {
    let daemon = start("events");
    let events = Events::start(&daemon);
    daemon.run(&["run", "-d", "--name", "e", "--", "sh", "-c", "read line; exit 3"]).unwrap();
    let made = events.until("made", is("made", "e"));
    assert_eq!(made.last().unwrap()["program"], "sh");
    daemon.run(&["send", "e", "go\n"]).unwrap();
    let ended = events.until("ended", is("ended", "e"));
    assert_eq!(ended.last().unwrap()["exit_code"], 3);
    daemon.run(&["kill", "e"]).unwrap();
    events.until("gone", is("gone", "e"));
}

#[test]
fn events_tells_a_session_killed_while_it_ran_as_ended_and_gone() {
    let daemon = start("events-killed");
    let events = Events::start(&daemon);
    daemon.run(&["kill", "lead"]).unwrap();
    let killed = events.until("gone", is("gone", "lead"));
    assert!(killed.iter().any(is("ended", "lead")), "{killed:?}");
}

#[test]
fn events_tells_who_sent_a_message_to_whom_and_never_what_was_sent() {
    let daemon = start("events-message");
    let events = Events::start(&daemon);
    daemon.run(&["run", "-d", "--name", "e", "--", "cat"]).unwrap();
    let (from, to) = (id(&daemon, "lead"), id(&daemon, "e"));
    daemon.run_in(from, &["send", "e", "secret", "--enter"]).unwrap();
    let message = events.until("the message", |v| v["event"] == "message");
    let message = message.last().unwrap();
    assert_eq!(
        (&message["kind"], &message["from"], &message["from_id"], &message["to"], &message["to_id"]),
        (&"typed".into(), &"lead".into(), &from.into(), &"e".into(), &to.into())
    );
    assert!(message.get("text").is_none() && !message.to_string().contains("secret"), "{message}");
}

#[test]
fn events_goes_on_through_a_hot_restart() {
    let daemon = start("events-restart");
    let events = Events::start(&daemon);
    hot_restart(&daemon);
    daemon.run(&["run", "-d", "--name", "after", "--", "sleep", "60"]).unwrap();
    let made = events.until("made after the restart", |v| v["event"] == "made");
    assert_eq!(made.last().unwrap()["name"], "after", "nothing else made by the restart: {made:?}");
}

#[test]
fn events_ends_once_no_daemon_answers() {
    let mut daemon = start("events-ends");
    let mut events = Events::start(&daemon);
    let _ = daemon.child.kill();
    let _ = daemon.child.wait();
    let ended = wait("events to end", || events.child.try_wait().unwrap());
    assert_eq!(ended.code(), Some(1));
    let mut said = String::new();
    std::io::Read::read_to_string(&mut events.child.stderr.take().unwrap(), &mut said).unwrap();
    assert!(said.contains("no daemon"), "{said}");
}
