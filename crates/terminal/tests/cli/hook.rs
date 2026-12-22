//! `hook`: what the agents' hooks tell of a session, and what they bring into its prompt's
//! context of the others; and what connects them.

use std::{
    io::{ErrorKind, Write},
    path::PathBuf,
    process::{Output, Stdio},
};

use serde_json::{Value, json};
use subline_terminal_proto::env::AGENT_TOOL_VARS;
use subline_terminal_testkit::{Scratch, daemon::Daemon, output};

use crate::helpers::{Cli, finish, id, listed, repository, said, start, terminal, text};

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
        self.agent_hook("claude", id, event, more, &[])
    }

    /// What the hook of `agent` prints at `event` with `more` members, with `vars` set.
    fn agent_hook(&self, agent: &str, id: Option<u64>, event: &str, more: &str, vars: &[(&str, &str)]) -> String {
        let mut command = self.daemon.cli(&["hook", agent]);
        // As an agent at a session's terminal: the tests may run under another one.
        command.env_remove("CLAUDE_CODE_ENTRYPOINT");
        for var in AGENT_TOOL_VARS {
            command.env_remove(var);
        }
        command.envs(vars.iter().copied());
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
    let all: Vec<String> = [
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PostToolUse",
        "PostToolUseFailure",
        "Notification",
        "Stop",
        "StopFailure",
        "Interrupt",
        "SessionEnd",
    ]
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

#[test]
fn codexs_hook_tells_the_session_from_a_prompt_to_its_answer() {
    let t = Tree::start("hook-codex");
    let hook = |event: &str, more: &str| t.agent_hook("codex", Some(t.b), event, more, &[]);
    assert!(hook("SessionStart", r#","source":"startup""#).contains(&format!("a [id {}]", t.a)), "the others, as text for the context");
    hook("UserPromptSubmit", r#","prompt":"fix it","session_id":"s1""#);
    let b = listed(&t.daemon, "b");
    assert_eq!((&b["status"]["state"], &b["agents"][0]["resume"]), (&"busy".into(), &"codex resume s1".into()));
    hook("PermissionRequest", r#","tool_name":"Bash","tool_input":{"command":"make install"}"#);
    let b = listed(&t.daemon, "b");
    assert_eq!((&b["status"]["state"], &b["tail"][0]), (&"waiting".into(), &"Bash: make install".into()));
    hook("Interrupt", "");
    assert_eq!(t.state_of_b(), "idle");
}

#[test]
fn geminis_hook_prints_the_others_as_the_json_it_takes() {
    let t = Tree::start("hook-gemini");
    let printed: Value = serde_json::from_str(&t.agent_hook("gemini", Some(t.b), "SessionStart", "", &[])).unwrap();
    assert!(printed["hookSpecificOutput"]["additionalContext"].as_str().unwrap().contains(&format!("a [id {}]", t.a)));
    assert_eq!(t.agent_hook("gemini", Some(t.b), "BeforeAgent", r#","prompt":"x""#, &[]), "", "told once, until it changes");
    assert_eq!(t.state_of_b(), "busy");
}

#[test]
fn an_agent_that_another_agents_tool_runs_leaves_the_sessions_status() {
    let t = Tree::start("hook-nested");
    t.hook(Some(t.b), "UserPromptSubmit");
    for agent in ["codex", "gemini"] {
        t.agent_hook(agent, Some(t.b), "SessionEnd", "", &[("CLAUDECODE", "1")]);
        assert_eq!(t.state_of_b(), "busy", "{agent}");
    }
    t.agent_hook("codex", Some(t.b), "SessionEnd", "", &[]);
    assert_eq!(t.state_of_b(), Value::Null);
}

#[test]
fn what_config_prints_is_what_check_looks_for() {
    let daemon = start("hook-config");
    let home = daemon.dir.join("home");
    let run = |words: &[&str]| -> Output { output(daemon.cli(words).env("HOME", &home).env_remove("CODEX_HOME").env("XDG_CONFIG_HOME", home.join(".config"))) };
    let codex = home.join(".codex");
    std::fs::create_dir_all(&codex).unwrap();
    std::fs::create_dir_all(home.join(".gemini")).unwrap();
    for (agent, file) in [("codex", ".codex/hooks.json"), ("gemini", ".gemini/settings.json")] {
        assert_eq!(run(&["hook", agent, "--check"]).status.code(), Some(1), "{agent}");
        let printed = run(&["hook", agent, "--config"]);
        assert!(text(&printed.stderr).contains(file), "says where it goes");
        std::fs::write(home.join(file), printed.stdout).unwrap();
    }
    assert_eq!(run(&["hook", "gemini", "--check"]).status.code(), Some(0));
    let shared = run(&["hook", "codex", "--check"]);
    assert_eq!(shared.status.code(), Some(1));
    assert!(text(&shared.stdout).contains("daemon_auto_start"), "its windows share a server");
    std::fs::write(codex.join("config.toml"), "[features]\ndaemon_auto_start = false\n").unwrap();
    assert_eq!(run(&["hook", "codex", "--check"]).status.code(), Some(0));
}

/// `hook AGENT WORDS...` with a home folder of the test's own.
#[cfg(unix)]
fn at_home(home: &Scratch, words: &[&str]) -> (Option<i32>, String, String) {
    let mut command = terminal();
    command.arg("hook").args(words).env("HOME", &**home).stdin(Stdio::null());
    for var in ["CLAUDE_CONFIG_DIR", "CODEX_HOME", "XDG_CONFIG_HOME"] {
        command.env_remove(var);
    }
    let out = output(&mut command);
    (out.status.code(), text(&out.stdout), text(&out.stderr))
}

#[cfg(unix)]
#[test]
fn a_hook_is_put_in_only_once_the_change_shown_is_wanted() {
    let home = Scratch::new("hook-install");
    let settings = home.join(".claude/settings.json");
    std::fs::create_dir(home.join(".claude")).unwrap();
    let mine = "{\n  // mine\n  \"model\": \"x\"\n}\n";
    std::fs::write(&settings, mine).unwrap();
    let read = || std::fs::read_to_string(&settings).unwrap();
    let (code, shown, told) = at_home(&home, &["claude", "--install"]);
    assert_eq!((code, read().as_str()), (Some(1), mine), "nobody could be asked");
    assert!(shown.contains(settings.to_str().unwrap()) && shown.contains("+   \"hooks\": {") && told.contains("--yes"), "{shown}{told}");
    assert_eq!(at_home(&home, &["claude", "--install", "--dry-run"]), (Some(0), shown, String::new()));
    assert_eq!((at_home(&home, &["claude", "--install", "--yes"]).0, at_home(&home, &["claude", "--check"]).0), (Some(0), Some(0)));
    assert!(read().starts_with("{\n  // mine\n"));
    assert_eq!(std::fs::read_to_string(home.join(".claude/settings.json.before-subline-terminal")).unwrap(), mine);
    let (code, shown, told) = at_home(&home, &["claude", "--install"]);
    assert_eq!((code, shown.as_str()), (Some(0), ""), "there is no change to make: {told}");
    assert_eq!(at_home(&home, &["claude", "--remove", "--yes"]).0, Some(0));
    assert_eq!(read(), mine);
}

#[cfg(unix)]
#[test]
fn every_agents_hook_is_put_in_where_nothing_was_and_taken_out() {
    let home = Scratch::new("hook-install-all");
    for agent in ["claude", "codex", "gemini", "opencode"] {
        let run = |word| at_home(&home, &[agent, word, "--yes"]);
        assert_eq!(run("--install").0, Some(0), "{agent}");
        assert_eq!(at_home(&home, &[agent, "--check"]).0, Some(0), "{agent}");
        assert_eq!(run("--remove").0, Some(0), "{agent}");
        assert_eq!(at_home(&home, &[agent, "--check"]).0, Some(1), "{agent}");
    }
    assert!(!home.join(".config/opencode/plugins/subline-terminal").exists());
    let left = std::fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    assert!(!left.contains("daemon_auto_start"), "{left}");
}

#[cfg(unix)]
#[test]
fn opencodes_plugin_is_written_by_the_script_config_prints() {
    let daemon = start("hook-opencode");
    let home = daemon.dir.join("home with space");
    let run = |words: &[&str]| -> Output { output(daemon.cli(words).env("HOME", &home).env("XDG_CONFIG_HOME", home.join("config"))) };
    let check = || run(&["hook", "opencode", "--check"]).status.code();
    assert_eq!(check(), Some(1));
    let script = daemon.dir.join("plugin.sh");
    std::fs::write(&script, run(&["hook", "opencode", "--config"]).stdout).unwrap();
    assert!(output(std::process::Command::new("sh").arg(&script).env("XDG_CONFIG_HOME", home.join("config"))).status.success());
    assert_eq!(check(), Some(0));
}

/// The plugin with a window's interface of the test's own, its hooks written down in place of run.
#[cfg(unix)]
#[test]
fn opencodes_plugin_holds_a_permission_with_the_call_it_is_for() {
    use std::os::unix::fs::PermissionsExt;
    let daemon = start("hook-plugin");
    let (dir, told) = (daemon.dir.join("bin"), daemon.dir.join("told"));
    std::fs::create_dir_all(&dir).unwrap();
    let hook = dir.join("subline-terminal");
    std::fs::write(&hook, "#!/bin/sh\nline=$(cat)\nprintf '%s\\n' \"$line\" >> \"$TOLD\"\n").unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(daemon.dir.join("tui.mjs"), include_str!("../../src/cli/hook/opencode.js")).unwrap();
    let script = r#"
import plugin from "./tui.mjs"
let heard
const ctx = { ui: { router: { current: () => ({ type: "session", sessionID: "s" }) } }, data: { session: { root: () => "s" }, listen: (f) => ((heard = f), () => {}) } }
plugin.setup(ctx)
const event = (type, data) => heard({ details: { type, data: { sessionID: "s", ...data } } })
event("session.tool.input.started", { id: "c", name: "shell" })
event("session.tool.called", { id: "c", input: { command: "cat a | sh" } })
event("permission.asked", { id: "p1", action: "shell", resources: ["cat a", "sh"], save: ["cat *"], source: { type: "tool", id: "c" } })
event("permission.asked", { id: "p2", action: "shell", resources: ["unseen"], source: { type: "tool", id: "before" } })
"#;
    std::fs::write(daemon.dir.join("run.mjs"), script).unwrap();
    let path = std::env::join_paths([dir].into_iter().chain(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()))).unwrap();
    let mut node = std::process::Command::new("node");
    match node.arg(daemon.dir.join("run.mjs")).env("PATH", path).env("TOLD", &told).env("SUBLINE_TERMINAL_ID", "1").output() {
        Err(e) if e.kind() == ErrorKind::NotFound => return eprintln!("skipped: no node"),
        out => assert!(out.as_ref().is_ok_and(|o| o.status.success()), "{out:?}"),
    }
    let told = std::fs::read_to_string(&told).unwrap();
    let held: Vec<Value> = told.lines().map(|l| serde_json::from_str(l).unwrap()).filter(|e: &Value| e["hook_event_name"] == "permission.hold").collect();
    assert_eq!(held.len(), 1, "one whose call was not seen is left to OpenCode: {told}");
    assert_eq!(held[0]["tool_input"], json!({ "tool": "shell", "input": { "command": "cat a | sh" }, "resources": ["cat a", "sh"] }));
}

#[test]
fn a_wait_sees_the_prompt_the_hook_told_of_since_the_mark() {
    let t = Tree::start("hook-taken");
    let taken = |mark: &str, time: &str| output(&mut t.daemon.cli(&["wait", "b", "--taken", "--since", mark, "--timeout", time]));
    t.hook(Some(t.b), "SessionStart");
    assert_eq!(taken("1", "0s").status.code(), Some(124), "it began, and took nothing");
    t.hook(Some(t.b), "UserPromptSubmit");
    let at = listed(&t.daemon, "b")["taken_ms"].as_u64().unwrap();
    let seen = taken(&at.to_string(), "10s");
    assert_eq!((text(&seen.stdout).as_str(), seen.status.code()), ("b\ttaken\t\n", Some(0)));
    t.hook(Some(t.b), "Stop");
    assert_eq!(taken(&(at + 1).to_string(), "0s").status.code(), Some(124), "what else the hook tells is no prompt");
    let none = output(&mut t.daemon.cli(&["wait", "a", "--taken", "--since", "1", "--timeout", "0s"]));
    assert_eq!(none.status.code(), Some(1));
    assert!(text(&none.stderr).contains("cannot be confirmed"), "{none:?}");
}

/// A script that runs `subline-terminal lock`, which stands for an agent: a program that is no
/// shell. It tells of itself through the hook, once by a program of the user's, and ends once
/// there is the file `end`.
#[cfg(unix)]
fn agent(daemon: &Daemon) -> PathBuf {
    let path = daemon.dir.join("agent.sh");
    let (slt, event) = (env!("CARGO_BIN_EXE_subline-terminal"), r#"{"hook_event_name":"Stop"}"#);
    let unset: String = AGENT_TOOL_VARS.iter().map(|v| format!("unset {v}; ")).collect();
    let end = daemon.dir.join("end");
    let script = format!(
        "{unset}unset CLAUDE_CODE_ENTRYPOINT\n\
         exec {slt} lock agent-$$ -- sh -c 'echo '\\''{event}'\\'' > event-$$; {slt} lock hook-$$ -- {slt} hook claude < event-$$; until [ -e {} ]; do sleep 0.05; done'",
        end.display()
    );
    crate::helpers::program(&path, &script);
    path
}

/// What the program of session `name` told, as `ls --json` has it.
#[cfg(unix)]
fn told(daemon: &Daemon, name: &str) -> Option<String> {
    listed(daemon, name)["status"]["state"].as_str().map(str::to_owned)
}

#[cfg(unix)]
#[test]
fn what_an_agent_told_goes_with_it_when_its_wrapper_goes_on_in_front() {
    use subline_terminal_testkit::wait;
    let daemon = start("hook-wrapped");
    let agent = agent(&daemon);
    for (name, then) in [("shell", "exec sh -i"), ("script", "read -r answer")] {
        let script = format!("cd {}; {}; echo over; {then}", daemon.dir.display(), agent.display());
        said(&mut daemon.cli(&["run", "-d", "--name", name, "--", "sh", "-c", &script])).unwrap();
        wait("the agent to tell", || told(&daemon, name).filter(|s| s == "done"));
    }
    // The hooks are over, and the agents go on through a hot restart.
    crate::helpers::hot_restart(&daemon);
    assert_eq!(["shell", "script"].map(|name| told(&daemon, name)), [Some("done".into()), Some("done".into())]);
    std::fs::write(daemon.dir.join("end"), "").unwrap();
    for name in ["shell", "script"] {
        wait("what it told to go", || told(&daemon, name).is_none().then_some(()));
        assert!(listed(&daemon, name)["ended"].is_null(), "its session goes on");
    }
}

#[cfg(unix)]
#[test]
fn what_an_agent_in_the_background_told_goes_with_it_though_nothing_is_written() {
    use subline_terminal_testkit::wait;
    let daemon = start("hook-background");
    let agent = agent(&daemon);
    said(&mut daemon.cli(&["new", "-d", "back"])).unwrap();
    let line = format!("cd {}; {} & true", daemon.dir.display(), agent.display());
    said(&mut daemon.cli(&["send", "back", &line, "--enter", "--now"])).unwrap();
    wait("the agent to tell", || told(&daemon, "back").filter(|s| s == "done"));
    said(&mut daemon.cli(&["send", "back", "echo at the pro''mpt", "--enter", "--now"])).unwrap();
    crate::helpers::shows(&daemon, "back", "at the prompt");
    assert_eq!(told(&daemon, "back").as_deref(), Some("done"), "it still runs");
    std::fs::write(daemon.dir.join("end"), "").unwrap();
    wait("what it told to go", || told(&daemon, "back").is_none().then_some(()));
}
