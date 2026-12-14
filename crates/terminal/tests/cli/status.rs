//! What the sessions say they do and how others read it: `status`, `say`, `self`, `peers`,
//! `ls --json` and `wait`.

use subline_terminal_testkit::{daemon::Daemon, has_bash, output, poll, wait};

use crate::helpers::{Cli, listed, start};

#[test]
fn sessions_say_what_they_do_and_see_the_others_in_their_tree() {
    if !has_bash() {
        return;
    }
    use std::io::{BufRead, Write};

    let daemon = start("status");
    let repo = daemon.dir.join("repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::create_dir_all(repo.join("src")).unwrap();
    for name in ["a", "b"] {
        daemon.bash_session(name, Some(&repo));
    }
    let (a, b) = (listed(&daemon, "a"), listed(&daemon, "b"));
    let id = |s: &serde_json::Value| s["id"].as_u64().unwrap().to_string();
    let (ida, idb) = (id(&a), id(&b));
    assert_ne!(ida, idb);
    assert_eq!(a["tree"], repo.canonicalize().unwrap().to_string_lossy().as_ref());
    assert_eq!((a["at_work"].clone(), a["status"].clone()), (false.into(), serde_json::Value::Null));
    let echoed = output(&mut daemon.cli(&["exec", "a", "--", "echo $SUBLINE_TERMINAL_ID"]));
    assert_eq!(String::from_utf8_lossy(&echoed.stdout).trim(), ida, "the session's number in it");

    let as_session = |id: &str, args: &[&str]| {
        let out = output(daemon.cli(args).current_dir(repo.join("src")).env("SUBLINE_TERMINAL_ID", id));
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        if out.status.success() { Ok(text(&out.stdout)) } else { Err(text(&out.stderr)) }
    };
    let mut watch = daemon.cli(&["ls", "--watch"]).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let mut lines = std::io::BufReader::new(watch.stdout.take().unwrap()).lines();
    assert!(lines.next().unwrap().unwrap().contains("\"name\":\"a\""));

    as_session(&ida, &["status", "busy", "refactoring", "auth"]).unwrap();
    let a = listed(&daemon, "a");
    assert_eq!((a["status"]["state"].as_str(), a["status"]["note"].as_str(), a["at_work"].as_bool()), (Some("busy"), Some("refactoring auth"), Some(true)));
    let seen = lines.find(|l| l.as_ref().unwrap().contains("refactoring auth"));
    assert!(seen.is_some(), "the watch saw it");
    let _ = watch.kill();
    let _ = watch.wait();

    let peers = as_session(&idb, &["peers"]).unwrap();
    assert!(peers.contains("this git working tree") && peers.contains(&format!("a [id {ida}], busy for")) && peers.contains("(refactoring auth)"), "{peers}");
    assert_eq!(as_session(&ida, &["peers"]).unwrap(), "", "not itself");
    let outside = output(daemon.cli(&["peers"]).current_dir(repo.join("src")));
    assert!(String::from_utf8_lossy(&outside.stdout).contains(&format!("a [id {ida}], busy for")), "outside a session, by the folder: {outside:?}");
    let own = as_session(&idb, &["self"]).unwrap();
    assert!(own.contains("\"name\":\"b\""), "{own}");
    let by_name = output(daemon.cli(&["self"]).env("SUBLINE_TERMINAL_SESSION", "a"));
    assert!(String::from_utf8_lossy(&by_name.stdout).contains(&format!("\"id\":{ida}")), "a session older than its number, by its name");
    assert!(daemon.run(&["self"]).unwrap_err().contains("not in a subline-terminal session"));
    assert!(as_session("999", &["status", "idle"]).unwrap_err().contains("no session numbered 999"));
    assert!(as_session(&ida, &["status", "sleepy"]).unwrap_err().contains("not a state"));

    // Claude Code's hooks: the other sessions at work into the prompt's context, its own status told.
    let hook_with = |id: Option<&str>, event: &str, more: &str| {
        let mut command = daemon.cli(&["hook", "claude"]);
        // As the Claude Code of a session's terminal: the tests may run under another one.
        command.env_remove("CLAUDE_CODE_ENTRYPOINT");
        command.current_dir(&repo).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped());
        if let Some(id) = id {
            command.env("SUBLINE_TERMINAL_ID", id);
        }
        let mut child = command.spawn().unwrap();
        let event = format!("{{\"hook_event_name\":\"{event}\",\"cwd\":{:?}{more}}}", repo.to_string_lossy());
        // Outside a session the hook ends without reading the event: its pipe may be closed by now.
        match child.stdin.take().unwrap().write_all(event.as_bytes()) {
            Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => panic!("{e}"),
            _ => {}
        }
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let hook = |id: Option<&str>, event: &str| hook_with(id, event, "");
    let told = hook(Some(&idb), "SessionStart");
    assert!(told.starts_with("Other subline-terminal sessions work in this git working tree") && told.contains(&format!("a [id {ida}]")), "{told}");
    assert_eq!(listed(&daemon, "b")["status"]["state"], "idle");
    assert_eq!(hook(Some(&idb), "UserPromptSubmit"), "", "told once, until it changes");
    assert_eq!(listed(&daemon, "b")["status"]["state"], "busy");
    as_session(&ida, &["status", "idle"]).unwrap();
    assert_eq!(hook(Some(&idb), "UserPromptSubmit"), "", "a resting one is not told at each prompt");
    assert!(hook(Some(&idb), "SessionStart").contains(&format!("a [id {ida}], idle for")), "but when it starts");
    let edit = format!(",\"tool_name\":\"Edit\",\"tool_input\":{{\"file_path\":{:?}}}", repo.join("src/x.rs").to_string_lossy());
    assert_eq!(hook_with(Some(&ida), "PostToolUse", &edit), "");
    assert_eq!(listed(&daemon, "a")["status"]["note"], "edited src/x.rs");
    let told = hook(Some(&idb), "UserPromptSubmit");
    assert!(told.contains(&format!("a [id {ida}], busy for")) && told.contains("(edited src/x.rs)"), "{told}");
    assert_eq!(hook(Some(&idb), "Stop"), "");
    assert_eq!(listed(&daemon, "b")["status"]["state"], "idle");

    // The same without Claude Code: any program's hooks can say as much.
    as_session(&idb, &["status", "busy", "--edited", "y.rs"]).unwrap();
    assert_eq!(listed(&daemon, "b")["status"]["note"], "edited src/y.rs", "from the tree, where it was said");
    as_session(&idb, &["status", "idle"]).unwrap();
    assert_eq!(listed(&daemon, "b")["status"]["note"], "edited src/y.rs", "the note stays without one");
    as_session(&ida, &["status", "busy", "again"]).unwrap();
    assert!(as_session(&idb, &["peers", "--changed"]).unwrap().contains("(again)"));
    assert_eq!(as_session(&idb, &["peers", "--changed"]).unwrap(), "", "told already");
    assert_eq!(hook(None, "UserPromptSubmit"), "", "outside a session, nothing");
    hook(Some(&idb), "SessionEnd");
    assert_eq!(listed(&daemon, "b")["status"], serde_json::Value::Null);

    // Saying nothing, a program that rang after it wrote is taken to wait.
    hook(Some(&idb), "SessionEnd");
    // The `:` after the sleep keeps sh in front: a sh that is bash execs the last command.
    daemon.run(&["send", "b", "sh -c 'echo started; sleep 0.2; printf \"\\a\"; sleep 30; :'\n"]).unwrap();
    // macOS's /bin/sh is a launcher that runs bash.
    let sh = if cfg!(target_os = "macos") { "bash" } else { "sh" };
    poll("sh waiting by its bell", || {
        let b = listed(&daemon, "b");
        if b["program"] == sh && b["activity"] == "waiting" && b["activity_told"] == false { Ok(()) } else { Err(b.to_string()) }
    });

    // The status goes with the program in front when it was told.
    as_session(&idb, &["status", "waiting"]).unwrap();
    assert_eq!(listed(&daemon, "b")["status"]["state"], "waiting");
    daemon.run(&["send", "b", "\u{3}"]).unwrap();
    poll("the status gone with sh", || {
        let b = listed(&daemon, "b");
        if b["status"].is_null() && b["program"].is_null() { Ok(()) } else { Err(b.to_string()) }
    });
}

/// What a program tells beside its status (its folder, its agent conversation), why a status
/// is judged so, and whether Claude Code's settings call the hook.
#[test]
fn a_status_tells_the_folder_and_the_conversation_and_says_why_it_is_so() {
    if !has_bash() {
        return;
    }
    let daemon = start("status-why");
    let repo = daemon.dir.join("repo");
    let wt = daemon.dir.join("wt");
    for tree in [&repo, &wt] {
        std::fs::create_dir_all(tree.join(".git")).unwrap();
    }
    daemon.bash_session("a", Some(&repo));
    let id = listed(&daemon, "a")["id"].as_u64().unwrap().to_string();
    let as_a = |args: &[&str]| {
        let out = output(daemon.cli(args).current_dir(&repo).env("SUBLINE_TERMINAL_ID", &id));
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let why = daemon.run(&["status", "--of", "a", "--why", "--since", "0"]).unwrap();
    assert!(why.contains("guessed: no program in front") && why.contains("after 0: yes"), "{why}");
    assert!(why.contains("wait sees"), "wait guesses by its own rules: {why}");

    as_a(&["status", "busy", "moving", "--dir", "../wt", "--transcript", "t.jsonl", "--resume", "agent --resume 7"]);
    let own: serde_json::Value = serde_json::from_str(&as_a(&["self"])).unwrap();
    let wt = wt.canonicalize().unwrap();
    assert_eq!(own["dir"], wt.to_string_lossy().as_ref(), "the folder it said, made absolute");
    assert_eq!(own["cwd"], repo.canonicalize().unwrap().to_string_lossy().as_ref(), "and the session's");
    assert_eq!((own["tree"].as_str(), own["status"]["note"].as_str()), (wt.to_str(), Some("moving")));
    assert_eq!(own["agents"][0]["transcript"], repo.canonicalize().unwrap().join("t.jsonl").to_string_lossy().as_ref());
    assert_eq!((own["agents"][0]["resume"].as_str(), own["agents"][0]["cwd"].as_str()), (Some("agent --resume 7"), wt.to_str()));
    assert_eq!(own["hook_ms"], serde_json::Value::Null, "no hook told it");
    let since = own["status"]["since_ms"].as_u64().unwrap();
    let why = daemon.run(&["status", "--of", "a", "--why", "--since", &(since + 1).to_string()]).unwrap();
    assert!(why.starts_with("a\tbusy\tmoving") && why.contains("told by the status command") && why.contains("process group"), "{why}");
    assert!(why.contains(&format!("after {}: no", since + 1)) && !why.contains("wait sees"), "{why}");
    assert!(daemon.run(&["status", "--of", "a", "--since", "1"]).is_err(), "--since is of --why");

    let mut hook = daemon.cli(&["hook", "claude"]);
    hook.env_remove("CLAUDE_CODE_ENTRYPOINT").env("SUBLINE_TERMINAL_ID", &id).stdin(std::process::Stdio::piped());
    let mut child = hook.stdout(std::process::Stdio::null()).spawn().unwrap();
    let event = format!("{{\"hook_event_name\":\"Stop\",\"cwd\":{:?},\"session_id\":\"s1\",\"transcript_path\":\"/t/s1.jsonl\"}}", wt.to_string_lossy());
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), event.as_bytes()).unwrap();
    assert!(child.wait().unwrap().success());
    let own: serde_json::Value = serde_json::from_str(&as_a(&["self"])).unwrap();
    assert!(own["hook_ms"].is_u64());
    assert_eq!((own["agents"][0]["resume"].as_str(), own["agents"][1]["resume"].as_str()), (Some("claude --resume s1"), Some("agent --resume 7")));
    assert!(daemon.run(&["status", "--of", "a", "--why"]).unwrap().contains("told by a hook"));

    let config = daemon.dir.join("claude");
    std::fs::create_dir_all(&config).unwrap();
    let check = || output(daemon.cli(&["hook", "claude", "--check"]).env("CLAUDE_CONFIG_DIR", &config));
    let none = check();
    assert_eq!(none.status.code(), Some(1), "no settings: {none:?}");
    let all: Vec<String> =
        ["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "PostToolUseFailure", "Notification", "Stop", "StopFailure", "SessionEnd"]
            .iter()
            .map(|e| format!("{e:?}: [{{ \"hooks\": [{{ \"type\": \"command\", \"command\": \"subline-terminal hook claude\" }}] }}]"))
            .collect();
    std::fs::write(config.join("settings.json"), format!("{{ \"hooks\": {{ {} }} }}", all[1..].join(", "))).unwrap();
    let some = check();
    assert_eq!(some.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&some.stdout).contains("not set for SessionStart"), "{some:?}");
    std::fs::write(config.join("settings.json"), format!("{{ \"hooks\": {{ {} }} }}", all.join(", "))).unwrap();
    assert_eq!(check().status.code(), Some(0));
}

#[test]
fn wait_ends_when_a_session_comes_to_a_state_asked_for_or_the_time_runs_out() {
    if !has_bash() {
        return;
    }
    let daemon = start("wait");
    daemon.bash_session("s", None);
    let id = listed(&daemon, "s")["id"].as_u64().unwrap().to_string();
    let says = |state: &str| assert!(output(daemon.cli(&["status", state]).env("SUBLINE_TERMINAL_ID", &id)).status.success());
    let ended = |args: &[&str]| {
        let out = output(&mut daemon.cli(args));
        (String::from_utf8_lossy(&out.stdout).into_owned(), out.status.code())
    };
    assert_eq!(ended(&["wait", "s", "--for", "idle,ended"]), ("s\tidle\t\n".into(), Some(0)), "the shell at its prompt");
    assert_eq!(ended(&["wait", "s", "--for", "waiting", "--timeout", "1"]), (String::new(), Some(124)));
    says("done");
    assert_eq!(ended(&["wait", "s", "--for", "done", "--next", "--timeout", "1"]), (String::new(), Some(124)), "not the done it was at already");
    let mut waiting = daemon.cli(&["wait", "s", "--for", "done", "--next", "--timeout", "30"]).stdout(std::process::Stdio::piped()).spawn().unwrap();
    // When the waiter began cannot be seen: the session is told done again until the waiter
    // has seen one told since.
    wait("the waiter to end", || {
        says("done");
        waiting.try_wait().unwrap()
    });
    let out = waiting.wait_with_output().unwrap();
    assert_eq!((String::from_utf8_lossy(&out.stdout).as_ref(), out.status.code()), ("s\tdone\t\n", Some(0)), "the done told after the wait began");
    assert!(daemon.run(&["wait", "nothing", "--for", "done"]).unwrap_err().contains("no session nothing"));
    assert!(daemon.run(&["wait", "s", "nothing", "--for", "done"]).unwrap_err().contains("no session nothing"), "one of those named");
    daemon.run(&["kill", "s"]).unwrap();
    assert_eq!(ended(&["wait", "s", "--for", "ended"]).1, Some(1), "a session that is gone was never seen");
}

/// A program started with `run` is the session's own process, with no shell behind it. It is
/// the program in front all the same, under its command's name (the stub is a script, whose
/// process has its interpreter's): an agent's name is one at work for `peers`, and what it
/// does is guessed from what it writes.
#[test]
fn a_session_started_with_a_program_is_listed_with_it_and_guessed_by_what_it_writes() {
    use std::os::unix::fs::PermissionsExt;

    let daemon = start("run-program");
    let repo = daemon.dir.join("repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    let bin = daemon.dir.join("bin");
    std::fs::create_dir(&bin).unwrap();
    // Quiet until it is given a line, then writing without rest.
    std::fs::write(bin.join("codex"), "#!/bin/sh\nread -r work\nwhile :; do echo working; sleep 0.2; done\n").unwrap();
    std::fs::set_permissions(bin.join("codex"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let in_repo = |args: &[&str]| {
        let out = output(daemon.cli(args).current_dir(&repo).env("PATH", &path));
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    in_repo(&["new", "-d", "lead"]);
    assert_eq!(in_repo(&["run", "-d", "--", "codex"]), "codex\n");
    assert_eq!(in_repo(&["run", "-d", "--name", "napper", "--", "sleep", "60"]), "napper\n");

    let (agent, lead, napper) = (listed(&daemon, "codex"), listed(&daemon, "lead"), listed(&daemon, "napper"));
    assert_eq!((agent["program"].as_str(), agent["at_work"].as_bool()), (Some("codex"), Some(true)), "before it has written anything");
    assert_eq!((napper["program"].as_str(), napper["at_work"].as_bool()), (Some("sleep"), Some(false)), "no agent");
    assert_eq!((lead["program"].as_str(), lead["at_work"].as_bool()), (None, Some(false)), "a shell");
    let peers = output(daemon.cli(&["peers"]).current_dir(&repo).env("SUBLINE_TERMINAL_ID", lead["id"].to_string()));
    let peers = String::from_utf8_lossy(&peers.stdout).into_owned();
    assert!(peers.contains(&format!("codex [id {}] codex, ", agent["id"])), "{peers}");
    assert!(!peers.contains("napper"), "{peers}");

    let guessed = |name: &str, state: &str| {
        wait(&format!("{name} guessed {state}"), || {
            let s = listed(&daemon, name);
            (s["activity"] == state && s["activity_told"] == false).then_some(())
        });
    };
    guessed("codex", "idle");
    guessed("napper", "idle");
    daemon.run(&["send", "codex", "go\n"]).unwrap();
    guessed("codex", "busy");
    assert_eq!(daemon.run(&["status", "--of", "codex", "napper"]).unwrap(), "codex\tbusy\t\nnapper\tidle\t\n");
    assert_eq!(daemon.run(&["wait", "codex", "--for", "busy,idle"]).unwrap(), "codex\tbusy\t\n", "as the list has it");
    assert_eq!(listed(&daemon, "codex")["program"], "codex", "not its process's name, a shell's");
}

/// A program for a session that stands in for an agent: it tells `idle`, and for each line it
/// reads tells `done` with the line as its note, without a `busy` between that a waiter could
/// see. It prints nothing but the terminal's echo of what is typed.
fn worker(daemon: &Daemon, name: &str) {
    let script = r#""$SUBLINE_TERMINAL_BIN" status idle; while read -r work; do "$SUBLINE_TERMINAL_BIN" status done "did $work"; done"#;
    let made = output(&mut daemon.cli(&["run", "-d", "--name", name, "--", "sh", "-c", script]));
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    // The idle it told, not the one guessed of a program that has written nothing yet.
    wait("the worker to tell that it rests", || listed(daemon, name)["activity_told"].as_bool().filter(|told| *told));
}

/// Work given with `send --mark` and waited for with `wait --since` is the work waited for,
/// however long after it finished the wait begins and whatever the session finished before.
#[test]
fn a_wait_from_the_mark_of_a_send_ends_at_what_the_session_came_to_after_it() {
    let daemon = start("since");
    worker(&daemon, "w");
    let given = |work: &str| daemon.run(&["send", "w", work, "--enter", "--mark"]).unwrap().trim().to_owned();
    let noted = || daemon.run(&["status", "--of", "w"]).unwrap();
    let since = |mark: &str, time: &str| {
        let out = output(&mut daemon.cli(&["wait", "w", "--for", "idle,done,error", "--since", mark, "--timeout", time]));
        (String::from_utf8_lossy(&out.stdout).into_owned(), out.status.code())
    };

    let first = given("one");
    poll("the first work done", || if noted() == "w\tdone\tdid one\n" { Ok(()) } else { Err(noted()) });
    // The session finished before this wait began, and no busy was there to see.
    assert_eq!(since(&first, "10"), ("w\tdone\tdid one\n".into(), Some(0)));

    // A mark taken later, as a second send's would be: the done there is of the work before.
    let later = daemon.run(&["send", "w", "", "--mark"]).unwrap().trim().to_owned();
    assert_eq!(since(&later, "1"), (String::new(), Some(124)), "nothing was done since");
    let second = given("two");
    assert!(second.parse::<u64>().unwrap() >= later.parse::<u64>().unwrap(), "a mark is a time: {later} then {second}");
    assert_eq!(since(&second, "10"), ("w\tdone\tdid two\n".into(), Some(0)), "the done of the second work, not of the first");
    assert_eq!(since(&first, "10").0, "w\tdone\tdid two\n", "and asked again from an earlier mark, what it is at now");

    // An ended session does nothing more: it counts whenever it ended.
    daemon.run(&["send", "w", "\u{4}"]).unwrap();
    daemon.run(&["wait", "w", "--for", "ended", "--timeout", "10"]).unwrap();
    let mark = (second.parse::<u64>().unwrap() + 600_000).to_string();
    assert_eq!(since(&mark, "1").1, Some(124), "ended was not asked for");
    let out = daemon.run(&["wait", "w", "--for", "done,ended", "--since", &mark, "--timeout", "10"]).unwrap();
    assert_eq!(out, "w\tended\t0\n", "with its exit code");
}

/// `wait` with several names ends at the first that comes to a state, and `status --of` prints
/// the same lines without waiting.
#[test]
fn a_wait_for_several_sessions_prints_the_first_to_come_to_a_state() {
    let daemon = start("several");
    for name in ["a", "b", "c d"] {
        worker(&daemon, name);
    }
    assert_eq!(daemon.run(&["status", "--of", "a", "c d"]).unwrap(), "a\tidle\t\nc d\tidle\t\n", "a line each, in the order named");
    assert!(daemon.run(&["status", "--of", "a", "nothing"]).unwrap_err().contains("no session nothing"));
    assert!(daemon.run(&["status", "--of"]).unwrap_err().contains("status --of NAME..."));

    let all = ["wait", "a", "b", "c d", "--for", "done,ended", "--timeout", "10"];
    assert_eq!(output(&mut daemon.cli(&[&all[..6], &["--timeout", "1"]].concat())).status.code(), Some(124), "none is done");
    let mark = daemon.run(&["send", "b", "second", "--enter", "--mark"]).unwrap();
    assert_eq!(daemon.run(&all).unwrap(), "b\tdone\tdid second\n", "the one that finished, not the one named first");
    daemon.run(&["send", "c d", "third", "--enter"]).unwrap();
    let rest = ["wait", "a", "c d", "--for", "done,ended", "--since", mark.trim(), "--timeout", "10"];
    assert_eq!(daemon.run(&rest).unwrap(), "c d\tdone\tdid third\n", "a name with a space is one field");
    assert_eq!(daemon.run(&all).unwrap(), "b\tdone\tdid second\nc d\tdone\tdid third\n", "both are done: a line each, in the order named");
    // One that closes the pipe, having read the first line or none, makes it no failure.
    let mut closed = daemon.cli(&all).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    drop(closed.stdout.take());
    let out = closed.wait_with_output().unwrap();
    assert_eq!((String::from_utf8_lossy(&out.stderr).as_ref(), out.status.code()), ("", Some(0)));
    daemon.run(&["kill", "a"]).unwrap();
    assert!(daemon.run(&["wait", "a", "b", "--for", "ended"]).unwrap_err().contains("no session a"), "one that is gone was never seen");
}

/// `wait --all` ends when every session is at rest, at once when one ends, and prints them all
/// when the time runs out too.
#[test]
fn a_wait_for_all_ends_when_every_session_is_at_rest() {
    let daemon = start("all");
    for name in ["a", "b"] {
        worker(&daemon, name);
    }
    let ended = |args: &[&str]| {
        let out = output(&mut daemon.cli(&[&["wait", "a", "b", "--all"], args].concat()));
        (String::from_utf8_lossy(&out.stdout).into_owned(), out.status.code())
    };
    assert_eq!(ended(&["--timeout", "10"]), ("a\tidle\t\nb\tidle\t\n".into(), Some(0)));
    let mark = daemon.run(&["send", "b", "one", "--enter", "--mark"]).unwrap();
    daemon.run(&["wait", "b", "--for", "done", "--timeout", "10"]).unwrap();
    let since = |time| ended(&["--since", mark.trim(), "--timeout", time]);
    assert_eq!(since("1"), ("a\tidle\t\nb\tdone\tdid one\n".into(), Some(124)), "a did nothing since: what is there when the time runs out");
    daemon.run(&["send", "a", "two", "--enter"]).unwrap();
    assert_eq!(since("10"), ("a\tdone\tdid two\nb\tdone\tdid one\n".into(), Some(0)));
    daemon.run(&["send", "a", "\u{4}"]).unwrap();
    daemon.run(&["wait", "a", "--for", "ended", "--timeout", "10"]).unwrap();
    assert_eq!(ended(&["--next", "--timeout", "10"]), ("a\tended\t0\nb\tdone\tdid one\n".into(), Some(0)), "b is not waited for");
}

#[test]
fn the_settings_say_whether_send_answers_a_session_that_waits() {
    let daemon = start("answers");
    for name in ["lead", "member"] {
        daemon.run(&["new", "-d", name]).unwrap();
    }
    let id = |name| listed(&daemon, name)["id"].as_u64().unwrap().to_string();
    let (lead, member) = (id("lead"), id("member"));
    let told = |state: &str| {
        let out = output(daemon.cli(&["status", state, "may I?"]).env("SUBLINE_TERMINAL_ID", &member));
        assert!(out.status.success(), "{out:?}");
    };
    let send = |from: &str| output(daemon.cli(&["send", "member", " "]).env("SUBLINE_TERMINAL_ID", from));

    told("waiting");
    assert_eq!(daemon.run(&["config", "get", "agents.answers"]).unwrap(), "agent\n");
    assert!(send(&lead).status.success(), "an agent answers unless the settings say otherwise");

    let folder = daemon.dir.join("subline-terminal");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("config.toml"), "[agents]\nanswers = \"user\"\n").unwrap();
    assert_eq!(daemon.run(&["config", "get", "agents.answers"]).unwrap(), "user\n");
    let refused = send(&lead);
    assert_eq!(refused.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("member waits for an answer"), "{refused:?}");
    assert!(send(&member).status.success(), "its own program");
    daemon.run(&["send", "member", " "]).expect("the user, from no session");
    told("busy");
    assert!(send(&lead).status.success(), "it waits no more");

    assert!(daemon.run(&["config", "get", "agents.nothing"]).unwrap_err().contains("no such setting"));
}
