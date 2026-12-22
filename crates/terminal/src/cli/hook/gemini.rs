//! Gemini CLI's hook events (its `docs/hooks/reference.md`, 0.74.1), as the commands any
//! program has.

use std::path::Path;

use serde_json::Value;
use subline_terminal_proto::Activity;

use super::{Hook, text};

/// The events the hook is set for.
pub const EVENTS: &[(&str, Option<&str>)] =
    &[("SessionStart", None), ("BeforeAgent", None), ("AfterTool", None), ("Notification", None), ("AfterAgent", None), ("SessionEnd", None)];

const WRITING: &[&str] = &["write_file", "replace"];
/// What a turn that was stopped has for an answer.
const NO_ANSWER: &str = "[no response text]";

pub fn event(input: &Value, here: &Path) -> Hook {
    match input["hook_event_name"].as_str().unwrap_or_default() {
        "SessionStart" => Hook::starts(input),
        "BeforeAgent" => Hook::prompted(input),
        "Notification" if input["notification_type"] == "ToolPermission" => {
            let details = &input["details"];
            let what =
                text(details, "command").or_else(|| text(details, "filePath")).map(|w| format!("{}: {w}", details["title"].as_str().unwrap_or("Confirm")));
            Hook::at(Activity::Waiting).saying(what.or_else(|| text(input, "message")))
        }
        "AfterTool" => {
            let wrote = input["tool_name"].as_str().is_some_and(|t| WRITING.contains(&t));
            Hook::wrote(text(&input["tool_input"], "file_path").filter(|_| wrote).into_iter().collect(), here)
        }
        "AfterAgent" => Hook::at(Activity::Done).saying(text(input, "prompt_response").filter(|said| said != NO_ANSWER)),
        "SessionEnd" => Hook::ends(),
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
        assert_eq!(at(json!({ "hook_event_name": "SessionStart", "source": "startup" })), Hook::starts(&Value::Null));
        assert!(at(json!({ "hook_event_name": "SessionStart", "source": "clear" })).taken, "/clear fires no prompt event");
        let prompted = at(json!({ "hook_event_name": "BeforeAgent", "prompt": "fix it" }));
        assert_eq!((prompted.peers, prompted.say.as_deref(), prompted.taken), (Some(true), Some("› fix it\n"), true));
        let details = json!({ "type": "exec", "title": "Confirm Shell Command", "command": "touch x", "rootCommand": "touch" });
        let asks =
            json!({ "hook_event_name": "Notification", "notification_type": "ToolPermission", "message": "Tool requires execution", "details": details });
        assert_eq!(at(asks), Hook::at(Activity::Waiting).saying(Some("Confirm Shell Command: touch x".into())));
        let other = json!({ "hook_event_name": "Notification", "notification_type": "ToolPermission", "message": "m", "details": { "type": "info" } });
        assert_eq!(at(other).say.as_deref(), Some("m"));
        assert_eq!(at(json!({ "hook_event_name": "Notification", "notification_type": "New" })), Hook::default());
        let answered = json!({ "hook_event_name": "AfterAgent", "prompt": "fix it", "prompt_response": "Fixed." });
        assert_eq!(at(answered), Hook::at(Activity::Done).saying(Some("Fixed.".into())));
        assert_eq!(at(json!({ "hook_event_name": "AfterAgent", "prompt_response": NO_ANSWER })).say, None);
        assert_eq!(at(json!({ "hook_event_name": "SessionEnd", "reason": "exit" })), Hook::ends());
    }

    #[test]
    fn a_tool_that_writes_notes_its_file() {
        let wrote = |tool: &str| at(json!({ "hook_event_name": "AfterTool", "tool_name": tool, "tool_input": { "file_path": "a.rs" } })).status;
        assert_eq!(wrote("replace"), Some(Some((Activity::Busy, Note::Edited(vec!["a.rs".into()], "/r".into())))));
        assert_eq!(wrote("read_file"), Some(Some((Activity::Busy, Note::Keep))));
    }
}
