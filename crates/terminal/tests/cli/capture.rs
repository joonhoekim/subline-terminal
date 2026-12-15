//! `capture` and `history`: a session's lines and the commands typed in it, read from outside.

use subline_terminal_proto::{Notice, Request, Size};
use subline_terminal_testkit::{
    daemon::{Client, Daemon},
    has_bash,
};

use crate::helpers::{Cli, start};

#[test]
fn capture_prints_all_a_session_shows_or_its_last_lines() {
    if !has_bash() {
        return;
    }
    let daemon = start("capture");
    daemon.bash_session("s", None);
    for line in ["echo one; echo two", "true"] {
        daemon.run(&["exec", "s", "--", line]).unwrap();
    }
    assert!(daemon.run(&["capture", "s"]).unwrap().contains("one\ntwo"));
    let last = daemon.run(&["capture", "s", "-n", "3"]).unwrap();
    assert_eq!(last.lines().count(), 3, "{last}");
    assert!(last.contains("true"), "{last}");
}

#[test]
fn history_prints_the_lines_typed_and_how_each_ended() {
    if !has_bash() {
        return;
    }
    let daemon = start("history");
    daemon.bash_session("s", None);
    let typed = ["echo one; echo two", "echo out; false", "true"];
    for line in typed {
        daemon.ended(&["exec", "s", "--", line]);
    }
    let history = daemon.run(&["history", "s"]).unwrap();
    let lines: Vec<&str> = history.lines().map(|l| l.rsplit('\t').next().unwrap()).collect();
    assert_eq!(lines, typed);
    assert!(history.lines().nth(1).unwrap().starts_with("1\t"), "{history}");
}

/// A session `s` 20 columns wide that has printed a line of two rows, one that fills its row,
/// and `next`; the client it has its size of.
fn narrow(daemon: &Daemon) -> Client {
    let mut narrow = daemon.client();
    let size = Size { cols: 20, rows: 24, cell_width: 10, cell_height: 20 };
    narrow.send(Request::New { name: Some("s".into()), size, cwd: None, command: Vec::new() });
    narrow.until_text("$");
    daemon.run(&["send", "s", "printf 'result: api: 2 files, 0 folders\\n01234567890123456789\\nnext\\n'\n"]).unwrap();
    narrow.until("the prompt under what it printed", |n| match n {
        Notice::Screen(s) => {
            let text = s.text();
            (s.cursor.row > 0 && text[s.cursor.row as usize - 1] == "next" && !text[s.cursor.row as usize].is_empty()).then_some(())
        }
        _ => None,
    });
    narrow
}

/// What `capture s ARGS` prints. The last line is the shell's prompt, a row and a line.
fn captured(daemon: &Daemon, args: &[&str]) -> Vec<String> {
    daemon.run(&[&["capture", "s"], args].concat()).unwrap().lines().map(str::to_owned).collect()
}

#[test]
fn capture_prints_a_line_a_narrow_session_wrapped_as_one_and_its_rows_when_asked() {
    let daemon = start("capture-lines");
    let _narrow = narrow(&daemon);
    let all = captured(&daemon, &[]);
    assert_eq!(all[all.len() - 4..all.len() - 1], ["result: api: 2 files, 0 folders", "01234567890123456789", "next"], "{all:?}");
    let rows = captured(&daemon, &["--rows"]);
    assert_eq!(rows[rows.len() - 5..rows.len() - 1], ["result: api: 2 files", ", 0 folders", "01234567890123456789", "next"], "{rows:?}");
}

#[test]
fn capture_counts_lines_however_many_rows_they_take_and_rows_when_asked() {
    let daemon = start("capture-count");
    let _narrow = narrow(&daemon);
    assert_eq!(captured(&daemon, &["-n", "3"])[..2], ["01234567890123456789", "next"], "the row filled to its end is a line");
    assert_eq!(captured(&daemon, &["-n", "4"])[0], "result: api: 2 files, 0 folders", "four lines are five rows");
    assert_eq!(captured(&daemon, &["--rows", "-n", "4"])[0], ", 0 folders", "with --rows it counts rows");
    assert_eq!(captured(&daemon, &["-n", "1000"]), captured(&daemon, &[]), "no more than there are");
}

#[test]
fn capture_says_what_is_wrong_with_what_it_is_asked() {
    let daemon = start("capture-wrong");
    daemon.run(&["new", "-d", "s"]).unwrap();
    assert!(daemon.run(&["capture", "nothing"]).unwrap_err().contains("no session nothing"));
    assert!(daemon.run(&["capture", "s", "--lines", "3"]).unwrap_err().contains("capture NAME [-n LINES] [--rows]"));
    assert!(daemon.run(&["capture", "s", "-n", "x"]).unwrap_err().contains("not a number of lines: x"));
}
