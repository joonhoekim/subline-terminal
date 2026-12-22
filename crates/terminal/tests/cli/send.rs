//! `send`: text typed into a session, its Enter apart from it, and waiting for what comes of it.

use std::{io::Write, process::Stdio};

use subline_terminal_testkit::{daemon::Daemon, has_bash, output, poll};

use crate::helpers::{Cli, finish, id, last_line_is, settings, shows, start, text};

#[test]
fn send_waits_for_what_a_program_writes_to_settle() {
    if !has_bash() {
        return;
    }
    let daemon = start("send-wait");
    daemon.bash_session("s", None);
    // The shell pauses by itself: a program started for it would make the pause as long as a
    // busy machine takes to start one.
    daemon.run(&["send", "s", "echo a; read -t 0.3 x; echo done-$((1+1))\n", "--wait", "2s"]).unwrap();
    assert!(daemon.run(&["capture", "s"]).unwrap().contains("\ndone-2"), "all of it, the pause in it waited out");
}

#[test]
fn send_that_waits_on_output_that_does_not_stop_ends_when_the_time_runs_out() {
    let daemon = start("send-timeout");
    daemon.run(&["run", "-d", "--name", "s", "--", "sh", "-c", "read -r go; while :; do echo x; sleep 0.1; done"]).unwrap();
    let out = output(&mut daemon.cli(&["send", "s", "go\n", "--wait", "1s", "--timeout", "1500ms"]));
    assert_eq!(out.status.code(), Some(124), "as timeout(1) ends");
}

#[test]
fn send_that_waits_on_a_session_renamed_meanwhile_fails_and_does_not_take_it_for_ended() {
    if !has_bash() {
        return;
    }
    let daemon = start("send-renamed");
    daemon.bash_session("s", None);
    last_line_is(&daemon, "s", "$");
    let waiting = daemon.cli(&["send", "s", "x", "--wait", "10s"]).stderr(Stdio::piped()).spawn().unwrap();
    last_line_is(&daemon, "s", "$ x");
    daemon.run(&["rename", "s", "t"]).unwrap();
    let out = finish(waiting);
    assert!(!out.status.success() && text(&out.stderr).contains("no session s"), "{out:?}");
}

/// The wait asked for is longer than a command of the tests may run.
#[test]
fn send_that_waits_ends_with_the_session() {
    let daemon = start("send-exit");
    daemon.run(&["new", "-d", "s"]).unwrap();
    daemon.run(&["send", "s", "exit\n", "--wait", "60s", "--timeout", "60s"]).unwrap();
}

#[test]
fn send_of_words_it_does_not_take_prints_its_usage() {
    let daemon = start("send-usage");
    daemon.run(&["new", "-d", "s"]).unwrap();
    for bad in [&["s", "x", "--bad"][..], &["s", "--wait"], &["s", "x", "--timeout", "1s"], &["s", "--file"], &["s", "x", "--file", "f"]] {
        let out = output(&mut daemon.cli(&[&["send"][..], bad].concat()));
        assert_eq!(out.status.code(), Some(2), "{bad:?}");
        assert!(text(&out.stderr).contains("usage: subline-terminal send"), "{bad:?}: {out:?}");
    }
}

/// A line editor in a session, as an agent's is: it reads in raw mode, and takes what comes in
/// one read with more than a key in it as pasted text, whose CR is a newline of the text. With
/// `brackets` it asks for bracketed paste and takes only what is inside the brackets as text.
/// It draws what it has after each read and prints `ran <text>` when Enter comes as a key by
/// itself, with `/` where the text has a newline.
pub fn line_editor(daemon: &Daemon, name: &str, brackets: bool) {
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
    daemon.run(&["run", "-d", "--name", name, "--", "sh", "-c", script, "editor", if brackets { "brackets" } else { "" }]).unwrap();
    shows(daemon, name, "ready");
}

/// What `send --enter` is for: text and its Enter sent at once are one read to the editor.
#[test]
fn send_without_enter_types_a_return_as_part_of_the_text() {
    let daemon = start("send-burst");
    line_editor(&daemon, "raw", false);
    daemon.run(&["send", "raw", "one\r"]).unwrap();
    shows(&daemon, "raw", "has one/");
    assert!(!daemon.run(&["capture", "raw"]).unwrap().contains("ran"), "sent at once, the Enter is in the text");
    daemon.run(&["send", "raw", "\r"]).unwrap();
    shows(&daemon, "raw", "ran one/");
}

/// Each time: the Enter goes only once the text was taken.
#[test]
fn send_enter_types_the_enter_apart_from_the_text() {
    let daemon = start("send-enter");
    line_editor(&daemon, "raw", false);
    for text in ["two words", "again 0", "again 1", "again 2", "again 3", "again 4"] {
        daemon.run(&["send", "raw", text, "--enter"]).unwrap();
        shows(&daemon, "raw", &format!("ran {text}"));
    }
}

#[test]
fn send_enter_types_the_text_as_a_paste_where_the_editor_asked_for_brackets() {
    let daemon = start("send-brackets");
    line_editor(&daemon, "pastes", true);
    daemon.run(&["send", "pastes", "first\nsecond\u{1b}[201~", "--enter"]).unwrap();
    shows(&daemon, "pastes", "ran first/second[201~");
    assert!(!daemon.run(&["capture", "pastes"]).unwrap().contains("200~"), "the brackets were the editor's to take");
}

#[test]
fn send_enter_gives_the_enter_to_a_program_that_writes_nothing_of_what_it_gets() {
    let daemon = start("send-quiet");
    let quiet = r#"stty -echo; echo ready; read -r line; echo "got $line""#;
    daemon.run(&["run", "-d", "--name", "quiet", "--", "sh", "-c", quiet]).unwrap();
    shows(&daemon, "quiet", "ready");
    daemon.run(&["send", "quiet", "silently", "--enter"]).unwrap();
    daemon.run(&["wait", "quiet", "--for", "ended", "--timeout", "10"]).unwrap();
    let shown = daemon.run(&["capture", "quiet"]).unwrap();
    assert_eq!(shown, "ready\ngot silently\n", "nothing was echoed, and the line was taken");
}

/// `send s ARGS` given `stdin`: what it wrote to stdout and to stderr.
fn sent(daemon: &Daemon, args: &[&str], stdin: &str) -> (String, String) {
    let mut command = daemon.cli(&[&["send", "s"][..], args].concat());
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let out = finish(child);
    assert!(out.status.success(), "{args:?}: {out:?}");
    (text(&out.stdout), text(&out.stderr))
}

/// A bash session `s` at its prompt.
fn at_prompt(name: &str) -> Daemon {
    let daemon = start(name);
    daemon.bash_session("s", None);
    shows(&daemon, "s", "$");
    daemon
}

#[test]
fn send_takes_its_text_from_a_file_without_the_line_ends_at_its_end() {
    if !has_bash() {
        return;
    }
    let daemon = at_prompt("send-file");
    let file = daemon.dir.join("brief.txt");
    std::fs::write(&file, "echo \"it's\" from-$((1+1))\n\n").unwrap();
    assert_eq!(sent(&daemon, &["--file", file.to_str().unwrap(), "--enter"], ""), (String::new(), "s\ttyped\n".to_owned()), "the line ends are Enter's");
    shows(&daemon, "s", "it's from-2");
}

#[test]
fn send_takes_its_text_from_stdin_and_keeps_stdout_for_the_mark() {
    if !has_bash() {
        return;
    }
    let daemon = at_prompt("send-stdin");
    let (mark, told) = sent(&daemon, &["--file", "-", "--enter", "--mark"], "echo from-stdin\n");
    assert!(mark.trim().parse::<u64>().is_ok() && told == "s\ttyped\n", "stdout keeps the mark alone: {mark:?} {told:?}");
    shows(&daemon, "s", "from-stdin");
}

#[test]
fn send_types_a_dash_as_it_is_and_tells_nothing_without_enter() {
    if !has_bash() {
        return;
    }
    let daemon = at_prompt("send-dash");
    assert_eq!(sent(&daemon, &["-"], ""), (String::new(), String::new()));
    last_line_is(&daemon, "s", "$ -");
}

#[test]
fn send_enter_tells_when_the_text_was_in_the_input_already() {
    if !has_bash() {
        return;
    }
    let daemon = at_prompt("send-twice");
    daemon.run(&["send", "s", "echo again"]).unwrap();
    last_line_is(&daemon, "s", "$ echo again");
    let (_, told) = sent(&daemon, &["echo again", "--enter"], "");
    assert!(told.starts_with("s\ttyped\n") && told.contains("in its input already"), "{told}");
    shows(&daemon, "s", "againecho again");
}

#[test]
fn send_enter_tells_when_the_program_was_writing() {
    let daemon = start("send-busy");
    daemon.run(&["run", "-d", "--name", "s", "--", "sh", "-c", "while :; do echo x; sleep 0.2; done"]).unwrap();
    poll("busy", || {
        let (_, told) = sent(&daemon, &["", "--enter"], "");
        if told == "s\ttyped-busy\n" { Ok(()) } else { Err(told) }
    });
}

/// Sessions `lead` and `member`, the second waiting for an answer: their numbers.
fn one_that_waits(daemon: &Daemon) -> (u64, u64) {
    for name in ["lead", "member"] {
        daemon.run(&["new", "-d", name]).unwrap();
    }
    let (lead, member) = (id(daemon, "lead"), id(daemon, "member"));
    daemon.run_in(member, &["status", "waiting", "may I?"]).unwrap();
    (lead, member)
}

#[test]
fn an_agent_answers_a_session_that_waits_unless_the_settings_say_otherwise() {
    let daemon = start("answers");
    let (lead, _) = one_that_waits(&daemon);
    daemon.run_in(lead, &["send", "member", " "]).unwrap();
}

#[test]
fn a_session_that_waits_is_the_users_to_answer_when_the_settings_say_so() {
    let daemon = start("answers-user");
    let (lead, member) = one_that_waits(&daemon);
    std::fs::write(settings(&daemon), "[agents]\nanswers = \"user\"\n").unwrap();
    let send = ["send", "member", " "];
    let refused = output(daemon.cli(&send).env("SUBLINE_TERMINAL_ID", lead.to_string()));
    assert_eq!(refused.status.code(), Some(1));
    assert!(text(&refused.stderr).contains("member waits for an answer"), "{refused:?}");
    daemon.run_in(member, &send).expect("its own program");
    daemon.run(&send).expect("the user, from no session");
    daemon.run_in(member, &["status", "busy", "may I?"]).unwrap();
    daemon.run_in(lead, &send).expect("it waits no more");
}

#[test]
fn send_with_a_mark_says_that_a_slash_command_may_not_be_confirmed() {
    let daemon = start("send-slash");
    daemon.run(&["new", "-d", "s"]).unwrap();
    let said = |words: &[&str]| text(&output(&mut daemon.cli(words)).stderr);
    assert!(said(&["send", "s", "/compact", "--enter", "--mark"]).contains("wait --taken may not see"));
    assert!(!said(&["send", "s", "/compact", "--enter"]).contains("wait --taken"), "nobody is to wait");
    assert!(!said(&["send", "s", "compact it", "--enter", "--mark"]).contains("wait --taken"));
}
