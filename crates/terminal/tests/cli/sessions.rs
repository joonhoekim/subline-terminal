//! Sessions made, typed into, read, renamed and ended: `new -d`, `run -d`, `send`, `capture`,
//! `exec`, `kill`, `rename` and `ls`.

use std::path::PathBuf;
#[cfg(unix)]
use std::time::Duration;

#[cfg(unix)]
use subline_terminal_proto::{Act, Request};
#[cfg(unix)]
use subline_terminal_testkit::{bash, daemon::Daemon, poll};
use subline_terminal_testkit::{has_bash, output, wait};

use crate::helpers::{Cli, listed, start};
#[cfg(unix)]
use crate::helpers::{Tmux, wait_err};

#[cfg(unix)]
#[test]
fn exec_runs_a_line_in_a_session_and_ends_as_it_did() {
    if !has_bash() {
        return;
    }
    let daemon = start("exec");
    daemon.bash_session("s", None);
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

#[test]
fn exec_tells_a_shell_without_the_integration_apart() {
    let daemon = start("exec-sh");
    daemon.run(&["new", "-d", "plain"]).unwrap();
    let err = daemon.run(&["exec", "plain", "--", "true"]).unwrap_err();
    assert!(err.contains("shows no prompts"), "{err}");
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
    daemon.bash_session("s", None);
    daemon.run(&["send", "s", "sh -c 'echo a; sleep 0.3; echo done-$((1+1))'\n", "--wait", "1s"]).unwrap();
    assert!(daemon.run(&["capture", "s"]).unwrap().contains("\ndone-2"), "all of it, the pause in it waited out");
    // Output that does not stop: the time runs out. It is one job that ends itself when it is
    // interrupted: a loop typed at the interactive bash now and then runs on after one
    // interrupt, as bash ends a loop only when the command it waited for died of the interrupt,
    // and a sleep just started may not.
    let started = std::time::Instant::now();
    let endless = "sh -c 'trap exit INT; while :; do echo x; sleep 0.1; done'\n";
    let out = output(&mut daemon.cli(&["send", "s", endless, "--wait", "--timeout", "1"]));
    assert_eq!(out.status.code(), Some(124), "as timeout(1) ends");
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
    for bad in [&["s", "x", "--bad"][..], &["s", "--wait"], &["s", "x", "--timeout", "1s"], &["s", "--file"], &["s", "x", "--file", "f"]] {
        let out = output(&mut daemon.cli(&[&["send"][..], bad].concat()));
        assert_eq!(out.status.code(), Some(2), "{bad:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("usage: subline-terminal send"), "{bad:?}: {out:?}");
    }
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

/// The user typing into a session that `send --enter` is called on: what the user typed stays.
#[cfg(unix)]
#[test]
fn send_types_its_text_apart_from_what_the_user_has_typed() {
    use std::os::unix::fs::PermissionsExt;
    use subline_terminal_proto::{Act, Activity, Notice, Request, Size};

    let daemon = start("drafts");
    let shows = |name: &str, line: &str| {
        poll(line, || {
            let shown = daemon.run(&["capture", name]).unwrap();
            if shown.lines().any(|l| l == line) { Ok(()) } else { Err(shown) }
        })
    };
    let typing = |name: &str, text: &str| {
        let mut user = daemon.client();
        user.send(Request::Attach { name: name.into(), size: Size { cols: 80, rows: 24, cell_width: 0, cell_height: 0 } });
        user.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
        user.send(Request::Input(text.into()));
        user.sessions();
        user
    };

    // A program that puts its text aside, by the name it goes by.
    let parks = r#"#!/bin/sh
stty raw -echo
cr=$(printf '\r'); stash=$(printf '\023')
line= aside=
printf 'ready\r\n'
while chunk=$(dd bs=4096 count=1 2>/dev/null; echo .); do
    chunk=${chunk%.}
    case $chunk in
        "$stash") aside=$line; line=; printf 'put aside\r\n' ;;
        "$cr") printf 'ran %s\r\n' "$line"; line=$aside; aside=; printf 'has %s\r\n' "$line" ;;
        '') exit ;;
        *) line=$line$chunk; printf 'has %s\r\n' "$line" ;;
    esac
done
"#;
    let program = daemon.dir.join("claude");
    std::fs::write(&program, parks).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(output(&mut daemon.cli(&["run", "-d", "--name", "agent", "--", program.to_str().unwrap()])).status.success());
    shows("agent", "ready");
    daemon.run(&["send", "agent", "alone", "--enter"]).unwrap();
    shows("agent", "ran alone");
    assert!(!daemon.run(&["capture", "agent"]).unwrap().contains("put aside"), "nothing was typed");
    let _user = typing("agent", "mine");
    shows("agent", "has mine");
    for text in ["first", "second"] {
        daemon.run(&["send", "agent", text, "--enter"]).unwrap();
        shows("agent", &format!("ran {text}"));
    }
    poll("the draft back each time", || {
        let shown = daemon.run(&["capture", "agent"]).unwrap();
        if shown.trim_end().ends_with("has mine") { Ok(()) } else { Err(shown) }
    });

    // Any other: waited for, unless told not to.
    line_editor(&daemon, "other", false);
    let mut user = typing("other", "draft");
    shows("other", "has draft");
    let sending = daemon.cli(&["send", "other", "message", "--enter"]).stderr(std::process::Stdio::piped()).spawn().unwrap();
    daemon.run(&["send", "other", "-now", "--enter", "--now"]).unwrap();
    shows("other", "ran draft-now");
    let sent = sending.wait_with_output().unwrap();
    assert!(sent.status.success(), "the draft is gone, and the message goes");
    assert_eq!(String::from_utf8_lossy(&sent.stderr), "other\twaited-draft\n", "it says that it waited");
    shows("other", "ran message");

    // Come to wait for an answer while a message waits for the draft, it is not given the message
    // for one. The status may come before the message is waiting, which is then an answer: again.
    let mut tries = 0;
    poll("a message that is no answer", || {
        tries += 1;
        let text = format!("unread{tries}.");
        user.send(Request::Input(b"held".to_vec()));
        user.sessions();
        let sending = daemon.cli(&["send", "other", &text, "--enter"]).stderr(std::process::Stdio::piped()).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50 * tries));
        user.send(Request::named("other", Act::SetStatus(subline_terminal_proto::Told::status(Some((Activity::Waiting, String::new()))))));
        user.send(Request::Input(b"\r".to_vec()));
        let sent = sending.wait_with_output().unwrap();
        user.send(Request::named("other", Act::SetStatus(subline_terminal_proto::Told::status(None))));
        user.sessions();
        let why = String::from_utf8_lossy(&sent.stderr);
        if sent.status.success() {
            return Err("it was typed".to_owned());
        }
        assert!(why.contains("came to wait for an answer"), "{why}");
        assert!(!daemon.run(&["capture", "other"]).unwrap().contains(&text), "nothing was typed");
        Ok(())
    });

    user.send(Request::Input(b"again".to_vec()));
    poll("the user's text", || {
        let shown = daemon.run(&["capture", "other"]).unwrap();
        if shown.trim_end().ends_with("again") { Ok(()) } else { Err(shown) }
    });
    let folder = daemon.dir.join("subline-terminal");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("config.toml"), "[agents]\ndrafts = \"ignore\"\n").unwrap();
    daemon.run(&["send", "other", "-set", "--enter"]).unwrap();
    shows("other", "ran again-set");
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
    daemon.bash_session("plain", None);
    assert_eq!(said(&output(&mut daemon.cli(&["exec", "plain", "--", "ssh host"])).stdout), "<host>");
}

/// An option given again is warned about on stderr, once, and skipped: the command goes on
/// with the first.
#[test]
fn an_option_given_again_is_warned_about_and_the_first_kept() {
    let daemon = start("again");
    #[cfg(unix)]
    let sleep = ["sleep", "30"].as_slice();
    #[cfg(windows)]
    let sleep = ["ping", "-n", "30", "127.0.0.1"].as_slice();
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let made = output(&mut daemon.cli(&[["run", "-d", "--name", "kept", "--name", "other", "--detached", "--"].as_slice(), sleep].concat()));
    assert!(made.status.success());
    assert_eq!(text(&made.stdout), "kept\n");
    assert_eq!(text(&made.stderr), "subline-terminal: --name given again: the first is kept\nsubline-terminal: --detached given again: the first is kept\n");
    let listed = output(&mut daemon.cli(&["ls", "--json", "--json"]));
    assert!(listed.status.success() && text(&listed.stdout).contains("\"name\":\"kept\""), "{}", text(&listed.stdout));
    assert_eq!(text(&listed.stderr), "subline-terminal: --json given again: the first is kept\n");
    daemon.run(&["kill", "kept"]).unwrap();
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
    for (name, dir) in [("in", repo.clone()), ("deeper", repo.join("src")), ("out", daemon.dir.clone()), ("moved", daemon.dir.clone())] {
        daemon.bash_session(name, Some(&dir));
    }
    assert_eq!(listed(&daemon, "deeper")["tree"], repo.canonicalize().unwrap().to_string_lossy().as_ref());
    // A program in it said it works in the tree, as an agent that went into a worktree does.
    let moved = listed(&daemon, "moved")["id"].as_u64().unwrap().to_string();
    let told = daemon.cli(&["status", "busy", "--dir", repo.to_str().unwrap()]).env("SUBLINE_TERMINAL_ID", &moved).status().unwrap();
    assert!(told.success());
    let ended = daemon.run(&["kill", "--tree", repo.join("src").to_str().unwrap()]).unwrap();
    let mut ended: Vec<&str> = ended.lines().collect();
    ended.sort();
    assert_eq!(ended, ["deeper", "in", "moved"]);
    let names: Vec<String> = daemon.run(&["ls"]).unwrap().lines().map(|l| l.split('\t').next().unwrap().trim().to_owned()).collect();
    assert_eq!(names, ["out"], "the session outside the tree is left");
    assert_eq!(daemon.run(&["kill", "--tree", repo.to_str().unwrap()]), Ok(String::new()), "none left there");
    assert!(daemon.run(&["kill", "--tree", daemon.dir.to_str().unwrap()]).unwrap_err().contains("no git work tree"));
}

/// `send --enter` says on stderr what it found, and the text comes from a file or stdin as well.
#[cfg(unix)]
#[test]
fn send_tells_what_it_found_and_takes_its_text_from_a_file_or_stdin() {
    use std::io::Write;

    if !has_bash() {
        return;
    }
    let daemon = start("send-file");
    daemon.bash_session("s", None);
    let shows = |line: &str| {
        poll(line, || {
            let shown = daemon.run(&["capture", "s"]).unwrap();
            if shown.lines().any(|l| l == line) { Ok(()) } else { Err(shown) }
        })
    };
    let sent = |args: &[&str], stdin: Option<&str>| {
        let mut command = daemon.cli(&[&["send", "s"][..], args].concat());
        command.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        let mut child = command.spawn().unwrap();
        let mut input = child.stdin.take().unwrap();
        input.write_all(stdin.unwrap_or_default().as_bytes()).unwrap();
        drop(input);
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        (String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
    };
    shows("$");

    let file = daemon.dir.join("brief.txt");
    std::fs::write(&file, "echo \"it's\" from-$((1+1))\n\n").unwrap();
    assert_eq!(sent(&["--file", file.to_str().unwrap(), "--enter"], None), (String::new(), "s\ttyped\n".to_owned()), "the line ends are Enter's");
    shows("it's from-2");
    let (mark, told) = sent(&["--file", "-", "--enter", "--mark"], Some("echo from-stdin\n"));
    assert!(mark.trim().parse::<u64>().is_ok() && told == "s\ttyped\n", "stdout keeps the mark alone: {mark:?} {told:?}");
    shows("from-stdin");
    assert_eq!(sent(&["-"], None), (String::new(), String::new()), "a dash is typed; without --enter nothing is told");
    poll("the dash typed", || {
        let shown = daemon.run(&["capture", "s", "-n", "1"]).unwrap();
        if shown.trim_end() == "$ -" { Ok(()) } else { Err(shown) }
    });
    daemon.run(&["send", "s", "\u{15}"]).unwrap();

    // The text typed before and not sent: it is in the input.
    daemon.run(&["send", "s", "echo again"]).unwrap();
    poll("the text typed", || {
        let shown = daemon.run(&["capture", "s", "-n", "1"]).unwrap();
        if shown.trim_end() == "$ echo again" { Ok(()) } else { Err(shown) }
    });
    let (_, told) = sent(&["echo again", "--enter"], None);
    assert!(told.starts_with("s\ttyped\n") && told.contains("in its input already"), "{told}");
    shows("againecho again");

    // A program writing: busy.
    daemon.run(&["send", "s", "while :; do echo x; sleep 0.2; done", "--enter"]).unwrap();
    poll("busy", || {
        let (_, told) = sent(&["", "--enter"], None);
        if told == "s\ttyped-busy\n" { Ok(()) } else { Err(told) }
    });
    daemon.run(&["send", "s", "\u{3}"]).unwrap();
}

/// `.` names the session a command runs in and `#N` the one numbered N, whatever it is named
/// now; a bare number is a name.
#[test]
fn a_session_is_named_by_dot_and_by_its_number() {
    let daemon = start("targets");
    daemon.run(&["new", "-d", "first"]).unwrap();
    let id = listed(&daemon, "first")["id"].as_u64().unwrap().to_string();
    daemon.run(&["rename", "first", "manager"]).unwrap();
    // Another takes its first name, and one is named as its number.
    daemon.run(&["new", "-d", "first"]).unwrap();
    daemon.run(&["new", "-d", &id]).unwrap();
    let numbered = format!("#{id}");
    let within = |args: &[&str]| {
        let out = output(daemon.cli(args).env("SUBLINE_TERMINAL_ID", &id));
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    for args in
        [&["capture", "."][..], &["capture", &numbered], &["history", "."], &["status", "--of", "."], &["wait", &numbered, "--for", "idle,done,waiting"]]
    {
        within(args);
    }
    assert!(within(&["status", "--of", ".", &numbered, &id]).lines().map(|l| l.split('\t').next().unwrap()).eq(["manager", "manager", id.as_str()]));
    assert_eq!(daemon.run(&["new", "-d", "--parent", &numbered, "child"]), Ok("child\n".into()));
    assert_eq!(listed(&daemon, "child")["parent"].as_u64().map(|p| p.to_string()), Some(id.clone()), "under the one numbered");
    within(&["rename", ".", "lead"]);
    assert_eq!(listed(&daemon, "lead")["id"].as_u64().unwrap().to_string(), id);

    let out = output(&mut daemon.cli(&["capture", "."]));
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("not run in a subline-terminal session"), "{out:?}");
    let out = output(&mut daemon.cli(&["capture", "#999"]));
    assert_eq!(out.status.code(), Some(1), "a session that is not there");
    assert!(String::from_utf8_lossy(&out.stderr).contains("no session"), "{out:?}");
    within(&["kill", &numbered]);
    assert!(daemon.run(&["ls"]).unwrap().lines().all(|l| !l.starts_with("lead")), "{}", daemon.run(&["ls"]).unwrap());
}

/// Words a command does not take end it with 2 and its lines of the usage; a session that is
/// not there with 1.
#[test]
fn a_usage_error_ends_with_2_and_a_missing_session_with_1() {
    let daemon = start("usage");
    daemon.run(&["new", "-d", "s"]).unwrap();
    for bad in [
        &["frobnicate"][..],
        &["kill"],
        &["capture", "s", "--bogus"],
        &["capture", "s", "-n", "many"],
        &["wait", "s", "--json"],
        &["wait", "s", "--for", "asleep"],
        &["wait", "s", "--timeout", "soon"],
        &["send", "s", "--file"],
        &["send", "s"],
        &["status", "working"],
        &["status", "--of"],
        &["peers", "--all"],
        &["run", "--beside", "--side", "middle", "--", "true"],
        &["exec", "s", "--", "a\nb"],
    ] {
        let out = output(&mut daemon.cli(bad));
        assert_eq!(out.status.code(), Some(2), "{bad:?}: {out:?}");
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(said.contains("usage: subline-terminal") || said.contains("no command"), "{bad:?}: {said}");
    }
    for missing in [&["capture", "nothing"][..], &["send", "nothing", "x"], &["kill", "nothing"], &["status", "--of", "nothing"]] {
        assert_eq!(output(&mut daemon.cli(missing)).status.code(), Some(1), "{missing:?}");
    }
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

/// `names` gives none that a session has, one whose program ended too, and starts no daemon.
#[test]
fn names_are_those_no_session_has() {
    let daemon = start("names");
    let names = |count: &str| daemon.run(&["names", count]).map(|out| out.lines().map(str::to_owned).collect::<Vec<_>>());
    let one = daemon.run(&["names"]).unwrap();
    assert_eq!(one.lines().count(), 1, "{one}");
    let one = one.trim();
    daemon.run(&["new", "-d", one]).unwrap();

    // All there are but the one taken.
    let why = names("10000").unwrap_err();
    let left = why.split_whitespace().find(|w| w.parse::<usize>().is_ok()).unwrap_or_else(|| panic!("{why}"));
    let rest = names(left).unwrap();
    assert_eq!(rest.len().to_string(), left);
    assert!(!rest.iter().any(|name| name == one), "{one} is taken");

    let ended = &rest[0];
    daemon.run(&["run", "-d", "--name", ended, "--", env!("CARGO_BIN_EXE_subline-terminal"), "--version"]).unwrap();
    daemon.run(&["wait", ended, "--for", "ended", "--timeout", "10s"]).unwrap();
    assert!(names(left).unwrap_err().contains("names are free"), "a session that ended keeps its name");
    daemon.run(&["kill", ended]).unwrap();
    assert!(names(left).unwrap().contains(ended));

    for wrong in ["0", "-1", "two"] {
        assert!(names(wrong).unwrap_err().starts_with("usage: subline-terminal names"), "{wrong}");
    }
    let socket = daemon.dir.join("none");
    let alone = output(daemon.cli(&["names", "2"]).env("SUBLINE_TERMINAL_SOCKET", &socket));
    assert!(alone.status.success() && alone.stdout.iter().filter(|b| **b == b'\n').count() == 2, "{alone:?}");
    assert!(!socket.exists(), "no daemon is started");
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
        daemon.bash_session(name, None);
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
    assert_eq!(out.status.code(), Some(124));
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
