//! Clients attached as bytes: the session drawn in a terminal of the client's own.

use std::time::{Duration, Instant};

#[cfg(unix)]
use subline_terminal_proto::{self as proto, Exit, Size};
use subline_terminal_proto::{Notice, Request};

use super::helpers::*;

#[cfg(unix)]
#[test]
fn a_client_attached_as_bytes_draws_the_same_screen_in_a_terminal_of_its_own() {
    let daemon = start("bytes");
    let mut w = attached(&daemon, "b");
    w.send(Request::Input(b"printf '\\033]133;A\\007$ \\033]133;B\\007'; echo before\n".to_vec()));
    w.until_text("before");
    let mut out = Outside::attach(&daemon, "b", SIZE, None);
    out.until_like("the dump", &w.screen.clone().unwrap().text());

    w.send(Request::Input(b"printf '\\033]133;A\\007'; echo after; printf '\\033[1;31mred\\033[0m\\n'\n".to_vec()));
    w.until_text("red");
    out.until_like("the output after", &w.screen.clone().unwrap().text());
    let bytes = String::from_utf8_lossy(&out.bytes);
    assert!(!bytes.contains("subline-terminal:prompt"), "no prompt marks of our own: {bytes:?}");
    assert!(bytes.contains("\x1b]133;A\x07"), "the shell's own marks pass");

    // Its size is the session's once it has the keys; at a new size it is all sent again.
    let small = Size { cols: 50, rows: 10, ..SIZE };
    out.client.send(Request::Focus(true));
    out.client.send(Request::Resize(small));
    w.until("the new size", |n| matches!(n, Notice::Screen(s) if s.cols == 50).then_some(()));
    out.term.resize(alacritty_terminal::term::test::TermSize::new(50, 10));
    out.until_like("at the new size", &w.screen.clone().unwrap().text());

    // The program stays until a line is typed: both have drawn its screen by then.
    out.client.send(Request::Input(b"printf '\\033[?1049h\\033[Hfull screen'; read x; printf '\\033[?1049l'\n".to_vec()));
    w.until("the full-screen program", |n| matches!(n, Notice::Screen(s) if s.modes.alt_screen && s.text()[0] == "full screen").then_some(()));
    out.until_like("a full-screen program", &w.screen.clone().unwrap().text());
    out.client.send(Request::Input(b"\n".to_vec()));
    out.until_like("and back", &{
        w.until("the shell again", |n| matches!(n, Notice::Screen(s) if !s.modes.alt_screen).then_some(()));
        w.screen.clone().unwrap().text()
    });

    out.client.send(Request::Input(b"echo bye; exit 3\n".to_vec()));
    let mut ended = None;
    while ended.is_none() {
        ended = out.take(Duration::from_millis(50));
    }
    assert_eq!(ended, Some(Exit { code: Some(3) }));
    assert!(out.text().iter().any(|l| l == "bye"), "the last output before the end: {:?}", out.text());
}

#[cfg(unix)]
#[test]
fn a_client_attached_as_bytes_answers_the_programs_questions_while_it_has_the_session() {
    if !has_bash() {
        return;
    }
    let daemon = start("bytes-answers");
    let mut w = attached(&daemon, "q");
    let mut out = Outside::attach(&daemon, "q", SIZE, None);
    out.client.send(Request::Input(unanswered("\\033[c", "c")));
    w.until_text("<>");
    w.send(Request::Focus(true));
    w.send(Request::Input(answer("\\033[c", "c")));
    w.until_text("<[?6;4>");
}

#[cfg(unix)]
#[test]
fn a_client_attached_as_bytes_gets_the_graphics_commands_and_blanks_for_pictures_put_before() {
    if !has_bash() {
        return;
    }
    let daemon = start("bytes-pictures");
    let mut w = attached(&daemon, "b");
    w.send(Request::Input(format!("printf '\\033_Ga=T,f=32,s=2,v=1,i=5,c=3,q=2;{RED_GREEN}\\033\\\\'; echo before\n").into_bytes()));
    w.until("the picture and the text after", |n| {
        matches!(n, Notice::Screen(s) if s.images.len() == 1 && s.text().iter().any(|l| l.ends_with("before"))).then_some(())
    });
    let mut out = Outside::attach(&daemon, "b", SIZE, None);
    let blanked: Vec<String> =
        w.screen.clone().unwrap().text().iter().map(|l| l.replace(proto::IMAGE_CELL, " ").replace(|c| proto::image::number(c).is_some(), "")).collect();
    out.until_like("the dump", &blanked);
    assert!(blanked.iter().any(|l| l == "   before"), "{blanked:?}");
    assert!(!String::from_utf8_lossy(&out.bytes).contains(proto::IMAGE_CELL));

    // The terminal outside has the session: it draws the pictures, and it answers.
    out.client.send(Request::Input(format!("printf '\\033_Ga=T,f=32,s=2,v=1,i=6;{BLUE_WHITE}\\033\\\\'; echo after\n").into_bytes()));
    w.until("the second picture", |n| matches!(n, Notice::Screen(s) if s.images.len() == 2 && s.text().iter().any(|l| l.ends_with("after"))).then_some(()));
    out.take(Duration::from_millis(200));
    let bytes = String::from_utf8_lossy(&out.bytes).into_owned();
    assert!(bytes.contains(&format!("\x1b_Ga=T,f=32,s=2,v=1,i=6;{BLUE_WHITE}\x1b\\")), "the command as it came: {bytes:?}");
    assert!(!bytes.contains(proto::IMAGE_CELL));
    out.client.send(Request::Input(unanswered("\\033_Ga=q,i=31,f=24,s=1,v=1;AAAA\\033\\\\\\\\", "\\\\\\\\")));
    w.until_text("<>");
}

#[test]
fn attaching_as_bytes_makes_the_session_when_asked_and_only_then() {
    let daemon = start("bytes-create");
    let mut c = daemon.client();
    c.send(Request::AttachBytes { name: "nope".into(), size: SIZE, cwd: None });
    c.until("no such session", |n| matches!(n, Notice::Error(_)).then_some(()));
    let mut out = Outside::attach(&daemon, "made", SIZE, Some(daemon.dir.clone()));
    out.client.send(Request::Input(line("echo made-$((6*7))", "echo made-4^2")));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !out.text().iter().any(|l| l.contains("made-42")) {
        assert!(Instant::now() < deadline, "{:?}", out.text());
        out.take(Duration::from_millis(50));
    }
    let list = c.sessions();
    assert_eq!((list[0].name.as_str(), list[0].attached), ("made", 1));
}
