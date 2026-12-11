//! Sessions shown beside another, and the panes of a window: `run --beside`, `attach --beside`
//! and `layout`.

use subline_terminal_proto::{
    Notice, Request, Size, Ticket,
    layout::{Dir, Mode, PaneNode, WindowLayout},
};
use subline_terminal_testkit::{
    daemon::{Client, Daemon},
    output,
};

use crate::helpers::{Cli, listed, start};

#[test]
fn a_program_outside_the_sessions_names_the_parent_and_the_session_beside() {
    let daemon = start("outside");
    #[cfg(unix)]
    let (sleep, quick) = (["sleep", "30"].as_slice(), ["true"].as_slice());
    #[cfg(windows)]
    let (sleep, quick) = (["ping", "-n", "30", "127.0.0.1"].as_slice(), ["cmd", "/c", "exit"].as_slice());
    let names = || daemon.run(&["ls"]).unwrap().lines().filter_map(|l| l.split('\t').next().map(str::to_owned)).collect::<Vec<_>>();
    daemon.run(&["new", "-d", "ws"]).unwrap();
    let ws = listed(&daemon, "ws")["id"].as_u64().unwrap();

    assert_eq!(daemon.run(&[["run", "-d", "--parent", "ws", "--name", "ws-test", "--"].as_slice(), sleep].concat()), Ok("ws-test\n".into()));
    assert_eq!(daemon.run(&["new", "-d", "ws-shell", "--parent", "ws"]), Ok("ws-shell\n".into()));
    for name in ["ws-test", "ws-shell"] {
        assert_eq!(listed(&daemon, name)["parent"].as_u64(), Some(ws), "{name}");
    }
    assert!(daemon.run(&["new", "-d", "--parent", "nope", "never"]).unwrap_err().contains("no session nope"));
    assert!(!names().contains(&"never".to_owned()), "nothing is made under no session");
    daemon.run(&[["run", "-d", "--name", "gone", "--"].as_slice(), quick].concat()).unwrap();
    daemon.run(&["wait", "gone", "--for", "ended", "--timeout", "10s"]).unwrap();
    assert!(daemon.run(&["new", "-d", "--parent", "gone"]).unwrap_err().contains("gone has ended"));

    // Beside a session no window shows: it is made, under that session, and said not shown.
    let out = output(daemon.cli(&[["run", "--beside", "--of", "ws", "--name", "ws-dev", "--"].as_slice(), sleep].concat()).current_dir(&daemon.dir));
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "ws-dev\n");
    assert!(String::from_utf8_lossy(&out.stderr).contains("ws-dev is not shown beside ws"), "{out:?}");
    assert_eq!(listed(&daemon, "ws-dev")["parent"].as_u64(), Some(ws));
    // In a session, --of wins over the session it runs in.
    daemon.run(&["new", "-d", "other"]).unwrap();
    let shell = listed(&daemon, "ws-shell")["id"].as_u64().unwrap();
    let out = output(daemon.cli(&["attach", "--of", "ws", "--beside", "other"]).env("SUBLINE_TERMINAL_ID", shell.to_string()));
    assert!(out.status.success(), "{out:?}");
    assert_eq!(listed(&daemon, "other")["parent"].as_u64(), Some(ws));
    let out = output(&mut daemon.cli(&[["run", "--beside", "--of", "nope", "--name", "never", "--"].as_slice(), sleep].concat()));
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("no session nope"), "{out:?}");
    assert!(!names().contains(&"never".to_owned()), "nothing is made beside no session");
    assert!(daemon.run(&["attach", "--beside", "--of", "nope", "other"]).unwrap_err().contains("no session nope"));

    // A side and a size are read before anything is made.
    let out =
        output(&mut daemon.cli(&[["run", "--beside", "--of", "ws", "--side", "below", "--size", "12c", "--name", "never", "--"].as_slice(), sleep].concat()));
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("--size 12c is columns"), "{out:?}");
    let out = output(&mut daemon.cli(&[["run", "--beside", "--of", "ws", "--side", "up", "--name", "never", "--"].as_slice(), sleep].concat()));
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("no side up"), "{out:?}");
    assert!(!names().contains(&"never".to_owned()), "nothing is made where it cannot go");
    assert!(daemon.run(&["attach", "--beside", "--of", "ws", "--side", "left", "--size", "0%", "other"]).unwrap_err().contains("no size 0%"));
    let out =
        output(&mut daemon.cli(&[["run", "--beside", "--of", "ws", "--side", "right", "--size", "30%", "--name", "ws-log", "--"].as_slice(), sleep].concat()));
    assert!(out.status.success() && String::from_utf8_lossy(&out.stderr).contains("ws-log is not shown beside ws"), "{out:?}");
}

/// `layout` asks the window that shows the session for its panes and prints them; with no
/// window, or no session to ask about, it fails.
#[test]
fn layout_prints_the_panes_of_the_window_that_shows_the_session() {
    let daemon = start("layout");
    daemon.run(&["new", "-d", "ws"]).unwrap();
    let ws = listed(&daemon, "ws")["id"].as_u64().unwrap();
    assert!(daemon.run(&["layout"]).unwrap_err().contains("not run in a subline-terminal session"));
    assert!(daemon.run(&["layout", "--of", "nope"]).unwrap_err().contains("no session nope"));
    assert!(daemon.run(&["layout", "--json", "--of", "ws"]).unwrap_err().contains("no window shows ws"));

    let mut window = window_on(&daemon, "ws");
    let pane = |session: &str, cols, focused| PaneNode::Pane { session: session.into(), cols, rows: 24, focused };
    let root = PaneNode::Split { dir: Dir::Row, children: vec![(700, pane("ws", 80, true)), (300, pane("ws-dev", 33, false))] };
    let layout = WindowLayout { mode: Mode::MasterStack, root };
    let ask = |args: &[&str], in_ws: bool| {
        let mut command = daemon.cli(args);
        if in_ws {
            command.env("SUBLINE_TERMINAL_ID", ws.to_string());
        }
        command.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap()
    };
    let answer = |window: &mut Client| {
        let ticket = window.until("asked", |n| if let Notice::TellLayout { ticket } = n { Some(*ticket) } else { None });
        window.send(Request::Layout { ticket, result: Ok(layout.clone()) });
    };

    let json = ask(&["layout", "--json"], true);
    answer(&mut window);
    let out = json.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let printed: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(printed["mode"], "master-stack");
    assert_eq!(printed["root"]["ratios"], serde_json::json!([0.7, 0.3]));
    assert_eq!(printed["root"]["children"][1], serde_json::json!({ "session": "ws-dev", "cols": 33, "rows": 24, "focused": false }));
    let lines = ask(&["layout", "--of", "ws"], false);
    answer(&mut window);
    let out = lines.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout), "master-stack\nrow\n  70.0% ws 80x24 focused\n  30.0% ws-dev 33x24\n", "{out:?}");
}

/// `layout --arrange` asks the window to arrange its panes, and prints them as they are then or
/// why it did not.
#[test]
fn layout_arrange_has_the_window_arrange_its_panes() {
    let daemon = start("arrange");
    daemon.run(&["new", "-d", "ws"]).unwrap();
    let ws = listed(&daemon, "ws")["id"].as_u64().unwrap();
    assert!(daemon.run(&["layout", "--arrange"]).unwrap_err().contains("not run in a subline-terminal session"));
    assert!(daemon.run(&["layout", "--arrange", "--of", "ws"]).unwrap_err().contains("no window shows ws"));

    let mut window = window_on(&daemon, "ws");
    let ask = |args: &[&str]| {
        let mut command = daemon.cli(args);
        command.env("SUBLINE_TERMINAL_ID", ws.to_string()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        command.spawn().unwrap()
    };
    let asked = |window: &mut Client| -> Ticket { window.until("asked to arrange", |n| if let Notice::Arrange { ticket } = n { Some(*ticket) } else { None }) };

    let arranged = ask(&["layout", "--arrange"]);
    let ticket = asked(&mut window);
    let layout = WindowLayout { mode: Mode::Auto, root: PaneNode::Pane { session: "ws".into(), cols: 80, rows: 24, focused: true } };
    window.send(Request::Layout { ticket, result: Ok(layout) });
    let out = arranged.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "auto\nws 80x24 focused\n");

    let refused = ask(&["layout", "--json", "--arrange", "--of", "ws"]);
    let ticket = asked(&mut window);
    window.send(Request::Layout { ticket, result: Err("no room".into()) });
    let out = refused.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(out.stdout.is_empty() && String::from_utf8_lossy(&out.stderr).contains("no room"), "{out:?}");
}

/// A client that shows session `name`, as a window's pane does.
fn window_on(daemon: &Daemon, name: &str) -> Client {
    let mut window = daemon.client();
    window.send(Request::Attach { name: name.into(), size: Size { cols: 80, rows: 24, cell_width: 0, cell_height: 0 } });
    window.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    window
}
