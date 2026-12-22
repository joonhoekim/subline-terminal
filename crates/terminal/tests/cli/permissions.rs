//! `permissions` and `answer`: what an agent's hook holds for an answer, answered from another
//! session, once the settings say so.

use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, Stdio},
};

use serde_json::{Value, json};
use subline_terminal_proto::env::AGENT_TOOL_VARS;
use subline_terminal_testkit::{daemon::Daemon, output, wait};

use crate::helpers::{Cli, finish, hot_restart, id, listed, settings, start, text};

/// Sessions `lead` and `member`, with requests held.
fn holding(name: &str) -> (Daemon, u64, u64) {
    let daemon = start(name);
    std::fs::write(settings(&daemon), "[agents]\nhold_permissions = true\n").unwrap();
    for name in ["lead", "member"] {
        daemon.run(&["new", "-d", name]).unwrap();
    }
    let (lead, member) = (id(&daemon, "lead"), id(&daemon, "member"));
    (daemon, lead, member)
}

/// Claude Code's hook started in session `of` at a PermissionRequest for `tool` with `input`.
fn asks(daemon: &Daemon, of: u64, tool: &str, input: &Value) -> Child {
    let suggestions = json!([
        { "type": "addDirectories", "directories": ["/x"], "destination": "session" },
        { "type": "setMode", "mode": "acceptEdits", "destination": "session" },
    ]);
    let event =
        json!({ "hook_event_name": "PermissionRequest", "tool_name": tool, "tool_input": input, "permission_suggestions": suggestions, "cwd": "/work/build" });
    let mut command = daemon.cli(&["hook", "claude"]);
    command.env_remove("CLAUDE_CODE_ENTRYPOINT").env("SUBLINE_TERMINAL_ID", of.to_string());
    for var in AGENT_TOOL_VARS {
        command.env_remove(var);
    }
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(event.to_string().as_bytes()).unwrap();
    child
}

fn pending(daemon: &Daemon) -> Vec<Value> {
    serde_json::from_str(&daemon.run(&["permissions", "--json"]).unwrap()).unwrap()
}

/// The one request held, once it is.
fn held(daemon: &Daemon) -> Value {
    wait("the request held", || pending(daemon).into_iter().next())
}

/// What the hook returned: its decision.
fn decision(hook: Child) -> Value {
    let out = finish(hook);
    assert!(out.status.success());
    let printed: Value = serde_json::from_slice(&out.stdout).unwrap();
    printed["hookSpecificOutput"]["decision"].clone()
}

#[test]
fn a_permission_is_answered_from_another_session_with_the_choice_named() {
    let (daemon, lead, member) = holding("ask-answer");
    let hook = asks(&daemon, member, "Bash", &json!({ "command": "make install" }));
    let p = held(&daemon);
    let number = p["id"].to_string();
    assert_eq!((&p["session_name"], &p["input"]["command"], p["always"].as_array().unwrap().len()), (&json!("member"), &json!("make install"), 2));
    assert_eq!(p["cwd"], if cfg!(unix) { json!("/work/build") } else { Value::Null });
    let row = listed(&daemon, "member");
    assert_eq!((&row["permissions"], &row["status"]["state"]), (&json!([p["id"]]), &json!("waiting")));
    assert!(daemon.run(&["permissions"]).unwrap().contains(r#""command": "make install""#));
    assert_eq!(daemon.run(&["permissions"]).unwrap().contains("\n  in /work/build\n"), cfg!(unix));

    assert!(daemon.run_in(member, &["answer", &number, "allow"]).unwrap_err().contains("another has to"));
    let which = daemon.run_in(lead, &["answer", &number, "always"]).unwrap_err();
    assert!(which.contains("always 2: change the permission mode"), "{which}");
    daemon.run_in(lead, &["answer", &number, "always", "1"]).unwrap();
    let decided = decision(hook);
    assert_eq!(decided["behavior"], "allow");
    assert_eq!(decided["updatedPermissions"], json!([{ "type": "addDirectories", "directories": ["/x"], "destination": "session" }]));
    assert!(daemon.run_in(lead, &["answer", &number, "allow"]).unwrap_err().contains(&format!("no request {number}")));

    let hook = asks(&daemon, member, "Bash", &json!({ "command": "rm x" }));
    daemon.run_in(lead, &["answer", &held(&daemon)["id"].to_string(), "deny", "not", "now"]).unwrap();
    assert_eq!(decision(hook), json!({ "behavior": "deny", "message": "not now" }));
}

#[test]
fn a_question_is_answered_with_an_option_or_other_words() {
    let (daemon, lead, member) = holding("ask-question");
    let input = json!({ "questions": [{ "question": "Which?", "options": [{ "label": "Red" }] }, { "question": "Sizes?", "multiSelect": true }] });
    let hook = asks(&daemon, member, "AskUserQuestion", &input);
    let number = held(&daemon)["id"].to_string();
    assert!(daemon.run_in(lead, &["answer", &number, "allow"]).unwrap_err().contains("it asks a question"));
    assert!(daemon.run_in(lead, &["answer", &number, "choose", "Red"]).unwrap_err().contains("2 questions"));
    daemon.run_in(lead, &["answer", &number, "choose", "a dark one", r#"["S","M"]"#]).unwrap();
    assert_eq!(decision(hook)["updatedInput"]["answers"], json!({ "Which?": "a dark one", "Sizes?": "S, M" }));
}

#[test]
fn nothing_is_held_until_the_settings_say_so() {
    let (daemon, _, member) = holding("ask-off");
    std::fs::write(settings(&daemon), "").unwrap();
    let out = finish(asks(&daemon, member, "Bash", &json!({ "command": "x" })));
    assert_eq!(text(&out.stdout), "", "no decision: the agent asks as it would");
    assert_eq!(listed(&daemon, "member")["status"]["state"], "waiting");
    let list = output(&mut daemon.cli(&["permissions"]));
    assert!(text(&list.stderr).contains("agents.hold_permissions is off"));
}

#[test]
fn a_request_that_is_the_users_is_not_answered_from_a_session() {
    let (daemon, lead, member) = holding("ask-user");
    std::fs::write(settings(&daemon), "[agents]\nhold_permissions = true\nanswers = \"user\"\n").unwrap();
    let hook = asks(&daemon, member, "Bash", &json!({ "command": "x" }));
    let number = held(&daemon)["id"].to_string();
    assert!(daemon.run_in(lead, &["answer", &number, "allow"]).unwrap_err().contains("the user's to answer"));
    daemon.run(&["answer", &number, "allow"]).unwrap();
    assert_eq!(decision(hook)["behavior"], "allow");
}

#[test]
fn a_request_is_over_when_the_agents_hook_tells_it_went_on() {
    let (daemon, _, member) = holding("ask-went-on");
    let hook = asks(&daemon, member, "Bash", &json!({ "command": "x" }));
    held(&daemon);
    let mut command = daemon.cli(&["hook", "claude"]);
    command.env_remove("CLAUDE_CODE_ENTRYPOINT").env("SUBLINE_TERMINAL_ID", member.to_string());
    let mut ran = command.stdin(Stdio::piped()).spawn().unwrap();
    ran.stdin.take().unwrap().write_all(br#"{"hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"x"}}"#).unwrap();
    assert!(finish(ran).status.success());
    assert_eq!(text(&finish(hook).stdout), "");
    assert!(pending(&daemon).is_empty());
}

#[cfg(unix)]
#[test]
fn a_watcher_ends_with_what_read_it_though_nothing_is_asked() {
    let (daemon, ..) = holding("ask-unread");
    let mut child = daemon.cli(&["permissions", "--watch"]).stdout(Stdio::piped()).spawn().unwrap();
    drop(child.stdout.take());
    let ended = wait("the watcher to end", || child.try_wait().unwrap());
    assert!(ended.success());
}

/// Lines of `permissions --watch`, ended with this.
struct Watch(Child, BufReader<std::process::ChildStdout>);

impl Watch {
    fn next(&mut self) -> Value {
        let mut line = String::new();
        self.1.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("{line:?}: {e}"))
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_watcher_is_told_each_request_and_how_it_ended_through_a_hot_restart() {
    let (daemon, lead, member) = holding("ask-watch");
    let hook = asks(&daemon, member, "Bash", &json!({ "command": "x" }));
    let number = held(&daemon)["id"].clone();
    let mut child = daemon.cli(&["permissions", "--watch"]).stdout(Stdio::piped()).spawn().unwrap();
    let out = BufReader::new(child.stdout.take().unwrap());
    let mut watch = Watch(child, out);
    let first = watch.next();
    assert_eq!((&first["event"], &first["id"], &first["tool"]), (&json!("pending"), &number, &json!("Bash")));
    if cfg!(unix) {
        hot_restart(&daemon);
        wait("the hook holding on under its number", || pending(&daemon).iter().any(|p| p["id"] == number).then_some(()));
    }
    // Told of another, the watcher is with the new daemon: what ends before that, it does not
    // know how. The first may be over and back until then, when the watcher was there before
    // the hook.
    let other = asks(&daemon, member, "Bash", &json!({ "command": "y" }));
    let second = std::iter::repeat_with(|| watch.next()).find(|e| e["event"] == "pending" && e["id"] != number).unwrap();
    for (number, hook) in [(&number, hook), (&second["id"], other)] {
        daemon.run_in(lead, &["answer", &number.to_string(), "allow"]).unwrap();
        assert_eq!(decision(hook)["behavior"], "allow");
        assert_eq!(watch.next(), json!({ "event": "over", "id": number, "how": "allowed" }));
    }
}
