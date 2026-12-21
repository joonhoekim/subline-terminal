//! `hook claude`: what Claude Code's hooks tell of a session, and what they bring into its
//! prompt's context of the others.

use std::{
    io::{ErrorKind, Write},
    path::PathBuf,
    process::{Output, Stdio},
};

use serde_json::Value;
use subline_terminal_testkit::{daemon::Daemon, output};

use crate::helpers::{Cli, finish, id, listed, repository, said, start, text};

/// Sessions `a` and `b` in the git work tree `repo`: the hooks run in `b`, with `a` at work.
struct Tree {
    daemon: Daemon,
    repo: PathBuf,
    a: u64,
    b: u64,
}

impl Tree {
    fn start(name: &str) -> Self {
        let daemon = start(name);
        let repo = repository(&daemon, "repo");
        for name in ["a", "b"] {
            said(daemon.cli(&["new", "-d", name]).current_dir(&repo)).unwrap();
        }
        let t = Self { repo, a: id(&daemon, "a"), b: id(&daemon, "b"), daemon };
        t.a_says("busy");
        t
    }

    fn a_says(&self, state: &str) {
        self.daemon.run_in(self.a, &["status", state]).unwrap();
    }

    /// What the hook prints at `event` in the session numbered `id`, or outside the sessions.
    fn hook(&self, id: Option<u64>, event: &str) -> String {
        self.hook_with(id, event, "")
    }

    /// As [`Tree::hook`], the event with `more` members.
    fn hook_with(&self, id: Option<u64>, event: &str, more: &str) -> String {
        let mut command = self.daemon.cli(&["hook", "claude"]);
        // As the Claude Code of a session's terminal: the tests may run under another one.
        command.env_remove("CLAUDE_CODE_ENTRYPOINT");
        command.current_dir(&self.repo).stdin(Stdio::piped()).stdout(Stdio::piped());
        if let Some(id) = id {
            command.env("SUBLINE_TERMINAL_ID", id.to_string());
        }
        let mut child = command.spawn().unwrap();
        let event = format!("{{\"hook_event_name\":\"{event}\",\"cwd\":{:?}{more}}}", self.repo.to_string_lossy());
        // Outside a session the hook ends without reading the event: its pipe may be closed by now.
        match child.stdin.take().unwrap().write_all(event.as_bytes()) {
            Err(e) if e.kind() != ErrorKind::BrokenPipe => panic!("{e}"),
            _ => {}
        }
        let out = finish(child);
        assert!(out.status.success());
        text(&out.stdout)
    }

    fn state_of_b(&self) -> Value {
        listed(&self.daemon, "b")["status"]["state"].clone()
    }
}

#[test]
fn the_hooks_tell_what_the_session_does_from_its_start_to_its_end() {
    let t = Tree::start("hook-status");
    for (event, state) in [("SessionStart", "idle"), ("UserPromptSubmit", "busy"), ("Stop", "done")] {
        t.hook(Some(t.b), event);
        assert_eq!(t.state_of_b(), state, "{event}");
    }
    t.hook_with(Some(t.b), "Notification", r#","notification_type":"idle_prompt""#);
    assert_eq!(t.state_of_b(), "done");
    t.hook(Some(t.b), "SessionEnd");
    assert_eq!(listed(&t.daemon, "b")["status"], Value::Null);
}

#[test]
fn a_late_stop_keeps_the_failure_until_the_next_prompt() {
    let t = Tree::start("hook-failure");
    t.hook(Some(t.b), "StopFailure");
    t.hook(Some(t.b), "Stop");
    assert_eq!(t.state_of_b(), "error");
    t.hook(Some(t.b), "UserPromptSubmit");
    assert_eq!(t.state_of_b(), "busy");
    t.hook(Some(t.b), "Stop");
    assert_eq!(t.state_of_b(), "done");
}

#[test]
fn a_session_hears_of_the_others_at_work_when_it_starts_and_then_of_what_changed() {
    let t = Tree::start("hook-peers");
    let told = t.hook(Some(t.b), "SessionStart");
    assert!(told.starts_with("Other subline-terminal sessions work in this git working tree") && told.contains(&format!("a [id {}]", t.a)), "{told}");
    assert_eq!(t.hook(Some(t.b), "UserPromptSubmit"), "", "told once, until it changes");
    assert_eq!(t.hook(Some(t.b), "Stop"), "");
}

#[test]
fn a_session_at_rest_is_told_to_one_that_starts_and_not_at_each_prompt() {
    let t = Tree::start("hook-resting");
    t.a_says("idle");
    assert_eq!(t.hook(Some(t.b), "UserPromptSubmit"), "");
    assert!(t.hook(Some(t.b), "SessionStart").contains(&format!("a [id {}], idle for", t.a)));
}

#[test]
fn a_file_edited_is_the_sessions_note_and_told_to_the_others_at_their_next_prompt() {
    let t = Tree::start("hook-edited");
    t.hook(Some(t.b), "SessionStart");
    let edit = format!(",\"tool_name\":\"Edit\",\"tool_input\":{{\"file_path\":{:?}}}", t.repo.join("src/x.rs").to_string_lossy());
    assert_eq!(t.hook_with(Some(t.a), "PostToolUse", &edit), "");
    assert_eq!(listed(&t.daemon, "a")["status"]["note"], "edited src/x.rs");
    let told = t.hook(Some(t.b), "UserPromptSubmit");
    assert!(told.contains(&format!("a [id {}], busy for", t.a)) && told.contains("(edited src/x.rs)"), "{told}");
}

#[test]
fn a_hook_outside_a_session_says_nothing() {
    let t = Tree::start("hook-outside");
    assert_eq!(t.hook(None, "UserPromptSubmit"), "");
}

/// The conversations a program told before stay behind it.
#[test]
fn the_hooks_conversation_is_the_sessions_newest_and_its_status_is_told_by_a_hook() {
    let t = Tree::start("hook-conversation");
    t.daemon.run_in(t.b, &["status", "busy", "--resume", "agent --resume 7"]).unwrap();
    t.hook_with(Some(t.b), "Stop", ",\"session_id\":\"s1\",\"transcript_path\":\"/t/s1.jsonl\"");
    let b = listed(&t.daemon, "b");
    assert!(b["hook_ms"].is_u64());
    assert_eq!((b["agents"][0]["resume"].as_str(), b["agents"][1]["resume"].as_str()), (Some("claude --resume s1"), Some("agent --resume 7")));
    assert!(t.daemon.run(&["status", "--of", "b", "--why"]).unwrap().contains("told by a hook"));
}

#[test]
fn hook_check_tells_which_events_claude_codes_settings_do_not_call_it_for() {
    let daemon = start("hook-check");
    let config = daemon.dir.join("claude");
    std::fs::create_dir_all(&config).unwrap();
    let check = || -> Output { output(daemon.cli(&["hook", "claude", "--check"]).env("CLAUDE_CONFIG_DIR", &config)) };
    let none = check();
    assert_eq!(none.status.code(), Some(1), "no settings: {none:?}");
    let all: Vec<String> =
        ["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "PostToolUseFailure", "Notification", "Stop", "StopFailure", "SessionEnd"]
            .iter()
            .map(|e| format!("{e:?}: [{{ \"hooks\": [{{ \"type\": \"command\", \"command\": \"subline-terminal hook claude\" }}] }}]"))
            .collect();
    let set = |events: &[String]| std::fs::write(config.join("settings.json"), format!("{{ \"hooks\": {{ {} }} }}", events.join(", "))).unwrap();
    set(&all[1..]);
    let some = check();
    assert_eq!(some.status.code(), Some(1));
    assert!(text(&some.stdout).contains("not set for SessionStart"), "{some:?}");
    set(&all);
    assert_eq!(check().status.code(), Some(0));
}
