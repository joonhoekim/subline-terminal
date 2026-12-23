//! `capture --json`, with `--watch` too, and `send --key`: a session drawn and answered from
//! outside, without attaching to it.

use std::{
    io::BufRead,
    process::{Child, Stdio},
    sync::mpsc,
    time::Instant,
};

use serde_json::{Value, json};
use subline_terminal_proto::Request;
use subline_terminal_testkit::{WITHIN, daemon::Daemon, wait};

use crate::helpers::{Cli, hot_restart, program, start, window_on};

struct Watch {
    child: Child,
    lines: Option<mpsc::Receiver<Value>>,
}

impl Watch {
    fn start(daemon: &Daemon, name: &str) -> Self {
        let mut child = daemon.cli(&["capture", name, "--json", "--watch"]).stdout(Stdio::piped()).spawn().unwrap();
        let out = std::io::BufReader::new(child.stdout.take().unwrap());
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in out.lines().map_while(Result::ok) {
                if tx.send(serde_json::from_str(&line).unwrap()).is_err() {
                    return;
                }
            }
        });
        Self { child, lines: Some(lines) }
    }

    fn until_text(&self, text: &str) -> Value {
        let by = Instant::now() + WITHIN;
        loop {
            let left = by.saturating_duration_since(Instant::now());
            let screen = self.lines.as_ref().unwrap().recv_timeout(left).unwrap_or_else(|e| panic!("{e} waiting for {text}"));
            if texts(&screen).iter().any(|t| t.contains(text)) {
                return screen;
            }
        }
    }

    fn ends(&mut self) -> Option<i32> {
        wait("the watch to end", || self.child.try_wait().unwrap()).code()
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn texts(screen: &Value) -> Vec<String> {
    let runs = |row: &Value| row["runs"].as_array().unwrap().iter().map(|r| r["text"].as_str().unwrap().to_owned()).collect();
    screen["rows"].as_array().unwrap().iter().map(runs).collect()
}

fn listed(daemon: &Daemon, name: &str) -> Value {
    let list: Value = serde_json::from_str(&daemon.run(&["ls", "--json"]).unwrap()).unwrap();
    list.as_array().unwrap().iter().find(|s| s["name"] == name).unwrap().clone()
}

/// Session `keys`, which writes the first `count` bytes it reads as octal numbers, after `asked`.
/// `dd` ends the input there: an `od` may gather a whole block before it writes (uutils does),
/// and the one of macOS has no `-w`.
fn reads_keys(daemon: &Daemon, asked: &str, count: usize) {
    let path = daemon.dir.join("keys");
    program(&path, &format!("#!/bin/sh\nstty raw -echo\nprintf '{asked}ready\\r\\n'\ndd bs=1 count={count} 2>/dev/null | od -An -v -to1\nsleep 60\n"));
    daemon.run(&["run", "-d", "--name", "keys", "--", path.to_str().unwrap()]).unwrap();
}

#[test]
fn the_screen_is_rows_of_runs_with_their_colours() {
    let daemon = start("json");
    daemon.run(&["run", "-d", "--name", "s", "--", "sh", "-c", "printf 'plain \\033[1;31mred\\033[0m 한글\\n'; sleep 60"]).unwrap();
    let screen = wait("the text", || {
        let screen: Value = serde_json::from_str(&daemon.run(&["capture", "s", "--json"]).unwrap()).unwrap();
        texts(&screen).concat().contains("한글").then_some(screen)
    });
    assert_eq!(
        screen["rows"][0]["runs"],
        json!([{ "text": "plain " }, { "text": "red", "fg": 1, "bold": true }, { "text": " " }, { "text": "한글", "wide": true }])
    );
    assert_eq!((&screen["name"], &screen["cols"], &screen["first"], &screen["full_screen"]), (&json!("s"), &json!(80), &json!(0), &json!(false)));
    assert_eq!(screen["cursor"], json!({ "row": 1, "col": 0 }));
}

#[test]
fn as_many_rows_as_are_asked_for_come_from_the_end() {
    let daemon = start("json-rows");
    daemon.run(&["run", "-d", "--name", "s", "--", "sh", "-c", "seq 100; printf end; sleep 60"]).unwrap();
    wait("the end", || daemon.run(&["capture", "s"]).unwrap().contains("end").then_some(()));
    let screen: Value = serde_json::from_str(&daemon.run(&["capture", "s", "--json", "-n", "3"]).unwrap()).unwrap();
    assert_eq!(texts(&screen), ["99", "100", "end"]);
    assert_eq!(screen["first"], 98, "the rows above are told of");
}

#[test]
fn watching_tells_each_change_and_leaves_the_session_as_it_was() {
    let daemon = start("json-watch");
    daemon.run(&["new", "-d", "s"]).unwrap();
    let mut watch = Watch::start(&daemon, "s");
    wait("output no window saw", || (listed(&daemon, "s")["unseen"] == true).then_some(()));
    daemon.run(&["send", "s", "echo fir''st\n"]).unwrap();
    watch.until_text("first");
    let s = listed(&daemon, "s");
    assert_eq!((&s["windows"], &s["state"], &s["unseen"]), (&json!(0), &json!("detached"), &json!(true)));
    daemon.run(&["send", "s", "stty size; echo sec''ond\n"]).unwrap();
    assert!(texts(&watch.until_text("second")).contains(&"24 80".to_owned()), "its size stays");
    daemon.run(&["kill", "s"]).unwrap();
    assert_eq!(watch.ends(), Some(0));
}

#[test]
fn watching_goes_on_through_a_hot_restart() {
    let daemon = start("json-restart");
    daemon.run(&["new", "-d", "s"]).unwrap();
    let watch = Watch::start(&daemon, "s");
    daemon.run(&["send", "s", "echo be''fore\n"]).unwrap();
    watch.until_text("before");
    hot_restart(&daemon);
    daemon.run(&["send", "s", "echo af''ter\n"]).unwrap();
    watch.until_text("after");
}

#[test]
fn watching_ends_when_nobody_reads_it_though_nothing_changes() {
    let daemon = start("json-unread");
    daemon.run(&["run", "-d", "--name", "s", "--", "sleep", "60"]).unwrap();
    let mut child = daemon.cli(&["capture", "s", "--json", "--watch"]).stdout(Stdio::piped()).spawn().unwrap();
    let mut out = std::io::BufReader::new(child.stdout.take().unwrap());
    out.read_line(&mut String::new()).unwrap();
    drop(out);
    wait("the watch to end", || child.try_wait().unwrap());
}

#[test]
fn no_session_is_an_error() {
    let daemon = start("json-none");
    for args in [&["capture", "none", "--json"][..], &["capture", "none", "--json", "--watch"], &["capture", "#99", "--json", "--watch"]] {
        let err = daemon.run(args).unwrap_err();
        assert!(err.contains("no session"), "{args:?}: {err}");
    }
}

#[test]
fn keys_are_sent_as_the_program_asked_for_them() {
    let daemon = start("keys");
    let wanted = "033 117 101 015 033 011 033 133 132 003";
    reads_keys(&daemon, "\\033[?1h", wanted.split(' ').count());
    wait("the program", || daemon.run(&["capture", "keys"]).unwrap().contains("ready").then_some(()));
    for key in ["up", "enter", "esc", "tab", "shift-tab", "ctrl-c"] {
        daemon.run(&["send", "keys", "--key", key]).unwrap();
    }
    wait("the keys", || {
        let read = daemon.run(&["capture", "keys"]).unwrap();
        read.split_whitespace().collect::<Vec<_>>().join(" ").ends_with(wanted).then_some(())
    });
    assert!(daemon.run(&["send", "keys", "--key", "hyper"]).unwrap_err().contains("no key hyper"));
}

#[test]
fn a_draft_in_the_way_is_told_at_once_with_no_wait() {
    let daemon = start("keys-draft");
    daemon.run(&["run", "-d", "--name", "s", "--", "cat"]).unwrap();
    let mut user = window_on(&daemon, "s");
    user.send(Request::Input("mine".into()));
    user.sessions();
    assert_eq!(daemon.ended(&["send", "s", "phone", "--enter", "--no-wait"]).1, Some(3));
    assert!(!daemon.run(&["capture", "s"]).unwrap().contains("phone"), "nothing is typed");
    assert_eq!(daemon.ended(&["send", "s", "phone", "--enter", "--now"]).1, Some(0));
}
