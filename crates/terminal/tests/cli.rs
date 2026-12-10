//! The command line without a window: sessions made, listed and ended from a shell.

#[cfg(unix)]
use std::process::Child;
use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

#[cfg(unix)]
use subline_terminal_proto::{Act, Request};
#[cfg(unix)]
use subline_terminal_testkit::{bash, has_bash, poll, reinstall};
use subline_terminal_testkit::{daemon::Daemon, output, wait};
#[cfg(windows)]
use subline_terminal_testkit::{daemon::shell, remove, scratch};

/// The daemon built beside the terminal under test, built now when only the terminal was.
fn daemon_program() -> PathBuf {
    let program = Path::new(env!("CARGO_BIN_EXE_subline-terminal")).with_file_name(format!("subline-terminald{}", std::env::consts::EXE_SUFFIX));
    if !program.is_file() {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let built = Command::new(cargo).args(["build", "-p", "subline-terminald"]).status().is_ok_and(|s| s.success());
        assert!(built, "building subline-terminald");
    }
    program
}

/// A daemon in a folder of its own, which is its sessions' home: a bash there has the prompt
/// `$ `, whatever the system's bashrc makes it. The tests read rows of the screen, and a prompt
/// with the host's name and the folder in it takes more of a row than they leave for what is
/// typed. Both of the files a bash started by the daemon may read first set it (macOS's reads
/// what a login bash reads).
fn start(name: &str) -> Daemon {
    let daemon = Daemon::start(&format!("cli-{name}"), &daemon_program());
    for rc in [".bashrc", ".bash_profile"] {
        std::fs::write(daemon.dir.join(rc), "PS1='$ '\n").unwrap();
    }
    daemon
}

/// The terminal under test run as a client of a daemon.
trait Cli {
    /// `subline-terminal ARGS` on this daemon.
    fn cli(&self, args: &[&str]) -> Command;

    /// `subline-terminal ARGS` run in the daemon's folder: its output, or its error when it failed.
    fn run(&self, args: &[&str]) -> Result<String, String>;
}

impl Cli for Daemon {
    fn cli(&self, args: &[&str]) -> Command {
        self.command(env!("CARGO_BIN_EXE_subline-terminal"), args)
    }

    fn run(&self, args: &[&str]) -> Result<String, String> {
        let out = output(self.cli(args).current_dir(&self.dir));
        let text = |b: Vec<u8>| String::from_utf8_lossy(&b).into_owned();
        if out.status.success() { Ok(text(out.stdout)) } else { Err(text(out.stderr)) }
    }
}

#[cfg(unix)]
#[test]
fn exec_runs_a_line_in_a_session_and_ends_as_it_did() {
    if !has_bash() {
        return;
    }
    let daemon = start("exec");
    let made = output(daemon.cli(&["new", "-d", "s"]).env("SHELL", bash()).env("HOME", &daemon.dir));
    assert!(made.status.success());
    let exec = |line: &str| {
        let out = output(&mut daemon.cli(&["exec", "s", "--", line]));
        assert!(out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
        (String::from_utf8_lossy(&out.stdout).into_owned(), out.status.code())
    };
    assert_eq!(exec("echo one; echo two"), ("one\ntwo\n".into(), Some(0)));
    assert_eq!(exec("echo out; false"), ("out\n".into(), Some(1)), "its status, not the last echo's");
    assert_eq!(exec("true"), (String::new(), Some(0)), "no output of its own, not the one before");
    let history = daemon.run(&["history", "s"]).unwrap();
    let lines: Vec<&str> = history.lines().map(|l| l.rsplit('\t').next().unwrap()).collect();
    assert_eq!(lines, ["echo one; echo two", "echo out; false", "true"]);
    assert!(history.lines().nth(1).unwrap().starts_with("1\t"), "{history}");
    let last = daemon.run(&["capture", "s", "-n", "3"]).unwrap();
    assert_eq!(last.lines().count(), 3, "{last}");
    assert!(last.contains("true"), "{last}");
    assert!(daemon.run(&["capture", "s"]).unwrap().contains("one\ntwo"));
    assert!(daemon.run(&["capture", "nothing"]).unwrap_err().contains("no session nothing"));

    // A history full enough that old prompts go as new ones come, and the same line twice.
    let typed = || daemon.run(&["history", "s"]).unwrap().lines().count();
    let before = typed();
    let (out, status) = exec("seq 1 10020");
    assert_eq!((out.lines().last(), status), (Some("10020"), Some(0)));
    assert!(typed() <= before, "the first prompts went with the rows");
    assert_eq!(exec("echo same"), ("same\n".into(), Some(0)));
    assert_eq!(exec("echo same"), ("same\n".into(), Some(0)));
    assert_eq!(exec("printf '\\341\\204\\200\\341\\205\\241\\n'"), ("\u{1100}\u{1161}\n".into(), Some(0)), "a decomposed syllable whole");
    assert!(daemon.run(&["capture", "s", "-n", "2"]).unwrap().contains("\u{1100}\u{1161}"));

    // A line that runs nothing has no status to end with: not a success.
    let nothing = daemon.run(&["exec", "s", "--", "# a comment"]).unwrap_err();
    assert!(nothing.contains("did not tell how the line ended"), "{nothing}");

    // A prompt of many lines that starts with a line break, as starship's.
    assert_eq!(exec("PS1='\\nrepo on main\\n> '"), (String::new(), Some(0)));
    assert_eq!(exec("echo many; false"), ("many\n".into(), Some(1)));
    assert!(daemon.run(&["history", "s"]).unwrap().lines().last().unwrap().ends_with("\techo many; false"));

    // Not typed into a full-screen program, nor into a session whose shell ended.
    daemon.run(&["send", "s", "printf '\\033[?1049h'; sleep 30\n"]).unwrap();
    let full = wait_err(&daemon, &["exec", "s", "--", "true"], "full-screen");
    assert!(full.contains("full-screen program"), "{full}");
    daemon.run(&["send", "s", "\u{3}exit 3\n"]).unwrap();
    let ended = wait_err(&daemon, &["exec", "s", "--", "true"], "has ended");
    assert!(ended.contains("s has ended"), "{ended}");
}

#[cfg(unix)]
#[test]
fn capture_prints_a_line_a_narrow_session_wrapped_as_one_and_its_rows_when_asked() {
    let daemon = start("capture-lines");
    // A client that attaches gives the session its size: 20 columns.
    let mut narrow = daemon.client();
    let size = subline_terminal_proto::Size { cols: 20, rows: 24, cell_width: 10, cell_height: 20 };
    narrow.send(Request::New { name: Some("s".into()), size, cwd: None, command: Vec::new() });
    narrow.until_text("$");
    daemon.run(&["send", "s", "printf 'result: api: 2 files, 0 folders\\n01234567890123456789\\nnext\\n'\n"]).unwrap();
    narrow.until("the prompt under what it printed", |n| match n {
        subline_terminal_proto::Notice::Screen(s) => {
            let text = s.text();
            (s.cursor.row > 0 && text[s.cursor.row as usize - 1] == "next" && !text[s.cursor.row as usize].is_empty()).then_some(())
        }
        _ => None,
    });
    let lines = |args: &[&str]| daemon.run(args).unwrap().lines().map(str::to_owned).collect::<Vec<_>>();
    // Under what it printed is the shell's prompt, a row and a line.
    let all = lines(&["capture", "s"]);
    assert_eq!(all[all.len() - 4..all.len() - 1], ["result: api: 2 files, 0 folders", "01234567890123456789", "next"], "{all:?}");
    let rows = lines(&["capture", "s", "--rows"]);
    assert_eq!(rows[rows.len() - 5..rows.len() - 1], ["result: api: 2 files", ", 0 folders", "01234567890123456789", "next"], "{rows:?}");
    assert_eq!(lines(&["capture", "s", "-n", "3"])[..2], ["01234567890123456789", "next"], "the row filled to its end is a line");
    assert_eq!(lines(&["capture", "s", "-n", "4"])[0], "result: api: 2 files, 0 folders", "-n counts lines: four of them are five rows");
    assert_eq!(lines(&["capture", "s", "--rows", "-n", "4"])[0], ", 0 folders", "with --rows it counts rows");
    assert_eq!(lines(&["capture", "s", "-n", "1000"]), all, "no more than there are");
    assert!(daemon.run(&["capture", "s", "--lines", "3"]).unwrap_err().contains("capture NAME [-n LINES] [--rows]"));
    assert!(daemon.run(&["capture", "s", "-n", "x"]).unwrap_err().contains("not a number of lines: x"));
}

#[cfg(unix)]
#[test]
fn send_waits_for_what_a_program_writes_to_settle() {
    if !has_bash() {
        return;
    }
    let daemon = start("send-wait");
    let made = output(daemon.cli(&["new", "-d", "s"]).env("SHELL", bash()).env("HOME", &daemon.dir));
    assert!(made.status.success());
    daemon.run(&["send", "s", "sh -c 'echo a; sleep 0.3; echo done-$((1+1))'\n", "--wait", "1s"]).unwrap();
    assert!(daemon.run(&["capture", "s"]).unwrap().contains("\ndone-2"), "all of it, the pause in it waited out");
    // Output that does not stop: the time runs out. It is one job that ends itself when it is
    // interrupted: a loop typed at the interactive bash now and then runs on after one
    // interrupt, as bash ends a loop only when the command it waited for died of the interrupt,
    // and a sleep just started may not.
    let started = std::time::Instant::now();
    let endless = "sh -c 'trap exit INT; while :; do echo x; sleep 0.1; done'\n";
    let out = output(&mut daemon.cli(&["send", "s", endless, "--wait", "--timeout", "1"]));
    assert_eq!(out.status.code(), Some(2));
    assert!(started.elapsed() < Duration::from_secs(5));
    daemon.run(&["send", "s", "\u{3}"]).unwrap();
    // Renamed meanwhile: not a session that ended.
    let waiting = daemon.cli(&["send", "s", "x", "--wait", "5s"]).stderr(std::process::Stdio::piped()).spawn().unwrap();
    poll("what the waiting send typed", || {
        let shown = daemon.run(&["capture", "s", "-n", "1"]).unwrap();
        if shown.trim_end().ends_with("$ x") { Ok(()) } else { Err(shown) }
    });
    let mut direct = daemon.client();
    let mut rename = |from: &str, to: &str| {
        direct.send(Request::named(from, Act::Rename { to: to.into(), numbered: false }));
        // Answered after the rename on the same connection: the daemon has it.
        direct.sessions();
    };
    rename("s", "t");
    let out = waiting.wait_with_output().unwrap();
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("no session s"), "{out:?}");
    rename("t", "s");
    daemon.run(&["send", "s", "\u{3}"]).unwrap();
    // The session ends: no more to wait for, though it asked for long.
    let started = std::time::Instant::now();
    daemon.run(&["send", "s", "exit\n", "--wait", "5s", "--timeout", "10s"]).unwrap();
    assert!(started.elapsed() < Duration::from_secs(3));
    for bad in [&["s", "x", "--bad"][..], &["s", "--wait"], &["s", "x", "--timeout", "1s"]] {
        assert!(daemon.run(&[&["send"][..], bad].concat()).unwrap_err().contains("send NAME TEXT"), "{bad:?}");
    }
}

/// `ls --json`'s session `name`.
fn listed(daemon: &Daemon, name: &str) -> serde_json::Value {
    let list: serde_json::Value = serde_json::from_str(&daemon.run(&["ls", "--json"]).unwrap()).unwrap();
    list.as_array().unwrap().iter().find(|s| s["name"] == name).cloned().unwrap_or_else(|| panic!("no {name} in {list}"))
}

#[cfg(unix)]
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
        let made = output(daemon.cli(&["new", "-d", name]).current_dir(&repo).env("SHELL", bash()).env("HOME", &daemon.dir));
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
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
    daemon.run(&["send", "b", "sh -c 'echo started; sleep 0.2; printf \"\\a\"; sleep 30'\n"]).unwrap();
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

/// The error of `subline-terminal ARGS` once it says `what`, tried for up to 10 s.
#[cfg(unix)]
fn wait_err(daemon: &Daemon, args: &[&str], what: &str) -> String {
    poll(what, || {
        let err = daemon.run(args).err().unwrap_or_default();
        if err.contains(what) { Ok(err) } else { Err(err) }
    })
}

#[cfg(unix)]
#[test]
fn wait_ends_when_a_session_comes_to_a_state_asked_for_or_the_time_runs_out() {
    if !has_bash() {
        return;
    }
    let daemon = start("wait");
    let made = output(daemon.cli(&["new", "-d", "s"]).env("SHELL", bash()).env("HOME", &daemon.dir));
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    let id = listed(&daemon, "s")["id"].as_u64().unwrap().to_string();
    let says = |state: &str| assert!(output(daemon.cli(&["status", state]).env("SUBLINE_TERMINAL_ID", &id)).status.success());
    let ended = |args: &[&str]| {
        let out = output(&mut daemon.cli(args));
        (String::from_utf8_lossy(&out.stdout).into_owned(), out.status.code())
    };
    assert_eq!(ended(&["wait", "s", "--for", "idle,ended"]), ("s\tidle\t\n".into(), Some(0)), "the shell at its prompt");
    assert_eq!(ended(&["wait", "s", "--for", "waiting", "--timeout", "1"]), (String::new(), Some(2)));
    says("done");
    assert_eq!(ended(&["wait", "s", "--for", "done", "--next", "--timeout", "1"]), (String::new(), Some(2)), "not the done it was at already");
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
#[cfg(unix)]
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
#[cfg(unix)]
fn worker(daemon: &Daemon, name: &str) {
    let script = r#""$SUBLINE_TERMINAL_BIN" status idle; while read -r work; do "$SUBLINE_TERMINAL_BIN" status done "did $work"; done"#;
    let made = output(&mut daemon.cli(&["run", "-d", "--name", name, "--", "sh", "-c", script]));
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    // The idle it told, not the one guessed of a program that has written nothing yet.
    wait("the worker to tell that it rests", || listed(daemon, name)["activity_told"].as_bool().filter(|told| *told));
}

/// Work given with `send --mark` and waited for with `wait --since` is the work waited for,
/// however long after it finished the wait begins and whatever the session finished before.
#[cfg(unix)]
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
    assert_eq!(since(&later, "1"), (String::new(), Some(2)), "nothing was done since");
    let second = given("two");
    assert!(second.parse::<u64>().unwrap() >= later.parse::<u64>().unwrap(), "a mark is a time: {later} then {second}");
    assert_eq!(since(&second, "10"), ("w\tdone\tdid two\n".into(), Some(0)), "the done of the second work, not of the first");
    assert_eq!(since(&first, "10").0, "w\tdone\tdid two\n", "and asked again from an earlier mark, what it is at now");

    // An ended session does nothing more: it counts whenever it ended.
    daemon.run(&["send", "w", "\u{4}"]).unwrap();
    daemon.run(&["wait", "w", "--for", "ended", "--timeout", "10"]).unwrap();
    let mark = (second.parse::<u64>().unwrap() + 600_000).to_string();
    assert_eq!(since(&mark, "1").1, Some(2), "ended was not asked for");
    let out = daemon.run(&["wait", "w", "--for", "done,ended", "--since", &mark, "--timeout", "10"]).unwrap();
    assert_eq!(out, "w\tended\t\n");
}

/// `wait` with several names ends at the first that comes to a state, and `status --of` prints
/// the same lines without waiting.
#[cfg(unix)]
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
    assert_eq!(output(&mut daemon.cli(&[&all[..6], &["--timeout", "1"]].concat())).status.code(), Some(2), "none is done");
    let mark = daemon.run(&["send", "b", "second", "--enter", "--mark"]).unwrap();
    assert_eq!(daemon.run(&all).unwrap(), "b\tdone\tdid second\n", "the one that finished, not the one named first");
    daemon.run(&["send", "c d", "third", "--enter"]).unwrap();
    let rest = ["wait", "a", "c d", "--for", "done,ended", "--since", mark.trim(), "--timeout", "10"];
    assert_eq!(daemon.run(&rest).unwrap(), "c d\tdone\tdid third\n", "a name with a space is one field");
    // Both are done: the one named first.
    assert_eq!(daemon.run(&all).unwrap(), "b\tdone\tdid second\n");
    daemon.run(&["kill", "a"]).unwrap();
    assert!(daemon.run(&["wait", "a", "b", "--for", "ended"]).unwrap_err().contains("no session a"), "one that is gone was never seen");
}

/// A line editor in a session, as an agent's is: it reads in raw mode, and takes what comes in
/// one read with more than a key in it as pasted text, whose CR is a newline of the text. With
/// `brackets` it asks for bracketed paste and takes only what is inside the brackets as text.
/// It draws what it has after each read and prints `ran <text>` when Enter comes as a key by
/// itself, with `/` where the text has a newline.
#[cfg(unix)]
fn line_editor(daemon: &Daemon, name: &str, brackets: bool) {
    let script = r#"
stty raw -echo
[ -z "$1" ] || printf '\033[?2004h'
cr=$(printf '\r'); open=$(printf '\033[200~'); close=$(printf '\033[201~')
line=
printf 'ready\r\n'
while chunk=$(dd bs=4096 count=1 2>/dev/null; echo .); do
    chunk=${chunk%.}
    [ -n "$chunk" ] || exit
    if [ "$chunk" = "$cr" ]; then
        printf 'ran %s\r\n' "$line"
        line=
        continue
    fi
    case $chunk in
        "$open"*"$close") chunk=${chunk#"$open"}; chunk=${chunk%"$close"} ;;
    esac
    line=$line$(printf '%s' "$chunk" | tr '\r' '/')
    printf 'has %s\r\n' "$line"
done
"#;
    let made = output(&mut daemon.cli(&["run", "-d", "--name", name, "--", "sh", "-c", script, "editor", if brackets { "brackets" } else { "" }]));
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    poll("the editor to read", || {
        let shown = daemon.run(&["capture", name]).unwrap();
        if shown.contains("ready") { Ok(()) } else { Err(shown) }
    });
}

/// Text and its Enter sent at once are one read to a line editor in raw mode, which takes the
/// Enter as a newline of pasted text. `send --enter` types the Enter apart, after the editor
/// drew the text, and the text as a paste where the editor asked for brackets.
#[cfg(unix)]
#[test]
fn send_types_enter_apart_from_the_text_for_a_line_editor_that_takes_a_burst_as_a_paste() {
    let daemon = start("enter");
    let shows = |name: &str, line: &str| {
        poll(line, || {
            let shown = daemon.run(&["capture", name]).unwrap();
            if shown.lines().any(|l| l == line) { Ok(()) } else { Err(shown) }
        })
    };

    line_editor(&daemon, "raw", false);
    daemon.run(&["send", "raw", "one\r"]).unwrap();
    shows("raw", "has one/");
    assert!(!daemon.run(&["capture", "raw"]).unwrap().contains("ran"), "sent at once, the Enter is in the text");
    daemon.run(&["send", "raw", "\r"]).unwrap();
    shows("raw", "ran one/");
    daemon.run(&["send", "raw", "two words", "--enter"]).unwrap();
    shows("raw", "ran two words");
    // Each time: the Enter goes only once the text was taken.
    for n in 0..5 {
        daemon.run(&["send", "raw", &format!("again {n}"), "--enter"]).unwrap();
        shows("raw", &format!("ran again {n}"));
    }

    line_editor(&daemon, "pastes", true);
    daemon.run(&["send", "pastes", "first\nsecond\u{1b}[201~", "--enter"]).unwrap();
    shows("pastes", "ran first/second[201~");
    assert!(!daemon.run(&["capture", "pastes"]).unwrap().contains("200~"), "the brackets were the editor's to take");

    // A program that writes nothing of what it gets has the Enter all the same, after a while.
    let quiet = r#"stty -echo; echo ready; read -r line; echo "got $line""#;
    assert!(output(&mut daemon.cli(&["run", "-d", "--name", "quiet", "--", "sh", "-c", quiet])).status.success());
    shows("quiet", "ready");
    daemon.run(&["send", "quiet", "silently", "--enter"]).unwrap();
    daemon.run(&["wait", "quiet", "--for", "ended", "--timeout", "10"]).unwrap();
    let shown = daemon.run(&["capture", "quiet"]).unwrap();
    assert_eq!(shown, "ready\ngot silently\n", "nothing was echoed, and the line was taken");
}

#[cfg(unix)]
#[test]
fn a_plain_ssh_takes_the_integration_along_when_the_settings_ask_and_any_other_is_as_it_was() {
    if !has_bash() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;

    let daemon = start("ssh");
    std::fs::create_dir_all(daemon.dir.join("subline-terminal")).unwrap();
    std::fs::write(daemon.dir.join("subline-terminal/config.toml"), "[shell_integration]\nssh = true\n").unwrap();
    // An ssh that says what it was given; one host's settings have a RemoteCommand.
    let bin = daemon.dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let fake = "#!/bin/sh\ncase \"$*\" in *-G*) case \"$*\" in *tmuxhost*) echo 'remotecommand tmux';; esac; exit 0;; esac\nfor a in \"$@\"; do case $a in command\\ -v*) echo '<there>';; *) echo \"<$a>\";; esac; done\n";
    std::fs::write(bin.join("ssh"), fake).unwrap();
    std::fs::set_permissions(bin.join("ssh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    // A login bash's own files put the system's folders first: the one with this ssh goes before them after.
    for rc in [".bashrc", ".bash_profile"] {
        std::fs::write(daemon.dir.join(rc), format!("PS1='$ '\nPATH='{}':$PATH\n", bin.display())).unwrap();
    }
    let made = output(
        daemon.cli(&["new", "-d", "s"]).env("SHELL", bash()).env("HOME", &daemon.dir).env("SUBLINE_TERMINAL_BIN", env!("CARGO_BIN_EXE_subline-terminal")),
    );
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    // The lines the stand-in wrote. bash on macOS now and then writes one of its own between
    // them (`child setpgid … Operation not permitted`, when it and the child it starts both
    // set the child's group).
    let said = |out: &[u8]| String::from_utf8_lossy(out).lines().filter(|l| l.starts_with('<')).collect::<String>();
    let ssh = |line: &str| said(&output(&mut daemon.cli(&["exec", "s", "--", line])).stdout);
    assert_eq!(ssh("ssh host"), "<-t><host><there>", "bash with the integration is asked for there");
    assert_eq!(ssh("ssh -p 2222 -i key me@host"), "<-t><-p><2222><-i><key><me@host><there>", "options with what they take");
    assert_eq!(ssh("ssh host uptime"), "<host><uptime>", "a command is the user's");
    assert_eq!(ssh("ssh -N -L 8080:localhost:80 host"), "<-N><-L><8080:localhost:80><host>", "a forward alone");
    assert_eq!(ssh("ssh -T host"), "<-T><host>");
    assert_eq!(ssh("ssh tmuxhost"), "<tmuxhost>", "a RemoteCommand of the settings is kept");
    assert_eq!(ssh("ssh host < /dev/null"), "<host>", "not at a terminal");
    assert_eq!(ssh("ssh -V"), "<-V>");

    let there = daemon.run(&["shell-integration", "ssh"]).unwrap();
    assert!(there.starts_with("command -v bash") && there.contains("bash --rcfile <(echo ") && there.ends_with("exec \"${SHELL:-sh}\" -l"), "{there}");
    // Without the setting ssh is not wrapped.
    std::fs::remove_file(daemon.dir.join("subline-terminal/config.toml")).unwrap();
    let made = output(daemon.cli(&["new", "-d", "plain"]).env("SHELL", bash()).env("HOME", &daemon.dir));
    assert!(made.status.success());
    assert_eq!(said(&output(&mut daemon.cli(&["exec", "plain", "--", "ssh host"])).stdout), "<host>");
}

#[test]
fn exec_tells_a_shell_without_the_integration_apart() {
    let daemon = start("exec-sh");
    daemon.run(&["new", "-d", "plain"]).unwrap();
    let err = daemon.run(&["exec", "plain", "--", "true"]).unwrap_err();
    assert!(err.contains("shows no prompts"), "{err}");
}

#[test]
fn detached_sessions_are_made_without_a_window() {
    let daemon = start("detached");
    assert_eq!(daemon.run(&["new", "-d", "keep"]), Ok("keep\n".into()));
    assert_eq!(daemon.run(&["new", "--detached", "keep"]), Ok("keep-1\n".into()), "names stay unique");
    #[cfg(unix)]
    let (sleep, pwd) = (["sleep", "30"].as_slice(), "pwd > here\n");
    #[cfg(windows)]
    let (sleep, pwd) = (["ping", "-n", "30", "127.0.0.1"].as_slice(), "cd > here\r");
    assert_eq!(daemon.run(&[["run", "-d", "--"].as_slice(), sleep].concat()), Ok(format!("{}\n", sleep[0])));
    let list = daemon.run(&["ls"]).unwrap();
    let states: Vec<(&str, &str)> = list.lines().filter_map(|l| l.split('\t').next().zip(l.split('\t').nth(1))).collect();
    assert_eq!(states, [("keep", "detached"), ("keep-1", "detached"), (sleep[0], "detached")]);

    daemon.run(&["send", "keep", pwd]).unwrap();
    let here = daemon.dir.join("here");
    let shown = wait("the shell", || std::fs::read_to_string(&here).ok().filter(|s| !s.is_empty()));
    let shown = PathBuf::from(shown.trim());
    assert_eq!(shown.canonicalize().unwrap(), daemon.dir.canonicalize().unwrap(), "in the folder it was made from");

    daemon.run(&["kill", "keep-1"]).unwrap();
    assert!(!daemon.run(&["ls"]).unwrap().contains("keep-1\tdetached"));
}

/// `board` draws a file from the top in its session and draws it again when it changes; a file
/// not there yet is said so, and drawn once written.
#[test]
fn board_draws_a_file_again_when_it_changes() {
    let daemon = start("board");
    let file = daemon.dir.join("progress.md");
    let bin = env!("CARGO_BIN_EXE_subline-terminal");
    daemon.run(&["run", "-d", "--name", "board", "--", bin, "board", file.to_str().unwrap()]).unwrap();
    let screen = || daemon.run(&["capture", "board", "--rows"]).unwrap_or_default();
    wait("the board to say the file is not there", || screen().contains("not written yet").then_some(()));
    std::fs::write(&file, "# Progress\nlovelace: busy\nhopper: done\n").unwrap();
    wait("the file drawn", || screen().contains("hopper: done").then_some(()));
    std::fs::write(&file, "# Progress\nall done\n").unwrap();
    wait("the file drawn again", || {
        let s = screen();
        (s.contains("all done") && !s.contains("hopper")).then_some(())
    });
    daemon.run(&["kill", "board"]).unwrap();
}

/// `kill --tree` ends the sessions of the work tree a path is in, from anywhere in it, and
/// leaves the others; a path in no work tree is refused.
#[test]
fn kill_tree_ends_the_sessions_of_one_work_tree() {
    if !has_bash() {
        return;
    }
    let daemon = start("kill-tree");
    let repo = daemon.dir.join("repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::create_dir_all(repo.join("src")).unwrap();
    for (name, dir) in [("in", repo.clone()), ("deeper", repo.join("src")), ("out", daemon.dir.clone())] {
        let made = output(daemon.cli(&["new", "-d", name]).current_dir(dir).env("SHELL", bash()).env("HOME", &daemon.dir));
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    }
    assert_eq!(listed(&daemon, "deeper")["tree"], repo.canonicalize().unwrap().to_string_lossy().as_ref());
    let ended = daemon.run(&["kill", "--tree", repo.join("src").to_str().unwrap()]).unwrap();
    let mut ended: Vec<&str> = ended.lines().collect();
    ended.sort();
    assert_eq!(ended, ["deeper", "in"]);
    let names: Vec<String> = daemon.run(&["ls"]).unwrap().lines().map(|l| l.split('\t').next().unwrap().trim().to_owned()).collect();
    assert_eq!(names, ["out"], "the session outside the tree is left");
    assert_eq!(daemon.run(&["kill", "--tree", repo.to_str().unwrap()]), Ok(String::new()), "none left there");
    assert!(daemon.run(&["kill", "--tree", daemon.dir.to_str().unwrap()]).unwrap_err().contains("no git work tree"));
}

/// `rename` keeps the session (its number) under the new name, and a name another session has is
/// refused rather than numbered.
#[test]
fn rename_names_a_session_and_refuses_a_name_taken() {
    let daemon = start("rename");
    for name in ["a", "b"] {
        daemon.run(&["new", "-d", name]).unwrap();
    }
    let id = listed(&daemon, "a")["id"].clone();
    assert_eq!(daemon.run(&["rename", "a", "knuth"]), Ok(String::new()));
    assert_eq!(listed(&daemon, "knuth")["id"], id, "the same session");
    assert!(daemon.run(&["rename", "knuth", "b"]).unwrap_err().contains("taken"));
    assert!(daemon.run(&["rename", "nothing", "c"]).unwrap_err().contains("nothing"));
    assert!(daemon.run(&["ls"]).unwrap().lines().any(|l| l.starts_with("knuth\t")), "still knuth");
}

#[test]
fn ls_prints_a_session_under_its_parent_and_the_json_names_the_parent() {
    let daemon = start("ls-tree");
    for name in ["lead", "other", "worker"] {
        daemon.run(&["new", "-d", name]).unwrap();
    }
    let lead = listed(&daemon, "lead")["id"].as_u64().unwrap();
    // Called beside the lead from inside it: no window shows the lead, and it is under it all the same.
    let beside = output(daemon.cli(&["attach", "--beside", "worker"]).env("SUBLINE_TERMINAL_ID", lead.to_string()));
    assert!(beside.status.success(), "{beside:?}");
    let list = daemon.run(&["ls"]).unwrap();
    let names: Vec<&str> = list.lines().filter_map(|l| l.split('\t').next()).collect();
    assert_eq!(names, ["lead", "  worker", "other"], "{list}");
    assert_eq!(listed(&daemon, "worker")["parent"].as_u64(), Some(lead));
    assert_eq!(listed(&daemon, "other")["parent"], serde_json::Value::Null);
}

#[test]
fn a_program_outside_the_sessions_names_the_parent_and_the_session_beside() {
    let daemon = start("outside");
    #[cfg(unix)]
    let (sleep, quick) = (["sleep", "30"].as_slice(), ["true"].as_slice());
    #[cfg(windows)]
    let (sleep, quick) = (["ping", "-n", "30", "127.0.0.1"].as_slice(), ["cmd", "/c", "exit"].as_slice());
    let names = || daemon.run(&["ls"]).unwrap().lines().filter_map(|l| l.split('\t').next().map(str::to_owned)).collect::<Vec<_>>();
    daemon.run(&["new", "-d", "ws"]).unwrap();
    let ws = listed(&daemon, "ws")["id"].as_u64().unwrap();

    assert_eq!(daemon.run(&[["run", "-d", "--parent", "ws", "--name", "ws-test", "--"].as_slice(), sleep].concat()), Ok("ws-test\n".into()));
    assert_eq!(daemon.run(&["new", "-d", "ws-shell", "--parent", "ws"]), Ok("ws-shell\n".into()));
    for name in ["ws-test", "ws-shell"] {
        assert_eq!(listed(&daemon, name)["parent"].as_u64(), Some(ws), "{name}");
    }
    assert!(daemon.run(&["new", "-d", "--parent", "nope", "never"]).unwrap_err().contains("no session nope"));
    assert!(!names().contains(&"never".to_owned()), "nothing is made under no session");
    daemon.run(&[["run", "-d", "--name", "gone", "--"].as_slice(), quick].concat()).unwrap();
    daemon.run(&["wait", "gone", "--for", "ended", "--timeout", "10s"]).unwrap();
    assert!(daemon.run(&["new", "-d", "--parent", "gone"]).unwrap_err().contains("gone has ended"));

    // Beside a session no window shows: it is made, under that session, and said not shown.
    let out = output(daemon.cli(&[["run", "--beside", "--of", "ws", "--name", "ws-dev", "--"].as_slice(), sleep].concat()).current_dir(&daemon.dir));
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "ws-dev\n");
    assert!(String::from_utf8_lossy(&out.stderr).contains("ws-dev is not shown beside ws"), "{out:?}");
    assert_eq!(listed(&daemon, "ws-dev")["parent"].as_u64(), Some(ws));
    // In a session, --of wins over the session it runs in.
    daemon.run(&["new", "-d", "other"]).unwrap();
    let shell = listed(&daemon, "ws-shell")["id"].as_u64().unwrap();
    let out = output(daemon.cli(&["attach", "--of", "ws", "--beside", "other"]).env("SUBLINE_TERMINAL_ID", shell.to_string()));
    assert!(out.status.success(), "{out:?}");
    assert_eq!(listed(&daemon, "other")["parent"].as_u64(), Some(ws));
    let out = output(&mut daemon.cli(&[["run", "--beside", "--of", "nope", "--name", "never", "--"].as_slice(), sleep].concat()));
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("no session nope"), "{out:?}");
    assert!(!names().contains(&"never".to_owned()), "nothing is made beside no session");
    assert!(daemon.run(&["attach", "--beside", "--of", "nope", "other"]).unwrap_err().contains("no session nope"));

    // A side and a size are read before anything is made.
    let out =
        output(&mut daemon.cli(&[["run", "--beside", "--of", "ws", "--side", "below", "--size", "12c", "--name", "never", "--"].as_slice(), sleep].concat()));
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("--size 12c is columns"), "{out:?}");
    let out = output(&mut daemon.cli(&[["run", "--beside", "--of", "ws", "--side", "up", "--name", "never", "--"].as_slice(), sleep].concat()));
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("no side up"), "{out:?}");
    assert!(!names().contains(&"never".to_owned()), "nothing is made where it cannot go");
    assert!(daemon.run(&["attach", "--beside", "--of", "ws", "--side", "left", "--size", "0%", "other"]).unwrap_err().contains("no size 0%"));
    let out =
        output(&mut daemon.cli(&[["run", "--beside", "--of", "ws", "--side", "right", "--size", "30%", "--name", "ws-log", "--"].as_slice(), sleep].concat()));
    assert!(out.status.success() && String::from_utf8_lossy(&out.stderr).contains("ws-log is not shown beside ws"), "{out:?}");
}

/// `layout` asks the window that shows the session for its panes and prints them; with no
/// window, or no session to ask about, it fails.
#[test]
fn layout_prints_the_panes_of_the_window_that_shows_the_session() {
    use subline_terminal_proto::{
        Notice, Size,
        layout::{Dir, Mode, PaneNode, WindowLayout},
    };

    let daemon = start("layout");
    daemon.run(&["new", "-d", "ws"]).unwrap();
    let ws = listed(&daemon, "ws")["id"].as_u64().unwrap();
    assert!(daemon.run(&["layout"]).unwrap_err().contains("not run in a subline-terminal session"));
    assert!(daemon.run(&["layout", "--of", "nope"]).unwrap_err().contains("no session nope"));
    assert!(daemon.run(&["layout", "--json", "--of", "ws"]).unwrap_err().contains("no window shows ws"));

    let mut window = daemon.client();
    window.send(Request::Attach { name: "ws".into(), size: Size { cols: 80, rows: 24, cell_width: 0, cell_height: 0 } });
    window.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    let pane = |session: &str, cols, focused| PaneNode::Pane { session: session.into(), cols, rows: 24, focused };
    let root = PaneNode::Split { dir: Dir::Row, children: vec![(700, pane("ws", 80, true)), (300, pane("ws-dev", 33, false))] };
    let layout = WindowLayout { mode: Mode::MasterStack, root };
    let ask = |args: &[&str], in_ws: bool| {
        let mut command = daemon.cli(args);
        if in_ws {
            command.env("SUBLINE_TERMINAL_ID", ws.to_string());
        }
        command.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap()
    };
    let answer = |window: &mut subline_terminal_testkit::daemon::Client| {
        let ticket = window.until("asked", |n| if let Notice::TellLayout { ticket } = n { Some(*ticket) } else { None });
        window.send(Request::Layout { ticket, result: Ok(layout.clone()) });
    };

    let json = ask(&["layout", "--json"], true);
    answer(&mut window);
    let out = json.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let printed: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(printed["mode"], "master-stack");
    assert_eq!(printed["root"]["ratios"], serde_json::json!([0.7, 0.3]));
    assert_eq!(printed["root"]["children"][1], serde_json::json!({ "session": "ws-dev", "cols": 33, "rows": 24, "focused": false }));
    let lines = ask(&["layout", "--of", "ws"], false);
    answer(&mut window);
    let out = lines.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout), "master-stack\nrow\n  70.0% ws 80x24 focused\n  30.0% ws-dev 33x24\n", "{out:?}");
}

/// `subline-terminal ARGS` with no daemon to talk to: its output, or its error when it failed.
fn alone(args: &[&str]) -> Result<String, String> {
    let out = output(Command::new(env!("CARGO_BIN_EXE_subline-terminal")).args(args));
    let text = |b: Vec<u8>| String::from_utf8_lossy(&b).into_owned();
    if out.status.success() { Ok(text(out.stdout)) } else { Err(text(out.stderr)) }
}

#[test]
fn the_skill_is_printed_and_installed_into_a_folder_of_skills() {
    let skill = include_str!("../../../skills/subline-terminal/SKILL.md");
    assert_eq!(alone(&["skill"]).as_deref(), Ok(skill));
    assert!(alone(&["help", "skill"]).unwrap().contains("skill install DIR"));
    assert!(alone(&["skill", "install"]).unwrap_err().starts_with("usage: subline-terminal skill ..."));

    let dir = subline_terminal_testkit::Scratch::new("cli-skill");
    let skills = dir.join("agent").join("skills");
    let file = skills.join("subline-terminal").join("SKILL.md");
    let install = || alone(&["skill", "install", skills.to_str().unwrap()]);
    assert_eq!(install(), Ok(format!("{}\n", file.display())), "the folders are made");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), skill);

    std::fs::write(&file, "---\nname: subline-terminal\ndescription: an earlier one\n---\n").unwrap();
    assert_eq!(install(), Ok(format!("{}\n", file.display())), "its own earlier copy is replaced");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), skill);

    let other = "---\nname: something-else\ndescription: not this skill\n---\n";
    std::fs::write(&file, other).unwrap();
    assert!(install().unwrap_err().contains("is not this skill"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), other, "another skill is left as it is");

    std::fs::remove_file(&file).unwrap();
    assert!(install().is_ok(), "an empty folder of its name is its own");
    std::fs::remove_file(&file).unwrap();
    std::fs::write(file.with_file_name("notes.txt"), "kept").unwrap();
    assert!(install().unwrap_err().contains("holds something that is not this skill"));
    assert!(!file.exists());

    std::fs::remove_dir_all(skills.join("subline-terminal")).unwrap();
    std::fs::write(skills.join("subline-terminal"), "a file").unwrap();
    assert!(install().is_err(), "a file of its name is not written over");
    assert_eq!(std::fs::read_to_string(skills.join("subline-terminal")).unwrap(), "a file");
}

/// The daemon a client starts holds nothing of the client's: a shell reading the client's output
/// through a pipe sees it end with the client.
#[cfg(windows)]
#[test]
fn a_daemon_started_leaves_the_output_of_its_client_to_end() {
    let dir = scratch("subline-terminal-cli-started");
    let built = Path::new(env!("CARGO_BIN_EXE_subline-terminal")).with_file_name("subline-terminald.exe");
    let program = dir.join("subline-terminald.exe");
    std::fs::copy(&built, &program).unwrap();
    let mut client = Command::new(env!("CARGO_BIN_EXE_subline-terminal"))
        .args(["new", "-d", "piped"])
        .env("SUBLINE_TERMINAL_SOCKET", dir.join("sock"))
        .env("XDG_CONFIG_HOME", &dir)
        .env("SUBLINE_TERMINALD", &program)
        .env("SHELL", shell())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = client.stdout.take().unwrap();
    let (sent, read) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = std::io::Read::read_to_string(&mut out, &mut text);
        let _ = sent.send(text);
    });
    let text = read.recv_timeout(Duration::from_secs(20));
    let _ = client.wait();
    let _ = Command::new(env!("CARGO_BIN_EXE_subline-terminal"))
        .args(["kill", "piped"])
        .env("SUBLINE_TERMINAL_SOCKET", dir.join("sock"))
        .env("XDG_CONFIG_HOME", &dir)
        .output();
    let stop = format!(
        "Get-CimInstance Win32_Process | Where-Object ExecutablePath -eq '{}' | ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force }}",
        program.display()
    );
    let _ = Command::new("powershell.exe").args(["-NoProfile", "-Command", &stop]).status();
    remove(&dir);
    assert_eq!(text, Ok("piped\n".into()), "the output ended with the client");
}

/// `subline-terminal ARGS` in a PTY of the test's own, as the program a terminal runs.
#[cfg(unix)]
struct Here {
    child: Child,
    master: std::fs::File,
    out: std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
}

#[cfg(unix)]
impl Here {
    fn start(daemon: &Daemon, args: &[&str], cols: u16, rows: u16) -> Self {
        use std::os::{fd::FromRawFd, unix::process::CommandExt};
        let (mut master, mut slave) = (0, 0);
        let mut ws = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
        // Safety: openpty fills the two fds.
        assert_eq!(unsafe { libc::openpty(&mut master, &mut slave, std::ptr::null_mut(), std::ptr::null_mut(), &raw mut ws) }, 0);
        // Safety: both were just opened here.
        let (master, slave) = unsafe { (std::fs::File::from_raw_fd(master), std::fs::File::from_raw_fd(slave)) };
        let mut command = daemon.cli(args);
        command.current_dir(&daemon.dir).stdin(slave.try_clone().unwrap()).stdout(slave.try_clone().unwrap()).stderr(slave);
        // Safety: setsid and TIOCSCTTY only, between fork and exec: the PTY becomes its
        // terminal, which tells it a new size.
        unsafe {
            command.pre_exec(|| {
                libc::setsid();
                libc::ioctl(0, libc::TIOCSCTTY as _, 0);
                Ok(())
            });
        }
        let child = command.spawn().unwrap();
        let out = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut reader = master.try_clone().unwrap();
        let o = out.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = std::io::Read::read(&mut reader, &mut buf) {
                if n == 0 {
                    break;
                }
                o.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        });
        Self { child, master, out }
    }

    fn type_in(&mut self, text: &str) {
        std::io::Write::write_all(&mut self.master, text.as_bytes()).unwrap();
    }

    fn until(&self, text: &str) {
        self.until_out(&format!("{text:?}"), |out| out.contains(text));
    }

    /// Waits for what the command wrote to pass `f`.
    fn until_out(&self, what: &str, f: impl Fn(&str) -> bool) {
        poll(what, || {
            let out = String::from_utf8_lossy(&self.out.lock().unwrap()).into_owned();
            if f(&out) { Ok(()) } else { Err(format!("{out:?}")) }
        });
    }

    fn resize(&self, cols: u16, rows: u16) {
        use std::os::fd::AsRawFd;
        let ws = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
        // Safety: TIOCSWINSZ reads the struct given.
        unsafe { libc::ioctl(self.master.as_raw_fd(), libc::TIOCSWINSZ, &ws) };
    }

    fn wait(&mut self) -> Option<i32> {
        wait("the command to end", || self.child.try_wait().unwrap()).code()
    }
}

#[cfg(unix)]
#[test]
fn attach_here_draws_a_session_in_the_terminal_it_runs_in_which_outlives_it() {
    let daemon = start("here");
    assert!(daemon.run(&["attach", "--here", "nope"]).is_err(), "not in a terminal");
    let mut here = Here::start(&daemon, &["attach", "--here", "nope"], 80, 24);
    assert_ne!(here.wait(), Some(0), "no such session");

    let mut here = Here::start(&daemon, &["attach", "--here", "--create", "h"], 80, 24);
    here.type_in("echo here-$((6*7))\n");
    here.until("here-42");
    assert!(daemon.run(&["ls"]).unwrap().starts_with("h\tattached (1)"));
    here.type_in("stty size\n");
    here.until("24 80");
    here.resize(50, 10);
    // The session takes the size a moment after the terminal has it: the shell waits for it.
    here.type_in("until [ \"$(stty size)\" = \"$((5+5)) 50\" ]; do sleep 0.05; done; stty size\n");
    here.until("10 50");

    // The terminal closes: the command goes and the session stays.
    // Safety: kill takes a pid and a signal; the pid is the child's, which this test still holds.
    unsafe { libc::kill(here.child.id() as i32, libc::SIGHUP) };
    here.wait();
    poll("the session left", || {
        let ls = daemon.run(&["ls"]).unwrap();
        if ls.starts_with("h\tdetached") { Ok(()) } else { Err(ls) }
    });

    let mut again = Here::start(&daemon, &["attach", "--here", "h"], 80, 24);
    again.until("here-42");
    // The daemon becomes another install of itself: the command attaches again.
    let program = daemon.dir.join("subline-terminald-new");
    reinstall(&daemon.program, &program);
    let restarted = output(daemon.cli(&["daemon", "restart"]).env("SUBLINE_TERMINALD", &program));
    assert!(restarted.status.success());
    again.until_out("attached again", |out| out.matches("\x1b[3J").count() >= 2);
    again.type_in("echo up-$((6*7))\n");
    again.until("up-42");
    again.type_in("exit 3\n");
    assert_eq!(again.wait(), Some(3), "ends as the session did");
    again.until("\x1b[?25h\x1b[0 q\x1b[0m");
}

/// What a program run as `tmux` in Claude Code's process said: its output, or its error.
#[cfg(unix)]
struct Tmux<'a> {
    daemon: &'a Daemon,
    link: PathBuf,
    /// What `subline-terminal claude` gave Claude Code alone.
    env: Vec<(String, String)>,
    /// The session Claude Code runs in.
    lead: u64,
}

#[cfg(unix)]
impl Tmux<'_> {
    fn command(&self, args: &[&str]) -> Command {
        let mut command = self.daemon.command(&self.link, args);
        command.envs(self.env.iter().map(|(k, v)| (k, v))).env("SUBLINE_TERMINAL_ID", self.lead.to_string()).current_dir(&self.daemon.dir);
        command
    }

    /// `tmux -S X ARGS`, as Claude Code calls it.
    fn run(&self, args: &[&str]) -> Result<String, String> {
        let out = output(&mut self.command(&[&["-S", "X"], args].concat()));
        let text = |b: Vec<u8>| String::from_utf8_lossy(&b).into_owned();
        if out.status.success() { Ok(text(out.stdout)) } else { Err(text(out.stderr)) }
    }
}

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

/// What a program in session `lead` sends to session `w` and reads of it with the commands, and
/// what the same commands do typed outside a session.
#[cfg(unix)]
#[test]
fn what_a_program_types_into_and_reads_of_another_session_is_told_as_passing_between_the_two() {
    use subline_terminal_proto::{MessageKind, Notice, Request, Size};
    use subline_terminal_testkit::daemon::Client;

    if !has_bash() {
        return;
    }
    let daemon = start("messages");
    for name in ["lead", "w"] {
        let made = output(daemon.cli(&["new", "-d", name]).env("SHELL", bash()).env("HOME", &daemon.dir));
        assert!(made.status.success());
    }
    let lead = listed(&daemon, "lead")["id"].as_u64().unwrap().to_string();
    let shows = |name: &str| {
        let mut window = daemon.client();
        window.send(Request::Attach { name: name.into(), size: Size { cols: 80, rows: 24, cell_width: 0, cell_height: 0 } });
        window.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
        window
    };
    let (mut at_lead, mut at_w) = (shows("lead"), shows("w"));
    // The messages a window was told of since it was last asked, once the daemon did all the
    // commands before asked of it.
    let told = |window: &mut Client| {
        window.sessions();
        let told: Vec<(String, MessageKind)> =
            window.notices.iter().filter_map(|n| if let Notice::Message { from, kind } = n { Some((from.clone(), *kind)) } else { None }).collect();
        window.notices.clear();
        told
    };
    let typed = [("lead".to_owned(), MessageKind::Typed)];
    let read = [("w".to_owned(), MessageKind::Read)];
    let within = |args: &[&str]| {
        let out = output(daemon.cli(args).env("SUBLINE_TERMINAL_ID", &lead));
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    };

    // `exec` types only at a prompt: the line sent before it, the last of w's history, has
    // ended. Asked outside a session, which is no message.
    let ended = |line: &str| {
        poll("the line sent to end", || {
            let history = daemon.run(&["history", "w"]).unwrap();
            if history.lines().last().is_some_and(|l| l.ends_with(&format!("\t{line}")) && !l.starts_with('…')) { Ok(()) } else { Err(history) }
        })
    };

    within(&["send", "w", "echo sent\n"]);
    assert_eq!((told(&mut at_w), told(&mut at_lead)), (typed.to_vec(), vec![]), "send: typed, lead to w");
    ended("echo sent");
    within(&["exec", "w", "--", "echo run"]);
    assert_eq!((told(&mut at_w), told(&mut at_lead)), (typed.to_vec(), read.to_vec()), "exec: the line typed, its output read, once each");
    within(&["capture", "w", "-n", "2"]);
    assert_eq!((told(&mut at_w), told(&mut at_lead)), (vec![], read.to_vec()), "capture: read once, though it looks twice");
    within(&["history", "w"]);
    assert_eq!((told(&mut at_w), told(&mut at_lead)), (vec![], read.to_vec()), "history");
    within(&["wait", "w", "--for", "idle"]);
    assert_eq!((told(&mut at_w), told(&mut at_lead)), (vec![], read.to_vec()), "wait: the state waited for reached the caller");
    within(&["status", "--of", "w"]);
    assert_eq!((told(&mut at_w), told(&mut at_lead)), (vec![], read.to_vec()), "status --of: the line it printed");
    within(&["send", "w", "echo entered", "--enter"]);
    assert_eq!((told(&mut at_w), told(&mut at_lead)), (typed.to_vec(), vec![]), "send --enter: one message, though it writes twice");
    within(&["send", "w", "echo settled\n", "--wait", "200ms"]);
    assert_eq!((told(&mut at_w), told(&mut at_lead)), (typed.to_vec(), read.to_vec()), "send --wait: typed, and its settling read");

    // The time ran out, or the command failed: nothing was handed over.
    let out = output(daemon.cli(&["wait", "w", "--for", "error", "--timeout", "1"]).env("SUBLINE_TERMINAL_ID", &lead));
    assert_eq!(out.status.code(), Some(2));
    assert!(!output(daemon.cli(&["capture", "nothing"]).env("SUBLINE_TERMINAL_ID", &lead)).status.success());
    assert_eq!((told(&mut at_w), told(&mut at_lead)), (vec![], vec![]));

    // Typed outside a session: no sender, so no message.
    daemon.run(&["send", "w", "echo outside\n"]).unwrap();
    ended("echo outside");
    daemon.run(&["exec", "w", "--", "echo outside"]).unwrap();
    daemon.run(&["capture", "w", "-n", "2"]).unwrap();
    daemon.run(&["wait", "w", "--for", "idle"]).unwrap();
    assert_eq!((told(&mut at_w), told(&mut at_lead)), (vec![], vec![]));

    // Run as tmux by a program in the session: send-keys is typed from it.
    let link = daemon.dir.join("tmux");
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_subline-terminal"), &link).unwrap();
    let tmux = Tmux { daemon: &daemon, link, env: vec![("TMUX_PANE".into(), format!("%{lead}"))], lead: lead.parse().unwrap() };
    let pane = format!("%{}", listed(&daemon, "w")["id"].as_u64().unwrap());
    tmux.run(&["send-keys", "-t", &pane, "echo keys", "Enter"]).unwrap();
    assert_eq!((told(&mut at_w), told(&mut at_lead)), (typed.to_vec(), vec![]), "send-keys");
}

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

/// A daemon from before the first published protocol has no message a client could ask it to
/// hot restart with: the commands say so and how to end it, and send it nothing but a hello.
#[test]
fn a_daemon_from_before_the_first_published_protocol_is_named_with_how_to_end_it() {
    use subline_terminal_proto::{self as proto, Request, compat::BASELINE};
    use subline_terminal_testkit::stub_daemon;

    let dir = subline_terminal_testkit::Scratch::new("cli-unpublished");
    let socket = dir.join("sock");
    let listener = proto::Listener::bind(&socket).unwrap();
    let (asked, was_asked) = std::sync::mpsc::channel();
    std::thread::spawn(move || stub_daemon::serve(listener, stub_daemon::UNPUBLISHED, |request| asked.send(request).unwrap()));
    let run = |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_subline-terminal"));
        command.args(args).env("SUBLINE_TERMINAL_SOCKET", &socket).env("SUBLINE_TERMINALD", daemon_program());
        output(&mut command)
    };
    let before = stub_daemon::UNPUBLISHED;
    for args in [&["ls"][..], &["ls", "--json"], &["new", "-d", "s"], &["kill", "s"], &["daemon", "restart"]] {
        let out = run(args);
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {said}");
        assert!(out.stdout.is_empty(), "{args:?}");
        assert!(
            said.contains(&format!("(pid {}) speaks protocol {before}, from before the first published one ({BASELINE})", std::process::id())),
            "{args:?}: {said}"
        );
        assert!(
            said.contains("its sessions end with it: `subline-terminal daemon restart --end-sessions` ends it and starts this version's"),
            "{args:?}: {said}"
        );
        assert!(!said.contains("run this again"), "it reads the same when an install ran the command: {said}");
    }
    let checked = run(&["daemon", "status"]);
    assert_eq!(checked.status.code(), Some(12), "{}", String::from_utf8_lossy(&checked.stderr));
    assert_eq!(String::from_utf8_lossy(&checked.stdout), format!("incompatible protocol={before} pid={}\n", std::process::id()));
    let asked: Vec<Request> = was_asked.try_iter().collect();
    assert!(!asked.is_empty() && asked.iter().all(|r| matches!(r, Request::Hello { .. })), "{asked:?}");
}

/// `daemon status` tells what `daemon restart` would meet and leaves it as it is: the daemon is
/// not started, not hot restarted, and its sessions stay.
#[test]
fn daemon_status_tells_what_runs_and_changes_nothing() {
    let checked = |command: &mut Command| {
        let out = output(command);
        (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
    };

    let nowhere = subline_terminal_testkit::Scratch::new("cli-check-none");
    let mut none = Command::new(env!("CARGO_BIN_EXE_subline-terminal"));
    none.args(["daemon", "status"]).env("SUBLINE_TERMINAL_SOCKET", nowhere.join("sock")).env("SUBLINE_TERMINALD", daemon_program());
    assert_eq!(checked(&mut none), (Some(10), "none\n".into(), String::new()));
    assert!(!nowhere.join("sock").exists(), "no daemon was started to ask");

    let daemon = start("check");
    assert_eq!(daemon.run(&["new", "-d", "kept"]).unwrap(), "kept\n");
    let (code, said, err) = checked(&mut daemon.cli(&["daemon", "status"]));
    assert_eq!((code, err.as_str()), (Some(0), ""), "{said}");
    let same =
        format!("same protocol={} pid={} build=", subline_terminal_proto::VERSION, if cfg!(unix) { daemon.child.id().to_string() } else { "unknown".into() });
    assert!(if cfg!(unix) { said.starts_with(&same) } else { said.starts_with("same protocol=") } && said.trim_end().len() > same.len(), "{said}");

    // Another install of the daemon on disk: `daemon restart` would hot restart, `daemon status` does not.
    #[cfg(unix)]
    {
        let program = daemon.dir.join("subline-terminald-new");
        reinstall(&daemon.program, &program);
        let restartable = (Some(11), format!("restartable protocol={} pid={}\n", subline_terminal_proto::VERSION, daemon.child.id()), String::new());
        for _ in 0..2 {
            assert_eq!(checked(daemon.cli(&["daemon", "status"]).env("SUBLINE_TERMINALD", &program)), restartable);
        }
        assert!(daemon.run(&["ls"]).unwrap().starts_with("kept\t"));
        assert!(output(daemon.cli(&["daemon", "restart"]).env("SUBLINE_TERMINALD", &program)).status.success());
        let (code, said, _) = checked(daemon.cli(&["daemon", "status"]).env("SUBLINE_TERMINALD", &program));
        assert_eq!(code, Some(0), "hot restarted: {said}");
        assert!(output(daemon.cli(&["ls"]).env("SUBLINE_TERMINALD", &program)).stdout.starts_with(b"kept\t"), "the session went on");
    }
}

/// `daemon restart --end-sessions` ends a daemon that cannot hand its sessions over, the process
/// that answered on the socket, and starts this version's; `daemon restart` alone leaves it
/// running.
#[cfg(unix)]
#[test]
fn daemon_restart_end_sessions_ends_a_daemon_from_before_the_first_published_protocol_and_starts_this_one() {
    use std::os::unix::process::ExitStatusExt;
    use subline_terminal_testkit::stub_daemon;

    let dir = subline_terminal_testkit::Scratch::new("cli-end-sessions");
    let socket = dir.join("sock");
    let mut old = Command::new(stub_daemon::program(Path::new(env!("CARGO_BIN_EXE_subline-terminal")))).arg(&socket).spawn().unwrap();
    wait("the old daemon's socket", || socket.exists().then_some(()));
    let run = |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_subline-terminal"));
        command.args(args).env("SUBLINE_TERMINAL_SOCKET", &socket).env("SUBLINE_TERMINALD", daemon_program()).env("XDG_CONFIG_HOME", &*dir).env("HOME", &*dir);
        let out = output(&mut command);
        (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
    };

    assert_eq!(run(&["daemon", "status"]), (Some(12), format!("incompatible protocol={} pid={}\n", stub_daemon::UNPUBLISHED, old.id()), String::new()));
    let (code, _, said) = run(&["daemon", "restart"]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("daemon restart --end-sessions"), "{said}");
    assert_eq!(old.try_wait().unwrap(), None, "it runs on until it is asked to be ended");

    let (code, said, err) = run(&["daemon", "restart", "--end-sessions"]);
    // This version's daemon, which the command started, is the test's to end.
    let started = subline_terminal_proto::Stream::connect(&socket).ok().and_then(|s| subline_terminal_proto::client::peer_pid(&s));
    let ended = old.wait().unwrap();
    let now = run(&["daemon", "status"]);
    let again = run(&["daemon", "restart", "--end-sessions"]);
    if let Some(pid) = started.filter(|pid| *pid != old.id()) {
        // Safety: signals the daemon on this test's socket.
        unsafe { libc::kill(pid as i32, libc::SIGKILL) };
    }
    assert_eq!((code, err.as_str()), (Some(0), ""), "{said}");
    assert_eq!(said, format!("ended the subline-terminald running (pid {}) and its sessions\n", old.id()));
    assert_eq!(ended.signal(), Some(libc::SIGTERM), "the old daemon was ended");
    assert_eq!(now.0, Some(0), "this version's daemon runs: {now:?}");
    assert_eq!(again, (Some(0), String::new(), String::new()), "a daemon of this version is not ended");
}
