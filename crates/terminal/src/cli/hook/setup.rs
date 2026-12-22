//! What connects an agent to `hook AGENT`: `--config` prints it and where it goes, `--check`
//! says whether it is there, and `--install` and `--remove` put it in and take it out, each
//! after showing the change.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use subline_terminal_core::config::Config;

use super::jsonc::{Step, Text};
use super::{Agent, claude, codex, gemini, opencode};
use crate::cli::Result;
use crate::cli::change::{Change, Go, offer, text_of};

/// The events `agent`'s settings call the hook at, each with the tools it is for when not
/// all; none for one that has a plugin instead.
fn events(agent: Agent) -> &'static [(&'static str, Option<&'static str>)] {
    match agent {
        Agent::Claude => claude::EVENTS,
        Agent::Codex => codex::EVENTS,
        Agent::Gemini => gemini::EVENTS,
        Agent::OpenCode => &[],
    }
}

/// The folder in the variable `var`, else `below` in the home folder.
fn folder(var: &str, below: &str) -> Result<PathBuf> {
    let given = std::env::var_os(var).filter(|d| !d.is_empty()).map(PathBuf::from);
    Ok(given.or_else(|| std::env::home_dir().map(|h| h.join(below))).ok_or("no home folder")?)
}

/// Where the user's settings of `agent` have its hooks, or the plugin's folder.
fn place(agent: Agent) -> Result<PathBuf> {
    Ok(match agent {
        Agent::Claude => folder("CLAUDE_CONFIG_DIR", ".claude")?.join("settings.json"),
        Agent::Codex => folder("CODEX_HOME", ".codex")?.join("hooks.json"),
        Agent::Gemini => std::env::home_dir().ok_or("no home folder")?.join(".gemini").join("settings.json"),
        Agent::OpenCode => folder("XDG_CONFIG_HOME", ".config")?.join("opencode").join("plugins").join("subline-terminal"),
    })
}

/// The command the settings call. It has no path: one would be wrong after an update that
/// installs elsewhere.
fn command(agent: Agent) -> String {
    format!("subline-terminal hook {}", agent.name())
}

/// What calls the hook at an event, for `tools` when not all.
fn entry(agent: Agent, tools: Option<&str>) -> Value {
    let mut entry = Map::new();
    if let Some(tools) = tools {
        entry.insert("matcher".into(), json!(tools));
    }
    entry.insert("hooks".into(), json!([{ "type": "command", "command": command(agent) }]));
    Value::Object(entry)
}

/// The settings that call the hook at every event.
fn hooks(agent: Agent) -> Value {
    let entry = |(event, tools): &(&str, Option<&str>)| ((*event).to_owned(), json!([entry(agent, *tools)]));
    json!({ "hooks": events(agent).iter().map(entry).collect::<Map<_, _>>() })
}

/// The program of `line` when the line is `agent`'s hook and nothing else, by whatever path.
/// One within a script of the user's is the user's.
fn program_of(line: &str, agent: Agent) -> Option<&Path> {
    let program = line.trim().strip_suffix(agent.name())?.trim_end().strip_suffix("hook")?;
    let program = program.strip_suffix([' ', '\t'])?.trim();
    let quoted = ['"', '\''].into_iter().find_map(|q| Some((q, program.strip_prefix(q)?.strip_suffix(q)?)));
    let program = match quoted {
        Some((quote, inside)) => Some(inside).filter(|p| !p.contains(quote)),
        // More than one word is a line of the user's that ends in the hook.
        None => Some(program).filter(|p| !p.contains(|c: char| c.is_whitespace() || "|&;<>()\"'`".contains(c))),
    };
    let program = Path::new(program?);
    let name = program.file_name()?.to_str()?;
    matches!(name, "subline-terminal" | "subline-terminal.exe").then_some(program)
}

/// Whether `line` is the hook by a path where nothing is any more.
fn gone(line: &str, agent: Agent) -> bool {
    program_of(line, agent).is_some_and(|p| p.is_absolute() && !p.exists())
}

/// Whether the program at `path` is one of this version, which its answer to `--version` tells.
/// One of another protocol cannot tell the daemon here anything.
fn same_version(path: &Path) -> bool {
    let of = |text: &str| text.split(", ").next().map(str::to_owned);
    let out = std::process::Command::new(path).arg("--version").stdin(std::process::Stdio::null()).output();
    out.is_ok_and(|out| out.status.success() && of(&String::from_utf8_lossy(&out.stdout)) == of(&crate::cli::daemon::version()))
}

/// The paths by which the settings call the hook and where this version's program is not.
fn strays(agent: Agent, settings: &Value) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = Vec::new();
    for (event, _) in events(agent) {
        for (_, _, line) in ours(agent, settings, event) {
            let path = program_of(&line, agent).filter(|p| p.is_absolute()).map(Path::to_owned);
            paths.extend(path.filter(|p| !paths.contains(p)));
        }
    }
    paths.retain(|p| !same_version(p));
    paths
}

/// Whether any of the hooks, at whatever event, is `agent`'s hook or a script that calls it.
fn ever_set(agent: Agent, settings: &Value) -> bool {
    let events = settings["hooks"].as_object().into_iter().flat_map(|hooks| hooks.values());
    let hooks = events.flat_map(|e| e.as_array().into_iter().flatten()).flat_map(|e| e["hooks"].as_array().into_iter().flatten());
    hooks.filter_map(|h| h["command"].as_str()).any(|line| calls(line, agent))
}

/// Whether `line` has the hook of `agent` in it.
fn calls(line: &str, agent: Agent) -> bool {
    line.contains("subline-terminal") && line.contains(&format!("hook {}", agent.name()))
}

/// Where in the hooks at `event` the settings call exactly the hook: the entry, the place in
/// its list, and the command.
fn ours(agent: Agent, settings: &Value, event: &str) -> Vec<(usize, usize, String)> {
    let mut found = Vec::new();
    for (i, entry) in settings["hooks"][event].as_array().into_iter().flatten().enumerate() {
        for (j, hook) in entry["hooks"].as_array().into_iter().flatten().enumerate() {
            if let Some(line) = hook["command"].as_str().filter(|line| program_of(line, agent).is_some()) {
                found.push((i, j, line.to_owned()));
            }
        }
    }
    found
}

/// Puts the hook in at the events without it, and its command right where its path leads to no
/// program of this version.
fn put_in(agent: Agent, text: &mut Text) -> std::result::Result<(), String> {
    let settings = text.value();
    if !settings.is_object() {
        return Err("the settings are no object".into());
    }
    if !matches!(settings["hooks"], Value::Null | Value::Object(_)) {
        return Err("`hooks` is no object".into());
    }
    let strays = strays(agent, &settings);
    for (event, _) in events(agent) {
        if !matches!(settings["hooks"][event], Value::Null | Value::Array(_)) {
            return Err(format!("`hooks.{event}` is no list"));
        }
        for (i, j, line) in ours(agent, &settings, event) {
            if program_of(&line, agent).is_some_and(|p| strays.iter().any(|s| s == p)) {
                text.set(&[Step::Name("hooks"), Step::Name(event), Step::At(i), Step::Name("hooks"), Step::At(j), Step::Name("command")], &command(agent));
            }
        }
    }
    let lacking = missing(agent, &text.value());
    let new = |event: &str| entry(agent, events(agent).iter().find(|(e, _)| *e == event).and_then(|(_, tools)| *tools));
    if settings["hooks"].is_null() {
        text.take(&[Step::Name("hooks")]);
        text.add(&[], Some("hooks"), &hooks(agent)["hooks"]);
        return Ok(());
    }
    for event in lacking {
        if settings["hooks"][event].is_array() {
            text.add(&[Step::Name("hooks"), Step::Name(event)], None, &new(event));
        } else {
            text.take(&[Step::Name("hooks"), Step::Name(event)]);
            text.add(&[Step::Name("hooks")], Some(event), &json!([new(event)]));
        }
    }
    Ok(())
}

/// Takes every call of the hook out, at events of another version too, with what is left
/// empty by it.
fn take_out(agent: Agent, text: &mut Text) {
    let settings = text.value();
    let Some(all) = settings["hooks"].as_object() else { return };
    let mut taken = false;
    for event in all.keys() {
        let at = [Step::Name("hooks"), Step::Name(event)];
        for (i, j, _) in ours(agent, &settings, event).into_iter().rev() {
            text.take(&[at[0], at[1], Step::At(i), Step::Name("hooks"), Step::At(j)]);
            taken = true;
            if text.value()["hooks"][event][i]["hooks"].as_array().is_some_and(Vec::is_empty) {
                text.take(&[at[0], at[1], Step::At(i)]);
            }
            if text.value()["hooks"][event].as_array().is_some_and(Vec::is_empty) {
                text.take(&at);
            }
        }
    }
    if taken && text.value()["hooks"].as_object().is_some_and(Map::is_empty) {
        text.take(&[Step::Name("hooks")]);
    }
}

/// What stands over the line this program added to Codex's `config.toml`.
const MARK: &str = "# Added by subline-terminal hook codex --install";

/// Codex's `config.toml` with its windows kept apart, or without the line that did that when
/// this program added it.
fn windows(text: &str, apart: bool) -> std::result::Result<String, String> {
    // What is written has the line ends `\n` alone, and nobody would see the others go.
    let returns = text.contains("\r\n");
    if returns && text.replace("\r\n", "").contains('\n') {
        return Err("its lines end in two ways: change it by hand".into());
    }
    let mut config: toml_edit::DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| e.to_string())?;
    let key = "daemon_auto_start";
    if apart {
        let features = config.entry("features").or_insert_with(toml_edit::table);
        if let Some(features) = features.as_table_mut() {
            let above = features.key(key).and_then(|k| k.leaf_decor().prefix()).and_then(|p| p.as_str()).unwrap_or_default().to_owned();
            if let Some(value) = features.get_mut(key).and_then(toml_edit::Item::as_value_mut) {
                let decor = value.decor().clone();
                *value = false.into();
                *value.decor_mut() = decor;
            } else {
                features.insert(key, toml_edit::value(false));
            }
            if let Some(mut key) = features.key_mut(key) {
                key.leaf_decor_mut().set_prefix(format!("{above}{MARK}\n"));
            }
        } else if let Some(features) = features.as_table_like_mut() {
            // Written within one line: there is none to mark.
            features.insert(key, toml_edit::value(false));
        }
    } else if let Some(features) = config.get_mut("features").and_then(toml_edit::Item::as_table_mut) {
        let prefix = features.key(key).and_then(|k| k.leaf_decor().prefix()).and_then(|p| p.as_str());
        if prefix.is_some_and(|p| p.contains(MARK)) {
            features.remove(key);
            if features.is_empty() {
                config.remove("features");
            }
        }
    }
    let new = config.to_string();
    Ok(if returns { new.replace('\n', "\r\n") } else { new })
}

/// The changes that put the hook in, or take it out.
fn changes(agent: Agent, put: bool) -> Result<Vec<Change>> {
    let place = place(agent)?;
    let mut changes = Vec::new();
    if agent == Agent::OpenCode {
        for (file, text) in [("package.json", opencode::PACKAGE), ("tui.js", opencode::PLUGIN)] {
            let path = place.join(file);
            changes.push(Change { old: text_of(&path)?, new: put.then(|| text.to_owned()), path, copy: false });
        }
    } else {
        let old = text_of(&place)?;
        let mut text = Text::read(old.as_deref().unwrap_or_default()).map_err(|e| format!("{}: {e}", place.display()))?;
        if put {
            put_in(agent, &mut text).map_err(|e| format!("{}: {e}: left as it is", place.display()))?;
        } else if old.is_some() {
            take_out(agent, &mut text);
        }
        let new = if put || old.is_some() { Some(text.as_str().to_owned()) } else { None };
        // A file of blanks alone is read as an object: that is no change to make.
        let same = old.as_deref().is_some_and(|o| o.trim().is_empty()) && !put;
        changes.push(Change { new: if same { old.clone() } else { new }, old, path: place.clone(), copy: true });
    }
    if agent == Agent::Codex {
        let path = place.with_file_name("config.toml");
        let old = text_of(&path)?;
        let text = old.as_deref().unwrap_or_default();
        let wrong = |e: String| format!("{}: {e}", path.display());
        if !put || !windows_apart(text).map_err(|e| wrong(e.to_string()))? {
            let new = windows(text, put).map_err(wrong)?;
            changes.push(Change { new: if old.is_none() && new.is_empty() { None } else { Some(new) }, old, path, copy: true });
        }
    }
    changes.retain(|c| c.old != c.new);
    Ok(changes)
}

/// `hook AGENT --install` and `--remove`: shows the change and makes it as far as `go` says.
pub fn install(agent: Agent, put: bool, go: Go) -> Result<i32> {
    let (changes, name) = (changes(agent, put)?, agent.name());
    if changes.is_empty() {
        eprintln!("hook {name} is {} already", if put { "set for every event" } else { "not set" });
        return Ok(0);
    }
    if !offer(&changes, go)? {
        return Ok(i32::from(go == Go::Ask));
    }
    if agent == Agent::OpenCode && !put {
        // Only when nothing else is in it.
        let _ = std::fs::remove_dir(place(agent)?);
    }
    if put {
        eprintln!("hook {name} is set. An agent that runs already takes it when it starts next.");
        if agent == Agent::Codex {
            eprintln!("Codex asks to trust the hooks then.");
        }
        warn_of_path();
    } else {
        eprintln!("hook {name} is not set any more.");
    }
    Ok(0)
}

/// Says so when an agent could not find the command its settings name.
fn warn_of_path() {
    let path = std::env::var_os("PATH");
    if subline_terminal_proto::program::which(Path::new("subline-terminal"), path.as_deref()).is_none() {
        eprintln!("subline-terminal is not on PATH here: the hook runs only where the agent finds it there.");
    }
}

/// `hook AGENT --config`: what to add on stdout, and on stderr where, and how to take it back.
pub fn config(agent: Agent) -> Result<i32> {
    let place = place(agent)?;
    let at = place.display();
    match agent {
        Agent::OpenCode => {
            print!("{}", plugin_script());
            eprintln!("\nThis script writes OpenCode 2's plugin to {at}; subline-terminal hook opencode --config | sh runs it.");
            eprintln!("Start OpenCode again after it. To take it back, remove that folder.");
        }
        _ => {
            println!("{}", serde_json::to_string_pretty(&hooks(agent))?);
            eprintln!("\nAdd these to {at} (with other hooks in it, each event's entry to that event's list).");
            if agent == Agent::Codex {
                eprintln!("In config.toml beside it, let each window run its own server, or its hooks cannot tell which session they are of:");
                eprintln!("  [features]\n  daemon_auto_start = false");
                eprintln!("Codex asks to trust the hooks when it starts next.");
            }
            eprintln!("subline-terminal hook {} --install puts them in, and --remove takes them back.", agent.name());
        }
    }
    Ok(0)
}

/// The commands for a shell that write OpenCode's plugin.
fn plugin_script() -> String {
    let (package, plugin) = (opencode::PACKAGE, opencode::PLUGIN);
    format!(
        "dir=\"${{XDG_CONFIG_HOME:-$HOME/.config}}/opencode/plugins/subline-terminal\"\nmkdir -p \"$dir\"\n\
         cat > \"$dir/package.json\" <<'END'\n{package}END\ncat > \"$dir/tui.js\" <<'END'\n{plugin}END\n"
    )
}

/// The events at which `settings` do not call `agent`'s hook.
fn missing(agent: Agent, settings: &Value) -> Vec<&'static str> {
    let called = |entry: &Value| {
        let hooks = entry["hooks"].as_array().into_iter().flatten();
        let ours = |c: &str| calls(c, agent) && !gone(c, agent);
        hooks.filter_map(|h| h["command"].as_str()).any(ours)
    };
    let set = |event: &str| settings["hooks"][event].as_array().is_some_and(|entries| entries.iter().any(called));
    events(agent).iter().map(|(event, _)| *event).filter(|e| !set(e)).collect()
}

/// Whether Codex's `config.toml` keeps its windows from sharing a server.
fn windows_apart(config: &str) -> std::result::Result<bool, toml::de::Error> {
    let config: toml::Table = config.parse()?;
    Ok(config.get("features").and_then(|f| f.get("daemon_auto_start")).and_then(toml::Value::as_bool) == Some(false))
}

/// `hook AGENT --check`: says what of [`config`] the user's settings do not have; 0 when they
/// have it all, else 1. A project's settings are not read.
pub fn check(agent: Agent) -> Result<i32> {
    let (path, name) = (place(agent)?, agent.name());
    let at = path.display();
    if agent == Agent::OpenCode {
        let is = |file: &str, text: &str| std::fs::read_to_string(path.join(file)).is_ok_and(|t| t == text);
        let there = is("tui.js", opencode::PLUGIN) && is("package.json", opencode::PACKAGE);
        let what = match there {
            true => "the plugin is there",
            false if path.exists() => "the plugin is damaged or another version's (subline-terminal hook opencode --install corrects it)",
            false => "the plugin is not set (subline-terminal hook opencode --install adds it)",
        };
        println!("{at}: {what}");
        return Ok(i32::from(!there));
    }
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("{at}: {e}").into()),
        Err(e) => {
            println!("{at}: {e}: no hook is set (subline-terminal hook {name} --install sets it)");
            return Ok(1);
        }
    };
    let settings = Text::read(&text).map_err(|e| format!("{at}: {e}"))?.value();
    let mut missing = missing(agent, &settings);
    // Only holding a request needs it; the status is told without.
    if agent == Agent::Claude && !Config::load().0.holds_permissions() {
        missing.retain(|event| *event != "PermissionRequest");
    }
    if missing.is_empty() {
        println!("{at}: hook {name} is set for every event");
    } else if !ever_set(agent, &settings) {
        println!("{at}: hook {name} is not set (subline-terminal hook {name} --install adds it)");
        return Ok(1);
    } else {
        println!("{at}: hook {name} is not set for {} (subline-terminal hook {name} --install adds it)", missing.join(", "));
    }
    let mut set = missing.is_empty();
    for stray in strays(agent, &settings) {
        let what = if stray.exists() { "is not this version's" } else { "is not there" };
        println!("{at}: hook {name} calls {}, which {what} (subline-terminal hook {name} --install corrects it)", stray.display());
        set = false;
    }
    if agent == Agent::Codex {
        let config = path.with_file_name("config.toml");
        let text = std::fs::read_to_string(&config).unwrap_or_default();
        if !windows_apart(&text).map_err(|e| format!("{}: {e}", config.display()))? {
            println!("{}: features.daemon_auto_start is not false: hooks of windows that share a server tell nothing", config.display());
            set = false;
        }
    }
    Ok(i32::from(!set))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_printed_are_the_ones_the_check_looks_for() {
        for agent in [Agent::Claude, Agent::Codex, Agent::Gemini] {
            let mut settings = hooks(agent);
            assert_eq!(missing(agent, &settings), Vec::<&str>::new(), "{agent:?}");
            let first = events(agent)[0].0;
            settings["hooks"].as_object_mut().unwrap().remove(first);
            assert_eq!(missing(agent, &settings), [first]);
            assert_eq!(missing(agent, &json!({})).len(), events(agent).len());
        }
    }

    #[test]
    fn a_hook_of_another_tool_or_agent_is_not_the_one_looked_for() {
        let hook = |command: &str| json!([{ "matcher": "", "hooks": [{ "type": "command", "command": command }] }]);
        let dir = subline_terminal_testkit::Scratch::new("hook-elsewhere");
        let elsewhere = dir.join("subline-terminal");
        std::fs::write(&elsewhere, "").unwrap();
        let mut settings = hooks(Agent::Claude);
        settings["hooks"]["Stop"] = hook("other-tool hook");
        settings["hooks"]["SessionEnd"] = hook("subline-terminal hook codex");
        settings["hooks"]["Notification"] = hook(&format!("{} hook claude", elsewhere.display()));
        assert_eq!(missing(Agent::Claude, &settings), ["Stop", "SessionEnd"]);
    }

    #[test]
    fn codexs_windows_are_apart_only_when_its_config_says_so() {
        assert!(windows_apart("model = \"x\"\n[features]\ndaemon_auto_start = false\n").unwrap());
        assert!(!windows_apart("[features]\ndaemon_auto_start = true\n").unwrap());
        assert!(!windows_apart("").unwrap());
        assert!(windows_apart("[features").is_err());
    }

    /// The settings `text` with the hook of Claude Code put in.
    fn with_hook(text: &str) -> Text {
        let mut text = Text::read(text).unwrap();
        put_in(Agent::Claude, &mut text).unwrap();
        text
    }

    #[test]
    fn the_hook_goes_in_beside_what_is_there_and_comes_out_alone() {
        let before = "{\n  // mine\n  \"model\": \"x\",\n  \"hooks\": {\n    \"Stop\": [\n      { \"hooks\": [{ \"type\": \"command\", \"command\": \"beep\" }] } // beeps\n    ]\n  }\n}\n";
        for before in [before, "{}\n", "{\n  \"model\": \"x\"\n}\n"] {
            let mut text = with_hook(before);
            assert_eq!(missing(Agent::Claude, &text.value()), Vec::<&str>::new(), "{}", text.as_str());
            assert_eq!(with_hook(text.as_str()), text, "put in once");
            take_out(Agent::Claude, &mut text);
            assert_eq!(text.as_str(), before);
        }
    }

    #[test]
    fn an_entry_by_a_path_that_is_gone_is_made_right() {
        let old = hooks(Agent::Claude).to_string().replace("subline-terminal hook", "/nix/store/none/bin/subline-terminal hook");
        assert_eq!(missing(Agent::Claude, &serde_json::from_str(&old).unwrap()).len(), events(Agent::Claude).len(), "it runs nothing");
        assert_eq!(with_hook(&old).value(), hooks(Agent::Claude));
        let mut text = Text::read(&old).unwrap();
        take_out(Agent::Claude, &mut text);
        assert_eq!(text.value(), json!({}));
    }

    #[cfg(unix)]
    #[test]
    fn an_entry_by_the_path_of_another_version_is_named_and_made_right() {
        use std::os::unix::fs::PermissionsExt;
        let dir = subline_terminal_testkit::Scratch::new("hook-old");
        let program = dir.join("subline-terminal");
        let says = |version: &str| {
            std::fs::write(&program, format!("#!/bin/sh\necho '{version}'\n")).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let set = hooks(Agent::Claude).to_string().replace("subline-terminal hook", &format!("{} hook", program.display()));
        let settings: Value = serde_json::from_str(&set).unwrap();
        says(&crate::cli::daemon::version());
        assert_eq!(strays(Agent::Claude, &settings), Vec::<PathBuf>::new());
        assert_eq!(with_hook(&set).value(), settings, "a path that works stays");
        says("subline-terminal 0.0.1 (protocol 1, subline-terminald build 1)");
        assert_eq!(strays(Agent::Claude, &settings), std::slice::from_ref(&program));
        assert_eq!(with_hook(&set).value(), hooks(Agent::Claude));
    }

    #[test]
    fn a_hook_that_was_never_set_is_told_from_one_that_lost_an_event() {
        let ever = |text: &str| ever_set(Agent::Claude, &serde_json::from_str(text).unwrap());
        let with = |line: &str| format!(r#"{{"hooks":{{"Stop":[{{"hooks":[{{"type":"command","command":"{line}"}}]}}]}}}}"#);
        assert!(!ever("{}") && !ever(&with("beep")) && !ever(&with("subline-terminal hook codex")));
        assert!(ever(&with("subline-terminal hook claude")) && ever(&with("/gone/subline-terminal hook claude")));
    }

    #[test]
    fn a_script_of_the_users_that_calls_the_hook_is_not_taken_out() {
        let program = |line| program_of(line, Agent::Claude).map(|p| p.to_str().unwrap());
        assert_eq!(program("\"/a b/subline-terminal\" hook claude"), Some("/a b/subline-terminal"));
        for other in [
            "tee log | subline-terminal hook claude",
            "/none/tee log | /x/subline-terminal hook claude",
            "env A=1 /x/subline-terminal hook claude",
            "'/a' && '/x/subline-terminal' hook claude",
            "subline-terminal hook codex",
            "subline-terminal hook claude --check",
            "my-subline-terminal hook claude",
        ] {
            assert_eq!(program(other), None, "{other}");
            assert!(!gone(other, Agent::Claude), "{other}");
        }
        let own = r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"tee log | subline-terminal hook claude"}]}]}}"#;
        let mut text = with_hook(own);
        assert_eq!(text.value()["hooks"]["Stop"].as_array().unwrap().len(), 1, "it calls the hook already");
        take_out(Agent::Claude, &mut text);
        assert_eq!(text.value(), serde_json::from_str::<Value>(own).unwrap());
    }

    #[test]
    fn settings_of_another_shape_are_left_alone() {
        for (odd, why) in [("[]", "no object"), ("{\"hooks\": []}", "`hooks` is"), ("{\"hooks\": {\"Stop\": {}}}", "`hooks.Stop`")] {
            let mut text = Text::read(odd).unwrap();
            assert!(put_in(Agent::Claude, &mut text).unwrap_err().contains(why), "{odd}");
            assert_eq!(text.as_str(), odd);
        }
        assert_eq!(missing(Agent::Claude, &with_hook("{\"hooks\": null}").value()), Vec::<&str>::new());
    }

    #[test]
    fn codexs_line_is_taken_back_only_when_it_was_added_here() {
        for before in ["", "model = \"x\" # mine\n", "[features]\nother = true\n\n[tui]\na = 1\n", "a = 1\r\n[features]\r\nother = true\r\n"] {
            let apart = windows(before, true).unwrap();
            assert!(windows_apart(&apart).unwrap(), "{apart}");
            assert_eq!(windows(&apart, false).unwrap(), before, "{apart}");
        }
        let own = "[features]\ndaemon_auto_start = false\n";
        assert_eq!(windows(own, false).unwrap(), own);
        let changed = windows("[features]\n# why\ndaemon_auto_start = true\n", true).unwrap();
        assert!(changed.contains("# why") && windows_apart(&changed).unwrap(), "{changed}");
        let kept = windows("[features]\ndaemon_auto_start = true # mine\n", true).unwrap();
        assert!(kept.contains("false # mine"), "{kept}");
        assert!(windows("a = 1\r\nb = 2\n", true).unwrap_err().contains("two ways"));
        assert!(windows_apart(&windows("features = { a = true }\n", true).unwrap()).unwrap());
    }

    #[test]
    fn no_line_of_the_plugin_ends_the_text_that_writes_it() {
        assert!(plugin_script().lines().filter(|l| *l == "END").count() == 2);
    }
}
