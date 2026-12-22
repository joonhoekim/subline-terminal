//! What OpenCode's plugin (`opencode.js`) tells, as the commands any program has. The names
//! are those of the events of OpenCode's own (`@opencode/plugin` 2.6.6, run in 2.5.1), and
//! `start` and `end` the plugin's.

use std::path::Path;

use serde_json::{Map, Value, json};
use subline_terminal_proto::{Activity, Choice, Decision, Question};

use super::{Asks, Hook, does, text};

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
        "start" => Hook { peers: None, ..Hook::starts(input) },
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

/// What a field may ask of its answer that a [`Question`] does not tell: OpenCode would refuse
/// an answer that does not keep to it.
const BOUNDS: &[&str] = &["hidden", "when", "format", "pattern", "minLength", "maxLength", "minItems", "maxItems"];

/// What the plugin holds a hook open for: a permission, or a form of questions. A form with a
/// field of another kind than words, or with [`BOUNDS`], is left to its own prompt.
pub fn asks(input: &Value) -> Option<Asks> {
    match input["hook_event_name"].as_str()? {
        "permission.hold" => {
            let kept: Vec<&str> = input["save"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let tool = text(input, "tool_name")?;
            let always = if kept.is_empty() { Vec::new() } else { vec![format!("always allow {tool} {}", kept.join(", "))] };
            Some(Asks { tool, input: input["tool_input"].to_string(), always, questions: Vec::new() })
        }
        "form.hold" => {
            let questions: Vec<Question> = input["fields"].as_array()?.iter().map(question).collect::<Option<_>>()?;
            let tool_input = json!({ "title": input["title"], "fields": input["fields"] }).to_string();
            Some(Asks { tool: "question".into(), input: tool_input, always: Vec::new(), questions }).filter(|a| !a.questions.is_empty())
        }
        _ => None,
    }
}

fn question(field: &Value) -> Option<Question> {
    let word = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_owned();
    let several = match field["type"].as_str()? {
        "string" => false,
        "multiselect" => true,
        _ => return None,
    };
    field["key"].as_str()?;
    if BOUNDS.iter().any(|b| !matches!(field[b], Value::Null | Value::Bool(false))) {
        return None;
    }
    let option = |o: &Value| Choice { label: word(o, "label"), description: word(o, "description") };
    let asks = text(field, "description").or_else(|| text(field, "title"))?;
    let options: Vec<Choice> = field["options"].as_array().into_iter().flatten().map(option).collect();
    let other = options.is_empty() || field["custom"] == true;
    Some(Question { text: asks, header: word(field, "title"), options, several, other })
}

/// `decision` as the plugin takes it: the members of OpenCode's own reply.
pub fn decided(input: &Value, decision: &Decision) -> Value {
    let form = input["hook_event_name"] == "form.hold";
    match decision {
        Decision::Allow => json!({ "decision": "once" }),
        Decision::Always(_) => json!({ "decision": "always" }),
        Decision::Deny(why) if form => json!({ "cancel": true, "message": why }),
        Decision::Deny(why) => json!({ "decision": "reject", "message": why }),
        Decision::Choose(answers) => {
            let fields = input["fields"].as_array().into_iter().flatten();
            // An option goes by its value, other words as they are.
            let value = |field: &Value, said: &String| {
                let option = field["options"].as_array().into_iter().flatten().find(|o| o["label"] == said.as_str());
                option.map_or_else(|| json!(said), |o| o["value"].clone())
            };
            let answer = fields.zip(answers).filter_map(|(field, said)| {
                let values: Vec<Value> = said.iter().map(|s| value(field, s)).collect();
                let one = field["type"] == "string";
                Some((field["key"].as_str()?.to_owned(), if one { values.into_iter().next()? } else { Value::Array(values) }))
            });
            json!({ "answer": answer.collect::<Map<_, _>>() })
        }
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
        assert_eq!(at(json!({ "hook_event_name": "start" })).status, Hook::starts(&Value::Null).status);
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
    fn a_permission_is_answered_in_opencodes_own_words() {
        let input = json!({ "hook_event_name": "permission.hold", "tool_name": "shell", "tool_input": { "resources": ["make x"] }, "save": ["make *"] });
        let asked = asks(&input).unwrap();
        assert_eq!((asked.tool.as_str(), asked.always), ("shell", vec!["always allow shell make *".to_owned()]));
        assert_eq!(event(&input, Path::new("/r")), Hook::default(), "its status was told apart");
        assert_eq!(decided(&input, &Decision::Allow), json!({ "decision": "once" }));
        assert_eq!(decided(&input, &Decision::Always(0)), json!({ "decision": "always" }));
        assert_eq!(decided(&input, &Decision::Deny("no".into())), json!({ "decision": "reject", "message": "no" }));
        assert!(asks(&json!({ "hook_event_name": "permission.asked", "tool_name": "shell" })).is_none(), "only what tells");
    }

    #[test]
    fn a_form_is_answered_by_its_fields_keys_and_its_options_values() {
        let options = json!([{ "value": "r", "label": "Red" }, { "value": "b", "label": "Blue" }]);
        let fields = json!([
            { "key": "q0", "title": "Colour", "description": "Which?", "type": "string", "options": options },
            { "key": "q1", "title": "Sizes", "type": "multiselect", "options": options, "custom": true },
        ]);
        let form = json!({ "hook_event_name": "form.hold", "title": "t", "fields": fields });
        let asked = asks(&form).unwrap().questions;
        assert_eq!((asked[0].text.as_str(), asked[1].text.as_str(), asked[1].several), ("Which?", "Sizes", true));
        assert_eq!((asked[0].other, asked[1].other), (false, true), "OpenCode refuses words where custom is not set");
        let chosen = Decision::Choose(vec![vec!["Red".into()], vec!["Blue".into(), "other".into()]]);
        assert_eq!(decided(&form, &chosen), json!({ "answer": { "q0": "r", "q1": ["b", "other"] } }));
        assert_eq!(decided(&form, &Decision::Deny(String::new())), json!({ "cancel": true, "message": "" }));
        let number = json!({ "hook_event_name": "form.hold", "fields": [{ "key": "n", "title": "How many", "type": "number" }] });
        assert!(asks(&number).is_none(), "left to its own prompt");
        for bound in [json!({ "pattern": "^a" }), json!({ "when": [{ "key": "q0", "op": "eq", "value": "r" }] }), json!({ "hidden": true })] {
            let mut field = json!({ "key": "n", "title": "Name", "type": "string", "hidden": false });
            assert!(asks(&json!({ "hook_event_name": "form.hold", "fields": [field] })).is_some());
            field.as_object_mut().unwrap().extend(bound.as_object().unwrap().clone());
            assert!(asks(&json!({ "hook_event_name": "form.hold", "fields": [field] })).is_none(), "{bound}");
        }
    }

    #[test]
    fn a_subagents_end_is_not_the_conversations_and_its_permission_is() {
        assert_eq!(at(json!({ "hook_event_name": "session.execution.succeeded", "subagent": true })), Hook::default());
        assert!(at(json!({ "hook_event_name": "permission.asked", "subagent": true })).status.is_some());
    }
}
