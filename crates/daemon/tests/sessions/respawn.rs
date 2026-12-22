//! A session's program replaced by another, the session staying as it was.

use std::time::Duration;

use subline_terminal_proto::{self as proto, Act, Exit, Notice, Request, SessionId, Size};

use super::helpers::*;

#[test]
fn a_respawned_session_runs_the_new_program_with_the_same_number_name_and_size() {
    let daemon = start("respawn");
    let mut a = attached(&daemon, "lead");
    let small = Size { cols: 60, rows: 20, ..SIZE };
    let mut w = attached(&daemon, "pane");
    w.send(Request::Resize(small));
    w.send(Request::Input(b"echo the-old-one\n".to_vec()));
    w.until_text("the-old-one");
    let lead = info_of(&a.sessions(), "lead").id;
    let mut cli = daemon.client();
    cli.send(Request::named("pane", Act::ShowBeside { of: lead, focus: false, place: None }));
    let (_, _, ticket) = told_to_show(&mut a);
    a.send(Request::Shown { ticket, result: Ok(()) });
    assert_eq!(shown(&mut cli).1, Ok(()));
    let before = info_of(&cli.sessions(), "pane");

    let command = ["sh", "-c", "echo new-in-$SUBLINE_TERMINAL_ID-$SUBLINE_TERMINAL_SESSION-$(stty size); exec sh"];
    respawn(&mut cli, "pane", &command);
    let expected = format!("new-in-{}-pane-20 60", before.id);
    w.until("the new program", |n| match n {
        Notice::Screen(s) => {
            let text = s.text();
            text.iter().any(|l| l == &expected).then(|| assert!(!text.iter().any(|l| l.contains("the-old-one")), "{text:?}"))
        }
        _ => None,
    });
    w.send(Request::Input(b"echo still-$((6*7))\n".to_vec()));
    w.until_text("still-42");
    let after = info_of(&w.sessions(), "pane");
    assert_eq!((after.id, after.ended, after.parent), (before.id, None, Some(lead)));
    assert!(before.pid.is_some() && after.pid.is_some() && after.pid != before.pid, "another process: {before:?} {after:?}");
    assert!(!w.notices.iter().any(|n| matches!(n, Notice::Exited { .. })), "the old program's end untold");
    cli.send(Request::numbered(SessionId(before.id.0 + 100), Act::Respawn { command: vec![], cwd: None }));
    cli.until("no such session", |n| matches!(n, Notice::Error(e) if e.starts_with("no session numbered")).then_some(()));
}

/// What the program set (its title, what it said it does, how far a window was scrolled back
/// in its output) goes with it; who owns the session stays.
#[test]
fn a_respawned_session_starts_over_on_what_its_program_set_and_keeps_its_owner() {
    let daemon = start("respawn-resets");
    let mut w = attached(&daemon, "pane");
    let mut other = daemon.client();
    other.send(Request::Attach { name: "pane".into(), size: SIZE });
    other.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    w.send(Request::Input(b"printf '\\033]2;the-old-title\\007'\n".to_vec()));
    w.until("the title", |n| matches!(n, Notice::Title(t) if t == "the-old-title").then_some(()));
    w.send(Request::Input(hundred()));
    w.until_text("line-100");
    w.send(Request::Scroll { offset: 60, above: 0 });
    w.until("history", |n| matches!(n, Notice::Screen(s) if s.offset == 60).then_some(()));
    let mut cli = daemon.client();
    let id = info_of(&cli.sessions(), "pane").id;
    cli.send(Request::numbered(id, Act::SetStatus(proto::Told::status(Some((proto::Activity::Busy, "building".into()))))));
    let before = info_of(&cli.sessions(), "pane");
    assert_eq!((before.title.as_str(), before.status.as_ref().map(|s| s.state)), ("the-old-title", Some(proto::Activity::Busy)));

    let told = w.notices.len();
    respawn(&mut cli, "pane", &["sh", "-c", "echo the-new-one; exec sh"]);
    let offset = w.until("the new program", |n| match n {
        Notice::Screen(s) if s.text().iter().any(|l| l == "the-new-one") => Some(s.offset),
        _ => None,
    });
    assert_eq!(offset, 0, "at the bottom");
    let since: Vec<&Notice> = w.notices[told..].iter().filter(|n| matches!(n, Notice::Attached { .. } | Notice::Title(_))).collect();
    assert!(matches!(since[..], [Notice::Attached { name }, Notice::Title(title)] if name == "pane" && title.is_empty()), "{since:?}");
    let after = info_of(&cli.sessions(), "pane");
    assert_eq!((after.id, after.title.as_str(), after.status, after.ended), (id, "", None, None));

    cli.send(Request::numbered(id, Act::Clipboard("copied".into())));
    w.until("the clipboard", |n| matches!(n, Notice::Clipboard(t) if t == "copied").then_some(()));
    other.sessions();
    assert!(!other.notices.iter().any(|n| matches!(n, Notice::Clipboard(_))), "the owner's alone");
}

#[test]
fn a_session_whose_program_ended_is_respawned_and_the_new_programs_end_is_told() {
    let daemon = start("respawn-ended");
    let mut w = attached_to_program(&daemon, "pane");
    w.send(Request::Input(b"exit 3\n".to_vec()));
    w.until("the end", |n| matches!(n, Notice::Exited(Exit { code: Some(3) })).then_some(()));
    let mut cli = daemon.client();
    assert_eq!(info_of(&cli.sessions(), "pane").ended, Some(Exit { code: Some(3) }));
    respawn(&mut cli, "pane", &[&shell_program()]);
    w.until("the shell again", |n| matches!(n, Notice::Screen(s) if s.text().iter().any(|l| l.starts_with('$'))).then_some(()));
    assert_eq!(info_of(&cli.sessions(), "pane").ended, None);
    w.send(Request::Input(b"echo again-$((6*7))\n".to_vec()));
    w.until_text("again-42");
    w.send(Request::Input(b"exit 4\n".to_vec()));
    w.until("the new program's end", |n| matches!(n, Notice::Exited(Exit { code: Some(4) })).then_some(()));
    assert_eq!(info_of(&cli.sessions(), "pane").ended, Some(Exit { code: Some(4) }));
}

#[test]
fn a_respawn_whose_program_does_not_start_leaves_the_session_running() {
    let daemon = start("respawn-fails");
    let mut w = attached(&daemon, "pane");
    w.send(Request::Input(b"echo the-old-one\n".to_vec()));
    w.until_text("the-old-one");
    let mut cli = daemon.client();
    let missing = daemon.dir.join("nothing-here");
    respawn(&mut cli, "pane", &[missing.to_str().unwrap()]);
    let start = format!("could not start {} in pane: ", missing.display());
    cli.until("the refusal", |n| matches!(n, Notice::Error(e) if e.starts_with(&start)).then_some(()));
    w.send(Request::Input(b"echo still-$((6*7))\n".to_vec()));
    w.until_text("still-42");
    let text = w.screen.as_ref().unwrap().text();
    assert!(text.iter().any(|l| l == "the-old-one"), "{text:?}");
    assert_eq!(info_of(&cli.sessions(), "pane").ended, None);
    assert!(!w.notices.iter().any(|n| matches!(n, Notice::Exited { .. })));
}

#[test]
fn a_client_attached_as_bytes_goes_on_with_the_respawned_program() {
    let daemon = start("respawn-bytes");
    let mut w = attached(&daemon, "pane");
    w.send(Request::Input(b"echo the-old-one\n".to_vec()));
    w.until_text("the-old-one");
    let mut out = Outside::attach(&daemon, "pane", SIZE, None);
    out.until_like("the dump", &mut w, |s| s.text().iter().any(|l| l == "the-old-one"));
    let mut cli = daemon.client();
    respawn(&mut cli, "pane", &["sh", "-c", "echo the-new-one; exec sh"]);
    w.until_text("the-new-one");
    w.send(Request::Input(b"echo typed-$((6*7))\n".to_vec()));
    out.until_like("the new program's screen", &mut w, |s| s.text().iter().any(|l| l == "typed-42"));
    assert!(!out.text().iter().any(|l| l.contains("the-old-one")), "{:?}", out.text());
    assert_eq!(out.take(Duration::from_millis(100)), None, "the old program's end untold");
}

/// The program that said what its last lines are is gone: a silent one after it said nothing.
#[test]
fn what_a_program_said_its_last_lines_are_goes_with_it_when_it_is_respawned() {
    let daemon = start("respawn-said");
    let _w = attached(&daemon, "pane");
    let mut cli = daemon.client();
    let id = info_of(&cli.sessions(), "pane").id;
    cli.send(Request::numbered(id, Act::Say(vec!["said by the old one".into()])));
    assert_eq!(info_of(&cli.sessions(), "pane").tail, ["said by the old one"]);
    respawn(&mut cli, "pane", &["sleep", "60"]);
    assert_ne!(info_of(&cli.sessions(), "pane").tail, ["said by the old one"]);
}

#[test]
fn a_respawned_session_has_the_program_it_was_given_in_front_and_none_when_given_the_shell() {
    let daemon = start("respawn-program");
    let _w = attached(&daemon, "pane");
    let mut cli = daemon.client();
    assert_eq!(info_of(&cli.sessions(), "pane").program, None);
    respawn(&mut cli, "pane", &["sleep", "60"]);
    assert_eq!(info_of(&cli.sessions(), "pane").program.as_deref(), Some("sleep"), "though it writes nothing");
    respawn(&mut cli, "pane", &[]);
    assert_eq!(info_of(&cli.sessions(), "pane").program, None, "the shell");
}

/// The agent conversations and the time a hook told are the session's; the status and the
/// folder said are the program's.
#[test]
fn the_agent_conversations_stay_when_a_session_is_respawned() {
    let daemon = start("respawn-agents");
    let _w = attached(&daemon, "pane");
    let mut cli = daemon.client();
    let id = info_of(&cli.sessions(), "pane").id;
    let agent = Some((Some("/t.jsonl".to_owned()), Some("claude --resume a".to_owned())));
    let told = proto::Told {
        status: Some((proto::Activity::Busy, String::new())),
        by: proto::Teller::Hook,
        dir: Some("/r/wt".into()),
        agent,
        taken: false,
        background: None,
    };
    cli.send(Request::numbered(id, Act::SetStatus(told)));
    let before = info_of(&cli.sessions(), "pane");
    respawn(&mut cli, "pane", &["sleep", "60"]);
    let after = info_of(&cli.sessions(), "pane");
    assert_eq!((after.agents, after.hook_ms), (before.agents, before.hook_ms));
    assert_eq!((after.status, after.told, after.dir), (None, None, None));
}
