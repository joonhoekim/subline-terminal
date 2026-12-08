//! subline-terminal: a terminal window whose panes each show a session that subline-terminald
//! keeps, and the commands that list, start and drive those sessions. Closing the window leaves
//! its sessions running; `subline-terminal attach NAME` shows one again, and `attach --here NAME`
//! in the terminal it is typed in.

mod cli;
mod platform;

use cli::{beside, here, hook, sessions, status, upgrade};
use subline_terminal_core::{
    config, prompt,
    start::{RunWords, Start, run_words},
};
use subline_terminal_proto as proto;

const USAGE: &str = "\
usage: subline-terminal [COMMAND]

Windows
  (no command)                                a window on what the settings open
  pick                                        a window on the session used last that none shows
  new [NAME]                                  a window on a new session
  attach NAME                                 a window on a session there is
  run [--name NAME] [--] PROGRAM [ARGS...]    a window on a session that runs PROGRAM
  restore LAYOUT...                           a window on panes as the app wrote them

Sessions
  new -d [NAME]                               a new session without a window; prints its name
  run -d [--name NAME] [--] PROGRAM [ARGS...] as run, without a window; prints its name
  run --beside [--focus] [--name NAME] [--] PROGRAM [ARGS...]
                                              as run, in a pane beside the session it is typed in
  attach --beside [--focus] NAME              a session in a pane beside the one it is typed in
  attach --here [--create] NAME               a session in the terminal it is typed in
  claude [ARGS...]                            Claude Code, its teammates in panes beside it
  ls [--json | --watch]                       the sessions
  kill NAME                                   ends a session
  send NAME TEXT [--wait [500ms]] [--timeout 1m]
                                              types TEXT into a session
  capture NAME [-n LINES]                     a session's text
  history NAME                                the commands typed in a session
  exec NAME -- COMMAND...                     runs a line in a session and ends as it did
  wait NAME --for STATE[,STATE...] [--next] [--timeout 20m]
                                              waits for a session to come to a state

The session a command runs in
  self                                        the session, as JSON
  status busy|idle|waiting|done|error [NOTE | --edited FILE]
                                              tells what the session does
  status clear                                takes that back
  say [TEXT...]                               the session's last line in the sidebar
  peers [--changed | --json]                  the other sessions in the same git work tree
  hook claude                                 Claude Code's hook: tells the session's status

The daemon
  upgrade                                     the daemon running becomes the one installed, its
                                              sessions kept (a hot restart)
  upgrade --check                             what runs, changing nothing: none (ends with 10),
                                              same (0), restartable (11), incompatible (12),
                                              newer (13)
  upgrade --end-sessions                      as upgrade, ending a daemon that cannot hand its
                                              sessions over, and its sessions

Settings and shells
  config schema                               every setting: what it is, its kind, its default
  config check [FILE]                         the warnings of a settings file
  prompt [--status N] [--duration MS]         the built-in prompt, for a shell's PS1
  prompt --demo [NAME...]                     the prompt themes, drawn
  shell-integration bash|powershell|ssh       the script a shell takes the integration from

  --help                                      this
  --version                                   the version, the protocol and the daemon's build
";

fn usage() -> ! {
    eprint!("{USAGE}");
    std::process::exit(2);
}

fn main() {
    #[cfg(unix)]
    if cli::tmux::called_as_tmux(std::env::args_os().next().as_deref()) {
        let args: Vec<String> = std::env::args().skip(1).collect();
        std::process::exit(cli::tmux::main(&args));
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    if let Some(start) = Start::from_words(&words) {
        if let Err(err) = platform::run(start) {
            eprintln!("subline-terminal: {err}");
            std::process::exit(1);
        }
        return;
    }
    let result = match words.as_slice() {
        ["new", "-d" | "--detached"] => sessions::detached(None, None),
        ["new", "-d" | "--detached", name] => sessions::detached(Some(name.to_string()), None),
        // Without -d or --beside, it is a window's.
        ["run", rest @ ..] => match run_words(rest) {
            Some(RunWords { beside: true, focus, name, command, .. }) => beside::run(name, command, focus),
            Some(RunWords { detached: true, name, command, .. }) => sessions::detached(name, Some(command)),
            _ => usage(),
        },
        ["attach", "--beside", name] if !name.starts_with("--") => beside::attach(name, false),
        ["attach", "--beside", "--focus", name] | ["attach", "--focus", "--beside", name] => beside::attach(name, true),
        ["attach", "--here", name] => here::run(name, false).map(|code| std::process::exit(code)),
        ["attach", "--here", "--create", name] => here::run(name, true).map(|code| std::process::exit(code)),
        ["ls"] => sessions::list(),
        ["ls", "--json"] => status::list_json(),
        ["ls", "--watch"] => status::watch(),
        ["self"] => status::own(),
        ["status", words @ ..] => status::status(words),
        ["say", words @ ..] => status::say(words),
        ["peers", words @ ..] => status::print_peers(words),
        ["wait", words @ ..] => status::wait(words).map(|code| std::process::exit(code)),
        #[cfg(unix)]
        ["claude", args @ ..] => cli::tmux::claude(args),
        #[cfg(not(unix))]
        ["claude", ..] => Err("subline-terminal claude is for macOS and Linux: on Windows, run claude in a session and its teammates in-process".into()),
        ["hook", "claude"] => {
            hook::run();
            Ok(())
        }
        ["kill", name] => sessions::kill(name),
        ["send", name, text, rest @ ..] => sessions::send(name, text, rest).map(|code| {
            if code != 0 {
                std::process::exit(code)
            }
        }),
        ["capture", name] => sessions::capture(name, None),
        ["capture", name, "-n", n] => n.parse().map_err(|_| format!("not a number of lines: {n}").into()).and_then(|n| sessions::capture(name, Some(n))),
        ["history", name] => sessions::history(name),
        ["exec", name, "--", line @ ..] if !line.is_empty() => sessions::exec(name, &line.join(" ")).map(|code| std::process::exit(code)),
        ["upgrade"] => upgrade::hot_restart(),
        ["upgrade", "--check"] => upgrade::check().map(|code| std::process::exit(code)),
        ["upgrade", "--end-sessions"] => upgrade::end_sessions(),
        ["prompt", "--demo", names @ ..] => {
            print!("{}", prompt::demo(names));
            Ok(())
        }
        ["prompt", rest @ ..] => {
            print!("{}", cli::prompt::ps1(rest));
            Ok(())
        }
        ["shell-integration", "bash"] => {
            print!("{}", proto::shell_integration::BASH);
            Ok(())
        }
        ["shell-integration", "ssh"] => {
            print!("{}", proto::shell_integration::ssh_command());
            Ok(())
        }
        ["shell-integration", "powershell"] => {
            print!("{}", proto::shell_integration::POWERSHELL);
            Ok(())
        }
        ["config", "schema"] => {
            print!("{}", config::schema());
            Ok(())
        }
        ["config", "check", rest @ ..] if rest.len() <= 1 => cli::config::check(rest.first().map(std::path::PathBuf::from)),
        ["--help" | "-h"] => {
            print!("{USAGE}");
            Ok(())
        }
        ["--version" | "-V"] => {
            println!("{}", upgrade::version());
            Ok(())
        }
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

    /// The lines of the usage, each as its words.
    fn usage_lines() -> Vec<Vec<&'static str>> {
        USAGE.lines().map(|line| line.split([' ', '|', '[', ']']).filter(|w| !w.is_empty()).collect()).collect()
    }

    /// The words an arm of `main`'s `match` begins with, for each arm: the string literals at
    /// the start of its slice pattern that are no options.
    fn dispatched() -> Vec<Vec<String>> {
        let source = include_str!("main.rs");
        let body =
            &source[source.find("let result = match words.as_slice()").expect("the dispatch")..source.find("if let Err(err) = result").expect("its end")];
        let mut arms = Vec::new();
        for line in body.lines().map(str::trim).filter(|l| l.starts_with('[')) {
            let pattern = line.split("=>").next().unwrap();
            for alternative in pattern.split("] | [") {
                let mut words = Vec::new();
                for part in alternative.trim_start_matches('[').split(',') {
                    let literals: Vec<&str> = part.split('"').skip(1).step_by(2).collect();
                    if literals.is_empty() || literals.iter().any(|w| w.starts_with('-') && !words.is_empty()) {
                        break;
                    }
                    words.push(literals.into_iter().map(str::to_owned).collect::<Vec<_>>());
                }
                // `"a" | "b"` in one place is a line of the usage for each.
                let mut lines = vec![Vec::new()];
                for choices in words {
                    lines = lines.iter().flat_map(|l: &Vec<String>| choices.iter().map(|c| l.iter().cloned().chain([c.clone()]).collect())).collect();
                }
                arms.extend(lines.into_iter().filter(|l| !l.is_empty()));
            }
        }
        arms
    }

    #[test]
    fn every_command_main_takes_is_in_the_usage() {
        let lines = usage_lines();
        let arms = dispatched();
        for command in ["upgrade", "shell-integration", "prompt", "hook", "config", "ls", "--version", "--help"] {
            assert!(arms.iter().any(|a| a[0] == command), "the dispatch is read: {command} in {arms:?}");
        }
        for arm in &arms {
            let first = &arm[0];
            let named = lines.iter().any(|line| line.first() == Some(&first.as_str()) && arm.iter().all(|w| line.contains(&w.as_str())));
            assert!(named || ["-h", "-V"].contains(&first.as_str()), "{arm:?} is not in the usage");
        }
        // The commands that open a window are read by `Start::from_words`.
        for words in [&["pick"][..], &["new", "s"], &["attach", "s"], &["run", "sh"], &["restore", "bsp", "pane", "s"]] {
            assert!(Start::from_words(words).is_some(), "{words:?} opens a window");
            assert!(lines.iter().any(|line| line.first() == Some(&words[0])), "{words:?} is not in the usage");
        }
    }

    #[test]
    fn the_usage_fits_a_terminal() {
        for line in USAGE.lines() {
            assert!(line.chars().count() <= 100, "{line}");
        }
    }
}
