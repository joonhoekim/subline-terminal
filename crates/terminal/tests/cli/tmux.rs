//! `claude` and the program run as `tmux`: Claude Code's teammates in sessions beside its own.

use std::{path::Path, process::Command};

use subline_terminal_testkit::{output, poll};

use crate::helpers::{Cli, Tmux, listed, start};

/// What a program in a new session prints of what `subline-terminal claude` gives Claude Code
/// alone, then it waits.
#[cfg(unix)]
const TELLS: &str = "echo started-$((6*7)) TMUX=${TMUX-none} PANE=${TMUX_PANE-none} SHIM=$(echo \"$PATH\" | grep -c tmux-shim) CC=${CLAUDECODE-none} EP=${CLAUDE_CODE_ENTRYPOINT-none}; exec cat";

#[cfg(unix)]
const NOTHING_GIVEN: &str = "started-42 TMUX=none PANE=none SHIM=0 CC=none EP=none";

/// Claude Code 2.1.335's calls as it starts a teammate beside the leader, then names it, and
/// what else it calls of tmux. The leader was itself shown beside another session.
#[cfg(unix)]
#[test]
fn claude_code_starts_its_teammates_in_sessions_beside_its_own_through_tmux() {
    use std::os::unix::fs::PermissionsExt;

    let daemon = start("tmux");
    daemon.run(&["new", "-d", "first"]).unwrap();
    let first = listed(&daemon, "first")["id"].as_u64().unwrap();
    let made = output(daemon.cli(&["run", "--beside", "--name", "lead", "--", "/bin/sh"]).env("SUBLINE_TERMINAL_ID", first.to_string()));
    assert!(made.status.success());
    let lead = listed(&daemon, "lead")["id"].as_u64().unwrap();
    assert_eq!(listed(&daemon, "lead")["parent"].as_u64(), Some(first));
    // A claude that says what it was given.
    let bin = daemon.dir.join("bin");
    std::fs::create_dir(&bin).unwrap();
    let fake = bin.join("claude");
    std::fs::write(&fake, "#!/bin/sh\necho \"args=$*\"\necho \"TMUX=$TMUX\"\necho \"TMUX_PANE=$TMUX_PANE\"\necho \"PATH=$PATH\"\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let out = output(daemon.cli(&["claude", "--resume", "x"]).env("PATH", &path).env("SUBLINE_TERMINAL_ID", lead.to_string()));
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    let given = |key: &str| said.lines().find_map(|l| l.strip_prefix(&format!("{key}="))).unwrap_or_else(|| panic!("no {key} in {said}")).to_owned();
    assert_eq!(given("args"), "--teammate-mode tmux --resume x");
    let shim = daemon.dir.join("tmux-shim");
    assert_eq!(given("TMUX"), format!("{},{},0", daemon.socket().display(), daemon.child.id()));
    assert_eq!(given("TMUX_PANE"), format!("%{lead}"));
    assert_eq!(given("PATH"), format!("{}:{path}", shim.display()));
    let link = shim.join("tmux");
    assert_eq!(std::fs::read_link(&link).unwrap(), Path::new(env!("CARGO_BIN_EXE_subline-terminal")).canonicalize().unwrap());
    let refused = output(daemon.cli(&["claude"]).env("PATH", &path));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("runs in a subline-terminal session"), "outside a session");

    // What Claude Code's own process has besides.
    let mut env: Vec<(String, String)> = ["TMUX", "TMUX_PANE", "PATH"].map(|k| (k.to_owned(), given(k))).to_vec();
    env.extend([("CLAUDECODE".into(), "1".into()), ("CLAUDE_CODE_ENTRYPOINT".into(), "cli".into())]);
    let tmux = Tmux { daemon: &daemon, link, env, lead };
    assert!(tmux.run(&["-V"]).unwrap().starts_with("tmux 3."));
    let window = tmux.run(&["display-message", "-t", &format!("%{lead}"), "-p", "#{window_id}"]).unwrap();
    assert_eq!(window, format!("@{lead}\n"), "the leader's own window, not the one it is beside");
    let window = window.trim();
    let panes = || tmux.run(&["list-panes", "-t", window, "-F", "#{pane_id}"]).unwrap();
    assert_eq!(panes(), format!("%{lead}\n"));
    let split =
        output(&mut tmux.command(&["-S", "X", "split-window", "-d", "-t", &format!("%{lead}"), "-h", "-l", "70%", "-P", "-F", "#{pane_id}", "--", "cat"]));
    assert!(split.status.success());
    assert!(String::from_utf8_lossy(&split.stderr).contains("not shown"), "no window shows the leader: {}", String::from_utf8_lossy(&split.stderr));
    let pane = String::from_utf8_lossy(&split.stdout).trim().to_owned();
    let id: u64 = pane.strip_prefix('%').and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("{pane}"));
    let made = listed(&daemon, "cat");
    assert_eq!((made["id"].as_u64(), made["parent"].as_u64()), (Some(id), Some(lead)));
    tmux.run(&["set-option", "-p", "-t", &pane, "remain-on-exit", "failed"]).unwrap();
    assert_eq!(tmux.run(&["show-options", "-Av", "-t", &pane, "default-shell"]).unwrap(), "/bin/sh\n");
    tmux.run(&["respawn-pane", "-k", "-t", &pane, "--", TELLS]).unwrap();
    let screen = |name: &str| daemon.run(&["capture", name]).unwrap();
    poll("the teammate's program", || screen("cat").contains(NOTHING_GIVEN).then_some(()).ok_or_else(|| screen("cat")));
    assert_eq!(listed(&daemon, "cat")["id"].as_u64(), Some(id), "the same session");
    tmux.run(&["set-option", "-p", "-t", &pane, "pane-border-format", "#[fg=blue,bold] #{pane_title} #[default]"]).unwrap();
    tmux.run(&["select-pane", "-t", &pane, "-T", "researcher"]).unwrap();
    assert_eq!(listed(&daemon, "researcher")["id"].as_u64(), Some(id));

    // A second teammate, beside the first as Claude Code asks, is beside the leader; what -P
    // prints by default names it back.
    let place = tmux.run(&["split-window", "-d", "-t", &pane, "-v", "-P", "-e", "SECOND=yes", "--", &format!("printf %s $SECOND-; {TELLS}")]).unwrap();
    assert_eq!(place, format!("{lead}:0.2\n"));
    let second = tmux.run(&["display-message", "-t", place.trim(), "-p", "#{pane_id}"]).unwrap();
    let second = second.trim();
    assert_eq!(panes(), format!("%{lead}\n{pane}\n{second}\n"));
    poll("the second's program", || screen("sh").contains(&format!("yes-{NOTHING_GIVEN}")).then_some(()).ok_or_else(|| screen("sh")));
    tmux.run(&["select-layout", "-t", window, "main-vertical"]).unwrap();
    tmux.run(&["resize-pane", "-t", &format!("%{lead}"), "-x", "30%"]).unwrap();
    tmux.run(&["select-pane", "-t", second, "-T", "researcher"]).unwrap();
    assert_eq!(listed(&daemon, "researcher-1")["id"].as_u64().map(|n| format!("%{n}")).as_deref(), Some(second), "a name taken gets -1");
    tmux.run(&["send-keys", "-t", second, "typed-in", "Enter"]).unwrap();
    poll("the keys", || (screen("researcher-1").matches("typed-in").count() == 2).then_some(()).ok_or_else(|| screen("researcher-1")));

    // The panes go by number: renamed, and its old name given to another session, it is the
    // one ended.
    tmux.run(&["select-pane", "-t", &pane, "-T", "moved"]).unwrap();
    daemon.run(&["new", "-d", "researcher"]).unwrap();
    tmux.run(&["kill-pane", "-t", &pane]).unwrap();
    assert_eq!(panes(), format!("%{lead}\n{second}\n"));
    let ls = daemon.run(&["ls"]).unwrap();
    assert!(!ls.contains("moved\t") && ls.contains("researcher\t"), "{ls}");
    assert!(tmux.run(&["kill-pane", "-t", &pane]).unwrap_err().contains(&format!("can't find pane: {pane}")));

    let unknown = tmux.run(&["new-session", "-d", "-s", "claude-swarm"]).unwrap_err();
    assert!(unknown.contains("unknown command: new-session"), "{unknown}");
    let log = std::fs::read_to_string(daemon.dir.join("terminal.log")).unwrap();
    assert!(log.contains("tmux -S X new-session -d -s claude-swarm"), "{log}");
}

/// Claude Code's own programs (its shell tool) have what `subline-terminal claude` gave it: the
/// sessions they start with the CLI do not.
#[cfg(unix)]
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
    let screen = |name: &str| daemon.run(&["capture", name]).unwrap();
    for name in ["d", "b"] {
        poll(name, || screen(name).contains(NOTHING_GIVEN).then_some(()).ok_or_else(|| screen(name)));
    }
    let real = "started-42 TMUX=/tmp/tmux-1/default,1,0 PANE=%9 SHIM=0 CC=none EP=none";
    poll("a real tmux's", || screen("r").contains(real).then_some(()).ok_or_else(|| screen("r")));
}

/// `split-window -t %MATE -v -l 8`, as Claude Code starts a second teammate: the window that
/// shows the first is told to split its pane below, 8 rows, and the new one is still the
/// leader's.
#[cfg(unix)]
#[test]
fn tmux_splits_the_pane_it_names_in_the_direction_and_size_it_gives() {
    use subline_terminal_proto::{
        Notice, Request, Size,
        layout::{Place, Share, Side},
    };

    let daemon = start("tmux-place");
    daemon.run(&["new", "-d", "lead"]).unwrap();
    daemon.run(&["new", "-d", "--parent", "lead", "mate"]).unwrap();
    let (lead, mate) = (listed(&daemon, "lead")["id"].as_u64().unwrap(), listed(&daemon, "mate")["id"].as_u64().unwrap());
    let link = daemon.dir.join("tmux");
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_subline-terminal"), &link).unwrap();
    let mut window = daemon.client();
    window.send(Request::Attach { name: "mate".into(), size: Size { cols: 80, rows: 24, cell_width: 0, cell_height: 0 } });
    window.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    let tmux = Tmux { daemon: &daemon, link, env: vec![("TMUX_PANE".into(), format!("%{lead}"))], lead };
    let split = ["-S", "X", "split-window", "-d", "-t", &format!("%{mate}"), "-v", "-l", "8", "-P", "-F", "#{pane_id}", "--", "cat"];
    let child = tmux.command(&split).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    let (ticket, place) = window.until("told where", |n| match n {
        Notice::ShowBeside { ticket, place, .. } => Some((*ticket, *place)),
        _ => None,
    });
    assert_eq!(place, Some(Place { side: Side::Below, size: Some(Share::Cells(8)) }));
    window.send(Request::Shown { ticket, result: Ok(()) });
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    let made = listed(&daemon, "cat");
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), format!("%{}", made["id"]));
    assert_eq!(made["parent"].as_u64(), Some(lead), "the leader's, not the teammate's beside which it is");
    assert!(tmux.run(&["split-window", "-h", "-l", "0", "--", "cat"]).unwrap_err().contains("bad size: 0"));
}

/// `load-buffer -w -`, as Claude Code copies: the text goes to the window that shows the
/// leader. Without `-w` it is tmux's buffer alone, which there is none of.
#[cfg(unix)]
#[test]
fn what_tmux_is_given_to_load_goes_to_the_clipboard_of_the_window_showing_the_session() {
    use std::io::Write;

    use subline_terminal_proto::{Notice, Request, Size};

    let daemon = start("tmux-clipboard");
    daemon.run(&["new", "-d", "lead"]).unwrap();
    let lead = listed(&daemon, "lead")["id"].as_u64().unwrap();
    let link = daemon.dir.join("tmux");
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_subline-terminal"), &link).unwrap();
    let mut window = daemon.client();
    window.send(Request::Attach { name: "lead".into(), size: Size { cols: 80, rows: 24, cell_width: 0, cell_height: 0 } });
    // Shown by the window before tmux is asked: the text goes to a window that shows the session.
    window.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    let tmux = Tmux { daemon: &daemon, link, env: vec![("TMUX_PANE".into(), format!("%{lead}"))], lead };
    for (args, text) in [(&["load-buffer", "-"][..], "not for the clipboard"), (&["load-buffer", "-w", "-"][..], "copied 한글")] {
        let mut child = tmux.command(args).stdin(std::process::Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
        assert!(child.wait().unwrap().success());
    }
    let copied = window.until("the clipboard", |n| if let Notice::Clipboard(text) = n { Some(text.clone()) } else { None });
    assert_eq!(copied, "copied 한글", "the one with -w alone");
}
