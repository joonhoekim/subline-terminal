//! Codex's hook events (its source at 0.179.0, `codex-rs/hooks`), as the commands any program
//! has.

use std::path::Path;

use serde_json::Value;
use subline_terminal_proto::Activity;

use super::{Hook, does, text};

/// The events the hook is set for.
pub const EVENTS: &[(&str, Option<&str>)] = &[
    ("SessionStart", None),
    ("UserPromptSubmit", None),
    ("PermissionRequest", None),
    ("PostToolUse", None),
    ("Stop", None),
    ("Interrupt", None),
    ("SessionEnd", None),
];

pub fn event(input: &Value, here: &Path) -> Hook {
    let name = input["hook_event_name"].as_str().unwrap_or_default();
    // A subagent's tools and end are not the conversation's; its permission is asked in it.
    if input["agent_id"].is_string() && name != "PermissionRequest" {
        return Hook::default();
    }
    match name {
        // Compacted in the middle of its work: what it is told of the others was lost with the rest.
        "SessionStart" if input["source"] == "compact" => Hook { peers: Some(false), ..Hook::default() },
        "SessionStart" => Hook::starts(input),
        "UserPromptSubmit" => Hook::prompted(input),
        "PermissionRequest" => Hook::at(Activity::Waiting).saying(Some(does(input["tool_name"].as_str().unwrap_or("a tool"), &input["tool_input"]))),
        "PostToolUse" if input["tool_name"] == "apply_patch" => Hook::wrote(patched(&input["tool_input"]), here),
        "PostToolUse" => Hook::at(Activity::Busy),
        "Stop" => Hook::at(Activity::Done).saying(text(input, "last_assistant_message")),
        "Interrupt" => Hook::at(Activity::Idle),
        "SessionEnd" => Hook::ends(),
        _ => Hook::default(),
    }
}

/// The files a patch of `apply_patch` writes.
fn patched(input: &Value) -> Vec<String> {
    let patch = input["command"].as_str().or(input["input"].as_str()).or(input.as_str()).unwrap_or_default();
    let written = |line: &str| ["*** Add File: ", "*** Update File: ", "*** Move to: "].iter().find_map(|p| line.strip_prefix(p)).map(|f| f.trim().to_owned());
    patch.lines().filter_map(written).collect()
}

/// Whether this hook was started by the server Codex's windows share: its environment is that
/// of the window that started the server, whichever window the event is of.
pub fn in_shared_server() -> bool {
    let mut pid = parent_of_this();
    // The hook's shell, Codex, and what may be between them.
    for _ in 0..8 {
        let Some((parent, args)) = pid.and_then(process) else { return false };
        if is_server(&args) {
            return true;
        }
        pid = Some(parent).filter(|p| *p > 1);
    }
    false
}

fn is_server(args: &[String]) -> bool {
    args.first().is_some_and(|program| program.contains("/app-server-daemon/")) || args.get(1).is_some_and(|a| a == "app-server")
}

#[cfg(unix)]
fn parent_of_this() -> Option<u32> {
    Some(std::os::unix::process::parent_id())
}

/// Windows tells a process's parent and words only through a debugger's interface.
#[cfg(not(unix))]
fn parent_of_this() -> Option<u32> {
    None
}

/// The parent of process `pid` and the words it was started with.
#[cfg(target_os = "linux")]
fn process(pid: u32) -> Option<(u32, Vec<String>)> {
    let stat = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    // The name before it may have spaces and brackets in it.
    let after = &stat[stat.iter().rposition(|b| *b == b')')? + 1..];
    let parent = String::from_utf8_lossy(after).split_whitespace().nth(1)?.parse().ok()?;
    let args = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    Some((parent, args.split(|b| *b == 0).map(|a| String::from_utf8_lossy(a).into_owned()).collect()))
}

#[cfg(not(target_os = "linux"))]
fn process(pid: u32) -> Option<(u32, Vec<String>)> {
    let out = std::process::Command::new("ps").args(["-o", "ppid=,command=", "-p", &pid.to_string()]).output().ok()?;
    let line = String::from_utf8_lossy(&out.stdout).into_owned();
    let mut words = line.split_whitespace();
    Some((words.next()?.parse().ok()?, words.map(str::to_owned).collect()))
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
        let prompted = at(json!({ "hook_event_name": "UserPromptSubmit", "prompt": "fix it", "turn_id": "t" }));
        assert_eq!(
            (prompted.status, prompted.say.as_deref(), prompted.taken),
            (Some(Some((Activity::Busy, Note::Set(String::new())))), Some("› fix it\n"), true)
        );
        let asks = at(json!({ "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": { "command": "touch /x", "description": "why" } }));
        assert_eq!(asks, Hook::at(Activity::Waiting).saying(Some("Bash: touch /x".into())));
        assert_eq!(at(json!({ "hook_event_name": "PostToolUse", "tool_name": "Bash", "tool_input": { "command": "x" } })), Hook::at(Activity::Busy));
        assert_eq!(at(json!({ "hook_event_name": "Stop", "last_assistant_message": "Fixed." })), Hook::at(Activity::Done).saying(Some("Fixed.".into())));
        assert_eq!(at(json!({ "hook_event_name": "Interrupt" })), Hook::at(Activity::Idle));
        assert_eq!(at(json!({ "hook_event_name": "SessionEnd", "reason": "other" })), Hook::ends());
        assert_eq!(at(json!({ "hook_event_name": "PreCompact" })), Hook::default());
    }

    #[test]
    fn a_compaction_leaves_the_status_and_tells_the_others_again() {
        assert_eq!(at(json!({ "hook_event_name": "SessionStart", "source": "compact" })), Hook { peers: Some(false), ..Hook::default() });
    }

    #[test]
    fn a_patch_notes_every_file_it_writes() {
        let patch = "*** Begin Patch\n*** Add File: a.rs\n+x\n*** Update File: src/b.rs\n*** Move to: src/c.rs\n*** Delete File: d.rs\n*** End Patch";
        let wrote = at(json!({ "hook_event_name": "PostToolUse", "tool_name": "apply_patch", "tool_input": { "command": patch } }));
        assert_eq!(wrote.status, Some(Some((Activity::Busy, Note::Edited(vec!["a.rs".into(), "src/b.rs".into(), "src/c.rs".into()], "/r".into())))));
    }

    #[test]
    fn a_subagent_tells_only_the_permission_it_waits_for() {
        assert_eq!(at(json!({ "hook_event_name": "PostToolUse", "tool_name": "Bash", "agent_id": "a" })), Hook::default());
        assert!(at(json!({ "hook_event_name": "PermissionRequest", "tool_name": "Bash", "agent_id": "a" })).status.is_some());
    }

    #[test]
    fn the_server_windows_share_is_known_by_its_words() {
        let args = |words: &str| words.split(' ').map(str::to_owned).collect::<Vec<_>>();
        assert!(is_server(&args("/h/.codex/packages/app-server-daemon/releases/0.179.0/codex app-server --listen unix://")));
        assert!(is_server(&args("codex app-server")));
        assert!(!is_server(&args("/n/vendor/codex")) && !is_server(&["codex".into(), "fix the app-server".into()]) && !is_server(&[]));
    }

    #[cfg(unix)]
    #[test]
    fn a_process_is_read_with_its_parent_and_its_words() {
        let mut child = std::process::Command::new("sleep").arg("60").spawn().unwrap();
        // A program that is just being started has no words yet.
        let read = subline_terminal_testkit::wait("its words", || process(child.id()).filter(|read| read.1.get(1).is_some_and(|word| !word.is_empty())));
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!((read.0, read.1[1].as_str()), (std::process::id(), "60"));
    }
}
