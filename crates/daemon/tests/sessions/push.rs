//! Messages sent to the user with the command of the settings, a script of the test's own.

use std::path::Path;

use subline_terminal_proto::{Act, Activity, Notice, Pushed, Request, SessionId, Told};
use subline_terminal_testkit::wait;

use super::helpers::*;

/// Writes down each message: its argument, its variables and its input, whole at once.
const WRITES: &str = "all=\"$1|$SUBLINE_TERMINAL_PUSH_STATE|$SUBLINE_TERMINAL_PUSH_SESSION|$(cat)\"; printf '%s\\n' \"$all\" >> \"$HOME/pushed\"";
const COMMAND: &str = "push.command = [\"send\", \"{title}: {text}\"]\n";

fn pushed(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("pushed")).unwrap_or_default().lines().map(str::to_owned).collect()
}

fn tell(client: &mut Client, id: SessionId, state: Activity, note: &str) {
    client.send(Request::numbered(id, Act::SetStatus(Told::status(Some((state, note.into()))))));
}

fn push(client: &mut Client, text: &str) {
    client.send(Request::Push { title: String::new(), text: text.into(), from: None });
}

fn answer(client: &mut Client) -> Pushed {
    client.until("what became of it", |n| if let Notice::Pushed(how) = n { Some(how.clone()) } else { None })
}

#[test]
fn a_state_is_sent_with_no_window_open_and_says_its_note_and_nothing_of_the_screen() {
    let daemon = start_with_program("push-state", COMMAND, "send", WRITES);
    let mut a = attached(&daemon, "api");
    let id = info_of(&a.sessions(), "api").id;
    a.send(Request::Input(b"echo on-the-screen\n".to_vec()));
    a.until_text("on-the-screen");
    a.send(Request::Detach);
    tell(&mut a, id, Activity::Waiting, "which one?");
    let said = wait("the message", || pushed(&daemon.dir).first().cloned());
    let json = r#"{"session":"api","state":"waiting","text":"waiting: which one?","title":"api"}"#;
    assert_eq!(said, format!("api: waiting: which one?|waiting|api|{json}"));
}

#[test]
fn with_a_window_focused_a_state_is_sent_only_when_the_setting_says_always() {
    for (when, sent) in [("away", vec!["later"]), ("always", vec!["api: waiting|waiting", "later"])] {
        let daemon = start_with_program(&format!("push-{when}"), &format!("{COMMAND}push.when = \"{when}\"\n"), "send", WRITES);
        let mut a = attached(&daemon, "api");
        a.send(Request::Focus(true));
        let id = info_of(&a.sessions(), "api").id;
        tell(&mut a, id, Activity::Waiting, "");
        // One told to a window later: the time of the first has gone.
        let mut other = attached(&daemon, "other");
        other.send(Request::Notifies);
        let second = info_of(&other.sessions(), "other").id;
        tell(&mut other, second, Activity::Waiting, "");
        other.until("the state told", |n| matches!(n, Notice::State { .. }).then_some(()));
        push(&mut other, "later");
        assert_eq!(answer(&mut other), Pushed::Sent);
        let lines = wait("all of them", || Some(pushed(&daemon.dir)).filter(|l| l.len() >= sent.len()));
        for what in &sent {
            assert!(lines.iter().any(|l| l.contains(what)), "{when}: {lines:?}");
        }
        assert_eq!(lines.iter().any(|l| l.contains("|waiting|api|")), when == "always", "{lines:?}");
    }
}

#[test]
fn a_worker_is_quiet_unless_the_setting_says_so() {
    let daemon = start_with_program("push-worker", COMMAND, "send", WRITES);
    let mut a = attached(&daemon, "lead");
    let mut b = attached(&daemon, "worker");
    let list = b.sessions();
    let (lead, worker) = (info_of(&list, "lead").id, info_of(&list, "worker").id);
    b.send(Request::numbered(worker, Act::SetParent(Some(lead))));
    tell(&mut b, worker, Activity::Waiting, "");
    tell(&mut a, lead, Activity::Waiting, "");
    let said = wait("the lead's", || Some(pushed(&daemon.dir)).filter(|l| !l.is_empty()));
    assert!(said.len() == 1 && said[0].contains("|lead|"), "{said:?}");
}

#[test]
fn who_asks_hears_why_it_was_not_sent() {
    let none = start("push-none");
    let mut c = none.client();
    push(&mut c, "hello");
    let Pushed::Failed(why) = answer(&mut c) else { panic!("sent with no command") };
    assert!(why.contains("push.command") && why.contains("config.toml"), "{why}");
    let daemon = start_with_program("push-fails", COMMAND, "send", "echo no such topic >&2; exit 3");
    let mut c = daemon.client();
    push(&mut c, "hello");
    let Pushed::Failed(why) = answer(&mut c) else { panic!("sent by a command that failed") };
    assert!(why.contains("no such topic") && why.contains('3'), "{why}");
    let missing = start_with_program("push-missing", "push.command = [\"no-such-program\"]\n", "send", "");
    let mut c = missing.client();
    push(&mut c, "hello");
    assert!(matches!(answer(&mut c), Pushed::Failed(why) if why.contains("no-such-program")));
}

#[test]
fn a_state_that_could_not_be_sent_is_told_to_the_next_window() {
    let daemon = start_with_program("push-trouble", COMMAND, "send", "echo offline >&2; exit 1");
    let mut a = attached(&daemon, "api");
    let id = info_of(&a.sessions(), "api").id;
    tell(&mut a, id, Activity::Error, "");
    let mut window = daemon.client();
    window.send(Request::Notifies);
    window.send(Request::Subscribe);
    let why = window.until("why", |n| if let Notice::Trouble(why) = n { Some(why.clone()) } else { None });
    assert!(why.contains("push.command") && why.contains("offline"), "{why}");
}

#[test]
fn past_what_runs_at_once_the_rest_wait_and_go_as_one() {
    let script = "while [ ! -e \"$HOME/go\" ] && [ -d \"$HOME\" ]; do sleep 0.02; done; printf '%s\\n' \"$SUBLINE_TERMINAL_PUSH_TITLE\" >> \"$HOME/pushed\"";
    let daemon = start_with_program("push-many", COMMAND, "send", script);
    let mut c = daemon.client();
    for i in 0..5 {
        push(&mut c, &format!("message {i}"));
    }
    assert_eq!([answer(&mut c), answer(&mut c)], [Pushed::Later, Pushed::Later], "three run, two wait");
    std::fs::write(daemon.dir.join("go"), "").unwrap();
    let said = wait("all of them", || Some(pushed(&daemon.dir)).filter(|l| l.len() == 4));
    assert_eq!(said.iter().filter(|l| *l == "2 messages").count(), 1, "{said:?}");
}

#[test]
fn a_hot_restart_hands_over_what_was_not_sent_yet() {
    let script = "[ -e \"$HOME/go\" ] || { touch \"$HOME/began\"; sleep 60; }; printf '%s\\n' \"$SUBLINE_TERMINAL_PUSH_TEXT\" >> \"$HOME/pushed\"";
    let daemon = start_with_program("push-restart", COMMAND, "send", script);
    let mut a = attached(&daemon, "a");
    let mut c = daemon.client();
    push(&mut c, "kept");
    wait("the command running", || daemon.dir.join("began").exists().then_some(()));
    std::fs::write(daemon.dir.join("go"), "").unwrap();
    hot_restart(&daemon, &mut a);
    assert_eq!(wait("sent by the new daemon", || Some(pushed(&daemon.dir)).filter(|l| !l.is_empty())), ["kept"]);
}

#[test]
fn a_hot_restart_that_fails_leaves_the_messages_to_this_daemon() {
    let script = "[ -e \"$HOME/go\" ] || { printf 'x\\n' >> \"$HOME/began\"; sleep 60; }; printf '%s\\n' \"$SUBLINE_TERMINAL_PUSH_TEXT\" >> \"$HOME/pushed\"";
    let daemon = start_with_program("push-restart-fails", COMMAND, "send", script);
    let mut a = attached(&daemon, "a");
    let mut c = daemon.client();
    for i in 0..3 {
        push(&mut c, &format!("kept {i}"));
    }
    wait("the commands running", || (std::fs::read_to_string(daemon.dir.join("began")).unwrap_or_default().lines().count() == 3).then_some(()));
    std::fs::write(daemon.dir.join("go"), "").unwrap();
    a.send(Request::HotRestart { program: daemon.dir.join("nothing-here") });
    assert!(hot_restart_over(&mut a).is_some_and(|why| why.contains("could not become")));
    wait("all of them", || {
        let all = pushed(&daemon.dir).join(" ");
        (0..3).all(|i| all.contains(&format!("kept {i}"))).then_some(())
    });
}
