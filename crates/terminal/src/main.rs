//! subline-terminal: a terminal window whose panes each show a session that subline-terminald
//! keeps, and the commands that list, start and drive those sessions. Closing the window leaves
//! its sessions running; `subline-terminal attach NAME` shows one again, and `attach --here NAME`
//! in the terminal it is typed in.

#[cfg(any(target_os = "linux", windows))]
mod attachment;

mod cli;
mod platform;

use cli::{
    beside,
    change::Go,
    daemon, events, here, hook, list, peers, sessions, status, wait,
    words::{BesideWords, Opt, beside_words, layout_words, new_words, options, warn_repeated},
};
use subline_terminal_core::{
    config, prompt,
    start::{RunWords, Start, run_words},
};
use subline_terminal_proto as proto;

const USAGE: &str = "\
subline-terminal: a terminal whose sessions outlive its windows

usage: subline-terminal [COMMAND]

A NAME is a session's name, `.` the session a command runs in, or #N the session numbered N.
Words a command does not take end it with 2, a time run out with 124.

Windows
  (no command)                                a window on what the settings open
  last                                        a window on the session used last that none shows
  new [NAME]                                  a window on a new session
  attach NAME                                 a window on a session there is
  run [--name NAME] [--] PROGRAM [ARGS...]    a window on a session that runs PROGRAM
  restore LAYOUT...                           a window on panes as the app wrote them
  windows [--json]                            the windows open on these sessions: the number of
                                              each, whether it has the keys, the sessions it shows
  windows front NUMBER                        brings one to the front; fails when the desktop
                                              does not give it the keys within a second

Sessions
  new -d [--parent NAME] [--cwd FOLDER] [NAME]
                                              a new session without a window; prints its name
  run -d [--parent NAME] [--name NAME] [--] PROGRAM [ARGS...]
                                              as run, without a window; prints its name
  run --beside [--focus] [--of NAME] [--side SIDE [--size SIZE]] [--name NAME]
      [--] PROGRAM [ARGS...]
                                              as run, in a pane beside the session it is typed in,
                                              or beside session NAME with --of; --side right, left,
                                              below or above splits that pane, --size N%, Nc or Nr
                                              is the new pane's share
  attach --beside [--focus] [--of NAME] [--side SIDE [--size SIZE]] NAME
                                              a session in a pane beside the one it is typed in
  attach --here [--create] NAME               a session in the terminal it is typed in
  layout [--arrange] [--of NAME] [--json]     the panes of the window that shows the session it
                                              is typed in, or session NAME, as a tree; --arrange
                                              arranges them first, the agents in a grid
  claude [ARGS...]                            Claude Code, its teammates in panes beside it
  ls [--json | --watch]                       the sessions, each under its parent
  ls --reports NAME                           JSON for NAME and its descendants: status and what
                                              they say, without screen text
  kill NAME                                   ends a session
  kill --tree PATH                            ends the sessions of the git work tree PATH is in;
                                              prints their names
  rename NAME NEW                             names a session NEW; a name taken is refused
  mute NAME                                   a session, and those under it, notify the user of
                                              nothing until unmuted; the list still marks them
  unmute NAME                                 takes that back
  names [COUNT]                               COUNT names that no session has, 1 when not given
  send NAME (TEXT | --file PATH) [--enter [--now | --no-wait] | --paste [--no-wait]] [--mark]
      [--wait [500ms]] [--timeout 1m]
                                              types TEXT, or the file's text (- for stdin), into a
                                              session; --enter types Enter after it and tells on
                                              stderr what it found, --mark prints the time for
                                              wait --since, --now does not heed what the user is
                                              typing. With that in the way for a minute it types
                                              nothing and ends with 3, with --no-wait at once.
                                              --paste types it as a paste and no Enter
  send NAME --key KEY                         a key: enter, esc, tab, shift-tab, up, down, left,
                                              right or ctrl-c
  capture NAME [-n LINES] [--rows]            a session's text by lines, or by the screen's rows
  capture NAME --json [-n ROWS] [--watch]     its last rows with their colors as JSON; --watch
                                              prints them again whenever they change
  history NAME                                the commands typed in a session
  exec NAME -- COMMAND...                     runs a line in a session and ends as it did
  wait NAME... [--all] [--for STATE,...] [--next | --since MARK] [--timeout 20m] [--exit-code]
                                              waits for the first of the sessions to come to a
                                              state, without --for to any but busy; prints the
                                              name, state and note of each that is at one (of
                                              one ended, its exit code); --all waits for all to
                                              come to done or idle, or to --for's, or for one to
                                              wait, fail or end; prints every one, also when
                                              the time runs out (then it ends with 124);
                                              --exit-code ends as the first ended program did
  wait NAME --taken --since MARK [--timeout 1m]
                                              waits until its program took the text sent at MARK;
                                              an error when no hook tells what it takes
  events                                      a line of JSON for each session made, renamed,
                                              respawned, ended or gone, each change of status
                                              and each message between sessions, until stopped
  status --of NAME...                         what sessions do: name, state and note on a line each
  status --of NAME... [--why [--since MARK]]  what sessions do: name, state and note on a line each;
                                              --why says how that is judged, and whether it
                                              counts as after MARK for wait --since
  lock NAME [--timeout 10m] -- COMMAND...     runs COMMAND holding the lock NAME, after those that
                                              asked before; ends as COMMAND ended, with 124 when
                                              the lock was not taken in time
  locks [--json]                              the locks held: who holds each, for how long, and
                                              who waits
  push [--title TITLE] TEXT                   sends the user a message, to a phone for one, with
                                              the command the setting push.command names
  push --test                                 sends a test message, for setting that up

Notes between agents, kept after sessions end (no daemon needed)
  msg init DIR                                make a new private board in a trusted local folder
  msg post DIR TOPIC [--key KEY]              post UTF-8 from stdin (1–16384 bytes); print its ID
                                              reuse KEY on retry for the same topic and text
  msg read DIR [--topic TOPIC] [--after ID] [--wait SECONDS]
                                              one JSON line per note, oldest first; no deletion
                                              wait 1–3600 s; empty on timeout, error if locked
                                              TOPIC is a short label, not a private address

The session a command runs in
  self                                        the session, as JSON
  status busy|idle|waiting|done|error [NOTE | --edited FILE]
                                              tells what the session does
  status busy|idle|waiting|done|error [--dir PATH] [--transcript PATH] [--resume CMD]
                                              and with it the folder it works in, the agent
                                              conversation it runs and the command that opens
                                              that again
  status done|idle --background TEXT          at rest, and it goes on when TEXT is over
  status clear                                takes that back
  say [TEXT...]                               the session's last line in the sidebar
  peers [--changed | --json]                  the other sessions in the same git work tree
  permissions [--json]                        what agents wait for that `answer` can answer
                                              (with agents.hold_permissions on)
  permissions --watch                         a line of JSON for each now, and as they come and go
  answer ID allow                             answers request ID of `permissions`, once
  answer ID always [N]                        allows it with the agent's own lasting choice N
  answer ID deny [REASON]                     refuses it, telling the agent why
  answer ID choose ANSWER...                  answers its questions, one ANSWER each: an option,
                                              other words, or a JSON array of several options
  hook claude|codex|gemini|opencode           the agent's hook: tells the session's status
  hook claude|codex|gemini|opencode --config  prints what connects it, and where that goes
  hook claude|codex|gemini|opencode --check   whether the agent's settings have that
  hook claude|codex|gemini|opencode --install [--yes | --dry-run]
                                              puts it into the agent's settings, once the change
                                              shown is confirmed; --yes does not ask, --dry-run
                                              only shows it
  hook claude|codex|gemini|opencode --remove [--yes | --dry-run]
                                              takes it out again, the same way

Another machine
  remote HOST [COMMAND...]                    COMMAND, or a window when none is given, on the
                                              sessions of HOST's daemon, through ssh
  remote --list [--check] [--json] [HOST...]  the machines reached before and those of ssh's
                                              settings: whether an ssh connection is up and the
                                              version there; --check reaches each first, asking
                                              for no password
  remote HOST --ports [--json]                the ports the programs of HOST's sessions listen on,
                                              and those open here
  remote HOST --forward PORT [--local PORT]   HOST's PORT opened on this machine's loopback until
                                              Ctrl+C, on another port when that one is taken
  remote HOST --stop PORT                     HOST's PORT open here no more
  remote HOST --relay                         this machine's end of the connections to HOST,
                                              which remote starts
  proxy                                       the other machine's end of a connection: joins
                                              standard input and output to the daemon
  proxy --check | --receive                   how long the machine has been up; a file a window
                                              sends, kept in the temporary folder, and its path
  proxy --files | --ports                     a file or the folders a window asks for; the ports
                                              the sessions' programs listen on, as they change

A phone's browser
  serve [--input] [--answer] [--start] [--listen ADDRESS[:PORT]] [--origin URL]...
                                              a page with the sessions, on 127.0.0.1:7780 until it
                                              is stopped; prints a link and its QR code that let one
                                              device in. Devices read; --input lets them type and
                                              send files too, --answer lets them answer what agents
                                              ask permission for (with agents.hold_permissions on),
                                              --start lets them start an agent in the projects
                                              allowed with slc phone projects (with slc installed).
                                              To reach it from a phone, carry the port over ssh
                                              (ssh -L 7780:127.0.0.1:7780 HOST), or have a private
                                              network serve it with TLS (a VPN's own HTTPS proxy)
                                              and name that address with --origin https://NAME.
                                              --listen on a private network's address goes without
                                              TLS: only where the network itself encrypts
  serve pair [--read-only | [--input] [--answer] [--start]]
                                              another link, for one more device, which may do all
                                              the page was started with, or only what is named
  serve devices                               the devices let in, and what each may do
  serve revoke (NUMBER | --all)               a device no longer let in, at once

The daemon
  daemon restart                              the daemon running becomes the one installed, its
                                              sessions kept (a hot restart)
  daemon status                               what runs, changing nothing: none (ends with 10),
                                              same (0), restartable (11), incompatible (12),
                                              newer (13)
  daemon restart --end-sessions               as daemon restart, ending a daemon that cannot hand
                                              its sessions over, and its sessions

Settings and shells
  web --link SOURCE                           print just the local button link for a workbench
  web [--inline [--height ROWS]] [--title TEXT] [--summary TEXT] [--wait [--timeout SECONDS]] SOURCE
                                              offer a web page here; SOURCE is an HTTP(S) URL,
                                              an HTML file or - for HTML from stdin
                                              --wait prints confirmed JSON for local HTML
  image FILE                                  draw an image here; - reads from stdin
  logs [-n LINES]                             where the daemon and the windows write their errors,
                                              and the last LINES of each, 20 when not given
  config schema                               every setting: what it is, its kind, its default
  config get KEY                              a setting's value, its default when not set
  config check [FILE]                         the warnings of a settings file
  config colors                               the colors in light and in dark mode, as JSON
  prompt [--status N] [--duration MS]         the built-in prompt, for a shell's PS1
  prompt --demo [NAME...]                     the prompt themes, drawn
  shell-integration bash|powershell|ssh       the script a shell takes the integration from
  skill                                       the skill that teaches an agent these commands
  skill members                               what it has on running other agents as members
  skill tools                                 what it has on programs that go well with sessions
  skill install [DIR]                         writes it as DIR/subline-terminal/SKILL.md;
                                              without DIR, for the agents found here
  skill check                                 the copies there, and what differs in each from
                                              this version's; ends with 1 when one does
  skill update                                writes it over the copies that differ

Help
  help, --help                                the commands, as here
  help COMMAND, COMMAND --help                one command's lines
  --version                                   the version, the protocol and the daemon's build

The guide: https://joonhoekim.github.io/subline-terminal/guide/
";

/// The lines of the usage that are about one command, those they go on in too.
fn command_usage(command: &str) -> Option<String> {
    let mut found = String::new();
    let mut taking = false;
    for line in USAGE.lines() {
        let entry = line.strip_prefix("  ").filter(|rest| !rest.starts_with(' '));
        taking = match entry {
            Some(entry) => entry.split([' ', ',']).next() == Some(command),
            None => taking && line.starts_with("   "),
        };
        if taking {
            found.push_str(line);
            found.push('\n');
        }
    }
    (!found.is_empty()).then_some(found)
}

/// What is said of words that are no command: the lines of the command they begin with, or
/// that there is no such command.
fn usage_of(words: &[&str]) -> String {
    match words.first().and_then(|command| Some((command, command_usage(command)?))) {
        Some((command, lines)) => format!("usage: subline-terminal {command} ...\n{lines}"),
        None => match words.first() {
            Some(word) => format!("subline-terminal: no command {word}\n`subline-terminal --help` lists the commands\n"),
            None => USAGE.to_owned(),
        },
    }
}

fn usage(words: &[&str]) -> ! {
    eprint!("{}", usage_of(words));
    std::process::exit(2);
}

/// The words when they ask for help, as the command asked about: `help`, `--help`,
/// `help COMMAND`, `COMMAND --help`, and `daemon` with its second word (`daemon restart --help`).
/// A `--help` further on is the command's own word, as in `run -- PROGRAM --help`, and the
/// words after `claude` are Claude Code's.
fn help_asked<'a>(words: &[&'a str]) -> Option<Option<&'a str>> {
    match words {
        ["help" | "--help" | "-h"] => Some(None),
        ["help", command] => Some(Some(command)),
        ["help", command @ "daemon", _] | [command @ "daemon", _, "--help" | "-h"] => Some(Some(command)),
        [command, "--help" | "-h"] if *command != "claude" => Some(Some(command)),
        _ => None,
    }
}

fn main() {
    // ssh starts its askpass program with the question alone.
    if let (Some(window), Some(said), None) = (std::env::var_os(proto::remote::ask::VAR), std::env::args_os().nth(1), std::env::args_os().nth(2)) {
        std::process::exit(proto::remote::ask::pass(&window, &said.to_string_lossy()));
    }
    #[cfg(unix)]
    if cli::tmux::called_as_tmux(std::env::args_os().next().as_deref()) {
        let args: Vec<String> = std::env::args().skip(1).collect();
        std::process::exit(cli::tmux::main(&args));
    }
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // A window attaches by name: a session named by number (`.`, `#N`) by the name it has now.
    if let [command, word] = args.as_mut_slice()
        && command == "attach"
        && !word.starts_with('-')
    {
        match cli::name_of(word) {
            Ok(name) => *word = name,
            Err(err) => {
                eprintln!("subline-terminal: {err}");
                std::process::exit(1);
            }
        }
    }
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match help_asked(&words) {
        Some(None) => return print!("{USAGE}"),
        Some(Some(command)) => match command_usage(command) {
            Some(lines) => return print!("usage: subline-terminal {command} ...\n{lines}"),
            None => usage(&[command]),
        },
        None => {}
    }
    // `run` is read again below when it opens no window: warned about once, here.
    if let ["run", rest @ ..] = words.as_slice()
        && let Some(run) = run_words(rest)
    {
        warn_repeated(&run.repeated);
    }
    if let Some(start) = Start::from_words(&words) {
        subline_terminal_core::window::start_log();
        if let Err(err) = platform::run(start) {
            subline_terminal_core::window::error(&err.to_string());
            std::process::exit(1);
        }
        return;
    }
    let result = match words.as_slice() {
        ["new", "-d" | "--detached", rest @ ..] => match new_words(rest) {
            Some(new) => sessions::folder(new.cwd).and_then(|cwd| sessions::detached(new.name.map(str::to_owned), None, new.parent, cwd)).map(done),
            None => usage(&words),
        },
        // Without -d or --beside, it is a window's.
        ["run", rest @ ..] => match run_words(rest) {
            Some(RunWords { beside: true, focus, of, side, size, name, command, .. }) => {
                beside::place(side.as_deref(), size.as_deref()).and_then(|place| beside::run(name, command, focus, of.as_deref(), place)).map(done)
            }
            Some(RunWords { detached: true, parent, name, command, .. }) => {
                sessions::detached(name, Some(command), parent.as_deref(), proto::remote::here()).map(done)
            }
            _ => usage(&words),
        },
        ["attach", rest @ ..] if rest.contains(&"--beside") => match beside_words(rest) {
            Some(BesideWords { focus, of, side, size, name }) => beside::place(side, size).and_then(|place| beside::attach(name, focus, of, place)).map(done),
            None => usage(&words),
        },
        ["layout", rest @ ..] => match layout_words(rest) {
            Some(asked) => beside::layout(asked).map(done),
            None => usage(&words),
        },
        ["attach", rest @ ..] if rest.first() == Some(&"--here") => match options(rest, &[Opt::flag(&["--here"]), Opt::flag(&["--create"])]) {
            Some(o) if o.rest.len() == 1 => cli::name_of(o.rest[0]).and_then(|name| here::run(&name, o.has("--create"))),
            _ => usage(&words),
        },
        ["ls", "--reports", name] if !name.starts_with('-') => list::reports(name).map(done),
        ["ls", rest @ ..] => match options(rest, &[Opt::flag(&["--json"]), Opt::flag(&["--watch"])]).filter(|o| o.rest.is_empty()) {
            Some(o) if o.has("--json") && o.has("--watch") => usage(&words),
            Some(o) if o.has("--json") => list::list_json().map(done),
            Some(o) if o.has("--watch") => list::watch().map(done),
            Some(_) => sessions::list().map(done),
            None => usage(&words),
        },
        ["web", "--link", source] => subline_terminal::web::offer(source, None, None, None, subline_terminal::web::Mode::Link).map(done),
        ["web", rest @ ..] => match options(
            rest,
            &[
                Opt::value(&["--title"]),
                Opt::value(&["--summary"]),
                Opt::flag(&["--inline"]),
                Opt::value(&["--height"]),
                Opt::flag(&["--wait"]),
                Opt::value(&["--timeout"]),
            ],
        ) {
            Some(o) if o.rest.len() == 1 && (o.has("--inline") || !o.has("--height")) && (o.has("--wait") || !o.has("--timeout")) => {
                let height = o.value("--height").map(str::parse::<usize>).transpose();
                match (height, o.value("--timeout").unwrap_or("900").parse::<u64>()) {
                    (Ok(rows @ (None | Some(4..=80))), Ok(seconds @ 1..)) => subline_terminal::web::offer(
                        o.rest[0],
                        o.value("--title"),
                        o.value("--summary"),
                        o.has("--inline").then_some(rows.unwrap_or(0)),
                        if o.has("--wait") {
                            subline_terminal::web::Mode::Wait(std::time::Duration::from_secs(seconds))
                        } else {
                            subline_terminal::web::Mode::Preview
                        },
                    )
                    .map(done),
                    _ => usage(&words),
                }
            }
            _ => usage(&words),
        },
        ["image", path] if !path.starts_with('-') || *path == "-" => cli::image::run(path).map(done),
        ["msg", rest @ ..] => cli::msg::run(rest).map(done),
        ["serve", rest @ ..] => cli::serve::run(rest),
        ["self"] => list::own().map(done),
        ["status", words @ ..] => status::status(words).map(done),
        ["say", words @ ..] => status::say(words).map(done),
        ["push", rest @ ..] => match cli::push::words(rest) {
            Some(message) => cli::push::push(message).map(done),
            None => usage(&words),
        },
        ["peers", words @ ..] => peers::print_peers(words).map(done),
        ["wait", words @ ..] => wait::wait(words),
        ["events"] => events::events(),
        ["lock", rest @ ..] => match cli::lock::words(rest) {
            Some(asked) => cli::lock::lock(asked),
            None => usage(&words),
        },
        ["locks", rest @ ..] => match options(rest, &[Opt::flag(&["--json"])]).filter(|o| o.rest.is_empty()) {
            Some(o) => cli::lock::locks(o.has("--json")).map(done),
            None => usage(&words),
        },
        ["permissions", rest @ ..] => match options(rest, &[Opt::flag(&["--json"]), Opt::flag(&["--watch"])]).filter(|o| o.rest.is_empty()) {
            Some(o) if o.has("--watch") => cli::permissions::watch(),
            Some(o) => cli::permissions::list(o.has("--json")).map(done),
            None => usage(&words),
        },
        ["answer", id, rest @ ..] => cli::permissions::answer(id, rest).map(done),
        #[cfg(unix)]
        ["claude", args @ ..] => cli::tmux::claude(args).map(done),
        #[cfg(not(unix))]
        ["claude", ..] => Err("subline-terminal claude is for macOS and Linux: on Windows, run claude in a session and its teammates in-process".into()),
        ["hook", agent, rest @ ..] => match (hook::Agent::named(agent), rest) {
            (Some(agent), []) => {
                hook::run(agent);
                Ok(0)
            }
            (Some(agent), ["--config"]) => hook::setup::config(agent),
            (Some(agent), ["--check"]) => hook::setup::check(agent),
            (Some(agent), [what @ ("--install" | "--remove"), rest @ ..]) => match Go::told(rest) {
                Some(go) => hook::setup::install(agent, *what == "--install", go),
                None => usage(&words),
            },
            _ => usage(&words),
        },
        ["kill", rest @ ..] if rest.first() == Some(&"--tree") => match options(rest, &[Opt::value(&["--tree"])]).filter(|o| o.rest.is_empty()) {
            Some(o) => sessions::kill_tree(o.value("--tree").unwrap_or_default()).map(done),
            None => usage(&words),
        },
        ["kill", name] => sessions::kill(name).map(done),
        ["mute", name] => sessions::mute(name, true).map(done),
        ["unmute", name] => sessions::mute(name, false).map(done),
        ["windows", rest @ ..] if rest.first() != Some(&"front") => match options(rest, &[Opt::flag(&["--json"])]).filter(|o| o.rest.is_empty()) {
            Some(o) => cli::windows::list(o.has("--json")).map(done),
            None => usage(&words),
        },
        ["windows", "front", number] => match number.parse() {
            Ok(number) => cli::windows::front(number).map(done),
            Err(_) => usage(&words),
        },
        ["rename", name, to] => sessions::rename(name, to).map(done),
        ["names"] => cli::names::print_names(1).map(done),
        ["names", count] => match count.parse() {
            Ok(count) if count > 0 => cli::names::print_names(count).map(done),
            _ => usage(&words),
        },
        ["send", name, "--key", key] => sessions::send_key(name, key).map(done),
        ["send", name, rest @ ..] => sessions::send(name, rest),
        ["capture", name, options @ ..] => sessions::capture(name, options).map(done),
        ["history", name] => sessions::history(name).map(done),
        ["exec", name, "--", line @ ..] if !line.is_empty() => sessions::exec(name, &line.join(" ")),
        ["remote", "--list", rest @ ..] => cli::remote_list::list(rest).unwrap_or_else(|| usage(&words)),
        ["remote", host, "--relay"] => proto::remote::relay(host).map(done).map_err(Into::into),
        ["remote", host, "--ports", rest @ ..] if !host.starts_with('-') => cli::remote_ports::list(host, rest).unwrap_or_else(|| usage(&words)),
        ["remote", host, "--forward", port, rest @ ..] if !host.starts_with('-') => {
            cli::remote_ports::forward(host, port, rest).unwrap_or_else(|| usage(&words))
        }
        ["remote", host, "--stop", port] if !host.starts_with('-') => cli::remote_ports::stop(host, port).unwrap_or_else(|| usage(&words)),
        ["remote", host, rest @ ..] if !host.starts_with('-') => cli::remote::run(host, rest),
        ["proxy"] => proto::remote::proxy().map(done).map_err(Into::into),
        ["proxy", "--check"] => {
            proto::remote::check();
            Ok(0)
        }
        ["proxy", "--files"] => proto::remote::files::serve(&mut std::io::stdin().lock(), &mut std::io::stdout().lock()).map(done).map_err(Into::into),
        ["proxy", "--ports"] => proto::remote::ports::tell(&mut std::io::stdout().lock()).map(done).map_err(Into::into),
        ["proxy", "--receive"] => proto::remote::upload::receive(&mut std::io::stdin().lock())
            .map(|path| {
                println!("{}", path.display());
                0
            })
            .map_err(|err| format!("the file is not kept: {err}").into()),
        ["daemon", "restart", rest @ ..] => match options(rest, &[Opt::flag(&["--end-sessions"])]).filter(|o| o.rest.is_empty()) {
            Some(o) if o.has("--end-sessions") => daemon::end_sessions().map(done),
            Some(_) => daemon::restart().map(done),
            None => usage(&words),
        },
        ["daemon", "status"] => daemon::status(),
        ["prompt", "--demo", names @ ..] => {
            print!("{}", prompt::demo(names));
            Ok(0)
        }
        ["prompt", rest @ ..] => {
            print!("{}", cli::prompt::ps1(rest));
            Ok(0)
        }
        ["shell-integration", "bash"] => {
            print!("{}", proto::shell_integration::BASH);
            Ok(0)
        }
        ["shell-integration", "ssh"] => {
            print!("{}", proto::shell_integration::ssh_command());
            Ok(0)
        }
        ["shell-integration", "powershell"] => {
            print!("{}", proto::shell_integration::POWERSHELL);
            Ok(0)
        }
        ["skill"] => {
            print!("{}", cli::skill::SKILL);
            Ok(0)
        }
        ["skill", "members"] => {
            print!("{}", cli::skill::MEMBERS);
            Ok(0)
        }
        ["skill", "tools"] => {
            print!("{}", cli::skill::TOOLS);
            Ok(0)
        }
        ["skill", "install"] => cli::skill::install_for_agents().map(done),
        ["skill", "check"] => cli::skill::check(),
        ["skill", "update"] => cli::skill::update().map(done),
        ["skill", "install", dir] => cli::skill::install(std::path::Path::new(dir)).map(done),
        ["logs"] => cli::logs::show(20).map(done),
        ["logs", "-n", count] => match count.parse() {
            Ok(count) => cli::logs::show(count).map(done),
            Err(_) => usage(&words),
        },
        ["config", "schema"] => {
            print!("{}", config::schema());
            Ok(0)
        }
        ["config", "colors"] => {
            cli::config::colors();
            Ok(0)
        }
        ["config", "get", key] => cli::config::get(key).map(done),
        ["config", "check", rest @ ..] if rest.len() <= 1 => cli::config::check(rest.first().map(std::path::PathBuf::from)).map(done),
        ["--version" | "-V"] => {
            println!("{}", daemon::version());
            Ok(0)
        }
        _ => usage(&words),
    };
    match result {
        Ok(0) => {}
        Ok(code) => std::process::exit(code),
        Err(err) if err.is::<cli::Usage>() => {
            if !err.to_string().is_empty() {
                eprintln!("subline-terminal: {err}");
            }
            eprint!("{}", usage_of(&words));
            std::process::exit(2);
        }
        Err(err) => {
            eprintln!("subline-terminal: {err}");
            std::process::exit(1);
        }
    }
}

/// The code a command that has none of its own ends with.
fn done((): ()) -> i32 {
    0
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
        let body = &source[source.find("let result = match words.as_slice()").expect("the dispatch")..source.find("match result {").expect("its end")];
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
        for command in ["daemon", "shell-integration", "prompt", "hook", "config", "ls", "--version"] {
            assert!(arms.iter().any(|a| a[0] == command), "the dispatch is read: {command} in {arms:?}");
        }
        for arm in &arms {
            let first = &arm[0];
            let named = lines.iter().any(|line| line.first() == Some(&first.as_str()) && arm.iter().all(|w| line.contains(&w.as_str())));
            assert!(named || ["-V"].contains(&first.as_str()), "{arm:?} is not in the usage");
        }
        // The commands that open a window are read by `Start::from_words`.
        for words in [&["last"][..], &["new", "s"], &["attach", "s"], &["run", "sh"], &["restore", "bsp", "pane", "s"]] {
            assert!(Start::from_words(words).is_some(), "{words:?} opens a window");
            assert!(lines.iter().any(|line| line.first() == Some(&words[0])), "{words:?} is not in the usage");
        }
    }

    /// What the usage has of one command before each description: its forms, each as its words.
    fn forms(command: &str) -> Vec<Vec<&'static str>> {
        let entries = USAGE.lines().filter_map(|line| line.strip_prefix("  ").filter(|rest| !rest.starts_with(' ')));
        let forms = entries.map(|entry| entry.split("  ").next().unwrap().split([' ', '|', '[', ']']).filter(|w| !w.is_empty()).collect::<Vec<_>>());
        forms.filter(|words| words.first() == Some(&command)).collect()
    }

    /// What is wrong with a command line as the usage has the command: no such command, an
    /// option none of its forms has, or a second word that is none of those its forms begin
    /// with when they all begin with one (`status busy`, `status clear`).
    fn fault(words: &[&str]) -> Option<String> {
        let command = words.first()?;
        if command_usage(command).is_none() {
            return Some(format!("no command {command}"));
        }
        let forms = forms(command);
        if let Some(option) = words.iter().find(|w| w.starts_with('-') && !forms.iter().any(|form| form.contains(w))) {
            return Some(format!("{command} has no {option}"));
        }
        let literal = |word: &&str| word.chars().all(|c| c.is_ascii_lowercase());
        let seconds: Vec<&str> = forms.iter().flat_map(|form| form[1..].iter().copied().take_while(|w| literal(w))).collect();
        // A form that goes on with an option (`status --of`) has no second word to check.
        let worded: Vec<_> = forms.iter().filter(|form| !form.get(1).is_some_and(|w| w.starts_with('-'))).collect();
        let checked = !worded.is_empty() && worded.iter().all(|form| form.get(1).is_some_and(literal));
        let second = words.get(1).filter(|w| checked && !w.starts_with('-'))?;
        (!seconds.contains(second)).then(|| format!("{command} has no {second}"))
    }

    /// The command lines the skill names: in its code blocks what follows `subline-terminal`,
    /// and in its text the code that does or that begins with a command. Each as its words, up
    /// to where the line is the shell's again or another program's.
    fn skill_lines() -> Vec<Vec<&'static str>> {
        const PROGRAM: &str = "subline-terminal ";
        let mut found = Vec::new();
        let mut fenced = false;
        for line in [cli::skill::SKILL, cli::skill::MEMBERS, cli::skill::TOOLS].into_iter().flat_map(str::lines) {
            if line.trim_start().starts_with("```") {
                fenced = !fenced;
                continue;
            }
            let code: Vec<&str> = if fenced { vec![line] } else { line.split('`').skip(1).step_by(2).collect() };
            for code in code {
                let called: Vec<&str> = code.match_indices(PROGRAM).map(|(at, _)| &code[at + PROGRAM.len()..]).collect();
                let bare = code.split_whitespace().next().is_some_and(|first| command_usage(first).is_some());
                for text in if called.is_empty() && !fenced && bare { vec![code] } else { called } {
                    let words = text.split_whitespace().map(|w| w.trim_end_matches(')'));
                    found.push(words.take_while(|w| !["--", "|", "&&", ";"].contains(w) && !w.starts_with('#')).collect());
                }
            }
        }
        found
    }

    #[test]
    fn every_command_line_in_the_skill_is_one_the_usage_has() {
        assert_eq!(fault(&["run", "--beside", "--name", "server"]), None);
        assert_eq!(fault(&["status", "waiting", "a note"]), None);
        assert_eq!(fault(&["skill", "install", "DIR"]), None);
        assert_eq!(fault(&["frobnicate"]).as_deref(), Some("no command frobnicate"));
        assert_eq!(fault(&["run", "--besides"]).as_deref(), Some("run has no --besides"));
        assert_eq!(fault(&["capture", "s", "--lines", "3"]).as_deref(), Some("capture has no --lines"));
        assert_eq!(fault(&["status", "working"]).as_deref(), Some("status has no working"));
        assert_eq!(fault(&["status", "--of", "worker"]), None);
        assert_eq!(fault(&["status", "--of", "worker", "--why", "--since", "12"]), None);
        assert_eq!(fault(&["status", "busy", "--dir", "wt", "--transcript", "t.jsonl", "--resume", "claude --resume x"]), None);
        assert_eq!(fault(&["hook", "claude", "--check"]), None);
        assert_eq!(fault(&["hook", "aider"]).as_deref(), Some("hook has no aider"));
        assert_eq!(fault(&["wait", "a", "b", "--for", "done", "--since", "$mark"]), None);
        assert_eq!(fault(&["wait", "a", "--taken", "--since", "$mark"]), None);
        assert_eq!(fault(&["wait", "a", "b", "--all", "--timeout", "60m"]), None);
        assert_eq!(fault(&["send", "worker", "text", "--enter", "--mark"]), None);

        let lines = skill_lines();
        for read in [
            &["run", "--beside", "--name", "server"][..],
            &["wait", "\"$name\"", "--for", "ended", "--exit-code", "--timeout", "20m"],
            &["peers", "--changed"],
            &["wait", "--since"],
        ] {
            assert!(lines.iter().any(|line| line == read), "the skill's lines are read: {read:?} in {lines:?}");
        }
        for line in &lines {
            assert_eq!(fault(line), None, "in the skill: subline-terminal {}", line.join(" "));
        }
        for rest in ["`subline-terminal skill members`", "`subline-terminal skill tools`"] {
            assert!(cli::skill::SKILL.contains(rest), "the skill says where the rest is: {rest}");
        }
        for command in ["self", "status", "say", "peers", "ls", "run", "new", "wait", "capture", "history", "exec", "send", "kill"] {
            assert!(lines.iter().any(|line| line[0] == command), "the skill says nothing of {command}");
        }
    }

    #[test]
    fn help_is_of_all_the_commands_or_of_one() {
        assert_eq!(help_asked(&["help"]), Some(None));
        assert_eq!(help_asked(&["--help"]), Some(None));
        assert_eq!(help_asked(&["help", "send"]), Some(Some("send")));
        assert_eq!(help_asked(&["new", "--help"]), Some(Some("new")));
        assert_eq!(help_asked(&["daemon", "--help"]), Some(Some("daemon")));
        assert_eq!(help_asked(&["daemon", "restart", "--help"]), Some(Some("daemon")));
        assert_eq!(help_asked(&["help", "daemon", "status"]), Some(Some("daemon")));
        assert_eq!(help_asked(&["run", "--", "ls", "--help"]), None);
        assert_eq!(help_asked(&["claude", "--help"]), None);
        assert_eq!(help_asked(&["help", "claude"]), Some(Some("claude")));
        assert!(Start::from_words(&["new", "--help"]).is_some(), "which is why help is read first");
        let new = command_usage("new").unwrap();
        assert_eq!(new.lines().count(), 3, "{new}");
        let send = command_usage("send").unwrap();
        assert!(send.lines().count() == 11 && send.contains("types TEXT, or the file's text"), "the lines it goes on in: {send}");
        assert!(command_usage("daemon").unwrap().lines().count() >= 6);
        assert!(command_usage("help").is_some() && command_usage("--version").is_some());
        assert_eq!(command_usage("nothing"), None);
        assert_eq!(command_usage("Windows"), None, "a heading is no command");
    }

    #[test]
    fn words_that_are_no_command_get_that_commands_lines() {
        assert!(usage_of(&["kill"]).starts_with("usage: subline-terminal kill ...\n  kill NAME"));
        assert!(usage_of(&["nothing", "x"]).starts_with("subline-terminal: no command nothing\n"));
    }

    #[test]
    fn the_usage_fits_a_terminal() {
        for line in USAGE.lines() {
            assert!(line.chars().count() <= 100, "{line}");
        }
    }
}
