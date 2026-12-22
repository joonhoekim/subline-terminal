//! What a client is shown of a session: the view back in its history, the rows that changed and
//! rows as text, lines unwrapped, a look without attaching, and the history cleared.

use std::time::{Duration, Instant};

use subline_terminal_proto::{self as proto, Act, Notice, Request};
#[cfg(windows)]
use subline_terminal_testkit::wait;

use super::helpers::*;

#[test]
fn a_client_scrolls_through_history_on_its_own() {
    let daemon = start("scroll");
    let mut a = daemon.client();
    a.send(new_session(None, Vec::new()));
    a.send(Request::Input(hundred()));
    a.until_text("line-100");
    a.send(Request::Scroll { offset: 60, above: 0 });
    a.until("history", |n| match n {
        Notice::Screen(s) if s.offset == 60 => Some(()),
        _ => None,
    });
    let text = a.screen.as_ref().unwrap().text();
    assert!(text.iter().any(|l| l == "line-30"), "{text:?}");
    assert!(!a.screen.as_ref().unwrap().cursor.visible, "the cursor is below what is shown");
}

#[test]
fn a_view_back_in_the_history_stays_while_output_comes() {
    let daemon = start("still");
    let mut a = daemon.client();
    a.send(new_session(None, Vec::new()));
    a.send(Request::Input(hundred()));
    a.until_text("line-100");
    a.send(Request::Scroll { offset: 60, above: 1 });
    a.until("history", |n| matches!(n, Notice::Screen(s) if s.offset == 60).then_some(()));
    let before = a.screen.as_ref().unwrap();
    assert_eq!((before.above, before.rows), (1, SIZE.rows + 1), "a line above the view");
    let seen = before.text();
    a.send(Request::Input(line("seq 1 10", "for /l %i in (1,1,10) do @echo %i")));
    a.until("more output", |n| matches!(n, Notice::Screen(s) if s.offset > 60).then_some(()));
    assert_eq!(a.screen.as_ref().unwrap().text(), seen, "the same lines shown");
}

#[test]
fn rows_are_read_as_text_with_whether_their_line_goes_on() {
    let daemon = start("rows");
    let mut a = attached(&daemon, "a");
    let long = "x".repeat(SIZE.cols as usize + 5);
    a.send(Request::Input(printf(&daemon, &format!("one\\n{long}\\ntwo\\n"))));
    a.until_line("two");
    // The whole screen, from its top row to its bottom one.
    a.send(Request::TextRows { top: SIZE.rows as usize - 1, bottom: 0 });
    let rows = a.until("the rows", |n| if let Notice::TextRows(rows) = n { Some(rows.clone()) } else { None });
    assert_eq!(rows.len(), SIZE.rows as usize);
    let seen: Vec<(&str, bool)> = rows.iter().map(|(text, on)| (text.trim_end(), *on)).collect();
    let one = seen.iter().position(|row| *row == ("one", false)).expect("the row of one");
    assert_eq!(seen[one + 1..one + 4], [(&long[..SIZE.cols as usize], true), ("xxxxx", false), ("two", false)]);
    a.send(Request::TextRows { top: 100_000, bottom: 99_999 });
    assert!(a.until("rows past the history", |n| if let Notice::TextRows(rows) = n { Some(rows.len()) } else { None }) <= 1);
}

#[test]
fn after_the_first_screen_only_changed_rows_go() {
    let daemon = start("rows-changed");
    let mut a = attached(&daemon, "r");
    a.send(Request::Input(line("echo one-line", "echo one-line")));
    a.until_text("one-line");
    // Read off the wire, as `until` turns rows into screens.
    let mut b = daemon.client();
    b.send(Request::Attach { name: "r".into(), size: SIZE });
    b.until_text("one-line");
    b.send(Request::Input(line("echo two", "echo two")));
    let mut whole = 0;
    let mut parts = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline && !b.screen.as_ref().is_some_and(|s| s.text().iter().any(|l| l == "two")) {
        match proto::read::<Notice>(&mut b.stream) {
            Ok(Some(Notice::Screen(s))) => {
                whole += 1;
                b.screen = Some(s);
            }
            Ok(Some(Notice::Rows(r))) => {
                parts.push(r.rows.len());
                let mut s = b.screen.clone().unwrap();
                assert!(s.apply(r));
                b.screen = Some(s);
            }
            _ => {}
        }
    }
    assert_eq!(whole, 0, "no whole screens once one was sent");
    assert!(!parts.is_empty() && parts.iter().all(|&n| n <= 4), "a few rows each time: {parts:?}");
}

#[test]
fn unwrapped_lines_are_joined_and_a_view_back_stays_still() {
    let daemon = start("unwrap");
    let mut a = attached(&daemon, "u");
    a.send(Request::Unwrap(true));
    let long = "x".repeat(200);
    a.send(Request::Input(line(&format!("seq 1 20; printf '%s\\n' {long}; seq 1 60"), &format!("echo {long}& for /l %i in (1,1,60) do @echo %i"))));
    a.until_line("60");
    // With the lines before it the long line is in the middle of the view, wherever a line the
    // shell writes of its own comes (macOS's sh, now and then, of a child it started). cmd has
    // it at the top, a line left out before its prompt.
    let offset = if cfg!(windows) { 39 } else { 49 };
    a.send(Request::Scroll { offset, above: 0 });
    let back = a.until("looking back", |n| match n {
        Notice::Screen(s) if s.offset == offset => Some((s.text(), s.cols)),
        _ => None,
    });
    let (back, cols) = back;
    assert!(back.contains(&long) && cols >= 200, "the long line whole: {back:?}");
    a.send(Request::Input(line("seq 100 130", "for /l %i in (100,1,130) do @echo %i")));
    a.until("more output, the view still", |n| match n {
        Notice::Screen(s) if s.offset > offset => {
            assert_eq!(s.text(), back);
            Some(())
        }
        _ => None,
    });
}

#[test]
fn a_session_is_peeked_at_without_attaching_and_back_up_its_history() {
    let daemon = start("peek");
    let mut a = attached(&daemon, "busy");
    a.send(Request::Input(hundred()));
    a.until("the prompt under the lines", |n| match n {
        Notice::Screen(s) => {
            let text = s.text();
            (text.iter().any(|l| l == "line-100") && s.cursor.visible && text.get(s.cursor.row as usize).is_some_and(|l| l == "$")).then_some(())
        }
        _ => None,
    });
    let mut b = daemon.client();
    let mut peek = |offset| {
        b.send(Request::named("busy", Act::Peek { offset, rows: 5 }));
        b.until("a peek", |n| match n {
            Notice::Peek { screen, .. } => Some(screen.clone().expect("the session is there")),
            _ => None,
        })
    };
    let now = peek(0);
    // cmd leaves a line out before its prompt, and starts with its banner.
    #[cfg(unix)]
    let (last, back_line, first) = (["line-99", "line-100", "$"], "line-51", ["for i in", "$"]);
    #[cfg(windows)]
    let (last, back_line, first) = (["line-100", "", "$"], "line-52", ["Microsoft Windows"]);
    assert_eq!(now.text()[2..], last, "the last lines, not the blank rows under them");
    assert!(now.cursor.visible && now.cursor.row == 4);
    let back = peek(50);
    assert_eq!((back.offset, back.text()[4].as_str()), (50, back_line));
    assert!(!back.cursor.visible);
    let top = peek(10_000);
    assert_eq!((top.offset, top.history), (top.history, top.history), "clamped to the history");
    let top = top.text();
    let began = top.iter().find(|l| !l.is_empty()).expect("a row with text");
    assert!(first.iter().any(|f| began.starts_with(f)), "the first row with text: {top:?}");
    assert!(!daemon.client().sessions().iter().any(|s| s.attached > 1), "peeking attaches nothing");
    b.send(Request::named("nothing", Act::Peek { offset: 0, rows: 5 }));
    b.until("no session", |n| matches!(n, Notice::Peek { screen: None, .. }).then_some(()));
}

// Windows' console draws the rows itself, and whether a row wrapped is as it tells it.
#[cfg(unix)]
#[test]
fn a_line_longer_than_a_narrow_session_is_read_as_one_line_and_a_row_filled_to_its_end_as_its_own() {
    let daemon = start("joined");
    let mut a = daemon.client();
    a.send(Request::New { name: Some("narrow".into()), size: proto::Size { cols: 20, ..SIZE }, cwd: None, command: Vec::new() });
    a.until_text("$");
    let mut b = daemon.client();
    b.send(Request::Subscribe);
    a.send(Request::Input(printf(&daemon, "result: api: 2 files, 0 folders\\n01234567890123456789\\nnext\\n")));
    a.until_line("next");
    b.send(Request::named("narrow", Act::Peek { offset: 0, rows: 5 }));
    let seen = b.until("a peek", |n| match n {
        Notice::Peek { screen, .. } => Some(screen.clone().expect("the session is there")),
        _ => None,
    });
    assert_eq!(seen.text(), ["result: api: 2 files", ", 0 folders", "01234567890123456789", "next", "$"], "the rows, 20 columns wide");
    assert_eq!(seen.lines(), ["result: api: 2 files, 0 folders", "01234567890123456789", "next", "$"], "the full row is not joined to the next");
    let last = ["result: api: 2 files, 0 folders", "01234567890123456789", "next"];
    b.send(Request::List);
    b.until("its last lines", |n| matches!(n, Notice::Sessions(s) if s[0].tail.ends_with(&last.map(String::from))).then_some(()));
}

// Windows' console moves what a program printed past the marks it passes on: see PowerShell's below.
#[cfg(unix)]
#[test]
fn clearing_the_history_keeps_the_prompt_at_the_top() {
    let daemon = start("clear");
    let mut a = daemon.client();
    a.send(new_session(None, Vec::new()));
    a.send(Request::Input(b"for i in $(seq 1 100); do echo line-$i; done; printf '\\033]133;A\\007kept\\n'\n".to_vec()));
    a.until("history", |n| match n {
        Notice::Screen(s) if s.history > 0 && s.text().iter().any(|l| l == "kept") => Some(()),
        _ => None,
    });
    a.send(Request::ClearHistory);
    a.until("cleared", |n| match n {
        Notice::Screen(s) if s.history == 0 => Some(()),
        _ => None,
    });
    let text = a.screen.as_ref().unwrap().text();
    assert_eq!(text[0], "kept", "{text:?}");
    assert_eq!(text[1], "$", "{text:?}");
    assert!(text[2..].iter().all(|l| l.is_empty()), "{text:?}");
    a.send(Request::Input(b"echo after\n".to_vec()));
    a.until_text("after");
}

#[test]
fn without_a_prompt_clearing_the_history_keeps_the_cursors_line() {
    let daemon = start("clear-plain");
    let mut a = daemon.client();
    a.send(new_session(None, Vec::new()));
    a.send(Request::Input(hundred()));
    a.until_text("line-100");
    a.send(Request::ClearHistory);
    // Windows' console may draw its screen blank before it draws the cursor's line again.
    a.until("cleared", |n| match n {
        Notice::Screen(s) if s.history == 0 && s.text().first().is_some_and(|l| !l.is_empty()) => Some(()),
        _ => None,
    });
    let text = a.screen.as_ref().unwrap().text();
    assert_eq!(text[0], "$", "{text:?}");
    assert!(text[1..].iter().all(|l| l.is_empty()), "{text:?}");
}

#[cfg(windows)]
#[test]
fn on_windows_clearing_the_history_keeps_powershells_prompt_at_the_top() {
    let daemon = start("clear-powershell");
    let mut a = powershell(&daemon, "ps", &daemon.dir);
    a.send(Request::Input(b"1..100 | % { \"line-$_\" }\r".to_vec()));
    a.until("history", |n| match n {
        Notice::Screen(s) if s.history > 0 && s.text().iter().any(|l| l == "line-100") => Some(()),
        _ => None,
    });
    wait("the prompt after", || {
        a.send(Request::Prompts);
        a.until("the prompts", |n| match n {
            Notice::Prompts(p) => Some(p.first() == Some(&0)),
            _ => None,
        })
        .then_some(())
    });
    a.send(Request::ClearHistory);
    a.until("cleared", |n| match n {
        Notice::Screen(s) if s.history == 0 => Some(()),
        _ => None,
    });
    let text = a.screen.as_ref().unwrap().text();
    assert!(text[0].starts_with("PS ") && text[1..].iter().all(|l| l.is_empty()), "{text:?}");
}

/// The rows of history the client is told of, once `text` is on the last of its screen.
#[cfg(unix)]
fn history_after(client: &mut Client, input: &str, text: &str) -> usize {
    client.send(Request::Input(format!("{input}\n").into_bytes()));
    client.until_line(text);
    client.screen.as_ref().unwrap().history
}

#[cfg(unix)]
#[test]
fn a_history_set_smaller_leaves_a_session_the_rows_it_has_and_larger_it_grows() {
    let daemon = start_with_program("history", "scroll.history = 200\n", "unused", "");
    let config = daemon.dir.join("subline-terminal/config.toml");
    let mut a = attached(&daemon, "a");
    assert_eq!(history_after(&mut a, "seq 1000; echo one-end", "one-end"), 200);
    let set = |rows: u32| {
        std::fs::write(&config, format!("scroll.history = {rows} # {rows}\n")).unwrap();
    };
    set(1000);
    subline_terminal_testkit::wait("the larger history", || (history_after(&mut a, "seq 1000; echo two-end", "two-end") == 1000).then_some(()));
    set(100);
    let mut b = daemon.client();
    subline_terminal_testkit::wait("the smaller history", || {
        make(&mut b, None, Vec::new());
        (history_after(&mut b, "seq 1000; echo new-end", "new-end") == 100).then_some(())
    });
    assert_eq!(history_after(&mut a, "seq 50; echo three-end", "three-end"), 1000, "no row it had is dropped for the setting");
    a.send(Request::ClearHistory);
    a.until("cleared", |n| matches!(n, Notice::Screen(s) if s.history == 0).then_some(()));
    assert_eq!(history_after(&mut a, "seq 1000; echo four-end", "four-end"), 100);
}

#[cfg(unix)]
#[test]
fn a_reset_clears_the_modes_a_program_left_and_nothing_else() {
    let daemon = start("reset");
    let mut a = attached(&daemon, "a");
    let left = "\\033[?2004hkept\\033]2;title\\007\\033[?1049h\\033[?1003h\\033[?1006h\\033[?1016h\\033[>5u\\033[?1h\\033[5;8r\\033[?25l";
    a.send(Request::Input(printf(&daemon, left)));
    let modes = a.until("the modes left", |n| if let Notice::Screen(s) = n { (s.modes.sgr_pixels && s.modes.app_cursor).then_some(s.modes) } else { None });
    assert!(modes.alt_screen && modes.mouse && modes.kitty != 0);
    a.send(Request::named("a", Act::Reset));
    a.until("the reset", |n| if let Notice::Screen(s) = n { (!s.modes.alt_screen).then_some(()) } else { None });
    let screen = a.screen.clone().unwrap();
    assert_eq!(screen.modes, subline_terminal_proto::Modes { bracketed_paste: true, ..Default::default() });
    assert!(screen.cursor.visible);
    assert!(screen.text().iter().any(|l| l.contains("kept")), "{:?}", screen.text());
    assert_eq!(a.sessions()[0].title, "title");
    a.send(Request::Input(b"clear; seq 40; echo end\n".to_vec()));
    a.until_line("end");
    assert_eq!(a.screen.as_ref().unwrap().text()[0], "19", "the whole screen scrolls again");
}
