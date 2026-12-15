//! The examples in `examples/`, run as a user would.

use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
};

use serde_json::Value;
use subline_terminal_testkit::{bash, daemon::Daemon, has_bash, output, poll};

use crate::helpers::{Cli, listed, names, program, repository, said, start, text};

/// The script `path` of `examples/`.
fn example(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples").join(path)
}

/// `script ARGS` run by bash outside the sessions.
fn outside(daemon: &Daemon, script: &Path) -> Output {
    output(daemon.command(bash(), &[]).arg(script).env("SUBLINE_TERMINAL_BIN", env!("CARGO_BIN_EXE_subline-terminal")))
}

/// The example harness (`examples/harness/`) run on the folders `one` and `two` as session
/// `lead`, with no window and its rests left out: how it ended, and what it printed. It leaves
/// neither a member nor a file.
fn harness(name: &str, folders: &[&str], env: &[(&str, &str)]) -> (Value, String) {
    let daemon = start(name);
    let (work, temporary) = (daemon.dir.join("work"), daemon.dir.join("tmp"));
    for folder in [work.join("one"), work.join("two/inner"), temporary.clone()] {
        std::fs::create_dir_all(folder).unwrap();
    }
    for file in ["one/a", "one/b", "two/c"] {
        std::fs::write(work.join(file), "").unwrap();
    }
    let mut run = daemon.cli(&["run", "-d", "--name", "lead", "--"]);
    run.arg(bash()).arg(example("harness/orchestrator.sh")).args(folders).current_dir(&work);
    said(run.env("HARNESS_PACE", "0").env("TMPDIR", &temporary).envs(env.iter().copied())).unwrap();
    daemon.run(&["wait", "lead", "--for", "ended", "--timeout", "60"]).unwrap();
    assert_eq!(names(&daemon), ["lead"], "its members are ended with it");
    assert_eq!(std::fs::read_dir(&temporary).unwrap().count(), 0, "and their results' folder is gone");
    (listed(&daemon, "lead")["exit_code"].clone(), daemon.run(&["capture", "lead"]).unwrap())
}

fn printed(shown: &str, lines: &[&str]) {
    for line in lines {
        assert!(shown.lines().any(|l| l == *line), "{line}: {shown}");
    }
}

/// With the member of its folder. Without folders named it takes those of the one it runs in.
#[test]
fn the_example_harness_gives_its_members_work_reads_their_results_and_ends_them() {
    if !has_bash() {
        return;
    }
    let (code, shown) = harness("harness", &[], &[]);
    assert_eq!(code, 0, "{shown}");
    let lines = [
        "member-1 <- one",
        "member-2 -> done",
        "member-1  done    one: 2 files, 0 folders",
        "member-2  done    two: 1 files, 1 folders",
        "all 2 members are done",
    ];
    printed(&shown, &lines);
}

#[test]
fn the_example_harness_ends_with_1_when_a_member_told_an_error() {
    if !has_bash() {
        return;
    }
    let (code, shown) = harness("harness-error", &["one", "nothing"], &[]);
    assert_eq!(code, 1, "{shown}");
    printed(&shown, &["member-1  done    one: 2 files, 0 folders", "member-2  error   no folder nothing", "1 of 2 members did not finish"]);
}

#[test]
fn the_example_harness_tells_where_members_stand_that_do_not_finish_in_time() {
    if !has_bash() {
        return;
    }
    let stuck = r#""$SUBLINE_TERMINAL_BIN" status idle; read -r work; "$SUBLINE_TERMINAL_BIN" status busy "at $work"; exec sleep 100"#;
    let (code, shown) = harness("harness-stuck", &["one", "two"], &[("HARNESS_MEMBER", stuck), ("HARNESS_TIMEOUT", "2")]);
    assert_eq!(code, 1, "{shown}");
    printed(&shown, &["member-1  timeout busy: at one", "member-2  timeout busy: at two", "2 of 2 members did not finish"]);
}

#[test]
fn the_example_harness_starts_nothing_outside_a_session() {
    if !has_bash() {
        return;
    }
    let daemon = start("harness-outside");
    let out = outside(&daemon, &example("harness/orchestrator.sh"));
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("not a subline-terminal session"), "{out:?}");
    assert_eq!(daemon.run(&["ls"]).unwrap(), "");
}

/// Whether `jq` is on PATH, which the Orca examples read JSON with; says that their tests are
/// skipped without it.
fn has_jq() -> bool {
    let found = Command::new("jq").arg("--version").output().is_ok_and(|o| o.status.success());
    if !found {
        eprintln!("the tests of examples/orca SKIPPED: there is no jq on PATH");
    }
    found
}

#[test]
fn the_example_orca_summary_tells_whether_an_orca_agent_waits_or_works() {
    if !has_bash() || !has_jq() {
        return;
    }
    let daemon = start("orca-summary");
    // An orca command that prints the list of agents in the file beside it, and fails without it.
    let orca = daemon.dir.join("orca");
    program(&orca, "#!/bin/sh\n[ \"$*\" = 'agent list --json' ] && exec cat \"$0.json\"\n");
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
    run.arg(bash()).arg(example("orca/summary.sh")).env("ORCA_CLI_COMMAND", &orca).env("ORCA_SUMMARY_INTERVAL", "0.2");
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
}

#[test]
fn the_example_orca_summary_reads_nothing_outside_a_session() {
    if !has_bash() || !has_jq() {
        return;
    }
    let daemon = start("orca-outside");
    let out = outside(&daemon, &example("orca/summary.sh"));
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("run it in a subline-terminal session"), "{out:?}");
}

/// Orca's archive script for `worktree`, the command at `bin`.
fn archive(daemon: &Daemon, worktree: &Path, bin: &Path) -> Output {
    let mut script = daemon.command(bash(), &[]);
    output(script.arg(example("orca/archive.sh")).current_dir(&daemon.dir).env("ORCA_WORKTREE_PATH", worktree).env("SUBLINE_TERMINAL_BIN", bin))
}

#[test]
fn the_example_orca_archive_script_ends_the_sessions_of_the_worktree_removed() {
    if !has_bash() {
        return;
    }
    let daemon = start("orca-archive");
    let (worktree, other) = (repository(&daemon, "worktree"), repository(&daemon, "other"));
    for (name, cwd) in [("dev", &worktree), ("tests", &worktree.join("src")), ("kept", &other)] {
        said(daemon.cli(&["new", "-d", name]).current_dir(cwd)).unwrap();
    }
    let out = archive(&daemon, &worktree, env!("CARGO_BIN_EXE_subline-terminal").as_ref());
    assert!(out.status.success(), "{out:?}");
    let printed = text(&out.stdout);
    assert!(printed.contains("session dev") && printed.contains("session tests"), "{printed}");
    assert_eq!(names(&daemon), ["kept"]);
}

/// Orca keeps a workspace whose archive script failed.
#[test]
fn the_example_orca_archive_script_succeeds_with_no_session_to_end_and_without_the_command() {
    if !has_bash() {
        return;
    }
    let daemon = start("orca-archive-none");
    let worktree = repository(&daemon, "worktree");
    for bin in [env!("CARGO_BIN_EXE_subline-terminal").as_ref(), &*daemon.dir.join("nothing")] {
        let out = archive(&daemon, &worktree, bin);
        assert!(out.status.success(), "{out:?}");
    }
}
