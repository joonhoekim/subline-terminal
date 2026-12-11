//! `hook claude`, for Claude Code's hooks: what Claude Code does in a session, told as the
//! commands any program has (`status`, `say`, `peers`).

use std::{
    io::Read,
    path::{Path, PathBuf},
};

use serde_json::Value;
use subline_terminal_proto::{self as proto, Activity};

use super::list::{all, own_in};
use super::peers::peers_told;
use super::status::{Note, last_lines, set_own, set_said};

/// What a Claude Code hook event is, in the commands any program can use: `status` (`Some(None)`
/// for `status clear`), `peers` (`Some(true)` for `--changed`), and `say` (empty for none).
#[derive(Debug, PartialEq, Eq)]
pub struct Hook {
    pub status: Option<Option<(Activity, Note)>>,
    pub peers: Option<bool>,
    pub say: Option<String>,
}

const WRITING: &[&str] = &["Edit", "MultiEdit", "Write", "NotebookEdit"];
/// Tools that wait for the person's answer, asked for whatever the permissions say.
const ASKING: &[&str] = &["AskUserQuestion", "ExitPlanMode"];

/// Whether a Claude Code of this entrypoint (`CLAUDE_CODE_ENTRYPOINT`) is the one at the
/// session's terminal: not a `claude -p` run in it, nor an editor's Claude started from it.
pub fn claude_at_terminal(entrypoint: Option<&str>) -> bool {
    entrypoint.is_none_or(|e| e == "cli")
}

pub fn claude_event(input: &Value, here: &Path) -> Hook {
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
            Some(file) => (status(Activity::Busy, Note::Edited(file.to_owned(), here.to_owned())), None),
            None => (status(Activity::Busy, Note::Keep), None),
        },
        "Stop" => (status(Activity::Idle, Note::Keep), None),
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
    let text = |key: &str| input[key].as_str().filter(|t| !t.trim().is_empty()).map(str::to_owned);
    let say = match input["hook_event_name"].as_str().unwrap_or_default() {
        "SessionStart" | "SessionEnd" => Some(String::new()),
        "UserPromptSubmit" => text("prompt").map(|asked| last_lines(&asked).iter().map(|line| format!("› {line}\n")).collect()),
        "Stop" => text("last_assistant_message"),
        "Notification" if matches!(status, Some(Some((Activity::Waiting, _)))) => text("message"),
        _ => None,
    };
    Hook { status, peers, say }
}

/// `hook claude`: the event on stdin, done as `status` and `peers`
/// would. Outside a session, or with no daemon, nothing; it never fails, which would stop the
/// agent.
pub fn run() {
    if proto::env::own_session().is_none() && std::env::var_os(proto::env::NAME_VAR).is_none() {
        return;
    }
    if !claude_at_terminal(std::env::var("CLAUDE_CODE_ENTRYPOINT").ok().as_deref()) {
        return;
    }
    let Ok(list) = all() else { return };
    let mut text = String::new();
    let _ = std::io::stdin().read_to_string(&mut text);
    let input: Value = serde_json::from_str(&text).unwrap_or_default();
    let here = input["cwd"].as_str().map(PathBuf::from).or_else(|| std::env::current_dir().ok()).unwrap_or_default();
    let hook = claude_event(&input, &here);
    if let Some(status) = hook.status {
        let _ = set_own(&list, status);
    }
    if let (Some(said), Some(id)) = (&hook.say, own_in(&list)) {
        let _ = set_said(id, said);
    }
    if let (Some(changed), Ok(list)) = (hook.peers, all()) {
        print!("{}", peers_told(&list, &here, changed));
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn claude_codes_hook_events_are_the_commands_any_program_has() {
        let here = Path::new("/r");
        let event = |v: Value| claude_event(&v, here);
        let status = |state, note| Some(Some((state, note)));
        assert_eq!(
            event(json!({ "hook_event_name": "SessionStart" })),
            Hook { status: status(Activity::Idle, Note::Set(String::new())), peers: Some(false), say: Some(String::new()) }
        );
        assert_eq!(
            event(json!({ "hook_event_name": "UserPromptSubmit", "prompt": "x" })),
            Hook { status: status(Activity::Busy, Note::Set(String::new())), peers: Some(true), say: Some("› x\n".into()) }
        );
        assert_eq!(event(json!({ "hook_event_name": "Stop" })), Hook { status: status(Activity::Idle, Note::Keep), peers: None, say: None });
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
        assert_eq!(event(edit).status, status(Activity::Busy, Note::Edited("/r/a.rs".into(), here.into())));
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
    fn only_the_claude_code_at_the_terminal_tells_the_sessions_status() {
        assert!(claude_at_terminal(Some("cli")));
        assert!(claude_at_terminal(None), "one too old to say");
        for other in ["sdk-cli", "sdk-ts", "claude-vscode", "mcp"] {
            assert!(!claude_at_terminal(Some(other)), "{other}");
        }
    }
}
