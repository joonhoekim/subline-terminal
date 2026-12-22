//! What connects an agent to `hook AGENT`: `--config` prints it and where it goes, and
//! `--check` says whether it is there. Neither changes a file.

use std::path::PathBuf;

use serde_json::{Map, Value, json};
use subline_terminal_core::config::Config;

use super::{Agent, claude, codex, gemini, opencode};
use crate::cli::Result;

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

/// The settings that call the hook at every event.
fn hooks(agent: Agent) -> Value {
    let entry = |(event, tools): &(&str, Option<&str>)| {
        let mut entry = Map::new();
        if let Some(tools) = tools {
            entry.insert("matcher".into(), json!(tools));
        }
        entry.insert("hooks".into(), json!([{ "type": "command", "command": format!("subline-terminal hook {}", agent.name()) }]));
        ((*event).to_owned(), json!([entry]))
    };
    json!({ "hooks": events(agent).iter().map(entry).collect::<Map<_, _>>() })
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
            eprintln!("To take them back, remove them again.");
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
    let calls = |entry: &Value| {
        let hooks = entry["hooks"].as_array().into_iter().flatten();
        let ours = |c: &str| c.contains("subline-terminal") && c.contains(&format!("hook {}", agent.name()));
        hooks.filter_map(|h| h["command"].as_str()).any(ours)
    };
    let set = |event: &str| settings["hooks"][event].as_array().is_some_and(|entries| entries.iter().any(calls));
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
        println!(
            "{at}: {}",
            if there { "the plugin is there" } else { "the plugin is not there, or is another version's (subline-terminal hook opencode --config)" }
        );
        return Ok(i32::from(!there));
    }
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) => {
            println!("{at}: {e}: no hook is set");
            return Ok(1);
        }
    };
    let settings: Value = serde_json::from_str(&text).map_err(|e| format!("{at}: {e}"))?;
    let mut missing = missing(agent, &settings);
    // Only holding a request needs it; the status is told without.
    if agent == Agent::Claude && !Config::load().0.holds_permissions() {
        missing.retain(|event| *event != "PermissionRequest");
    }
    if missing.is_empty() {
        println!("{at}: hook {name} is set for every event");
    } else {
        println!("{at}: hook {name} is not set for {} (subline-terminal hook {name} --config prints the settings)", missing.join(", "));
    }
    let mut set = missing.is_empty();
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
        let mut settings = hooks(Agent::Claude);
        settings["hooks"]["Stop"] = hook("other-tool hook");
        settings["hooks"]["SessionEnd"] = hook("subline-terminal hook codex");
        settings["hooks"]["Notification"] = hook("/nix/store/x/bin/subline-terminal hook claude");
        assert_eq!(missing(Agent::Claude, &settings), ["Stop", "SessionEnd"]);
    }

    #[test]
    fn codexs_windows_are_apart_only_when_its_config_says_so() {
        assert!(windows_apart("model = \"x\"\n[features]\ndaemon_auto_start = false\n").unwrap());
        assert!(!windows_apart("[features]\ndaemon_auto_start = true\n").unwrap());
        assert!(!windows_apart("").unwrap());
        assert!(windows_apart("[features").is_err());
    }

    #[test]
    fn no_line_of_the_plugin_ends_the_text_that_writes_it() {
        assert!(plugin_script().lines().filter(|l| *l == "END").count() == 2);
    }
}
