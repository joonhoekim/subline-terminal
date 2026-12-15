//! Sessions made under or beside another, and the panes of a window: `--parent`, `run --beside`,
//! `attach --beside` and `layout`.

use std::process::{Child, Output, Stdio};

use subline_terminal_proto::{
    Notice, Request,
    layout::{Dir, Mode, PaneNode, WindowLayout},
};
use subline_terminal_testkit::{daemon::Daemon, output};

use crate::helpers::{Cli, finish, id, listed, names, sleeper, start, text, window_on};

/// Session `ws`: its number.
fn ws(daemon: &Daemon) -> u64 {
    daemon.run(&["new", "-d", "ws"]).unwrap();
    id(daemon, "ws")
}

/// `OPTIONS -- PROGRAM`, the program one that runs on.
fn running<'a>(options: &[&'a str]) -> Vec<&'a str> {
    [options, &["--"], sleeper()].concat()
}

/// The error of `subline-terminal ARGS`, which makes no session `never`.
fn makes_none(daemon: &Daemon, args: &[&str]) -> String {
    let err = daemon.run(args).unwrap_err();
    assert!(!names(daemon).contains(&"never".to_owned()), "{args:?}");
    err
}

#[test]
fn a_session_is_made_under_the_parent_named() {
    let daemon = start("parent");
    let ws = ws(&daemon);
    assert_eq!(daemon.run(&running(&["run", "-d", "--parent", "ws", "--name", "ws-test"])), Ok("ws-test\n".into()));
    assert_eq!(daemon.run(&["new", "-d", "ws-shell", "--parent", "ws"]), Ok("ws-shell\n".into()));
    for name in ["ws-test", "ws-shell"] {
        assert_eq!(listed(&daemon, name)["parent"].as_u64(), Some(ws), "{name}");
    }
}

#[test]
fn nothing_is_made_under_a_parent_that_is_not_there_or_has_ended() {
    let daemon = start("parent-none");
    assert!(makes_none(&daemon, &["new", "-d", "--parent", "nope", "never"]).contains("no session nope"));
    let quick = if cfg!(windows) { &["cmd", "/c", "exit"][..] } else { &["true"] };
    daemon.run(&[&["run", "-d", "--name", "gone", "--"], quick].concat()).unwrap();
    daemon.run(&["wait", "gone", "--for", "ended", "--timeout", "10s"]).unwrap();
    assert!(makes_none(&daemon, &["new", "-d", "--parent", "gone", "never"]).contains("gone has ended"));
}

#[test]
fn a_session_run_beside_one_no_window_shows_is_made_under_it_and_said_not_shown() {
    let daemon = start("beside");
    let ws = ws(&daemon);
    for (name, place) in [("ws-dev", &[][..]), ("ws-log", &["--side", "right", "--size", "30%"])] {
        let args = running(&[&["run", "--beside", "--of", "ws", "--name", name], place].concat());
        let out = output(daemon.cli(&args).current_dir(&daemon.dir));
        assert!(out.status.success(), "{out:?}");
        assert_eq!(text(&out.stdout), format!("{name}\n"));
        assert!(text(&out.stderr).contains(&format!("{name} is not shown beside ws")), "{out:?}");
        assert_eq!(listed(&daemon, name)["parent"].as_u64(), Some(ws));
    }
}

#[test]
fn the_session_named_to_be_beside_wins_over_the_one_a_command_runs_in() {
    let daemon = start("beside-of");
    let ws = ws(&daemon);
    for name in ["shell", "other"] {
        daemon.run(&["new", "-d", name]).unwrap();
    }
    daemon.run_in(id(&daemon, "shell"), &["attach", "--of", "ws", "--beside", "other"]).unwrap();
    assert_eq!(listed(&daemon, "other")["parent"].as_u64(), Some(ws));
}

#[test]
fn nothing_is_made_or_shown_beside_a_session_that_is_not_there() {
    let daemon = start("beside-none");
    daemon.run(&["new", "-d", "other"]).unwrap();
    assert!(makes_none(&daemon, &running(&["run", "--beside", "--of", "nope", "--name", "never"])).contains("no session nope"));
    assert!(daemon.run(&["attach", "--beside", "--of", "nope", "other"]).unwrap_err().contains("no session nope"));
}

#[test]
fn a_side_and_a_size_are_read_before_anything_is_made() {
    let daemon = start("beside-place");
    ws(&daemon);
    daemon.run(&["new", "-d", "other"]).unwrap();
    let beside = ["run", "--beside", "--of", "ws", "--name", "never"];
    let below = makes_none(&daemon, &running(&[&beside[..], &["--side", "below", "--size", "12c"]].concat()));
    assert!(below.contains("--size 12c is columns"), "{below}");
    let up = makes_none(&daemon, &running(&[&beside[..], &["--side", "up"]].concat()));
    assert!(up.contains("no side up"), "{up}");
    assert!(daemon.run(&["attach", "--beside", "--of", "ws", "--side", "left", "--size", "0%", "other"]).unwrap_err().contains("no size 0%"));
}

#[test]
fn layout_with_no_session_to_ask_about_or_no_window_on_it_fails() {
    let daemon = start("layout-none");
    ws(&daemon);
    assert!(daemon.run(&["layout", "--of", "nope"]).unwrap_err().contains("no session nope"));
    for (args, of) in [(&["layout"][..], &["layout", "--json", "--of", "ws"][..]), (&["layout", "--arrange"], &["layout", "--arrange", "--of", "ws"])] {
        assert!(daemon.run(args).unwrap_err().contains("not run in a subline-terminal session"), "{args:?}");
        assert!(daemon.run(of).unwrap_err().contains("no window shows ws"), "{of:?}");
    }
}

/// `subline-terminal ARGS` run by a program in the session numbered `own`, or outside the
/// sessions, going on while a window answers it.
fn asking(daemon: &Daemon, own: Option<u64>, args: &[&str]) -> Child {
    let mut command = daemon.cli(args);
    if let Some(own) = own {
        command.env("SUBLINE_TERMINAL_ID", own.to_string());
    }
    command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()
}

/// What `layout ARGS` prints when the window on `ws` answers that it has two panes.
fn printed(name: &str, in_ws: bool, args: &[&str]) -> String {
    let daemon = start(name);
    let ws = ws(&daemon);
    let mut window = window_on(&daemon, "ws");
    let asked = asking(&daemon, in_ws.then_some(ws), &[&["layout"], args].concat());
    let ticket = window.until("asked", |n| if let Notice::TellLayout { ticket } = n { Some(*ticket) } else { None });
    let pane = |session: &str, cols, focused| PaneNode::Pane { session: session.into(), cols, rows: 24, focused };
    let root = PaneNode::Split { dir: Dir::Row, children: vec![(700, pane("ws", 80, true)), (300, pane("ws-dev", 33, false))] };
    window.send(Request::Layout { ticket, result: Ok(WindowLayout { mode: Mode::MasterStack, root }) });
    let out = finish(asked);
    assert!(out.status.success(), "{out:?}");
    text(&out.stdout)
}

#[test]
fn layout_prints_the_panes_of_the_window_that_shows_the_session() {
    assert_eq!(printed("layout", false, &["--of", "ws"]), "master-stack\nrow\n  70.0% ws 80x24 focused\n  30.0% ws-dev 33x24\n");
}

#[test]
fn layout_json_has_the_panes_of_the_window_that_shows_the_session_it_runs_in() {
    let printed: serde_json::Value = serde_json::from_str(&printed("layout-json", true, &["--json"])).unwrap();
    assert_eq!(printed["mode"], "master-stack");
    assert_eq!(printed["root"]["ratios"], serde_json::json!([0.7, 0.3]));
    assert_eq!(printed["root"]["children"][1], serde_json::json!({ "session": "ws-dev", "cols": 33, "rows": 24, "focused": false }));
}

/// How `layout ARGS` ends when the window on `ws`, asked to arrange its panes, answers `result`.
fn arranged(name: &str, args: &[&str], result: Result<WindowLayout, String>) -> Output {
    let daemon = start(name);
    let ws = ws(&daemon);
    let mut window = window_on(&daemon, "ws");
    let asked = asking(&daemon, Some(ws), &[&["layout"], args].concat());
    let ticket = window.until("asked to arrange", |n| if let Notice::Arrange { ticket } = n { Some(*ticket) } else { None });
    window.send(Request::Layout { ticket, result });
    finish(asked)
}

#[test]
fn layout_arrange_prints_the_panes_as_the_window_arranged_them() {
    let layout = WindowLayout { mode: Mode::Auto, root: PaneNode::Pane { session: "ws".into(), cols: 80, rows: 24, focused: true } };
    let out = arranged("arrange", &["--arrange"], Ok(layout));
    assert!(out.status.success(), "{out:?}");
    assert_eq!(text(&out.stdout), "auto\nws 80x24 focused\n");
}

#[test]
fn layout_arrange_says_why_the_window_did_not() {
    let out = arranged("arrange-refused", &["--json", "--arrange", "--of", "ws"], Err("no room".into()));
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(out.stdout.is_empty() && text(&out.stderr).contains("no room"), "{out:?}");
}
