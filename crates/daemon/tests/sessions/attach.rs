//! Windows on a session: one comes to what another left, and the one that used it last owns it,
//! with its size, the keys and the clipboard.

use subline_terminal_proto::{Act, Notice, Request, SessionId, Size};
use subline_terminal_testkit::poll;

use super::helpers::*;

#[test]
fn a_session_outlives_its_window_and_shows_the_same_screen_again() {
    let daemon = start("outlive");
    let mut a = daemon.client();
    a.send(Request::New { name: Some("work".into()), size: SIZE, cwd: None, command: Vec::new() });
    a.until("attached", |n| matches!(n, Notice::Attached { name } if name == "work").then_some(()));
    a.send(Request::Input(line("echo hello-$((6*7))", "echo hello-4^2")));
    a.until_text("hello-42");
    drop(a);

    let mut b = daemon.client();
    // The daemon may greet the next connection before it sees that the other closed.
    let list = poll("the window gone", || {
        let list = b.sessions();
        if list.iter().all(|s| s.attached == 0) { Ok(list) } else { Err(format!("{list:?}")) }
    });
    assert_eq!(list.len(), 1);
    assert_eq!((list[0].name.as_str(), list[0].attached, list[0].ended), ("work", 0, None));
    b.send(Request::Attach { name: "work".into(), size: SIZE });
    b.until_text("hello-42");
    b.send(Request::Input(line("echo again", "echo again")));
    b.until_text("again");
}

#[test]
fn a_window_that_comes_to_a_session_gets_its_title() {
    let daemon = start("title");
    let mut a = attached(&daemon, "titled");
    a.send(Request::Input(printf(&daemon, "\\033]2;the-title\\007")));
    a.until("the title", |n| matches!(n, Notice::Title(t) if t == "the-title").then_some(()));
    let mut b = attached(&daemon, "other");
    b.send(Request::Attach { name: "titled".into(), size: SIZE });
    b.until("its title", |n| matches!(n, Notice::Title(t) if t == "the-title").then_some(()));
}

#[test]
fn osc_52_reaches_the_window_and_notifications_too() {
    let daemon = start("osc");
    let mut a = attached(&daemon, "o");
    a.send(Request::Input(printf(&daemon, "\\033]52;c;aGVsbG8=\\007")));
    a.until("the clipboard", |n| matches!(n, Notice::Clipboard(t) if t == "hello").then_some(()));
    a.send(Request::Input(printf(&daemon, "\\033]777;notify;Claude;waiting\\033\\\\")));
    a.until("the notification", |n| matches!(n, Notice::Notify { title, body } if title == "Claude" && body == "waiting").then_some(()));
    a.send(Request::Input(printf(&daemon, "\\033]9;done\\007")));
    a.until("iTerm2's", |n| matches!(n, Notice::Notify { title, body } if title.is_empty() && body == "done").then_some(()));
}

#[test]
fn the_window_that_used_a_session_last_has_its_size() {
    let daemon = start("owner");
    let mut wide = attached(&daemon, "s");
    let small = Size { cols: 40, rows: 12, ..SIZE };
    let mut narrow = daemon.client();
    narrow.send(Request::Attach { name: "s".into(), size: small });
    narrow.until("narrow, attached last", |n| matches!(n, Notice::Screen(s) if s.cols == 40).then_some(()));
    wide.send(Request::Resize(SIZE));
    // Answered after the resize on the same connection: the daemon has it.
    wide.sessions();
    narrow.send(Request::Input(cols()));
    narrow.until("still the narrow window's", |n| match n {
        Notice::Screen(s) => s.text().iter().any(|l| l == "40").then_some(()),
        _ => None,
    });
    wide.send(Request::Focus(true));
    wide.send(Request::Input(cols()));
    wide.until("the wide window's once it has the keys", |n| match n {
        Notice::Screen(s) => s.text().iter().any(|l| l == "80").then_some(()),
        _ => None,
    });
    let used = wide.sessions()[0].used_ms;
    assert!(used > 0);
    wide.send(Request::Detach);
    narrow.until("the one left has its size", |n| matches!(n, Notice::Screen(s) if s.cols == 40).then_some(()));
}

#[cfg(unix)]
#[test]
fn a_window_sees_the_size_another_gave_its_session_though_the_program_draws_nothing() {
    let daemon = start("resized");
    let mut owner = daemon.client();
    owner.send(Request::New { name: Some("s".into()), size: SIZE, cwd: None, command: vec!["sleep".into(), "30".into()] });
    owner.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    let mut other = daemon.client();
    other.send(Request::Attach { name: "s".into(), size: SIZE });
    other.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    owner.send(Request::Focus(true));
    owner.send(Request::Resize(Size { cols: 50, rows: 10, ..SIZE }));
    other.until("the owner's new size", |n| matches!(n, Notice::Screen(s) if (s.cols, s.rows) == (50, 10)).then_some(()));
}

#[cfg(unix)]
#[test]
fn the_program_hears_when_the_windows_showing_it_have_the_keys_and_losing_them_takes_nothing() {
    let daemon = start("focus-out");
    let mut wide = attached(&daemon, "s");
    let small = Size { cols: 40, rows: 12, ..SIZE };
    let mut narrow = daemon.client();
    narrow.send(Request::Attach { name: "s".into(), size: small });
    narrow.until("narrow, attached last", |n| matches!(n, Notice::Screen(s) if s.cols == 40).then_some(()));
    narrow.send(Request::Input(b"printf '\\033[?1004hready\\n'; cat -v\n".to_vec()));
    narrow.until_text("ready");
    wide.send(Request::Focus(true));
    wide.until("told focus came, at the wide size", |n| match n {
        Notice::Screen(s) => (s.cols == 80 && s.text().iter().any(|l| l.contains("^[[I"))).then_some(()),
        _ => None,
    });
    // Each answered on its connection before the next is sent: the daemon has it.
    narrow.send(Request::Focus(true));
    narrow.sessions();
    wide.send(Request::Focus(false));
    wide.sessions();
    narrow.send(Request::Focus(false));
    narrow.until("told focus went once no window has the keys", |n| match n {
        Notice::Screen(s) => s.text().iter().any(|l| l.contains("^[[O")).then_some(()),
        _ => None,
    });
    let screen = narrow.screen.as_ref().unwrap();
    assert!(screen.text().iter().any(|l| l == "^[[I^[[O"), "told only of changes: {:?}", screen.text());
    assert_eq!(screen.cols, 40, "the narrow window's, which had the keys last; losing them took nothing");
}

#[test]
fn text_for_the_clipboard_goes_to_the_window_that_owns_the_session() {
    let daemon = start("clipboard");
    let mut owner = attached(&daemon, "lead");
    let mut other = daemon.client();
    other.send(Request::Attach { name: "lead".into(), size: SIZE });
    other.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    owner.send(Request::Input(line("echo typed", "echo typed")));
    let id = info_of(&owner.sessions(), "lead").id;
    let mut cli = daemon.client();
    cli.send(Request::numbered(id, Act::Clipboard("copied 한글".into())));
    owner.until("the clipboard", |n| matches!(n, Notice::Clipboard(t) if t == "copied 한글").then_some(()));
    other.sessions();
    assert!(!other.notices.iter().any(|n| matches!(n, Notice::Clipboard(_))), "the owner's alone");
    cli.send(Request::numbered(SessionId(999), Act::Clipboard(String::new())));
    cli.until("no such session", |n| matches!(n, Notice::Error(e) if e == "no session numbered 999").then_some(()));
}
