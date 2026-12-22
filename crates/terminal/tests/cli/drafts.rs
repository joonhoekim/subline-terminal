//! `send --enter` into a session the user is typing into: what the user typed stays.

use std::{
    io::Write,
    path::PathBuf,
    process::{Child, Stdio},
    sync::mpsc,
};

use subline_terminal_proto::{self as proto, Act, Activity, Listener, Notice, Request, Stream, Told};
use subline_terminal_testkit::{
    WITHIN,
    daemon::{Client, Daemon},
    wait,
};

use crate::{
    helpers::{Cli, finish, last_line_is, program, settings, shows, start, text, window_on},
    send::line_editor,
};

/// The user typing `text` into session `name`, from a window that shows it.
fn typing(daemon: &Daemon, name: &str, text: &str) -> Client {
    let mut user = window_on(daemon, name);
    types(&mut user, text);
    user
}

fn types(user: &mut Client, text: &str) {
    user.send(Request::Input(text.into()));
    // Answered after what was typed on the same connection: the daemon has it.
    user.sessions();
}

/// Session `agent` of a program that puts its draft aside at Ctrl+S and has it back once it ran
/// what came after: the daemon knows such a program by its name.
fn one_that_parks(daemon: &Daemon) {
    let path = daemon.dir.join("claude");
    program(&path, PARKS);
    daemon.run(&["run", "-d", "--name", "agent", "--", path.to_str().unwrap()]).unwrap();
    shows(daemon, "agent", "ready");
}

const PARKS: &str = r#"#!/bin/sh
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

#[test]
fn a_program_that_parks_drafts_is_not_asked_to_when_nothing_was_typed() {
    let daemon = start("drafts-none");
    one_that_parks(&daemon);
    daemon.run(&["send", "agent", "alone", "--enter"]).unwrap();
    shows(&daemon, "agent", "ran alone");
    assert!(!daemon.run(&["capture", "agent"]).unwrap().contains("put aside"));
}

#[test]
fn a_program_that_parks_drafts_has_the_users_back_after_each_message() {
    let daemon = start("drafts-parked");
    one_that_parks(&daemon);
    let _user = typing(&daemon, "agent", "mine");
    shows(&daemon, "agent", "has mine");
    for text in ["first", "second"] {
        daemon.run(&["send", "agent", text, "--enter"]).unwrap();
        shows(&daemon, "agent", &format!("ran {text}"));
    }
    last_line_is(&daemon, "agent", "has mine");
}

/// `send other TEXT --enter`, going on.
fn sending(daemon: &Daemon, text: &str) -> Child {
    daemon.cli(&["send", "other", text, "--enter"]).stderr(Stdio::piped()).spawn().unwrap()
}

/// A socket that passes on to the daemon what one command says and back what it answers, and
/// tells when a draft kept the command from the session: nothing else shows that it waits.
fn relay_telling_refusals(daemon: &Daemon) -> (PathBuf, mpsc::Receiver<()>) {
    let path = daemon.dir.join("relay");
    let listener = Listener::bind(&path).unwrap();
    let mut to = Stream::connect(daemon.socket()).unwrap();
    let (tell, refused) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut command, _) = listener.accept().unwrap();
        let (mut asked, mut asking) = (command.try_clone().unwrap(), to.try_clone().unwrap());
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut asked, &mut asking);
            // The daemon hangs up in its turn, which ends the thread below.
            let _ = asking.shutdown(std::net::Shutdown::Both);
        });
        while let Ok(Some(notice)) = proto::read::<Notice>(&mut to) {
            if matches!(notice, Notice::Held { taken: false, draft: true }) {
                let _ = tell.send(());
            }
            if proto::write(&mut command, &notice).is_err() {
                break;
            }
        }
    });
    (path, refused)
}

#[test]
fn a_message_waits_for_the_users_draft_to_be_gone_unless_told_not_to() {
    let daemon = start("drafts-wait");
    line_editor(&daemon, "other", false);
    let _user = typing(&daemon, "other", "draft");
    shows(&daemon, "other", "has draft");
    let (relay, refused) = relay_telling_refusals(&daemon);
    let sending = daemon.cli(&["send", "other", "message", "--enter"]).env("SUBLINE_TERMINAL_SOCKET", relay).stderr(Stdio::piped()).spawn().unwrap();
    refused.recv_timeout(WITHIN).expect("the message kept waiting by the draft");
    daemon.run(&["send", "other", "-now", "--enter", "--now"]).unwrap();
    shows(&daemon, "other", "ran draft-now");
    let sent = finish(sending);
    assert!(sent.status.success(), "the draft is gone, and the message goes");
    assert_eq!(text(&sent.stderr), "other\twaited-draft\n", "it says that it waited");
    shows(&daemon, "other", "ran message");
}

/// The settings are read once `send` has seen that the session does not wait: from a FIFO they
/// hold it there until the session does.
#[test]
fn a_session_that_comes_to_wait_for_an_answer_is_not_given_the_message_for_one() {
    use std::os::unix::fs::OpenOptionsExt;

    let daemon = start("drafts-waiting");
    line_editor(&daemon, "other", false);
    let mut user = typing(&daemon, "other", "held");
    let fifo = settings(&daemon);
    assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let sending = sending(&daemon, "unread");
    let mut read = wait("send reading its settings", || std::fs::OpenOptions::new().write(true).custom_flags(libc::O_NONBLOCK).open(&fifo).ok());
    user.send(Request::named("other", Act::SetStatus(Told::status(Some((Activity::Waiting, String::new()))))));
    user.sessions();
    read.write_all(b"[agents]\n").unwrap();
    drop(read);
    types(&mut user, "\r");
    let sent = finish(sending);
    assert!(!sent.status.success());
    assert!(text(&sent.stderr).contains("came to wait for an answer"), "{sent:?}");
    assert!(!daemon.run(&["capture", "other"]).unwrap().contains("unread"), "nothing was typed");
}

#[test]
fn a_message_goes_into_the_users_draft_when_the_settings_ignore_drafts() {
    let daemon = start("drafts-ignored");
    line_editor(&daemon, "other", false);
    let _user = typing(&daemon, "other", "again");
    shows(&daemon, "other", "has again");
    std::fs::write(settings(&daemon), "[agents]\ndrafts = \"ignore\"\n").unwrap();
    daemon.run(&["send", "other", "-set", "--enter"]).unwrap();
    shows(&daemon, "other", "ran again-set");
}
