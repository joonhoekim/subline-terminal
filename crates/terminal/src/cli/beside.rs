//! `run --beside` and `attach --beside`: a session shown in a pane beside the session the
//! command runs in, or the one `--of` names, by the window that shows that one. The command's
//! connection never shows a session itself, so it takes no session's size. `layout`: the panes of
//! that window.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use subline_terminal_proto::{
    self as proto, Act, Notice, Request, SessionId, Target,
    layout::{PaneNode, Place, WindowLayout},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// How long the window's answer is waited for.
const WAIT: Duration = Duration::from_secs(5);

/// The place `--side` and `--size` ask for, read before anything is made: none without a side.
pub fn place(side: Option<&str>, size: Option<&str>) -> Result<Option<Place>> {
    Ok(side.map(|side| Place::read(side, size)).transpose()?)
}

/// A new session of `command`, by `name` if given, shown beside this one or session `of` (at
/// `place` when given); its name is printed.
pub fn run(name: Option<String>, command: Vec<String>, focus: bool, of: Option<&str>, place: Option<Place>) -> Result<()> {
    // Its environment is this program's, as a program it starts would have.
    let mut daemon = proto::client::connect_or_start(&super::session_env())?;
    let beside = beside(&mut daemon, of)?;
    let name = start(&mut daemon, name, std::env::current_dir().ok(), Some(command))?;
    let shown = show(&mut daemon, beside, &name, focus, place)?;
    report(&name, of, shown)
}

/// Session `name` shown beside this one or session `of` (at `place` when given); its name is
/// printed.
pub fn attach(name: &str, focus: bool, of: Option<&str>, place: Option<Place>) -> Result<()> {
    let mut daemon = super::connect()?;
    let beside = beside(&mut daemon, of)?;
    let shown = show(&mut daemon, beside, name, focus, place)?;
    report(name, of, shown)
}

/// The session to show beside: the one `of` names, which must be there, else the one this runs
/// in.
fn beside(daemon: &mut proto::Stream, of: Option<&str>) -> Result<Option<SessionId>> {
    let Some(of) = of else { return Ok(proto::env::own_session()) };
    let list = super::status::sessions(daemon)?;
    let session = list.iter().find(|s| s.name == of).ok_or_else(|| format!("no session {of}"))?;
    Ok(Some(session.id))
}

/// A new session of `command` (a program and its arguments; none: the shell) in `cwd` and the
/// environment the connection was told, by `name` if given, which the connection leaves at
/// once: attached, it would own the session and the window's pane would not. Its name.
pub fn start(daemon: &mut proto::Stream, name: Option<String>, cwd: Option<PathBuf>, command: Option<Vec<String>>) -> Result<String> {
    let size = proto::Size { cols: 80, rows: 24, cell_width: 0, cell_height: 0 };
    let request = Request::New { name, size, cwd, command: command.unwrap_or_default() };
    proto::write(daemon, &request)?;
    let name = loop {
        match proto::read::<Notice>(daemon)? {
            Some(Notice::Error(err)) => return Err(err.into()),
            Some(Notice::Attached { name }) => break name,
            Some(_) => {}
            None => return Err("the daemon hung up".into()),
        }
    };
    proto::write(daemon, &Request::Detach)?;
    Ok(name)
}

/// Asks for session `name` beside session `of` (the one this runs in), at `place` when given,
/// and waits for the window's answer: shown, or why not. Not shown, it stays in the list all the
/// same: that is no failure.
pub fn show(daemon: &mut proto::Stream, of: Option<SessionId>, name: &str, focus: bool, place: Option<Place>) -> Result<std::result::Result<(), String>> {
    let Some(of) = of else {
        // Of a session there is, as the daemon would say.
        let list = super::status::sessions(daemon)?;
        if !list.iter().any(|s| s.name == name) {
            return Err(format!("no session {name}").into());
        }
        return Ok(Err(format!("not run in a subline-terminal session (no ${})", proto::env::ID_VAR)));
    };
    proto::write(daemon, &Request::named(name, Act::ShowBeside { of, focus, place }))?;
    answer(daemon, |notice| match notice {
        Notice::Shown { result, .. } => Some(result),
        _ => None,
    })
}

/// The window's answer, as `pick` takes it from the notices that come, waited for up to `WAIT`:
/// what it said, or why there is none. The daemon's refusal is an error.
fn answer<T>(daemon: &mut proto::Stream, pick: impl Fn(Notice) -> Option<std::result::Result<T, String>>) -> Result<std::result::Result<T, String>> {
    let until = Instant::now() + WAIT;
    let late = || Ok(Err("no window answered in time".to_owned()));
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return late();
        }
        daemon.set_read_timeout(Some(left))?;
        let notice = proto::read::<Notice>(daemon);
        daemon.set_read_timeout(None)?;
        match notice {
            // A notice cut short by the time out: nothing more is read on this connection.
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => return late(),
            Ok(Some(Notice::Error(err))) => return Err(err.into()),
            Ok(Some(notice)) => {
                if let Some(answered) = pick(notice) {
                    return Ok(answered);
                }
            }
            Ok(None) => return Ok(Err("the daemon restarted before a window answered".into())),
            Err(e) => return Ok(Err(format!("the daemon went before a window answered: {e}"))),
        }
    }
}

/// The name printed, and why it is not shown on stderr.
fn report(name: &str, of: Option<&str>, shown: std::result::Result<(), String>) -> Result<()> {
    if let Err(why) = shown {
        let beside = of.unwrap_or("this session");
        eprintln!("subline-terminal: {name} is not shown beside {beside}: {why}");
    }
    println!("{name}");
    Ok(())
}

/// The panes of the window that shows this session or session `of`, as `--beside` would choose
/// that window: an indented tree, or JSON. No window, or no answer, is a failure.
pub fn layout(of: Option<&str>, as_json: bool) -> Result<()> {
    let target = match of {
        Some(name) => Target::Name(name.to_owned()),
        None => Target::Id(
            proto::env::own_session().ok_or_else(|| format!("not run in a subline-terminal session (no ${}): name one with --of", proto::env::ID_VAR))?,
        ),
    };
    let mut daemon = super::connect()?;
    proto::write(&mut daemon, &Request::Session(target, Act::Layout))?;
    let layout = answer(&mut daemon, |notice| match notice {
        Notice::Layout(result) => Some(result),
        _ => None,
    })??;
    if as_json {
        println!("{}", json!({ "mode": layout.mode.name(), "root": node_json(&layout.root) }));
    } else {
        print!("{}", tree(&layout));
    }
    Ok(())
}

/// The layout as lines: its mode, then a node to a line, each child two spaces in after its
/// split and led by its share.
fn tree(layout: &WindowLayout) -> String {
    fn node(n: &PaneNode, depth: usize, share: Option<u16>, out: &mut String) {
        out.push_str(&"  ".repeat(depth));
        if let Some(share) = share {
            out.push_str(&format!("{:.1}% ", f64::from(share) / 10.0));
        }
        match n {
            PaneNode::Pane { session, cols, rows, focused } => {
                out.push_str(&format!("{session} {cols}x{rows}{}\n", if *focused { " focused" } else { "" }));
            }
            PaneNode::Split { dir, children } => {
                out.push_str(dir.name());
                out.push('\n');
                for (share, child) in children {
                    node(child, depth + 1, Some(*share), out);
                }
            }
        }
    }
    let mut out = format!("{}\n", layout.mode.name());
    node(&layout.root, 0, None, &mut out);
    out
}

fn node_json(node: &PaneNode) -> Value {
    match node {
        PaneNode::Pane { session, cols, rows, focused } => json!({ "session": session, "cols": cols, "rows": rows, "focused": focused }),
        PaneNode::Split { dir, children } => json!({
            "split": dir.name(),
            "ratios": children.iter().map(|(share, _)| f64::from(*share) / 1000.0).collect::<Vec<_>>(),
            "children": children.iter().map(|(_, c)| node_json(c)).collect::<Vec<_>>(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use proto::layout::{Dir, Mode};

    use super::*;

    #[test]
    fn a_layout_is_a_tree_of_lines_and_a_nested_object() {
        let pane = |name: &str, cols, rows, focused| PaneNode::Pane { session: name.into(), cols, rows, focused };
        let stack = PaneNode::Split { dir: Dir::Column, children: vec![(500, pane("w1", 59, 19, false)), (500, pane("w2", 59, 19, false))] };
        let layout =
            WindowLayout { mode: Mode::MasterStack, root: PaneNode::Split { dir: Dir::Row, children: vec![(667, pane("lead", 120, 40, true)), (333, stack)] } };
        assert_eq!(tree(&layout), "master-stack\nrow\n  66.7% lead 120x40 focused\n  33.3% column\n    50.0% w1 59x19\n    50.0% w2 59x19\n");
        let json = node_json(&layout.root);
        assert_eq!(json["split"], "row");
        assert_eq!(json["ratios"], json!([0.667, 0.333]));
        assert_eq!(json["children"][0], json!({ "session": "lead", "cols": 120, "rows": 40, "focused": true }));
        assert_eq!(json["children"][1]["children"][1]["session"], "w2");
        assert_eq!(tree(&WindowLayout { mode: Mode::Bsp, root: pane("one", 80, 24, true) }), "bsp\none 80x24 focused\n");
    }
}
