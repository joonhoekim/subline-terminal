//! Claude Code's hook events (code.claude.com/docs/en/hooks), as the commands any program has.

use std::path::Path;

use serde_json::Value;
use subline_terminal_proto::Activity;

use super::{Hook, asked, beside, text};
use crate::cli::status::{Beside, Note};

/// The events the guide sets the hook for, each with the tools it is for when not all.
pub const EVENTS: &[(&str, Option<&str>)] = &[
    ("SessionStart", None),
    ("UserPromptSubmit", None),
    ("PreToolUse", Some("AskUserQuestion|ExitPlanMode")),
    ("PostToolUse", None),
    ("PostToolUseFailure", Some("AskUserQuestion|ExitPlanMode")),
    ("Notification", None),
    ("Stop", None),
    ("StopFailure", None),
    ("SessionEnd", None),
];

const WRITING: &[&str] = &["Edit", "MultiEdit", "Write", "NotebookEdit"];
/// Tools that wait for the person's answer, asked for whatever the permissions say.
const ASKING: &[&str] = &["AskUserQuestion", "ExitPlanMode"];

/// Whether a Claude Code of this entrypoint (`CLAUDE_CODE_ENTRYPOINT`) is the one at the
/// session's terminal: not a `claude -p` run in it, nor an editor's Claude started from it.
pub fn at_terminal(entrypoint: Option<&str>) -> bool {
    entrypoint.is_none_or(|e| e == "cli")
}

pub fn event(input: &Value, here: &Path) -> Hook {
    let tool = &input["tool_input"];
    let written = input["tool_name"].as_str().filter(|t| WRITING.contains(t)).and(tool["file_path"].as_str().or(tool["notebook_path"].as_str()));
    let status = |state, note| Some(Some((state, note)));
    let (status, peers) = match input["hook_event_name"].as_str().unwrap_or_default() {
        "SessionStart" => (status(Activity::Idle, Note::Set(String::new())), Some(false)),
        "UserPromptSubmit" => (status(Activity::Busy, Note::Set(String::new())), Some(true)),
        "PreToolUse" if input["tool_name"].as_str().is_some_and(|t| ASKING.contains(&t)) => (status(Activity::Waiting, Note::Keep), None),
        // The question or the plan failed: it works on, unless the person stopped it (no Stop
        // comes then).
        "PostToolUseFailure" if input["is_interrupt"].as_bool() == Some(true) => (status(Activity::Idle, Note::Keep), None),
        "PostToolUseFailure" => (status(Activity::Busy, Note::Keep), None),
        "PostToolUse" => match written {
            Some(file) => (status(Activity::Busy, Note::Edited(vec![file.to_owned()], here.to_owned())), None),
            None => (status(Activity::Busy, Note::Keep), None),
        },
        "Stop" => (status(Activity::Done, Note::Keep), None),
        // The turn ended on an error (the API's).
        "StopFailure" => (status(Activity::Error, Note::Keep), None),
        "Notification" => match input["notification_type"].as_str() {
            Some("idle_prompt") => (status(Activity::Idle, Note::Keep), None),
            Some("permission_prompt" | "elicitation_dialog" | "elicitation_url_dialog" | "worker_permission_prompt") | None => {
                (status(Activity::Waiting, Note::Keep), None)
            }
            Some(_) => (None, None),
        },
        "SessionEnd" => (Some(None), None),
        _ => (None, None),
    };
    // Its screen ends in its input box: what was asked while it works, what it answered once
    // it stops, what it asks while it waits.
    let say = match input["hook_event_name"].as_str().unwrap_or_default() {
        "SessionStart" | "SessionEnd" => Some(String::new()),
        "UserPromptSubmit" => asked(input),
        "Stop" => text(input, "last_assistant_message"),
        "Notification" if matches!(status, Some(Some((Activity::Waiting, _)))) => text(input, "message"),
        _ => None,
    };
    Hook { status, peers, say }
}

/// What an event tells beside the status.
pub fn tells_beside(input: &Value) -> Beside {
    beside(input, "claude --resume")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::cli::status::last_lines;

    #[test]
    fn claude_codes_hook_events_are_the_commands_any_program_has() {
        let here = Path::new("/r");
        let event = |v: Value| event(&v, here);
        let status = |state, note| Some(Some((state, note)));
        assert_eq!(
            event(json!({ "hook_event_name": "SessionStart" })),
            Hook { status: status(Activity::Idle, Note::Set(String::new())), peers: Some(false), say: Some(String::new()) }
        );
        assert_eq!(
            event(json!({ "hook_event_name": "UserPromptSubmit", "prompt": "x" })),
            Hook { status: status(Activity::Busy, Note::Set(String::new())), peers: Some(true), say: Some("› x\n".into()) }
        );
        assert_eq!(event(json!({ "hook_event_name": "Stop" })), Hook { status: status(Activity::Done, Note::Keep), peers: None, say: None });
        let stopped = event(json!({ "hook_event_name": "Stop", "last_assistant_message": "Done.\n\n- a\n- b\n" }));
        assert_eq!(stopped.say.as_deref().map(last_lines), Some(vec!["Done.".to_owned(), "- a".into(), "- b".into()]), "what it answered");
        let asks = event(json!({ "hook_event_name": "Notification", "notification_type": "permission_prompt", "message": "Claude needs your permission" }));
        assert_eq!(asks.say.as_deref(), Some("Claude needs your permission"));
        assert_eq!(event(json!({ "hook_event_name": "Notification", "notification_type": "idle_prompt", "message": "waiting" })).say, None);
        assert_eq!(event(json!({ "hook_event_name": "Notification", "notification_type": "permission_prompt" })).status, status(Activity::Waiting, Note::Keep));
        assert_eq!(event(json!({ "hook_event_name": "Notification", "notification_type": "idle_prompt" })).status, status(Activity::Idle, Note::Keep));
        assert_eq!(event(json!({ "hook_event_name": "Notification", "notification_type": "auth_success" })).status, None);
        assert_eq!(event(json!({ "hook_event_name": "SessionEnd" })).status, Some(None));
        assert_eq!(event(json!({})), Hook { status: None, peers: None, say: None });
        let edit = json!({ "hook_event_name": "PostToolUse", "tool_name": "Edit", "tool_input": { "file_path": "/r/a.rs" } });
        assert_eq!(event(edit).status, status(Activity::Busy, Note::Edited(vec!["/r/a.rs".into()], here.into())));
        let read = json!({ "hook_event_name": "PostToolUse", "tool_name": "Read", "tool_input": { "file_path": "/r/a.rs" } });
        assert_eq!(event(read).status, status(Activity::Busy, Note::Keep), "only what writes");
        let tool = |name: &str, tool| event(json!({ "hook_event_name": name, "tool_name": tool })).status;
        assert_eq!(tool("PreToolUse", "AskUserQuestion"), status(Activity::Waiting, Note::Keep));
        assert_eq!(tool("PreToolUse", "ExitPlanMode"), status(Activity::Waiting, Note::Keep));
        assert_eq!(tool("PreToolUse", "Bash"), None);
        assert_eq!(tool("PostToolUseFailure", "ExitPlanMode"), status(Activity::Busy, Note::Keep));
        let stopped = json!({ "hook_event_name": "PostToolUseFailure", "tool_name": "AskUserQuestion", "is_interrupt": true });
        assert_eq!(event(stopped).status, status(Activity::Idle, Note::Keep));
        assert_eq!(event(json!({ "hook_event_name": "StopFailure", "error": "rate_limit" })).status, status(Activity::Error, Note::Keep));
        assert_eq!(
            event(json!({ "hook_event_name": "Notification", "notification_type": "worker_permission_prompt" })).status,
            status(Activity::Waiting, Note::Keep)
        );
    }

    #[test]
    fn a_hook_event_tells_the_folder_the_transcript_and_how_to_resume() {
        let beside = tells_beside(&json!({ "cwd": "/r/wt", "transcript_path": "/t/a.jsonl", "session_id": "abc", "hook_event_name": "Stop" }));
        assert_eq!(beside, Beside { dir: Some("/r/wt".into()), transcript: Some("/t/a.jsonl".into()), resume: Some("claude --resume abc".into()) });
        assert_eq!(tells_beside(&json!({ "hook_event_name": "Stop", "session_id": "" })), Beside::default());
    }

    #[test]
    fn only_the_claude_code_at_the_terminal_tells_the_sessions_status() {
        assert!(at_terminal(Some("cli")));
        assert!(at_terminal(None), "one too old to say");
        for other in ["sdk-cli", "sdk-ts", "claude-vscode", "mcp"] {
            assert!(!at_terminal(Some(other)), "{other}");
        }
    }
}
