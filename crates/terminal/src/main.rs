//! subline-terminal: a window on one session that subline-terminald keeps. Closing the window
//! leaves the session running; `subline-terminal attach NAME` shows it again, and `attach --here
//! NAME` in the terminal it is typed in.

// Much of what fingers and the window's own title bar do is for Linux's alone.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

mod beside;
mod bindings;
mod boxes;
mod commands;
mod config;
mod find;
mod font;
mod help;
mod here;
mod hints;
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
mod panes;
mod picker;
mod picture;
mod prompt;
mod scene;
mod schemes;
mod scroll;
mod scrollbar;
mod selection;
mod settings;
mod status;
#[cfg(unix)]
mod tmux;
mod tui;
mod view;
#[cfg(windows)]
mod windows;

use std::time::{Duration, Instant};

use subline_terminal_proto::{self as proto, Notice, Request};

#[derive(Debug, PartialEq)]
pub enum Start {
    /// As the settings' `start` says.
    Chosen,
    /// The session picker when there are sessions, else a new one.
    Pick,
    /// The newest layouts kept as windows closed, taken back from the daemon: one in this
    /// window, each other in a window of its own. With none kept, as `Pick`.
    Recent,
    New(Option<String>),
    Attach(String),
    /// A new session running this program and its arguments, by this name if one is given.
    Run {
        name: Option<String>,
        command: Vec<String>,
    },
    /// Panes as a window had them before a hot restart (`panes::write_args`).
    Restore(proto::Layout),
}

impl Start {
    /// What `Chosen` is with the settings' `start`.
    pub fn as_set(self, start: &str) -> Self {
        match self {
            Self::Chosen if start == "recent" => Self::Recent,
            Self::Chosen => Self::New(None),
            start => start,
        }
    }
}

#[cfg(windows)]
use self::windows::run;
#[cfg(target_os = "linux")]
use linux::run;
#[cfg(target_os = "macos")]
use macos::run;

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
    config::Config::load().0.for_sessions();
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

/// `send NAME TEXT [--wait [500ms]] [--timeout 1m]`: with `--wait`, until the session wrote
/// and then wrote nothing for that long; 2 when the time ran out first.
fn send(name: &str, text: &str, rest: &[&str]) -> Result<i32, Box<dyn std::error::Error>> {
    const USAGE: &str = "send NAME TEXT [--wait [500ms]] [--timeout 1m]";
    // `send NAME --wait` would type the flag.
    if matches!(text, "--wait" | "--timeout") {
        return Err(USAGE.into());
    }
    let (mut quiet, mut timeout) = (None, None);
    let mut words = rest.iter().peekable();
    while let Some(word) = words.next() {
        match *word {
            "--wait" => quiet = Some(words.next_if(|w| status::duration(w).is_some()).and_then(|w| status::duration(w)).unwrap_or(Duration::from_millis(500))),
            "--timeout" => timeout = Some(words.next().and_then(|t| status::duration(t)).ok_or(USAGE)?),
            _ => return Err(USAGE.into()),
        }
    }
    if timeout.is_some() && quiet.is_none() {
        return Err(USAGE.into());
    }
    let timeout = timeout.unwrap_or(Duration::from_secs(60));
    let mut daemon = proto::connect()?;
    // The last output's time, None once the session ended.
    let written = |daemon: &mut proto::Stream| -> Result<Option<u64>, Box<dyn std::error::Error>> {
        let list = ask(daemon, &Request::List, |n| if let Notice::Sessions(list) = n { Some(list) } else { None })?;
        let s = list.into_iter().find(|s| s.name == name).ok_or_else(|| format!("no session {name} (renamed or ended)"))?;
        Ok(s.ended.is_none().then_some(s.active_ms))
    };
    let before = written(&mut daemon)?;
    proto::write(&mut daemon, &Request::Send { name: name.to_owned(), bytes: text.as_bytes().to_vec() })?;
    let after = written(&mut daemon)?;
    let (Some(quiet), Some(mut seen)) = (quiet, before) else { return Ok(0) };
    // Output came when the time of the last one changed; it settled when it has not for `quiet`.
    let (until, mut came, mut changed) = (Instant::now() + timeout, false, Instant::now());
    let mut now = after;
    loop {
        match now {
            None => return Ok(0),
            Some(t) if t != seen => (seen, came, changed) = (t, true, Instant::now()),
            Some(_) if came && changed.elapsed() >= quiet => return Ok(0),
            Some(_) => {}
        }
        if Instant::now() >= until {
            return Ok(2);
        }
        std::thread::sleep(Duration::from_millis(50));
        now = written(&mut daemon)?;
    }
}

/// What `pick` takes from the notices that answer `request`, or the daemon's error.
fn ask<T>(daemon: &mut proto::Stream, request: &Request, mut pick: impl FnMut(Notice) -> Option<T>) -> Result<T, Box<dyn std::error::Error>> {
    proto::write(daemon, request)?;
    while let Some(notice) = proto::read::<Notice>(daemon)? {
        if let Notice::Error(err) = notice {
            return Err(err.into());
        }
        if let Some(t) = pick(notice) {
            return Ok(t);
        }
    }
    Err("the daemon hung up".into())
}

fn peek(daemon: &mut proto::Stream, name: &str, rows: u16) -> Result<proto::Screen, Box<dyn std::error::Error>> {
    let request = Request::Peek { name: name.to_owned(), offset: 0, rows };
    ask(daemon, &request, |n| match n {
        Notice::Peek { screen, .. } => Some(screen),
        _ => None,
    })?
    .ok_or_else(|| format!("no session {name}").into())
}

/// The session's last `lines` lines, its whole history without; one look asks for one row first
/// to learn how many there are, as the rows past them would come as blank cells.
fn capture(name: &str, lines: Option<usize>) -> Result<(), Box<dyn std::error::Error>> {
    if lines == Some(0) {
        return Ok(());
    }
    let mut daemon = proto::connect()?;
    let all = peek(&mut daemon, name, 1)?.history + 1;
    let rows = lines.unwrap_or(all).min(all).clamp(1, u16::MAX as usize) as u16;
    let mut text = peek(&mut daemon, name, rows)?.text();
    while text.last().is_some_and(String::is_empty) {
        text.pop();
    }
    for line in text {
        println!("{line}");
    }
    Ok(())
}

fn commands(daemon: &mut proto::Stream, name: &str) -> Result<Vec<proto::Command>, Box<dyn std::error::Error>> {
    ask(daemon, &Request::HistoryOf { name: name.to_owned() }, |n| match n {
        Notice::History(h) => Some(h),
        _ => None,
    })
}

/// The commands typed at the session's prompts, the oldest first: how each ended, how long it
/// ran, what it was.
fn history(name: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mut daemon = proto::connect()?;
    for c in commands(&mut daemon, name)?.iter().rev() {
        let status = match (c.done, c.status) {
            (false, _) => "…".to_owned(),
            (true, Some(s)) => s.to_string(),
            (true, None) => "-".to_owned(),
        };
        let ms = c.ms.map_or("-".to_owned(), |ms| format!("{ms}ms"));
        println!("{status}\t{ms}\t{}", c.text);
    }
    Ok(())
}

/// `line` typed at the session's prompt; once its next prompt comes, its output printed and its
/// status returned. The prompts are the shell integration's (OSC 133), so a shell without it is
/// told apart by the line never showing as a command. Not typed into a full-screen program, nor
/// while the last command runs: the keys would go to it.
fn exec(name: &str, line: &str) -> Result<i32, Box<dyn std::error::Error>> {
    use std::time::{Duration, Instant};
    if line.contains(['\n', '\r']) {
        return Err("exec takes one line".into());
    }
    let mut daemon = proto::connect()?;
    let sessions = ask(&mut daemon, &Request::List, |n| match n {
        Notice::Sessions(s) => Some(s),
        _ => None,
    })?;
    match sessions.iter().find(|s| s.name == name) {
        None => return Err(format!("no session {name}").into()),
        Some(s) if s.ended.is_some() => return Err(format!("{name} has ended").into()),
        Some(_) => {}
    }
    if peek(&mut daemon, name, 1)?.modes.alt_screen {
        return Err(format!("{name} shows a full-screen program").into());
    }
    let before = commands(&mut daemon, name)?;
    if before.first().is_some_and(|c| !c.done) {
        return Err(format!("{name} is still running {}", before[0].text).into());
    }
    // The number, not the count: once the history is full, old prompts go as new ones come.
    let last = before.first().map(|c| c.n);
    let enter = if cfg!(windows) { "\r" } else { "\n" };
    let request = Request::Send { name: name.to_owned(), bytes: format!("{line}{enter}").into_bytes() };
    proto::write(&mut daemon, &request)?;
    let (typed, mut seen) = (Instant::now(), false);
    let command = loop {
        match commands(&mut daemon, name)?.into_iter().next() {
            Some(c) if Some(c.n) != last => {
                if c.done {
                    break c;
                }
                seen = true;
            }
            _ if seen => return Err(format!("{name}: the command's output outgrew the history, so how it ended is lost").into()),
            _ if typed.elapsed() > Duration::from_secs(5) => {
                return Err(
                    format!("{name} shows no prompts: exec needs the shell integration (bash, PowerShell), and output no longer than the history").into()
                );
            }
            _ => {}
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let output = ask(&mut daemon, &Request::CommandOutputOf { name: name.to_owned(), below: command.line }, |n| match n {
        Notice::CommandOutput(text) => Some(text),
        _ => None,
    })?;
    if !output.is_empty() {
        println!("{output}");
    }
    Ok(command.status.unwrap_or(0))
}

const USAGE: &str = "usage: subline-terminal [pick | new [-d] [NAME] | attach NAME | attach --here [--create] NAME | attach --beside [--focus] NAME | run [-d | --beside [--focus]] [--name NAME] [--] PROGRAM [ARGS...] | ls [--json | --watch] | self | status busy|idle|waiting|done|error [NOTE | --edited FILE] | status clear | say [TEXT...] | peers [--changed | --json] | wait NAME --for STATE[,STATE...] [--next] [--timeout 20m] | claude [ARGS...] | hook claude | kill NAME | send NAME TEXT [--wait [500ms]] [--timeout 1m] | capture NAME [-n LINES] | history NAME | exec NAME -- COMMAND... | upgrade | config schema | config check [FILE] | shell-integration bash|powershell]";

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

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn is_detached(word: &str) -> bool {
    matches!(word, "-d" | "--detached")
}

/// What the words after `run` ask.
#[derive(Debug, PartialEq)]
struct RunWords {
    detached: bool,
    /// Shown beside the session it runs in, taking the keys when `focus`.
    beside: bool,
    focus: bool,
    name: Option<String>,
    /// The program and its arguments.
    command: Vec<String>,
}

/// The words after `run` (`[-d | --beside [--focus]] [--name NAME] [--] PROGRAM [ARGS...]`, the
/// options in any order).
fn run_words(mut words: &[&str]) -> Option<RunWords> {
    let (mut detached, mut beside, mut focus, mut name) = (false, false, false, None);
    loop {
        match words {
            [word, rest @ ..] if is_detached(word) && !detached => (detached, words) = (true, rest),
            ["--beside", rest @ ..] if !beside => (beside, words) = (true, rest),
            ["--focus", rest @ ..] if !focus => (focus, words) = (true, rest),
            ["--name", given, rest @ ..] if name.is_none() => (name, words) = (Some(given.to_string()), rest),
            ["--", rest @ ..] => {
                words = rest;
                break;
            }
            _ => break,
        }
    }
    let command: Vec<String> = words.iter().map(|w| w.to_string()).collect();
    let fits = !command.is_empty() && !(detached && beside) && (beside || !focus);
    fits.then_some(RunWords { detached, beside, focus, name, command })
}

/// What a window is opened on, for the commands that open one.
pub fn window(words: &[&str]) -> Option<Start> {
    Some(match words {
        [] => Start::Chosen,
        ["pick"] => Start::Pick,
        ["new"] => Start::New(None),
        ["new", name] if !is_detached(name) => Start::New(Some(name.to_string())),
        ["attach", name] if !name.starts_with("--") => Start::Attach(name.to_string()),
        ["run", rest @ ..] => match run_words(rest)? {
            RunWords { detached: false, beside: false, name, command, .. } => Start::Run { name, command },
            _ => return None,
        },
        ["restore", ..] => Start::Restore(panes::read_args(words)?),
        _ => return None,
    })
}

fn main() {
    #[cfg(unix)]
    if tmux::called_as_tmux(std::env::args_os().next().as_deref()) {
        let args: Vec<String> = std::env::args().skip(1).collect();
        std::process::exit(tmux::main(&args));
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    if let Some(start) = window(&words) {
        config::Config::load().0.for_sessions();
        if let Err(err) = run(start) {
            eprintln!("subline-terminal: {err}");
            std::process::exit(1);
        }
        return;
    }
    let result = match words.as_slice() {
        ["new", "-d" | "--detached"] => detached(None, None),
        ["new", "-d" | "--detached", name] => detached(Some(name.to_string()), None),
        // Without -d or --beside, `window` took it.
        ["run", rest @ ..] => match run_words(rest) {
            Some(RunWords { beside: true, focus, name, command, .. }) => beside::run(name, command, focus),
            Some(RunWords { detached: true, name, command, .. }) => detached(name, Some(command)),
            _ => usage(),
        },
        ["attach", "--beside", name] if !name.starts_with("--") => beside::attach(name, false),
        ["attach", "--beside", "--focus", name] | ["attach", "--focus", "--beside", name] => beside::attach(name, true),
        ["attach", "--here", name] => here::run(name, false).map(|code| std::process::exit(code)),
        ["attach", "--here", "--create", name] => here::run(name, true).map(|code| std::process::exit(code)),
        ["ls"] => list(),
        ["ls", "--json"] => status::list_json(),
        ["ls", "--watch"] => status::watch(),
        ["self"] => status::own(),
        ["status", words @ ..] => status::status(words),
        ["say", words @ ..] => status::say(words),
        ["peers", words @ ..] => status::print_peers(words),
        ["wait", words @ ..] => status::wait(words).map(|code| std::process::exit(code)),
        #[cfg(unix)]
        ["claude", args @ ..] => tmux::claude(args),
        #[cfg(not(unix))]
        ["claude", ..] => Err("subline-terminal claude is for macOS and Linux: on Windows, run claude in a session and its teammates in-process".into()),
        ["hook", "claude"] => {
            status::claude_hook();
            Ok(())
        }
        ["kill", name] => kill(name),
        ["send", name, text, rest @ ..] => send(name, text, rest).map(|code| {
            if code != 0 {
                std::process::exit(code)
            }
        }),
        ["capture", name] => capture(name, None),
        ["capture", name, "-n", n] => n.parse().map_err(|_| format!("not a number of lines: {n}").into()).and_then(|n| capture(name, Some(n))),
        ["history", name] => history(name),
        ["exec", name, "--", line @ ..] if !line.is_empty() => exec(name, &line.join(" ")).map(|code| std::process::exit(code)),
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
        ["shell-integration", "ssh"] => {
            print!("{}", proto::ssh_command());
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
        _ => usage(),
    };
    if let Err(err) = result {
        eprintln!("subline-terminal: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(name: Option<&str>, command: &[&str]) -> Start {
        Start::Run { name: name.map(str::to_owned), command: command.iter().map(|w| w.to_string()).collect() }
    }

    #[test]
    fn run_takes_a_name_and_the_detached_mark_in_any_order_before_the_program() {
        assert_eq!(window(&["run", "make", "-d"]), Some(run(None, &["make", "-d"])));
        assert_eq!(window(&["run", "--name", "build", "make"]), Some(run(Some("build"), &["make"])));
        assert_eq!(window(&["run", "--name", "x", "--", "--name", "y"]), Some(run(Some("x"), &["--name", "y"])));
        assert_eq!(window(&["run", "--name", "build"]), None, "no program");
        assert_eq!(window(&["run", "--name", "build", "-d", "make"]), None, "detached: not a window's");
        let detached = |words: &[&str]| run_words(words).map(|w| (w.detached, w.name, w.command.join(" ")));
        assert_eq!(detached(&["-d", "--name", "w1", "claude", "--resume"]), Some((true, Some("w1".into()), "claude --resume".into())));
        assert_eq!(detached(&["--name", "w1", "--detached", "--", "-d"]), Some((true, Some("w1".into()), "-d".into())));
        assert_eq!(detached(&["-d", "-d", "x"]), Some((true, None, "-d x".into())), "the second -d is the program");
    }

    #[test]
    fn run_beside_takes_focus_and_a_name_and_is_not_a_windows() {
        let words = |w: &[&str]| run_words(w);
        let beside = |focus, name: Option<&str>, command: &[&str]| RunWords {
            detached: false,
            beside: true,
            focus,
            name: name.map(str::to_owned),
            command: command.iter().map(|w| w.to_string()).collect(),
        };
        assert_eq!(words(&["--beside", "--name", "w1", "--", "worker", "--focus"]), Some(beside(false, Some("w1"), &["worker", "--focus"])));
        assert_eq!(words(&["--focus", "--beside", "worker"]), Some(beside(true, None, &["worker"])));
        assert_eq!(words(&["--focus", "worker"]), None, "--focus only beside");
        assert_eq!(words(&["--beside", "-d", "worker"]), None, "beside or detached");
        assert_eq!(window(&["run", "--beside", "worker"]), None, "not a window's");
    }

    #[test]
    fn restore_opens_a_window_on_the_layout_written() {
        let saved = proto::Layout { mode: panes::Mode::Bsp, root: proto::layout::Node::Pane("--x".into()), focus: 0, zoom: false };
        let args = panes::write_args(&saved);
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        assert_eq!(words, ["restore", "bsp", "pane", "--x"]);
        assert_eq!(window(&words), Some(Start::Restore(saved)));
        assert_eq!(window(&["restore", "bsp", "pane"]), None, "no name");
    }
}
