//! subline-terminal: a window on one session that subline-terminald keeps. Closing the window
//! leaves the session running; `subline-terminal attach NAME` shows it again, and `attach --here
//! NAME` in the terminal it is typed in.

// Much of what fingers and the window's own title bar do is for Linux's alone.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

mod bindings;
mod boxes;
mod commands;
mod config;
mod find;
mod font;
mod here;
mod keys;
mod lang;
mod links;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
mod menu;
mod mouse;
mod opener;
mod palette;
mod picker;
mod prompt;
mod scene;
mod schemes;
mod scroll;
mod scrollbar;
mod selection;
mod settings;
mod tui;
mod view;
#[cfg(windows)]
mod windows;

use subline_terminal_proto::{self as proto, Notice, Request};

pub enum Start {
    /// As the settings' `start` says.
    Chosen,
    /// The session picker when there are sessions, else a new one.
    Pick,
    New(Option<String>),
    Attach(String),
    /// A new session running this program and its arguments.
    Run(Vec<String>),
}

#[cfg(target_os = "linux")]
use linux::run;
#[cfg(target_os = "macos")]
use macos::run;
#[cfg(windows)]
use self::windows::run;

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn run(_: Start) -> Result<(), Box<dyn std::error::Error>> {
    Err("no window here: ls, kill, send and the others without one work".into())
}

fn list() -> Result<(), Box<dyn std::error::Error>> {
    let Ok(mut daemon) = proto::connect() else {
        return Ok(());
    };
    proto::write(&mut daemon, &Request::List)?;
    while let Some(notice) = proto::read::<Notice>(&mut daemon)? {
        if let Notice::Sessions(sessions) = notice {
            for s in sessions {
                let state = match (s.ended, s.attached) {
                    (Some(Some(code)), _) => format!("ended ({code})"),
                    (Some(None), _) => "ended".to_owned(),
                    (None, 0) => "detached".to_owned(),
                    (None, n) => format!("attached ({n})"),
                };
                println!("{}\t{state}\t{}", s.name, s.title);
            }
            break;
        }
    }
    Ok(())
}

/// A new session with no window on it, at 80 × 24 until one shows it; its name is printed.
fn detached(name: Option<String>, command: Option<Vec<String>>) -> Result<(), Box<dyn std::error::Error>> {
    proto::set_shell(&config::Config::load().0.shell);
    let mut daemon = proto::connect_or_start()?;
    let size = proto::Size { cols: 80, rows: 24, cell_width: 0, cell_height: 0 };
    let cwd = std::env::current_dir().ok();
    let request = match command {
        Some(command) => Request::Run { name, size, cwd, command },
        None => Request::New { name, size, cwd },
    };
    proto::write(&mut daemon, &request)?;
    while let Some(notice) = proto::read::<Notice>(&mut daemon)? {
        match notice {
            Notice::Error(err) => return Err(err.into()),
            Notice::Attached { name } => {
                println!("{name}");
                return Ok(());
            }
            _ => {}
        }
    }
    Err("the daemon hung up".into())
}

fn kill(name: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mut daemon = proto::connect()?;
    proto::write(&mut daemon, &Request::Kill { name: name.to_owned() })?;
    proto::write(&mut daemon, &Request::List)?;
    while let Some(notice) = proto::read::<Notice>(&mut daemon)? {
        match notice {
            Notice::Error(err) => return Err(err.into()),
            Notice::Sessions(_) => break,
            _ => {}
        }
    }
    Ok(())
}

fn send(name: &str, text: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mut daemon = proto::connect()?;
    proto::write(&mut daemon, &Request::Send { name: name.to_owned(), bytes: text.as_bytes().to_vec() })?;
    proto::write(&mut daemon, &Request::List)?;
    while let Some(notice) = proto::read::<Notice>(&mut daemon)? {
        match notice {
            Notice::Error(err) => return Err(err.into()),
            Notice::Sessions(_) => break,
            _ => {}
        }
    }
    Ok(())
}

const USAGE: &str = "usage: subline-terminal [pick | new [-d] [NAME] | attach NAME | attach --here [--create] NAME | run [-d] [--] PROGRAM [ARGS...] | ls | kill NAME | send NAME TEXT | upgrade | config schema | config check [FILE] | shell-integration bash|powershell]";

/// The PS1 of the settings' prompt.theme for `prompt --status N --duration MS`; nothing for
/// "shell", the prompt bash has.
fn prompt_for(args: &[&str]) -> String {
    let arg = |name: &str| args.iter().position(|a| *a == name).and_then(|i| args.get(i + 1)).copied();
    let (config, _) = config::Config::load();
    let Some(theme) = prompt::theme(&config.prompt_theme) else { return String::new() };
    let status = arg("--status").and_then(|s| s.parse().ok()).unwrap_or(0);
    let duration = arg("--duration").and_then(|s| s.parse().ok());
    prompt::render(&theme, &prompt::Context::here(status, duration))
}

/// The settings file's warnings; none is success.
fn check(file: Option<std::path::PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    let path = file.unwrap_or_else(config::path);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (_, warnings) = config::Config::parse(&text);
    for w in &warnings {
        println!("{}: {w}", path.display());
    }
    if warnings.is_empty() { Ok(()) } else { Err(format!("{} warnings", warnings.len()).into()) }
}

fn is_detached(word: &str) -> bool {
    matches!(word, "-d" | "--detached")
}

/// What a window is opened on, for the commands that open one.
pub fn window(words: &[&str]) -> Option<Start> {
    Some(match words {
        [] => Start::Chosen,
        ["pick"] => Start::Pick,
        ["new"] => Start::New(None),
        ["new", name] if !is_detached(name) => Start::New(Some(name.to_string())),
        ["attach", name] if !name.starts_with("--") => Start::Attach(name.to_string()),
        ["run", "--", command @ ..] if !command.is_empty() => Start::Run(command.iter().map(|c| c.to_string()).collect()),
        ["run", command @ ..] if command.first().is_some_and(|c| *c != "--" && !is_detached(c)) => Start::Run(command.iter().map(|c| c.to_string()).collect()),
        _ => return None,
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    if let Some(start) = window(&words) {
        proto::set_shell(&config::Config::load().0.shell);
        if let Err(err) = run(start) {
            eprintln!("subline-terminal: {err}");
            std::process::exit(1);
        }
        return;
    }
    let result = match words.as_slice() {
        ["new", "-d" | "--detached"] => detached(None, None),
        ["new", "-d" | "--detached", name] => detached(Some(name.to_string()), None),
        ["run", "-d" | "--detached", "--", command @ ..] if !command.is_empty() => detached(None, Some(command.iter().map(|c| c.to_string()).collect())),
        ["run", "-d" | "--detached", command @ ..] if command.first().is_some_and(|c| *c != "--") => {
            detached(None, Some(command.iter().map(|c| c.to_string()).collect()))
        }
        ["attach", "--here", name] => here::run(name, false).map(|code| std::process::exit(code)),
        ["attach", "--here", "--create", name] => here::run(name, true).map(|code| std::process::exit(code)),
        ["ls"] => list(),
        ["kill", name] => kill(name),
        ["send", name, text] => send(name, text),
        ["upgrade"] => proto::connect_or_start().map(drop).map_err(Into::into),
        ["prompt", "--demo", names @ ..] => {
            print!("{}", prompt::demo(names));
            Ok(())
        }
        ["prompt", rest @ ..] => {
            print!("{}", prompt_for(rest));
            Ok(())
        }
        ["shell-integration", "bash"] => {
            print!("{}", proto::BASH);
            Ok(())
        }
        ["shell-integration", "powershell"] => {
            print!("{}", proto::POWERSHELL);
            Ok(())
        }
        ["config", "schema"] => {
            print!("{}", config::schema());
            Ok(())
        }
        ["config", "check", rest @ ..] if rest.len() <= 1 => check(rest.first().map(std::path::PathBuf::from)),
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    };
    if let Err(err) = result {
        eprintln!("subline-terminal: {err}");
        std::process::exit(1);
    }
}
