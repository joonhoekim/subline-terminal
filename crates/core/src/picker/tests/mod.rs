use subline_terminal_proto::{Activity, Exit, SessionId};

use super::*;

mod buttons;
mod choosing;
mod ending;
mod groups;
mod marks;
mod order;
mod pages;
mod refusals;
mod rows;

const ENDED: Option<Exit> = Some(Exit { code: None });

fn session(name: &str, attached: u32, ended: Option<Exit>) -> SessionInfo {
    SessionInfo {
        name: name.into(),
        title: format!("{name}'s title"),
        attached,
        ended,
        active_ms: 0,
        used_ms: 0,
        unseen: false,
        bell: false,
        cwd: None,
        program: None,
        id: SessionId(0),
        status: None,
        notified_ms: 0,
        progress: None,
        parent: None,
        tail: Vec::new(),
        folded: false,
        pid: None,
        dir: None,
        said_ms: None,
        told: None,
        hook_ms: None,
        agents: Vec::new(),
        locks: Vec::new(),
        permissions: Vec::new(),
        taken_ms: None,
        background: None,
        muted: false,
        out_of_memory: false,
    }
}

fn key(p: &mut Picker, sym: Keysym, text: Option<&str>, ctrl: bool, shift: bool) -> Option<Choice> {
    let event = Key { keysym: sym, utf8: text.map(str::to_owned) };
    p.key(&event, &Modifiers { ctrl, shift, ..Default::default() })
}

fn typing(p: &mut Picker, text: &str) {
    for c in text.chars() {
        key(p, Keysym::new(c as u32), Some(&c.to_string()), false, false);
    }
}

fn picker() -> Picker {
    let mut p = Picker::over("main");
    p.set_sessions(vec![session("old", 0, Some(Exit { code: Some(0) })), session("main", 1, None), session("build", 0, None)]);
    p
}

fn side(p: &Picker) -> Vec<String> {
    p.side_screen(30, 20, true).text()
}

/// The (row, col) of the first cell of `text` on the list.
fn find(p: &Picker, text: &str) -> (usize, usize) {
    let lines = side(p);
    let row = lines.iter().position(|l| l.contains(text)).unwrap_or_else(|| panic!("no {text:?} in {lines:#?}"));
    (row, width(&lines[row][..lines[row].find(text).unwrap()]))
}

/// `main`, `build` and `more` running and `old` ended, their ids 1 to 4.
fn numbered() -> Picker {
    let mut p = Picker::default();
    let list = [("main", None), ("build", None), ("old", ENDED), ("more", None)];
    p.set_sessions(list.iter().zip(1..).map(|((name, ended), id)| SessionInfo { id: SessionId(id), ..session(name, 0, *ended) }).collect());
    p
}

/// What a key or a drag asks of the daemon: session `id`'s parent changed from `was` to `now`,
/// and its place before session `before` (`Some(None)`: the end).
fn moved(id: u64, parent: Option<(Option<u64>, Option<u64>)>, before: Option<Option<u64>>) -> Option<Moved> {
    let id_of = |n: Option<u64>| n.map(SessionId);
    Some(Moved { id: SessionId(id), parent: parent.map(|(was, now)| (id_of(was), id_of(now))), before: before.map(id_of) })
}

/// `lead` with `a` and `b` under it and `x` under `a`, then `solo`: ids 1 to 5.
fn grouped() -> Picker {
    let mut p = Picker::default();
    p.set_sessions(crate::tree::tests::listed(&["lead", "a<lead", "x<a", "b<lead", "solo"]));
    p
}

/// The characters of column `col` of the sidebar, 30 × 60, in `rows`.
fn column(p: &Picker, col: usize, rows: std::ops::Range<usize>) -> String {
    let lines = p.side_screen(30, 60, true).text();
    lines[rows].iter().map(|l| l.chars().nth(col).unwrap()).collect()
}
