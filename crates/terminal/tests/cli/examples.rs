//! The examples in `examples/`, run as a user would.

use std::{path::Path, process::Command};

use subline_terminal_testkit::{bash, has_bash, output, poll};

use crate::helpers::{Cli, listed, start};

/// The example harness (`examples/harness/`) run in a session without a window, with the member
/// of its folder: its members are started, given their work, waited for and ended, and its
/// summary and exit code say how they ended.
#[cfg(unix)]
#[test]
fn the_example_harness_gives_its_members_work_reads_their_results_and_ends_them() {
    if !has_bash() {
        return;
    }
    let daemon = start("harness");
    let orchestrator = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/harness/orchestrator.sh");
    let (work, temporary) = (daemon.dir.join("work"), daemon.dir.join("tmp"));
    for folder in [work.join("one"), work.join("two/inner"), temporary.clone()] {
        std::fs::create_dir_all(folder).unwrap();
    }
    for file in ["one/a", "one/b", "two/c"] {
        std::fs::write(work.join(file), "").unwrap();
    }
    // The orchestrator as session `lead`, its rests left out: how it ended, and what it printed.
    let harness = |folders: &[&str], env: &[(&str, &str)]| {
        let mut run = daemon.cli(&["run", "-d", "--name", "lead", "--"]);
        run.arg(bash()).arg(&orchestrator).args(folders).current_dir(&work).env("HARNESS_PACE", "0").env("TMPDIR", &temporary).envs(env.iter().copied());
        assert!(output(&mut run).status.success());
        daemon.run(&["wait", "lead", "--for", "ended", "--timeout", "60"]).unwrap();
        let (code, printed) = (listed(&daemon, "lead")["exit_code"].clone(), daemon.run(&["capture", "lead"]).unwrap());
        assert_eq!(daemon.run(&["ls"]).unwrap().lines().count(), 1, "its members are ended with it");
        assert_eq!(std::fs::read_dir(&temporary).unwrap().count(), 0, "and their results' folder is gone");
        daemon.run(&["kill", "lead"]).unwrap();
        (code, printed)
    };

    // Without folders named: the folders of the one it runs in.
    let (code, printed) = harness(&[], &[]);
    assert_eq!(code, 0, "{printed}");
    for line in [
        "member-1 <- one",
        "member-2 -> done",
        "member-1  done    one: 2 files, 0 folders",
        "member-2  done    two: 1 files, 1 folders",
        "all 2 members are done",
    ] {
        assert!(printed.lines().any(|l| l == line), "{line}: {printed}");
    }

    // A member that told an error: the summary has it, and the orchestrator ends with 1.
    let (code, printed) = harness(&["one", "nothing"], &[]);
    assert_eq!(code, 1, "{printed}");
    for line in ["member-1  done    one: 2 files, 0 folders", "member-2  error   no folder nothing", "1 of 2 members did not finish"] {
        assert!(printed.lines().any(|l| l == line), "{line}: {printed}");
    }

    // Members that do not finish in time: the summary has where each stands.
    let stuck = r#""$SUBLINE_TERMINAL_BIN" status idle; read -r work; "$SUBLINE_TERMINAL_BIN" status busy "at $work"; exec sleep 100"#;
    let (code, printed) = harness(&["one", "two"], &[("HARNESS_MEMBER", stuck), ("HARNESS_TIMEOUT", "2")]);
    assert_eq!(code, 1, "{printed}");
    for line in ["member-1  timeout busy: at one", "member-2  timeout busy: at two", "2 of 2 members did not finish"] {
        assert!(printed.lines().any(|l| l == line), "{line}: {printed}");
    }

    // Outside a session it starts nothing.
    let mut outside = daemon.command(bash(), &[]);
    outside
        .arg(&orchestrator)
        .env("SUBLINE_TERMINAL_BIN", env!("CARGO_BIN_EXE_subline-terminal"))
        .env_remove("SUBLINE_TERMINAL_ID")
        .env_remove("SUBLINE_TERMINAL_SESSION");
    let out = output(&mut outside);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("not a subline-terminal session"), "{out:?}");
    assert_eq!(daemon.run(&["ls"]).unwrap(), "");
}

/// Whether `jq` is on PATH, which the Orca examples read JSON with; says that their tests are
/// skipped without it.
#[cfg(unix)]
fn has_jq() -> bool {
    let found = Command::new("jq").arg("--version").output().is_ok_and(|o| o.status.success());
    if !found {
        eprintln!("the tests of examples/orca SKIPPED: there is no jq on PATH");
    }
    found
}

#[cfg(unix)]
#[test]
fn the_example_orca_summary_tells_whether_an_orca_agent_waits_or_works() {
    if !has_bash() || !has_jq() {
        return;
    }
    let daemon = start("orca-summary");
    let summary = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/orca/summary.sh");
    // An orca command that prints the list of agents in the file beside it, and fails without it.
    let orca = daemon.dir.join("orca");
    std::fs::write(&orca, "#!/bin/sh\n[ \"$*\" = 'agent list --json' ] && exec cat \"$0.json\"\n").unwrap();
    std::fs::set_permissions(&orca, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let agents = |list: &[(&str, &str, &str)]| {
        let agents: Vec<serde_json::Value> =
            list.iter().map(|(state, workspace, agent)| serde_json::json!({"state": state, "workspace": workspace, "agent": agent})).collect();
        std::fs::write(daemon.dir.join("orca.json"), serde_json::json!({"ok": true, "result": {"agents": agents}}).to_string()).unwrap();
    };
    let told = |state: &str, note: &str| {
        daemon.run(&["wait", "orca", "--for", state, "--timeout", "10"]).unwrap();
        assert_eq!(daemon.run(&["status", "--of", "orca"]).unwrap().trim_end(), format!("orca\t{state}\t{note}"));
    };

    agents(&[("done", "one", "claude"), ("waiting", "two", "codex"), ("working", "one", "claude")]);
    let mut run = daemon.cli(&["run", "-d", "--name", "orca", "--"]);
    run.arg(bash()).arg(&summary).env("ORCA_CLI_COMMAND", &orca).env("ORCA_SUMMARY_INTERVAL", "0.2");
    assert!(output(&mut run).status.success());
    told("waiting", "1 of 3 agents wait");
    let tail = |s: &serde_json::Value| s["tail"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_owned()).collect::<Vec<_>>();
    poll("the agents that wait first, then those at work", || {
        let tail = tail(&listed(&daemon, "orca"));
        if tail == ["two: codex waits", "one: claude works"] { Ok(()) } else { Err(format!("{tail:?}")) }
    });
    agents(&[("done", "one", "claude"), ("working", "two", "codex")]);
    told("busy", "1 of 2 agents work");
    agents(&[("done", "one", "claude")]);
    told("done", "every agent is done (1)");
    std::fs::remove_file(daemon.dir.join("orca.json")).unwrap();
    told("idle", "Orca does not answer");
    daemon.run(&["kill", "orca"]).unwrap();

    // Outside a session it reads nothing.
    let mut outside = daemon.command(bash(), &[]);
    outside.arg(&summary).env("SUBLINE_TERMINAL_BIN", env!("CARGO_BIN_EXE_subline-terminal"));
    let out = output(&mut outside);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("run it in a subline-terminal session"), "{out:?}");
}

#[cfg(unix)]
#[test]
fn the_example_orca_archive_script_ends_the_sessions_of_the_worktree_removed() {
    if !has_bash() {
        return;
    }
    let daemon = start("orca-archive");
    let archive = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/orca/archive.sh");
    let (worktree, other) = (daemon.dir.join("worktree"), daemon.dir.join("other"));
    for repo in [&worktree, &other] {
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("src")).unwrap();
    }
    for (name, cwd) in [("dev", worktree.clone()), ("tests", worktree.join("src")), ("kept", other.clone())] {
        assert!(output(daemon.cli(&["new", "-d", name]).current_dir(cwd)).status.success());
    }
    let script = || {
        let mut command = daemon.command(bash(), &[]);
        command.arg(&archive).current_dir(&daemon.dir).env("ORCA_WORKTREE_PATH", &worktree).env("SUBLINE_TERMINAL_BIN", env!("CARGO_BIN_EXE_subline-terminal"));
        output(&mut command)
    };
    let out = script();
    assert!(out.status.success(), "{out:?}");
    let printed = String::from_utf8_lossy(&out.stdout);
    assert!(printed.contains("session dev") && printed.contains("session tests"), "{printed}");
    assert_eq!(daemon.run(&["ls"]).unwrap().lines().map(|l| l.split_whitespace().next().unwrap().to_owned()).collect::<Vec<_>>(), ["kept"]);

    // With no session of the worktree, or without the command, it still ends with 0: Orca keeps
    // a workspace whose archive script failed.
    daemon.run(&["kill", "kept"]).unwrap();
    assert!(script().status.success());
    let mut missing = daemon.command(bash(), &[]);
    missing.arg(&archive).env("ORCA_WORKTREE_PATH", &worktree).env("SUBLINE_TERMINAL_BIN", daemon.dir.join("nothing"));
    assert!(output(&mut missing).status.success());
}
