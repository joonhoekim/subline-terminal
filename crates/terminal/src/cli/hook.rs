//! `hook claude`, for Claude Code's hooks: what Claude Code does in a session, told as the
//! commands any program has (`status`, `say`, `peers`); and `hook claude --check`, whether
//! Claude Code's settings call it.

use std::{
    io::Read,
    path::{Path, PathBuf},
};

use serde_json::Value;
use subline_terminal_proto::{self as proto, Activity, Teller};

use super::Result;
use super::list::{all, own_in};
use super::peers::peers_told;
use super::status::{Beside, Note, last_lines, set_own, set_said};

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

/// What a Claude Code hook event tells beside the status: the folder Claude Code works in, its
/// transcript, and the command that opens the conversation again.
pub fn claude_beside(input: &Value) -> Beside {
    let text = |key: &str| input[key].as_str().filter(|t| !t.is_empty());
    Beside {
        dir: text("cwd").map(PathBuf::from),
        transcript: text("transcript_path").map(str::to_owned),
        resume: text("session_id").map(|id| format!("claude --resume {id}")),
    }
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
        let _ = set_own(&list, status, Teller::Hook, claude_beside(&input));
    }
    if let (Some(said), Some(id)) = (&hook.say, own_in(&list)) {
        let _ = set_said(id, said);
    }
    if let (Some(changed), Ok(list)) = (hook.peers, all()) {
        print!("{}", peers_told(&list, &here, changed));
    }
}

/// The hook events the guide sets `hook claude` for.
const EVENTS: &[&str] =
    &["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "PostToolUseFailure", "Notification", "Stop", "StopFailure", "SessionEnd"];

/// Of [`EVENTS`], those Claude Code's `settings` do not call `subline-terminal hook claude` at.
pub fn missing_hooks(settings: &Value) -> Vec<&'static str> {
    let calls = |entry: &Value| {
        let hooks = entry["hooks"].as_array().into_iter().flatten();
        hooks.filter_map(|h| h["command"].as_str()).any(|c| c.contains("subline-terminal") && c.contains("hook claude"))
    };
    let set = |event: &str| settings["hooks"][event].as_array().is_some_and(|entries| entries.iter().any(calls));
    EVENTS.iter().copied().filter(|e| !set(e)).collect()
}

/// Claude Code's user settings: in `$CLAUDE_CONFIG_DIR`, else `~/.claude`.
fn settings_file() -> Option<PathBuf> {
    let dir = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).or_else(|| std::env::home_dir().map(|h| h.join(".claude")))?;
    Some(dir.join("settings.json"))
}

/// `hook claude --check`: says which events Claude Code's user settings do not call `hook
/// claude` at; 0 when it is called at all of them, else 1.
pub fn check() -> Result<i32> {
    let path = settings_file().ok_or("no home folder")?;
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) => {
            println!("{}: {e}: no hook is set", path.display());
            return Ok(1);
        }
    };
    let settings: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    match missing_hooks(&settings)[..] {
        [] => {
            println!("{}: hook claude is set for every event", path.display());
            Ok(0)
        }
        ref missing => {
            println!("{}: hook claude is not set for {} (the guide's \"Claude Code\" has the settings)", path.display(), missing.join(", "));
            Ok(1)
        }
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
    fn a_hook_event_tells_the_folder_the_transcript_and_how_to_resume() {
        let beside = claude_beside(&json!({ "cwd": "/r/wt", "transcript_path": "/t/a.jsonl", "session_id": "abc", "hook_event_name": "Stop" }));
        assert_eq!(beside, Beside { dir: Some("/r/wt".into()), transcript: Some("/t/a.jsonl".into()), resume: Some("claude --resume abc".into()) });
        assert_eq!(claude_beside(&json!({ "hook_event_name": "Stop", "session_id": "" })), Beside::default());
    }

    #[test]
    fn the_check_names_the_events_whose_hook_is_not_set() {
        let hook = |command: &str| json!([{ "matcher": "", "hooks": [{ "type": "command", "command": command }] }]);
        let all: serde_json::Map<String, Value> = EVENTS.iter().map(|e| (e.to_string(), hook("subline-terminal hook claude"))).collect();
        assert_eq!(missing_hooks(&json!({ "hooks": all.clone() })), Vec::<&str>::new());
        let mut some = all.clone();
        some.remove("Stop");
        some.insert("SessionEnd".into(), hook("other-tool hook"));
        some.insert("Notification".into(), hook("/nix/store/x/bin/subline-terminal hook claude"));
        assert_eq!(missing_hooks(&json!({ "hooks": some })), ["Stop", "SessionEnd"]);
        assert_eq!(missing_hooks(&json!({})), EVENTS);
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
