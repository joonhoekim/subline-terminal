//! What OpenCode's plugin (`opencode.js`) tells, as the commands any program has. The names
//! are those of the events of OpenCode's own (`@opencode/plugin` 2.6.6, run in 2.5.1), and
//! `start` and `end` the plugin's.

use std::path::Path;

use serde_json::Value;
use subline_terminal_proto::Activity;

use super::{Hook, does, text};

/// The plugin, which runs in OpenCode's window: its server is shared by the windows, and does
/// not know which session shows a conversation.
pub const PLUGIN: &str = include_str!("opencode.js");

/// What names the folder a plugin for the window.
pub const PACKAGE: &str = "{ \"name\": \"subline-terminal\", \"version\": \"1.0.0\", \"type\": \"module\", \"exports\": { \"./tui\": \"./tui.js\" } }\n";

const WRITING: &[&str] = &["edit", "write", "patch"];

pub fn event(input: &Value, here: &Path) -> Hook {
    let name = input["hook_event_name"].as_str().unwrap_or_default();
    // A subagent's work is the conversation's, its beginning and end are not.
    if input["subagent"] == true && (name.starts_with("session.execution.") || name == "session.inbox.enqueued") {
        return Hook::default();
    }
    match name {
        "start" => Hook { peers: None, ..Hook::starts() },
        "session.inbox.enqueued" => Hook { peers: None, ..Hook::prompted(input) },
        "session.execution.started" | "permission.replied" | "form.replied" | "form.cancelled" => Hook::at(Activity::Busy),
        "session.tool.success" => {
            let wrote = input["tool_name"].as_str().is_some_and(|t| WRITING.contains(&t));
            Hook::wrote(text(&input["tool_input"], "path").filter(|_| wrote).into_iter().collect(), here)
        }
        "permission.asked" => Hook::at(Activity::Waiting).saying(Some(does(input["tool_name"].as_str().unwrap_or("a tool"), &input["tool_input"]))),
        "form.created" => Hook::at(Activity::Waiting).saying(text(input, "message")),
        "session.execution.succeeded" => Hook::at(Activity::Done).saying(text(input, "answer")),
        "session.execution.failed" => Hook::at(Activity::Error),
        "session.execution.interrupted" => Hook::at(Activity::Idle),
        "end" => Hook::ends(),
        _ => Hook::default(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::cli::status::Note;

    fn at(v: Value) -> Hook {
        event(&v, Path::new("/r"))
    }

    #[test]
    fn a_turn_goes_from_its_prompt_through_a_permission_to_its_answer() {
        assert_eq!(at(json!({ "hook_event_name": "start" })).status, Hook::starts().status);
        assert_eq!(at(json!({ "hook_event_name": "session.inbox.enqueued", "prompt": "fix it" })).say.as_deref(), Some("› fix it\n"));
        let asks = json!({ "hook_event_name": "permission.asked", "tool_name": "shell", "tool_input": { "command": "touch x" } });
        assert_eq!(at(asks), Hook::at(Activity::Waiting).saying(Some("shell: touch x".into())));
        assert_eq!(at(json!({ "hook_event_name": "permission.replied" })), Hook::at(Activity::Busy));
        assert_eq!(at(json!({ "hook_event_name": "form.created", "message": "Which?" })).say.as_deref(), Some("Which?"));
        let done = json!({ "hook_event_name": "session.execution.succeeded", "answer": "Fixed." });
        assert_eq!(at(done), Hook::at(Activity::Done).saying(Some("Fixed.".into())));
        assert_eq!(at(json!({ "hook_event_name": "session.execution.failed" })), Hook::at(Activity::Error));
        assert_eq!(at(json!({ "hook_event_name": "session.execution.interrupted" })), Hook::at(Activity::Idle));
        assert_eq!(at(json!({ "hook_event_name": "end" })), Hook::ends());
        assert_eq!(at(json!({ "hook_event_name": "session.created" })), Hook::default());
    }

    #[test]
    fn a_tool_that_writes_notes_its_file() {
        let wrote = at(json!({ "hook_event_name": "session.tool.success", "tool_name": "edit", "tool_input": { "path": "a.rs" } }));
        assert_eq!(wrote.status, Some(Some((Activity::Busy, Note::Edited(vec!["a.rs".into()], "/r".into())))));
        assert_eq!(at(json!({ "hook_event_name": "session.tool.success" })), Hook::at(Activity::Busy));
    }

    #[test]
    fn a_subagents_end_is_not_the_conversations_and_its_permission_is() {
        assert_eq!(at(json!({ "hook_event_name": "session.execution.succeeded", "subagent": true })), Hook::default());
        assert!(at(json!({ "hook_event_name": "permission.asked", "subagent": true })).status.is_some());
    }
}
