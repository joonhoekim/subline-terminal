//! What the sessions say they do and how others read it: `status`, `self`, `peers`, `ls --json`
//! and `ls --watch`.

use std::{
    io::{BufRead, BufReader},
    path::PathBuf,
    process::Stdio,
};

use serde_json::Value;
use subline_terminal_testkit::{daemon::Daemon, has_bash, poll, wait};

use crate::helpers::{Cli, id, listed, names, program, repository, said, start};

/// Sessions `a` and `b` in the git work tree `repo`.
struct Tree {
    daemon: Daemon,
    repo: PathBuf,
    a: u64,
    b: u64,
}

impl Tree {
    fn start(name: &str) -> Self {
        let daemon = start(name);
        let repo = repository(&daemon, "repo");
        for name in ["a", "b"] {
            said(daemon.cli(&["new", "-d", name]).current_dir(&repo)).unwrap();
        }
        Self { repo, a: id(&daemon, "a"), b: id(&daemon, "b"), daemon }
    }

    /// `subline-terminal ARGS` in the tree's folder `src`, by a program in the session numbered
    /// `id`.
    fn run_in(&self, id: u64, args: &[&str]) -> Result<String, String> {
        said(self.daemon.cli(args).current_dir(self.repo.join("src")).env("SUBLINE_TERMINAL_ID", id.to_string()))
    }
}

#[test]
fn a_session_is_listed_with_its_work_tree_and_no_status_until_one_is_told() {
    let t = Tree::start("status-none");
    let a = listed(&t.daemon, "a");
    assert_ne!(t.a, t.b);
    assert_eq!(a["tree"], t.repo.canonicalize().unwrap().to_string_lossy().as_ref());
    assert_eq!((a["at_work"].clone(), a["status"].clone()), (false.into(), Value::Null));
}

#[test]
fn a_sessions_programs_are_given_its_number() {
    let daemon = start("status-number");
    daemon.run(&["run", "-d", "--name", "a", "--", "sh", "-c", "echo \"<$SUBLINE_TERMINAL_ID>\""]).unwrap();
    daemon.run(&["wait", "a", "--for", "ended", "--timeout", "10"]).unwrap();
    assert_eq!(daemon.run(&["capture", "a"]).unwrap().trim(), format!("<{}>", id(&daemon, "a")));
}

#[test]
fn a_status_told_is_listed_with_its_note_and_the_session_is_at_work() {
    let t = Tree::start("status");
    t.run_in(t.a, &["status", "busy", "refactoring", "auth"]).unwrap();
    let a = listed(&t.daemon, "a");
    assert_eq!((a["status"]["state"].as_str(), a["status"]["note"].as_str(), a["at_work"].as_bool()), (Some("busy"), Some("refactoring auth"), Some(true)));
}

#[test]
fn ls_watch_prints_the_list_at_once_and_again_when_a_status_is_told() {
    let t = Tree::start("status-watch");
    let mut watch = t.daemon.cli(&["ls", "--watch"]).stdout(Stdio::piped()).spawn().unwrap();
    let (tx, lines) = std::sync::mpsc::channel();
    let out = BufReader::new(watch.stdout.take().unwrap());
    std::thread::spawn(move || out.lines().map_while(Result::ok).try_for_each(|line| tx.send(line)));
    let within = subline_terminal_testkit::WITHIN;
    let first = lines.recv_timeout(within).unwrap();
    assert!(first.contains("\"name\":\"a\""), "{first}");
    t.run_in(t.a, &["status", "busy", "refactoring auth"]).unwrap();
    while !lines.recv_timeout(within).expect("the watch to see the status").contains("refactoring auth") {}
    let _ = watch.kill();
    let _ = watch.wait();
}

#[test]
fn peers_are_the_other_sessions_at_work_in_the_tree() {
    let t = Tree::start("peers");
    t.run_in(t.a, &["status", "busy", "refactoring", "auth"]).unwrap();
    let peers = t.run_in(t.b, &["peers"]).unwrap();
    let busy = format!("a [id {}], busy for", t.a);
    assert!(peers.contains("this git working tree") && peers.contains(&busy) && peers.contains("(refactoring auth)"), "{peers}");
    assert_eq!(t.run_in(t.a, &["peers"]).unwrap(), "", "not itself");
    let outside = said(t.daemon.cli(&["peers"]).current_dir(t.repo.join("src"))).unwrap();
    assert!(outside.contains(&busy), "outside a session, by the folder: {outside}");
}

#[test]
fn peers_changed_tells_each_change_once() {
    let t = Tree::start("peers-changed");
    t.run_in(t.a, &["status", "busy", "again"]).unwrap();
    assert!(t.run_in(t.b, &["peers", "--changed"]).unwrap().contains("(again)"));
    assert_eq!(t.run_in(t.b, &["peers", "--changed"]).unwrap(), "", "told already");
}

#[test]
fn self_is_the_session_a_command_runs_in() {
    let t = Tree::start("self");
    let own = t.run_in(t.b, &["self"]).unwrap();
    assert!(own.contains("\"name\":\"b\""), "{own}");
    let by_name = said(t.daemon.cli(&["self"]).env("SUBLINE_TERMINAL_SESSION", "a")).unwrap();
    assert!(by_name.contains(&format!("\"id\":{}", t.a)), "a session older than its number, by its name: {by_name}");
    assert!(t.daemon.run(&["self"]).unwrap_err().contains("not in a subline-terminal session"));
}

#[test]
fn a_status_of_no_session_and_a_state_there_is_not_are_refused() {
    let t = Tree::start("status-wrong");
    assert!(t.run_in(999, &["status", "idle"]).unwrap_err().contains("no session numbered 999"));
    assert!(t.run_in(t.a, &["status", "sleepy"]).unwrap_err().contains("not a state"));
}

/// What a program's hooks can say, whatever agent it is.
#[test]
fn a_status_told_with_the_file_edited_notes_it_from_the_tree_until_another_note_comes() {
    let t = Tree::start("status-edited");
    t.run_in(t.b, &["status", "busy", "--edited", "y.rs"]).unwrap();
    assert_eq!(listed(&t.daemon, "b")["status"]["note"], "edited src/y.rs", "from the tree, where it was said");
    t.run_in(t.b, &["status", "idle"]).unwrap();
    assert_eq!(listed(&t.daemon, "b")["status"]["note"], "edited src/y.rs", "the note stays without one");
}

/// Its status is guessed, as it tells none.
#[test]
fn a_program_that_rang_after_it_wrote_is_taken_to_wait() {
    if !has_bash() {
        return;
    }
    let daemon = start("status-bell");
    daemon.bash_session("b", None);
    // The `:` after the sleep keeps sh in front: a sh that is bash execs the last command.
    daemon.run(&["send", "b", "sh -c 'echo started; sleep 0.2; printf \"\\a\"; sleep 30; :'\n"]).unwrap();
    // macOS's /bin/sh is a launcher that runs bash.
    let sh = if cfg!(target_os = "macos") { "bash" } else { "sh" };
    poll("sh waiting by its bell", || {
        let b = listed(&daemon, "b");
        if b["program"] == sh && b["activity"] == "waiting" && b["activity_told"] == false { Ok(()) } else { Err(b.to_string()) }
    });
}

#[test]
fn a_status_goes_with_the_program_that_was_in_front_when_it_was_told() {
    if !has_bash() {
        return;
    }
    let daemon = start("status-goes");
    daemon.bash_session("b", None);
    daemon.run(&["send", "b", "sh -c 'echo started; sleep 30; :'\n"]).unwrap();
    poll("sh in front", || {
        let b = listed(&daemon, "b");
        if b["program"].is_string() { Ok(()) } else { Err(b.to_string()) }
    });
    daemon.run_in(id(&daemon, "b"), &["status", "waiting"]).unwrap();
    assert_eq!(listed(&daemon, "b")["status"]["state"], "waiting");
    daemon.run(&["send", "b", "\u{3}"]).unwrap();
    poll("the status gone with sh", || {
        let b = listed(&daemon, "b");
        if b["status"].is_null() && b["program"].is_null() { Ok(()) } else { Err(b.to_string()) }
    });
}

#[test]
fn status_of_prints_a_line_for_each_session_in_the_order_named() {
    let t = Tree::start("status-of");
    said(t.daemon.cli(&["new", "-d", "c d"]).current_dir(&t.repo)).unwrap();
    for name in ["a", "c d"] {
        t.run_in(id(&t.daemon, name), &["status", "idle"]).unwrap();
    }
    assert_eq!(t.daemon.run(&["status", "--of", "a", "c d"]).unwrap(), "a\tidle\t\nc d\tidle\t\n");
    assert!(t.daemon.run(&["status", "--of", "a", "nothing"]).unwrap_err().contains("no session nothing"));
    assert!(t.daemon.run(&["status", "--of"]).unwrap_err().contains("status --of NAME..."));
}

/// Beside its status: its folder, its agent conversation.
#[test]
fn a_program_tells_the_folder_it_works_in_and_its_conversation() {
    let t = Tree::start("status-dir");
    let wt = repository(&t.daemon, "wt").canonicalize().unwrap();
    let repo = t.repo.canonicalize().unwrap();
    let in_a = |args: &[&str]| said(t.daemon.cli(args).current_dir(&t.repo).env("SUBLINE_TERMINAL_ID", t.a.to_string())).unwrap();
    in_a(&["status", "busy", "moving", "--dir", "../wt", "--transcript", "t.jsonl", "--resume", "agent --resume 7"]);
    let own: Value = serde_json::from_str(&in_a(&["self"])).unwrap();
    assert_eq!(own["dir"], wt.to_string_lossy().as_ref(), "the folder it said, made absolute");
    assert_eq!(own["cwd"], repo.to_string_lossy().as_ref(), "and the session's");
    assert_eq!((own["tree"].as_str(), own["status"]["note"].as_str()), (wt.to_str(), Some("moving")));
    assert_eq!(own["agents"][0]["transcript"], repo.join("t.jsonl").to_string_lossy().as_ref());
    assert_eq!((own["agents"][0]["resume"].as_str(), own["agents"][0]["cwd"].as_str()), (Some("agent --resume 7"), wt.to_str()));
    assert_eq!(own["hook_ms"], Value::Null, "no hook told it");
}

#[test]
fn status_why_says_what_a_guess_goes_by() {
    let daemon = start("status-why-guess");
    daemon.run(&["new", "-d", "a"]).unwrap();
    let why = daemon.run(&["status", "--of", "a", "--why", "--since", "0"]).unwrap();
    assert!(why.contains("guessed: no program in front") && why.contains("after 0: yes"), "{why}");
    assert!(why.contains("wait sees"), "wait guesses by its own rules: {why}");
}

#[test]
fn status_why_says_who_told_it_and_whether_it_came_after_a_mark() {
    let daemon = start("status-why-told");
    daemon.run(&["new", "-d", "a"]).unwrap();
    daemon.run_in(id(&daemon, "a"), &["status", "busy", "moving"]).unwrap();
    let after = listed(&daemon, "a")["status"]["since_ms"].as_u64().unwrap() + 1;
    let why = daemon.run(&["status", "--of", "a", "--why", "--since", &after.to_string()]).unwrap();
    assert!(why.starts_with("a\tbusy\tmoving") && why.contains("told by the status command") && why.contains("process group"), "{why}");
    assert!(why.contains(&format!("after {after}: no")) && !why.contains("wait sees"), "{why}");
    assert!(daemon.run(&["status", "--of", "a", "--since", "1"]).is_err(), "--since is of --why");
}

/// A git work tree with a shell `lead`, `codex`, which is quiet until it is given a line and
/// then writes without rest, and `napper`, a sleep. `codex` is a script, whose process has its
/// interpreter's name.
fn with_programs(name: &str) -> (Daemon, PathBuf) {
    let daemon = start(name);
    let repo = repository(&daemon, "repo");
    let bin = daemon.dir.join("bin");
    std::fs::create_dir(&bin).unwrap();
    program(&bin.join("codex"), "#!/bin/sh\nread -r work\nwhile :; do echo working; sleep 0.2; done\n");
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let in_repo = |args: &[&str]| said(daemon.cli(args).current_dir(&repo).env("PATH", &path)).unwrap();
    in_repo(&["new", "-d", "lead"]);
    assert_eq!(in_repo(&["run", "-d", "--", "codex"]), "codex\n");
    assert_eq!(in_repo(&["run", "-d", "--name", "napper", "--", "sleep", "60"]), "napper\n");
    (daemon, repo)
}

/// The session's own process, with no shell behind it, is the program in front all the same: an
/// agent's name is one at work for `peers`.
#[test]
fn a_session_started_with_a_program_is_listed_with_it_under_its_commands_name() {
    let (daemon, repo) = with_programs("run-program");
    assert_eq!(names(&daemon), ["lead", "codex", "napper"]);
    let of = |name: &str| {
        let s = listed(&daemon, name);
        (s["program"].as_str().map(str::to_owned), s["at_work"].as_bool())
    };
    assert_eq!(of("codex"), (Some("codex".into()), Some(true)), "before it has written anything");
    assert_eq!(of("napper"), (Some("sleep".into()), Some(false)), "no agent");
    assert_eq!(of("lead"), (None, Some(false)), "a shell");
    let peers = said(daemon.cli(&["peers"]).current_dir(&repo).env("SUBLINE_TERMINAL_ID", id(&daemon, "lead").to_string())).unwrap();
    assert!(peers.contains(&format!("codex [id {}] codex, ", id(&daemon, "codex"))), "{peers}");
    assert!(!peers.contains("napper"), "{peers}");
}

#[test]
fn what_a_session_started_with_a_program_does_is_guessed_by_what_it_writes() {
    let (daemon, _) = with_programs("run-guessed");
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
