//! `claude` and the program run as `tmux`: Claude Code's teammates in sessions beside its own.

use std::{path::Path, process::Command};

use subline_terminal_testkit::{daemon::Daemon, output, poll};

use crate::helpers::{Cli, Tmux, finish, id, listed, names, program, said, start, text, window_on};

/// What a program in a new session prints of what `subline-terminal claude` gives Claude Code
/// alone, then it waits.
const TELLS: &str = "echo started-$((6*7)) TMUX=${TMUX-none} PANE=${TMUX_PANE-none} SHIM=$(echo \"$PATH\" | grep -c tmux-shim) CC=${CLAUDECODE-none} EP=${CLAUDE_CODE_ENTRYPOINT-none}; exec cat";

const NOTHING_GIVEN: &str = "started-42 TMUX=none PANE=none SHIM=0 CC=none EP=none";

/// Claude Code as `subline-terminal claude` starts it in session `lead`, itself shown beside
/// session `first`: a stand-in that says what it was given.
fn claude(daemon: &Daemon) -> (String, u64, String) {
    daemon.run(&["new", "-d", "first"]).unwrap();
    daemon.run_in(id(daemon, "first"), &["run", "--beside", "--name", "lead", "--", "/bin/sh"]).unwrap();
    let bin = daemon.dir.join("bin");
    std::fs::create_dir(&bin).unwrap();
    program(&bin.join("claude"), "#!/bin/sh\necho \"args=$*\"\necho \"TMUX=$TMUX\"\necho \"TMUX_PANE=$TMUX_PANE\"\necho \"PATH=$PATH\"\n");
    let (lead, path) = (id(daemon, "lead"), format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()));
    let told = said(daemon.cli(&["claude", "--resume", "x"]).env("PATH", &path).env("SUBLINE_TERMINAL_ID", lead.to_string())).unwrap();
    (told, lead, path)
}

fn given(told: &str, key: &str) -> String {
    told.lines().find_map(|l| l.strip_prefix(&format!("{key}="))).unwrap_or_else(|| panic!("no {key} in {told}")).to_owned()
}

/// The `tmux` Claude Code calls from its own process in session `lead` ([`claude`]).
fn leader(daemon: &Daemon) -> Tmux<'_> {
    let (told, lead, _) = claude(daemon);
    let mut env: Vec<(String, String)> = ["TMUX", "TMUX_PANE", "PATH"].map(|k| (k.to_owned(), given(&told, k))).to_vec();
    env.extend([("CLAUDECODE".into(), "1".into()), ("CLAUDE_CODE_ENTRYPOINT".into(), "cli".into())]);
    Tmux { daemon, link: daemon.dir.join("tmux-shim").join("tmux"), env, lead }
}

/// The panes of the leader's window, as Claude Code lists them.
fn panes(tmux: &Tmux) -> Vec<String> {
    tmux.run(&["list-panes", "-t", &format!("@{}", tmux.lead), "-F", "#{pane_id}"]).unwrap().lines().map(str::to_owned).collect()
}

/// A teammate as Claude Code makes its pane: the pane, its program `cat`.
fn teammate(tmux: &Tmux) -> String {
    tmux.run(&["split-window", "-d", "-t", &format!("%{}", tmux.lead), "-h", "-l", "70%", "-P", "-F", "#{pane_id}", "--", "cat"]).unwrap().trim().to_owned()
}

fn number(pane: &str) -> u64 {
    pane.strip_prefix('%').and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("{pane}"))
}

/// Waits for session `name` to show `what`.
fn has(daemon: &Daemon, name: &str, what: &str) {
    poll(what, || {
        let shown = daemon.run(&["capture", name]).unwrap();
        if shown.contains(what) { Ok(()) } else { Err(shown) }
    });
}

#[test]
fn claude_gives_claude_code_the_environment_of_a_tmux_pane_and_a_tmux_of_ours() {
    let daemon = start("tmux-claude");
    let (told, lead, path) = claude(&daemon);
    assert_eq!(listed(&daemon, "lead")["parent"].as_u64(), Some(id(&daemon, "first")));
    assert_eq!(given(&told, "args"), "--teammate-mode tmux --resume x");
    assert_eq!(given(&told, "TMUX"), format!("{},{},0", daemon.socket().display(), daemon.child.id()));
    assert_eq!(given(&told, "TMUX_PANE"), format!("%{lead}"));
    let shim = daemon.dir.join("tmux-shim");
    assert_eq!(given(&told, "PATH"), format!("{}:{path}", shim.display()));
    assert_eq!(std::fs::read_link(shim.join("tmux")).unwrap(), Path::new(env!("CARGO_BIN_EXE_subline-terminal")).canonicalize().unwrap());
    let refused = said(daemon.cli(&["claude"]).env("PATH", &path)).unwrap_err();
    assert!(refused.contains("runs in a subline-terminal session"), "outside a session: {refused}");
}

#[test]
fn tmux_tells_its_version_and_the_leaders_own_window() {
    let daemon = start("tmux-window");
    let tmux = leader(&daemon);
    assert!(tmux.run(&["-V"]).unwrap().starts_with("tmux 3."));
    let window = tmux.run(&["display-message", "-t", &format!("%{}", tmux.lead), "-p", "#{window_id}"]).unwrap();
    assert_eq!(window, format!("@{}\n", tmux.lead), "not the one it is beside");
    assert_eq!(panes(&tmux), [format!("%{}", tmux.lead)]);
}

/// Claude Code 2.1.335's calls as it starts a teammate beside the leader, then names it.
#[test]
fn claude_code_starts_a_teammate_in_a_session_beside_its_own_through_tmux() {
    let daemon = start("tmux");
    let tmux = leader(&daemon);
    let split = output(&mut tmux.command(&[
        "-S",
        "X",
        "split-window",
        "-d",
        "-t",
        &format!("%{}", tmux.lead),
        "-h",
        "-l",
        "70%",
        "-P",
        "-F",
        "#{pane_id}",
        "--",
        "cat",
    ]));
    assert!(split.status.success());
    assert!(text(&split.stderr).contains("not shown"), "no window shows the leader: {}", text(&split.stderr));
    let pane = text(&split.stdout).trim().to_owned();
    let made = listed(&daemon, "cat");
    assert_eq!((made["id"].as_u64(), made["parent"].as_u64()), (Some(number(&pane)), Some(tmux.lead)));
    tmux.run(&["set-option", "-p", "-t", &pane, "remain-on-exit", "failed"]).unwrap();
    assert_eq!(tmux.run(&["show-options", "-Av", "-t", &pane, "default-shell"]).unwrap(), "/bin/sh\n");
    tmux.run(&["respawn-pane", "-k", "-t", &pane, "--", TELLS]).unwrap();
    has(&daemon, "cat", NOTHING_GIVEN);
    assert_eq!(id(&daemon, "cat"), number(&pane), "the same session");
    tmux.run(&["set-option", "-p", "-t", &pane, "pane-border-format", "#[fg=blue,bold] #{pane_title} #[default]"]).unwrap();
    tmux.run(&["select-pane", "-t", &pane, "-T", "researcher"]).unwrap();
    assert_eq!(id(&daemon, "researcher"), number(&pane));
}

/// It asks for it beside the first, and what `-P` prints by default names the pane back.
#[test]
fn a_second_teammate_is_beside_the_leader_and_has_the_environment_given() {
    let daemon = start("tmux-second");
    let tmux = leader(&daemon);
    let first = teammate(&tmux);
    let place = tmux.run(&["split-window", "-d", "-t", &first, "-v", "-P", "-e", "SECOND=yes", "--", &format!("printf %s $SECOND-; {TELLS}")]).unwrap();
    assert_eq!(place, format!("{}:0.2\n", tmux.lead));
    let second = tmux.run(&["display-message", "-t", place.trim(), "-p", "#{pane_id}"]).unwrap().trim().to_owned();
    assert_eq!(panes(&tmux), [format!("%{}", tmux.lead), first, second]);
    has(&daemon, "sh", &format!("yes-{NOTHING_GIVEN}"));
}

#[test]
fn a_teammate_named_as_another_is_numbered_and_typed_into_by_its_pane() {
    let daemon = start("tmux-keys");
    let tmux = leader(&daemon);
    let (first, second) = (teammate(&tmux), teammate(&tmux));
    for pane in [&first, &second] {
        tmux.run(&["select-pane", "-t", pane, "-T", "researcher"]).unwrap();
    }
    assert_eq!(id(&daemon, "researcher-1"), number(&second), "a name taken gets -1");
    tmux.run(&["send-keys", "-t", &second, "typed-in", "Enter"]).unwrap();
    poll("the keys, echoed and written back by cat", || {
        let shown = daemon.run(&["capture", "researcher-1"]).unwrap();
        if shown.matches("typed-in").count() == 2 { Ok(()) } else { Err(shown) }
    });
}

#[test]
fn the_layouts_claude_code_asks_for_are_taken() {
    let daemon = start("tmux-layout");
    let tmux = leader(&daemon);
    teammate(&tmux);
    tmux.run(&["select-layout", "-t", &format!("@{}", tmux.lead), "main-vertical"]).unwrap();
    tmux.run(&["resize-pane", "-t", &format!("%{}", tmux.lead), "-x", "30%"]).unwrap();
}

/// Renamed, and its old name given to another session, it is the one ended.
#[test]
fn kill_pane_ends_the_session_with_the_panes_number_whatever_it_is_named_now() {
    let daemon = start("tmux-kill");
    let tmux = leader(&daemon);
    let (pane, second) = (teammate(&tmux), teammate(&tmux));
    for name in ["researcher", "moved"] {
        tmux.run(&["select-pane", "-t", &pane, "-T", name]).unwrap();
    }
    daemon.run(&["new", "-d", "researcher"]).unwrap();
    tmux.run(&["kill-pane", "-t", &pane]).unwrap();
    assert_eq!(panes(&tmux), [format!("%{}", tmux.lead), second]);
    let left = names(&daemon);
    assert!(!left.contains(&"moved".to_owned()) && left.contains(&"researcher".to_owned()), "{left:?}");
    assert!(tmux.run(&["kill-pane", "-t", &pane]).unwrap_err().contains(&format!("can't find pane: {pane}")));
}

#[test]
fn a_tmux_command_there_is_not_is_refused_and_kept_in_the_log() {
    let daemon = start("tmux-unknown");
    let unknown = leader(&daemon).run(&["new-session", "-d", "-s", "claude-swarm", "a prompt", "--key=secret"]).unwrap_err();
    assert!(unknown.contains("unknown command: new-session"), "{unknown}");
    let log = std::fs::read_to_string(daemon.dir.join("terminal.log")).unwrap();
    assert!(log.ends_with("not known as tmux: tmux -S … new-session -d -s … … --key\n"), "{log}");
}

/// Claude Code's own programs (its shell tool) have what `subline-terminal claude` gave it: the
/// sessions they start with the CLI do not.
#[test]
fn sessions_started_from_claude_codes_programs_are_not_in_its_tmux() {
    let daemon = start("tmux-env");
    let shim = daemon.dir.join("tmux-shim");
    let ours = format!("{},1,0", daemon.socket().display());
    let path = format!("{}:{}", shim.display(), std::env::var("PATH").unwrap());
    let given = |command: &mut Command, tmux: &str| {
        command.env("TMUX", tmux).env("TMUX_PANE", "%9").env("PATH", &path).env("CLAUDECODE", "1").env("CLAUDE_CODE_ENTRYPOINT", "cli");
    };
    let mut detached = daemon.cli(&["run", "-d", "--name", "d", "--", "/bin/sh", "-c", TELLS]);
    given(&mut detached, &ours);
    assert!(output(&mut detached).status.success());
    let mut beside = daemon.cli(&["run", "--beside", "--name", "b", "--", "/bin/sh", "-c", TELLS]);
    given(&mut beside, &ours);
    assert!(output(&mut beside).status.success());
    let mut real = daemon.cli(&["run", "-d", "--name", "r", "--", "/bin/sh", "-c", TELLS]);
    given(&mut real, "/tmp/tmux-1/default,1,0");
    assert!(output(&mut real).status.success());
    for name in ["d", "b"] {
        has(&daemon, name, NOTHING_GIVEN);
    }
    // A real tmux's stays.
    has(&daemon, "r", "started-42 TMUX=/tmp/tmux-1/default,1,0 PANE=%9 SHIM=0 CC=none EP=none");
}

/// `split-window -t %MATE -v -l 8`, as Claude Code starts a second teammate: the window that
/// shows the first is told to split its pane below, 8 rows, and the new one is still the
/// leader's.
#[test]
fn tmux_splits_the_pane_it_names_in_the_direction_and_size_it_gives() {
    use subline_terminal_proto::{
        Notice, Request,
        layout::{Place, Share, Side},
    };

    let daemon = start("tmux-place");
    daemon.run(&["new", "-d", "lead"]).unwrap();
    daemon.run(&["new", "-d", "--parent", "lead", "mate"]).unwrap();
    let mut window = window_on(&daemon, "mate");
    let tmux = Tmux::of(&daemon, "lead");
    let split = ["-S", "X", "split-window", "-d", "-t", &format!("%{}", id(&daemon, "mate")), "-v", "-l", "8", "-P", "-F", "#{pane_id}", "--", "cat"];
    let child = tmux.command(&split).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    let (ticket, place) = window.until("told where", |n| match n {
        Notice::ShowBeside { ticket, place, .. } => Some((*ticket, *place)),
        _ => None,
    });
    assert_eq!(place, Some(Place { side: Side::Below, size: Some(Share::Cells(8)) }));
    window.send(Request::Shown { ticket, result: Ok(()) });
    let out = finish(child);
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    let made = listed(&daemon, "cat");
    assert_eq!(text(&out.stdout).trim(), format!("%{}", made["id"]));
    assert_eq!(made["parent"].as_u64(), Some(tmux.lead), "the leader's, not the teammate's beside which it is");
}

#[test]
fn tmux_refuses_to_split_a_pane_of_no_size() {
    let daemon = start("tmux-size");
    daemon.run(&["new", "-d", "lead"]).unwrap();
    assert!(Tmux::of(&daemon, "lead").run(&["split-window", "-h", "-l", "0", "--", "cat"]).unwrap_err().contains("bad size: 0"));
}

/// `load-buffer -w -`, as Claude Code copies: the text goes to the window that shows the
/// leader. Without `-w` it is tmux's buffer alone, which there is none of.
#[test]
fn what_tmux_is_given_to_load_goes_to_the_clipboard_of_the_window_showing_the_session() {
    use std::io::Write;

    use subline_terminal_proto::Notice;

    let daemon = start("tmux-clipboard");
    daemon.run(&["new", "-d", "lead"]).unwrap();
    // Before tmux is asked: the text goes to a window that shows the session.
    let mut window = window_on(&daemon, "lead");
    let tmux = Tmux::of(&daemon, "lead");
    for (args, given) in [(&["load-buffer", "-"][..], "not for the clipboard"), (&["load-buffer", "-w", "-"][..], "copied 한글")] {
        let mut child = tmux.command(args).stdin(std::process::Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(given.as_bytes()).unwrap();
        assert!(finish(child).status.success());
    }
    let copied = window.until("the clipboard", |n| if let Notice::Clipboard(text) = n { Some(text.clone()) } else { None });
    assert_eq!(copied, "copied 한글", "the one with -w alone");
}
