//! subline-terminal: a terminal window whose panes each show a session that subline-terminald
//! keeps, and the commands that list, start and drive those sessions. Closing the window leaves
//! its sessions running; `subline-terminal attach NAME` shows one again, and `attach --here NAME`
//! in the terminal it is typed in.

mod cli;
mod platform;

use cli::{beside, here, hook, sessions, status};
use subline_terminal_core::{
    config::{self, Config},
    prompt,
    start::{RunWords, Start, run_words},
};
use subline_terminal_proto as proto;

const USAGE: &str = "usage: subline-terminal [pick | new [-d] [NAME] | attach NAME | attach --here [--create] NAME | attach --beside [--focus] NAME | run [-d | --beside [--focus]] [--name NAME] [--] PROGRAM [ARGS...] | ls [--json | --watch] | self | status busy|idle|waiting|done|error [NOTE | --edited FILE] | status clear | say [TEXT...] | peers [--changed | --json] | wait NAME --for STATE[,STATE...] [--next] [--timeout 20m] | claude [ARGS...] | hook claude | kill NAME | send NAME TEXT [--wait [500ms]] [--timeout 1m] | capture NAME [-n LINES] | history NAME | exec NAME -- COMMAND... | upgrade | config schema | config check [FILE] | shell-integration bash|powershell]";

fn usage() -> ! {
    eprintln!("{USAGE}");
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
        Config::load().0.for_sessions();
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
        ["upgrade"] => proto::client::connect_or_start().map(drop).map_err(Into::into),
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
        _ => usage(),
    };
    if let Err(err) = result {
        eprintln!("subline-terminal: {err}");
        std::process::exit(1);
    }
}
