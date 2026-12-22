//! Claude Code's hook events (code.claude.com/docs/en/hooks), as the commands any program has.

use std::path::Path;

use serde_json::{Value, json};
use subline_terminal_proto::{Activity, Choice, Decision, Question};

use super::{Asks, Hook, Over, asked, beside, does, text};
use crate::cli::status::{Beside, Note};

/// The events the guide sets the hook for, each with the tools it is for when not all.
pub const EVENTS: &[(&str, Option<&str>)] = &[
    ("SessionStart", None),
    ("UserPromptSubmit", None),
    ("PreToolUse", Some("AskUserQuestion|ExitPlanMode")),
    ("PermissionRequest", None),
    ("PostToolUse", None),
    ("PostToolUseFailure", Some("AskUserQuestion|ExitPlanMode")),
    ("Notification", None),
    ("Stop", None),
    ("StopFailure", None),
    ("Interrupt", None),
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
        "PermissionRequest" => (status(Activity::Waiting, Note::Keep), None),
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
        // The turn was stopped before its end: no Stop comes.
        "Interrupt" => (status(Activity::Idle, Note::Keep), None),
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
        "PermissionRequest" => Some(wants(input)),
        "Notification" if matches!(status, Some(Some((Activity::Waiting, _)))) => text(input, "message"),
        _ => None,
    };
    // /clear starts the conversation anew and fires no prompt event.
    let taken = match input["hook_event_name"].as_str().unwrap_or_default() {
        "SessionStart" => input["source"] == "clear",
        name => name == "UserPromptSubmit",
    };
    Hook { status, peers, say, taken }
}

/// What it waits for, in a few lines: the questions, else what the tool is to do.
fn wants(input: &Value) -> String {
    let questions: Vec<String> = questions(input).into_iter().map(|q| q.text).collect();
    if questions.is_empty() { does(input["tool_name"].as_str().unwrap_or("a tool"), &input["tool_input"]) } else { questions.join("\n") }
}

/// The questions of AskUserQuestion; none of another tool.
fn questions(input: &Value) -> Vec<Question> {
    let word = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_owned();
    let option = |o: &Value| Choice { label: word(o, "label"), description: word(o, "description") };
    let question = |q: &Value| Question {
        text: word(q, "question"),
        header: word(q, "header"),
        options: q["options"].as_array().into_iter().flatten().map(option).collect(),
        several: q["multiSelect"] == true,
        other: true,
    };
    let asked = input["tool_input"]["questions"].as_array().filter(|_| input["tool_name"] == "AskUserQuestion");
    asked.into_iter().flatten().map(question).collect()
}

/// What a PermissionRequest asks for.
pub fn asks(input: &Value) -> Option<Asks> {
    let tool = input["tool_name"].as_str().filter(|_| input["hook_event_name"] == "PermissionRequest")?;
    let always = input["permission_suggestions"].as_array().into_iter().flatten().map(lasting).collect();
    Some(Asks { tool: tool.to_owned(), input: input["tool_input"].to_string(), always, questions: questions(input) })
}

/// A permission Claude Code suggests to keep, in words; as its JSON when it is of a kind not
/// known here.
fn lasting(s: &Value) -> String {
    let list =
        |key: &str, of: &dyn Fn(&Value) -> Option<String>| s[key].as_array().and_then(|l| l.iter().map(of).collect::<Option<Vec<_>>>()).map(|l| l.join(", "));
    let rule = |r: &Value| {
        let tool = r["toolName"].as_str()?;
        Some(r["ruleContent"].as_str().map_or(tool.to_owned(), |c| format!("{tool}({c})")))
    };
    let words = match s["type"].as_str().unwrap_or_default() {
        "addRules" => list("rules", &rule).zip(s["behavior"].as_str()).map(|(rules, behavior)| format!("always {behavior} {rules}")),
        "addDirectories" => list("directories", &|d| d.as_str().map(str::to_owned)).map(|d| format!("allow the folders {d}")),
        "setMode" => s["mode"].as_str().map(|m| format!("change the permission mode to {m}")),
        _ => None,
    };
    match (words, s["destination"].as_str()) {
        (Some(words), Some(kept)) => format!("{words} (kept in {kept})"),
        _ => s.to_string(),
    }
}

/// `decision` on what `input` asks, as a PermissionRequest hook returns it.
pub fn decided(input: &Value, decision: &Decision) -> Value {
    let asked = &input["tool_input"];
    let mut out = json!({ "behavior": "allow" });
    match decision {
        // A tool that asks the person takes a yes only with its input handed back.
        Decision::Allow if input["tool_name"].as_str().is_some_and(|t| ASKING.contains(&t)) => out["updatedInput"] = asked.clone(),
        Decision::Allow => {}
        Decision::Always(at) => out["updatedPermissions"] = json!([input["permission_suggestions"][*at as usize]]),
        Decision::Deny(why) => out = json!({ "behavior": "deny", "message": if why.is_empty() { "Denied." } else { why } }),
        Decision::Choose(answers) => {
            let answers = questions(input).into_iter().zip(answers).map(|(q, a)| (q.text, json!(a.join(", ")))).collect();
            out["updatedInput"] = asked.clone();
            out["updatedInput"]["answers"] = Value::Object(answers);
        }
    }
    json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": out } })
}

/// The requests that are over by an event: the turn went on or ended without an answer to them
/// from here.
pub fn over(input: &Value) -> Option<Over> {
    match input["hook_event_name"].as_str()? {
        "PostToolUse" | "PostToolUseFailure" => Some(Over::Tool(input["tool_name"].as_str()?.to_owned(), input["tool_input"].to_string())),
        "SessionStart" | "UserPromptSubmit" | "Stop" | "StopFailure" | "Interrupt" | "SessionEnd" => Some(Over::All),
        _ => None,
    }
}

/// What an event tells beside the status.
pub fn tells_beside(input: &Value) -> Beside {
    let background = (input["hook_event_name"] == "Stop").then(|| background(input));
    Beside { background, ..beside(input, "claude --resume") }
}

/// What a turn that ended left running, and when it is to wake by itself: empty for nothing.
fn background(input: &Value) -> String {
    const LONGEST: usize = 80;
    let list = |key: &str| input[key].as_array().cloned().unwrap_or_default();
    let task = |t: &Value| ["description", "command", "name", "tool", "type"].iter().find_map(|k| text(t, k));
    let wakes = |c: &Value| text(c, "schedule").map(|at| format!("scheduled {at}"));
    let mut work: Vec<String> = list("background_tasks").iter().filter_map(task).collect();
    work.extend(list("session_crons").iter().filter_map(wakes));
    let short = |w: &String| w.lines().next().unwrap_or_default().chars().take(LONGEST).collect::<String>();
    match &work[..] {
        [first, _, ..] => format!("{} and {} more", short(first), work.len() - 1),
        _ => work.iter().map(short).collect(),
    }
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
            Hook { status: status(Activity::Idle, Note::Set(String::new())), peers: Some(false), say: Some(String::new()), taken: false }
        );
        assert_eq!(
            event(json!({ "hook_event_name": "UserPromptSubmit", "prompt": "x" })),
            Hook { status: status(Activity::Busy, Note::Set(String::new())), peers: Some(true), say: Some("› x\n".into()), taken: true }
        );
        assert!(event(json!({ "hook_event_name": "SessionStart", "source": "clear" })).taken);
        assert!(!event(json!({ "hook_event_name": "SessionStart", "source": "compact" })).taken, "it compacts by itself too");
        assert_eq!(event(json!({ "hook_event_name": "Stop" })), Hook { status: status(Activity::Done, Note::Keep), ..Hook::default() });
        let stopped = event(json!({ "hook_event_name": "Stop", "last_assistant_message": "Done.\n\n- a\n- b\n" }));
        assert_eq!(stopped.say.as_deref().map(last_lines), Some(vec!["Done.".to_owned(), "- a".into(), "- b".into()]), "what it answered");
        let asks = event(json!({ "hook_event_name": "Notification", "notification_type": "permission_prompt", "message": "Claude needs your permission" }));
        assert_eq!(asks.say.as_deref(), Some("Claude needs your permission"));
        assert_eq!(event(json!({ "hook_event_name": "Notification", "notification_type": "idle_prompt", "message": "waiting" })).say, None);
        assert_eq!(event(json!({ "hook_event_name": "Notification", "notification_type": "permission_prompt" })).status, status(Activity::Waiting, Note::Keep));
        assert_eq!(event(json!({ "hook_event_name": "Notification", "notification_type": "idle_prompt" })).status, status(Activity::Idle, Note::Keep));
        assert_eq!(event(json!({ "hook_event_name": "Notification", "notification_type": "auth_success" })).status, None);
        assert_eq!(event(json!({ "hook_event_name": "SessionEnd" })).status, Some(None));
        assert_eq!(event(json!({})), Hook::default());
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
        assert_eq!(event(json!({ "hook_event_name": "Interrupt", "source": "user", "reason": "stop" })).status, status(Activity::Idle, Note::Keep));
        assert!(matches!(over(&json!({ "hook_event_name": "Interrupt" })), Some(Over::All)));
        assert_eq!(
            event(json!({ "hook_event_name": "Notification", "notification_type": "worker_permission_prompt" })).status,
            status(Activity::Waiting, Note::Keep)
        );
    }

    #[test]
    fn a_turns_end_tells_the_work_it_left_running() {
        let left = |tasks: Value, crons: Value| {
            let stop = json!({ "hook_event_name": "Stop", "background_tasks": tasks, "session_crons": crons });
            tells_beside(&stop).background.unwrap()
        };
        let shell = json!({ "id": "1", "type": "shell", "status": "running", "description": "", "command": "make -j8\nmake check" });
        assert_eq!(left(json!([shell]), json!([])), "make -j8");
        assert_eq!(left(json!([{ "type": "subagent", "description": "Read the logs" }, shell]), json!([])), "Read the logs and 1 more");
        assert_eq!(left(json!([]), json!([{ "id": "c", "schedule": "0 9 * * 1-5" }])), "scheduled 0 9 * * 1-5");
        assert_eq!(left(json!([]), json!([])), "", "nothing left takes back what was told before");
        assert_eq!(tells_beside(&json!({ "hook_event_name": "Stop" })).background.as_deref(), Some(""));
        assert_eq!(tells_beside(&json!({ "hook_event_name": "Notification" })).background, None, "it says nothing of it");
    }

    #[test]
    fn a_permission_is_asked_for_with_its_input_and_its_lasting_choices() {
        let suggestions = json!([
            { "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "make:*" }, { "toolName": "Read" }], "behavior": "allow", "destination": "localSettings" },
            { "type": "addDirectories", "directories": ["/x"], "destination": "session" },
            { "type": "setMode", "mode": "acceptEdits", "destination": "session" },
            { "type": "new", "x": 1 },
        ]);
        let input =
            json!({ "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": { "command": "make" }, "permission_suggestions": suggestions });
        let told = event(&input, Path::new("/r"));
        assert_eq!(told, Hook { status: Some(Some((Activity::Waiting, Note::Keep))), say: Some("Bash: make".into()), ..Hook::default() });
        let asks = asks(&input).unwrap();
        assert_eq!((asks.tool.as_str(), asks.input.as_str()), ("Bash", r#"{"command":"make"}"#));
        let words = ["always allow Bash(make:*), Read (kept in localSettings)", "allow the folders /x (kept in session)"];
        assert_eq!(asks.always[..2], words);
        assert_eq!(asks.always[2..], ["change the permission mode to acceptEdits (kept in session)", r#"{"type":"new","x":1}"#]);
        let decision = |d| decided(&input, &d)["hookSpecificOutput"]["decision"].clone();
        assert_eq!(decision(Decision::Allow), json!({ "behavior": "allow" }));
        assert_eq!(decision(Decision::Always(1)), json!({ "behavior": "allow", "updatedPermissions": [suggestions[1]] }), "the one chosen, not all");
        assert_eq!(decision(Decision::Deny("no".into())), json!({ "behavior": "deny", "message": "no" }));
        assert!(super::asks(&json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash" })).is_none());
    }

    #[test]
    fn a_question_is_answered_in_the_tools_input() {
        let questions = json!([
            { "question": "Which colour?", "header": "Colour", "options": [{ "label": "Red", "description": "warm" }] },
            { "question": "Sizes?", "multiSelect": true, "options": [] },
        ]);
        let input = json!({ "hook_event_name": "PermissionRequest", "tool_name": "AskUserQuestion", "tool_input": { "questions": questions } });
        assert_eq!(event(&input, Path::new("/r")).say.as_deref(), Some("Which colour?\nSizes?"));
        let asked = asks(&input).unwrap().questions;
        assert_eq!((asked[0].options[0].label.as_str(), asked[0].several, asked[1].several), ("Red", false, true));
        let chosen = Decision::Choose(vec![vec!["Red".into()], vec!["S".into(), "M".into()]]);
        let updated = &decided(&input, &chosen)["hookSpecificOutput"]["decision"]["updatedInput"];
        assert_eq!(updated, &json!({ "questions": questions, "answers": { "Which colour?": "Red", "Sizes?": "S, M" } }));
        let plan = json!({ "tool_name": "ExitPlanMode", "tool_input": { "plan": "p" } });
        assert_eq!(decided(&plan, &Decision::Allow)["hookSpecificOutput"]["decision"]["updatedInput"], json!({ "plan": "p" }));
    }

    #[test]
    fn a_request_is_over_when_its_tool_ran_or_the_turn_ended() {
        let ran = json!({ "hook_event_name": "PostToolUse", "tool_name": "Bash", "tool_input": { "command": "make" } });
        assert_eq!(over(&ran), Some(Over::Tool("Bash".into(), r#"{"command":"make"}"#.into())), "that request, not one beside it");
        assert_eq!(over(&json!({ "hook_event_name": "Stop" })), Some(Over::All));
        assert_eq!(over(&json!({ "hook_event_name": "Notification" })), None);
    }

    #[test]
    fn a_hook_event_tells_the_folder_the_transcript_and_how_to_resume() {
        let beside = tells_beside(&json!({ "cwd": "/r/wt", "transcript_path": "/t/a.jsonl", "session_id": "abc", "hook_event_name": "Stop" }));
        assert_eq!(
            beside,
            Beside {
                dir: Some("/r/wt".into()),
                transcript: Some("/t/a.jsonl".into()),
                resume: Some("claude --resume abc".into()),
                taken: false,
                background: Some(String::new())
            }
        );
        assert_eq!(tells_beside(&json!({ "hook_event_name": "Notification", "session_id": "" })), Beside::default());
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
