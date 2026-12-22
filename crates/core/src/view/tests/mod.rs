//! The view without a window: input in, what it asks of the window and the daemon out. The
//! daemon is the other end of a socket pair, read here.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use subline_terminal_proto::{
    self as proto, Color, Cursor, CursorShape, Exit, Modes, Notice, Request, Screen,
    env::SessionEnv,
    remote::{
        Again, Refusal, Signs,
        ask::Talk,
        upload::{Content, Progress, Trouble},
    },
};

use super::{context::Line, *};
use crate::tui::Canvas;

mod asking;
mod clipboard;
mod connections;
mod dragging;
mod embedded;
mod even;
mod failures;
mod far;
mod fingers;
mod flows;
mod folding;
mod ime;
mod keyboard;
mod layouts;
mod long_lines;
mod lost;
mod machines;
mod on_screen;
mod page_picks;
mod pages;
mod panels;
mod presence;
mod probing;
mod raise;
mod roles;
mod sending;
mod session_actions;
mod session_list;
mod sessions;
mod sizing;
mod slc;
mod splits;
mod stack_below;
mod start;
mod taking_keys;
mod taking_presses;
mod to_window;
mod topbar;
mod uploads;
mod views;

struct Rig {
    view: View,
    /// The modifiers held, which the rig sends with each key and pointer event as a window does.
    held: Modifiers,
    /// The daemon's ends of the window's connections, in the order they were opened: the
    /// window's own first, then the pane's.
    daemon: Rc<RefCell<Vec<proto::Stream>>>,
    /// How many connections the daemon takes in all, when it is to refuse the ones past them.
    takes: Rc<Cell<Option<usize>>>,
    /// The environment each connection was opened with, in the order they were opened.
    envs: Rc<RefCell<Vec<SessionEnv>>>,
    /// The machines whose connections the window let go.
    let_go: Rc<RefCell<Vec<String>>>,
    far: Rc<RefCell<Far>>,
}

/// How another machine answers a window whose connection was lost, and what was asked of it.
#[derive(Default)]
struct Far {
    /// What the next tries come to, in order; not reached once they run out.
    answers: std::collections::VecDeque<Result<Option<Duration>, Refusal>>,
    /// Each try, whether the user asked for it.
    tries: Vec<bool>,
    signs: Signs,
    /// What ssh asks as the next machine is reached: `SSH_ASKPASS_PROMPT` and what it says.
    asks: Vec<(&'static str, &'static str)>,
    answered: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    /// That ssh ends when this says so, answered or not.
    ends: Option<std::sync::mpsc::Receiver<()>>,
    /// What the next copies come to, in order.
    copies: std::collections::VecDeque<Result<Vec<String>, Trouble>>,
    /// The names of the files of each copy, and the largest size it takes.
    sent: Vec<(Vec<String>, u64)>,
    progress: Vec<std::sync::Arc<Progress>>,
    /// What was asked of the machine's files and ports, and what the next come to, in order.
    asked: Vec<conn::FarAsk>,
    comes: std::collections::VecDeque<conn::FarCame>,
    /// The machine's ports, when they changed.
    ports: Option<proto::remote::ports::Ports>,
}

/// Connections that are socket pairs, the daemon's ends kept for the test; none past `takes`.
/// The daemon is `machine`'s, when it is another machine's.
struct Pairs {
    daemon: Rc<RefCell<Vec<proto::Stream>>>,
    takes: Rc<Cell<Option<usize>>>,
    envs: Rc<RefCell<Vec<SessionEnv>>>,
    machine: Option<String>,
    let_go: Rc<RefCell<Vec<String>>>,
    far: Rc<RefCell<Far>>,
}

impl Connector for Pairs {
    fn connect(&mut self, _: ConnKind, env: &SessionEnv) -> std::io::Result<proto::Stream> {
        if self.takes.get().is_some_and(|most| self.daemon.borrow().len() >= most) {
            return Err(std::io::ErrorKind::ConnectionRefused.into());
        }
        let (ours, theirs) = proto::Stream::pair()?;
        theirs.set_read_timeout(Some(Duration::from_millis(200)))?;
        self.daemon.borrow_mut().push(theirs);
        self.envs.borrow_mut().push(env.clone());
        Ok(ours)
    }

    fn client_of_running_daemon(&self, _: &std::path::Path) -> Option<std::path::PathBuf> {
        None
    }

    fn machine(&self) -> Option<String> {
        self.machine.clone()
    }

    fn machines(&self) -> Vec<String> {
        vec!["box".into(), "me@lab".into()]
    }

    /// A machine named `unreached` is not reached, saying so; any other is, once what its ssh
    /// asks is answered.
    fn reacher(&self, host: &str, talk: Talk) -> Box<dyn FnOnce() -> Result<(), String> + Send> {
        let mut far = self.far.borrow_mut();
        let (asks, answers, ends) = (std::mem::take(&mut far.asks), far.answered.clone(), far.ends.take());
        if !asks.is_empty() {
            return Box::new(move || {
                for (hint, said) in asks {
                    let (program, window) = proto::Stream::pair().unwrap();
                    if let Some(ends) = &ends {
                        let mut program = program;
                        for (tag, words) in [(0u8, hint), (0, said)] {
                            std::io::Write::write_all(&mut program, &[&[tag][..], &(words.len() as u32).to_le_bytes(), words.as_bytes()].concat()).unwrap();
                        }
                        talk.hear(window).unwrap();
                        let _ = ends.recv();
                        return Err("ssh went".to_owned());
                    }
                    let program = std::thread::spawn(move || proto::remote::ask::ask(program, hint, said));
                    talk.hear(window).unwrap();
                    let answer = program.join().unwrap().map_err(|_| "no answer".to_owned())?;
                    answers.lock().unwrap().push(String::from_utf8(answer).unwrap());
                }
                Ok(())
            });
        }
        let answer = if host.contains("unreached") { Err(format!("ssh could not reach {host}")) } else { Ok(()) };
        Box::new(move || answer)
    }

    fn let_go(&self, host: &str) {
        self.let_go.borrow_mut().push(host.to_owned());
    }

    fn attacher(&self, host: &str, count: usize, talk: Option<Talk>) -> Box<dyn FnOnce() -> Result<Again, Refusal> + Send> {
        let mut far = self.far.borrow_mut();
        far.tries.push(talk.is_some());
        let answer = far.answers.pop_front().unwrap_or_else(|| Err(Refusal::Unreached(format!("no route to {host}"))));
        let again = answer.map(|up| {
            let (streams, theirs): (Vec<_>, Vec<_>) = (0..count).map(|_| proto::Stream::pair().unwrap()).unzip();
            for stream in &theirs {
                stream.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
            }
            self.daemon.borrow_mut().extend(theirs);
            Again { streams, up }
        });
        Box::new(move || again)
    }

    fn sender(&self, _: &str, files: Vec<Content>, limit: u64, progress: std::sync::Arc<Progress>) -> Box<dyn FnOnce() -> Result<Vec<String>, Trouble> + Send> {
        let mut far = self.far.borrow_mut();
        far.sent.push((files.iter().map(Content::name).collect(), limit));
        far.progress.push(progress);
        let came = far.copies.pop_front().unwrap_or(Err(Trouble::Cancelled));
        Box::new(move || came)
    }

    fn asker(&self, _: Option<String>, ask: conn::FarAsk, _: std::sync::Arc<Progress>) -> Box<dyn FnOnce() -> conn::FarCame + Send> {
        let mut far = self.far.borrow_mut();
        far.asked.push(ask);
        let came = far.comes.pop_front().unwrap_or(conn::FarCame::Stopped(Ok(())));
        Box::new(move || came)
    }

    fn ports(&self, _: &str, _: &mut Option<(std::time::SystemTime, u64)>) -> Option<proto::remote::ports::Ports> {
        self.far.borrow_mut().ports.take()
    }

    fn signs(&self, _: &str) -> Signs {
        self.far.borrow().signs.clone()
    }
}

impl Rig {
    /// A window with the session alone, its list collapsed.
    fn new(start: Start) -> Self {
        Self::with(start, alone())
    }

    /// A window with the list beside the session.
    fn sided(start: Start) -> Self {
        Self::with(start, config::Config { topbar: false, ..Default::default() })
    }

    fn with(start: Start, config: config::Config) -> Self {
        Self::able(start, config, Abilities::default())
    }

    fn able(start: Start, config: config::Config, abilities: Abilities) -> Self {
        let mut rig = Self::not_scaled(start, config, abilities);
        rig.view.set_scale(2.0);
        rig
    }

    /// A window that has not been given a size or a scale yet.
    fn not_scaled(start: Start, config: config::Config, abilities: Abilities) -> Self {
        Self::on(None, start, config, abilities)
    }

    /// A window on machine `host`'s daemon, with its topbar and no list.
    fn on_machine(host: &str, start: Start) -> Self {
        let mut rig = Self::on(Some(host.into()), start, config::Config { sidebar: false, ..Default::default() }, Abilities::default());
        rig.view.set_scale(2.0);
        rig
    }

    fn on(machine: Option<String>, start: Start, config: config::Config, abilities: Abilities) -> Self {
        let (daemon, takes, envs) = (Rc::new(RefCell::new(Vec::new())), Rc::new(Cell::new(None)), Rc::new(RefCell::new(Vec::new())));
        let let_go = Rc::new(RefCell::new(Vec::new()));
        let far = Rc::new(RefCell::new(Far::default()));
        let connector = Pairs { daemon: daemon.clone(), takes: takes.clone(), envs: envs.clone(), machine, let_go: let_go.clone(), far: far.clone() };
        let mut view = View::new(start, config, Box::new(connector), abilities, (800, 400)).unwrap();
        view.slc.program = None;
        Self { view, daemon, takes, envs, let_go, far, held: Modifiers::default() }
    }

    /// The modifiers held from now on.
    fn hold(&mut self, modifiers: Modifiers) {
        self.held = modifiers;
        self.view.modifiers_changed(modifiers);
    }

    fn key(&mut self, key: &Key) {
        self.view.key(key, self.held);
    }

    fn key_repeat(&mut self, key: &Key) {
        self.view.key_repeat(key, self.held);
    }

    fn key_release(&mut self, key: &Key) {
        self.view.key_release(key, self.held);
    }

    fn pointer(&mut self, at: (f64, f64), kind: Pointer) {
        self.view.pointer(at, kind, self.held);
    }

    /// The requests sent on connection `i` (in the order opened) since the last look, but that
    /// it is a window's, which every one is told to be, and used ([`Self::sent_on`]).
    fn requests_on(&mut self, i: usize) -> Vec<Request> {
        self.sent_on(i).into_iter().filter(|r| !matches!(r, Request::Notifies | Request::Window(_) | Request::Present(_) | Request::Visible(_))).collect()
    }

    /// As [`Self::requests_on`], every one.
    fn sent_on(&mut self, i: usize) -> Vec<Request> {
        let mut out = Vec::new();
        let mut daemon = self.daemon.borrow_mut();
        let Some(stream) = daemon.get_mut(i) else { return out };
        stream.set_nonblocking(true).unwrap();
        while let Ok(Some(request)) = proto::read::<Request>(stream) {
            out.push(request);
        }
        stream.set_nonblocking(false).unwrap();
        out
    }

    /// The requests sent on every connection since the last look, a connection's after the
    /// one's opened before it.
    fn requests(&mut self) -> Vec<Request> {
        let opened = self.daemon.borrow().len();
        (0..opened).flat_map(|i| self.requests_on(i)).collect()
    }

    /// What the window asked of the daemon and of the platform so far, dropped.
    fn drain(&mut self) {
        self.requests();
        self.view.effects();
    }

    fn inputs(&mut self) -> Vec<Vec<u8>> {
        self.requests().into_iter().filter_map(|r| if let Request::Input(bytes) = r { Some(bytes) } else { None }).collect()
    }

    /// A notice on the focused pane's connection.
    fn notice(&mut self, notice: Notice) {
        let conn = self.view.pane().conn.id();
        self.view.notice(conn, notice);
    }

    /// A notice on the window's own connection.
    fn window(&mut self, notice: Notice) {
        let conn = self.view.conns.window.id();
        self.view.notice(conn, notice);
    }

    /// A frame drawn, for what drawing it tells.
    fn frame(&mut self) {
        self.view.frame(&mut scene::Atlas::default(), &mut Nowhere);
    }

    /// A session attached, showing `rows`.
    fn attached(&mut self, rows: &[&str], modes: Modes) {
        self.view.set_size((800, 400));
        self.notice(Notice::Attached { name: "s".into() });
        self.notice(Notice::Screen(screen(rows, modes)));
        self.drain();
    }
}

/// The settings of a window with the session alone: no list beside it, no topbar.
fn alone() -> config::Config {
    config::Config { sidebar: false, topbar: false, ..Default::default() }
}

/// The settings of a window with the session alone, in master stack.
fn master_stack() -> config::Config {
    config::Config { layout: panes::Mode::MasterStack, ..alone() }
}

fn screen(rows: &[&str], modes: Modes) -> Screen {
    let cols = 20;
    let mut canvas: Canvas<()> = Canvas::new(cols, rows.len());
    for (i, row) in rows.iter().enumerate() {
        canvas.put(i, 0..cols, row, Color::Foreground, Color::Background, 0);
    }
    let cursor = Cursor { col: 0, row: rows.len() as u16 - 1, shape: CursorShape::Block, visible: true, blinking: false };
    Screen {
        cols: cols as u16,
        rows: rows.len() as u16,
        cells: canvas.cells,
        cursor,
        modes,
        offset: 0,
        history: 0,
        above: 0,
        links: vec![],
        scrolled: 0,
        images: vec![],
    }
}

/// An atlas texture that keeps nothing.
struct Nowhere;

impl scene::Texture for Nowhere {
    fn upload(&mut self, _: i32, _: i32, _: i32, _: i32, _: &[u8]) {}
    fn clear(&mut self) {}
}

fn key(c: char) -> Key {
    Key { keysym: Keysym::new(c as u32), utf8: Some(c.to_string()) }
}

fn ctrl_shift() -> Modifiers {
    Modifiers { ctrl: true, shift: true, ..Modifiers::default() }
}

fn info(name: &str) -> proto::SessionInfo {
    proto::SessionInfo {
        name: name.into(),
        title: String::new(),
        attached: 0,
        ended: None,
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

/// A session `s` attached beside the list, which has `s` and `names` in it.
fn beside_sidebar(names: &[&str]) -> Rig {
    let mut rig = Rig::sided(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    let mut all = vec![proto::SessionInfo { attached: 1, ..info("s") }];
    all.extend(names.iter().map(|n| info(n)));
    rig.window(Notice::Sessions(all));
    rig.drain();
    rig
}

fn attach_asked(requests: &[Request]) -> Option<String> {
    requests.iter().find_map(|r| if let Request::Attach { name, .. } = r { Some(name.clone()) } else { None })
}

fn press_key(rig: &mut Rig, sym: Keysym) {
    rig.key(&Key { keysym: sym, utf8: None });
}

fn moves(requests: &[Request]) -> Vec<(u64, Option<u64>)> {
    requests
        .iter()
        .filter_map(|r| if let Request::Session(proto::Target::Id(id), Act::Move { before }) = r { Some((id.0, before.map(|b| b.0))) } else { None })
        .collect()
}

/// The parents asked for: each session's id and its new parent's.
fn parents(requests: &[Request]) -> Vec<(u64, Option<u64>)> {
    requests
        .iter()
        .filter_map(|r| if let Request::Session(proto::Target::Id(id), Act::SetParent(p)) = r { Some((id.0, p.map(|p| p.0))) } else { None })
        .collect()
}

/// The middle of a rectangle of buffer pixels, as a surface point.
fn middle(rig: &Rig, r: Rect) -> (f64, f64) {
    let s = rig.view.shared.scale;
    ((r.x + r.w / 2.0) as f64 / s, (r.y + r.h / 2.0) as f64 / s)
}

fn redraws(rig: &mut Rig) -> usize {
    rig.view.effects().into_iter().filter(|e| matches!(e, Effect::Redraw)).count()
}

fn asked(rig: &mut Rig) -> Vec<u32> {
    rig.requests().into_iter().filter_map(|r| if let Request::Image { id } = r { Some(id) } else { None }).collect()
}

/// The end heard of the last work done on a thread of its own, as the window's reader tells it.
fn work_ends(rig: &mut Rig) {
    let (id, stream) =
        rig.view.effects().into_iter().rev().find_map(|e| if let Effect::Listen(id, s) = e { Some((id, s)) } else { None }).expect("work under way");
    let (sender, incoming) = std::sync::mpsc::channel();
    crate::window::listen(id, stream, move |_, event| drop(sender.send(event)));
    assert!(incoming.recv_timeout(Duration::from_secs(10)).unwrap().is_none());
    rig.view.heard(id, None);
}

impl Rig {
    /// A second pane at the right of the first, showing session `name`; the first keeps the keys.
    fn beside(&mut self, name: &str, rows: &[&str]) -> PaneId {
        let view = &mut self.view;
        let id = PaneId(view.panes.next);
        view.panes.next += 1;
        let conn = view.conns.open_pane(&SessionEnv::default(), &mut view.shared.out).unwrap();
        let heard = conn.id();
        view.panes.all.insert(id, Pane::new(conn, false));
        let first = panes::Node::Pane(view.panes.focus);
        view.panes.tree = panes::Layout::with_root(
            panes::Mode::MasterStack,
            panes::Node::Split { dir: panes::Dir::Row, children: vec![(0.5, first), (0.5, panes::Node::Pane(id))] },
        );
        view.notice(heard, Notice::Attached { name: name.into() });
        view.notice(heard, Notice::Screen(screen(rows, Modes::default())));
        self.drain();
        id
    }
}

/// A window on session `s`, the first split's hint taken as shown unless `hint`.
fn panes_rig(hint: bool) -> Rig {
    panes_in(Rig::new(Start::New(None)), hint)
}

/// As `panes_rig`, in master stack.
fn stack_rig() -> Rig {
    panes_in(Rig::with(Start::New(None), master_stack()), false)
}

/// `rig` with its own state file, which says the first split's hint was shown unless `hint`, and
/// a session attached.
fn panes_in(mut rig: Rig, hint: bool) -> Rig {
    static MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let made = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let state = config::path().with_file_name(format!("state-{made}.toml"));
    if !hint {
        std::fs::write(&state, "split_hint = true\n").unwrap();
    }
    rig.view.state_file = state;
    rig.attached(&["$ "], Modes::default());
    rig
}

/// The focused pane split with the key, the new pane's connection told the folder and the
/// session started there: the index of that connection.
fn split_by_key(rig: &mut Rig, name: &str) -> usize {
    rig.hold(ctrl_shift());
    rig.key(&key('D'));
    rig.hold(Modifiers::default());
    assert!(rig.requests().contains(&Request::Cwd), "the folder asked of the focused pane's session");
    rig.notice(Notice::Cwd(Some(std::env::temp_dir())));
    let opened = rig.daemon.borrow().len() - 1;
    rig.notice(Notice::Attached { name: name.into() });
    rig.notice(Notice::Screen(screen(&["$ "], Modes::default())));
    opened
}

fn closed(rig: &Rig, i: usize) -> bool {
    let mut daemon = rig.daemon.borrow_mut();
    let stream = &mut daemon[i];
    stream.set_nonblocking(true).unwrap();
    let eof = matches!(proto::read::<Request>(stream), Ok(None));
    stream.set_nonblocking(false).unwrap();
    eof
}

fn kept(requests: &[Request]) -> Vec<proto::SavedLayout> {
    requests.iter().find_map(|r| if let Request::KeepLayouts(batch) = r { Some(batch.clone()) } else { None }).unwrap_or_default()
}

/// A window of three panes in master stack, each on a connection of its own: the panes in front
/// order, and the places of their connections.
fn three_panes() -> (Rig, [PaneId; 3], [usize; 3]) {
    three_panes_in(stack_rig())
}

/// `rig` split twice by the key, each new pane on a connection of its own: the panes in front
/// order, and the places of their connections.
fn three_panes_in(mut rig: Rig) -> (Rig, [PaneId; 3], [usize; 3]) {
    let first = rig.view.panes.focus;
    let two = split_by_key(&mut rig, "t");
    let second = rig.view.panes.focus;
    let three = split_by_key(&mut rig, "u");
    let third = rig.view.panes.focus;
    rig.drain();
    (rig, [first, second, third], [1, two, three])
}

fn tile_of(rig: &Rig, id: PaneId) -> panes::Tile {
    *rig.view.arrangement().tile(id)
}

/// A surface point `fx` of the way along pane `id`'s header, its middle down.
fn on_header(rig: &Rig, id: PaneId, fx: f32) -> (f64, f64) {
    let h = tile_of(rig, id).header.unwrap();
    let s = rig.view.shared.scale;
    ((h.x + fx * h.w) as f64 / s, (h.y + h.h / 2.0) as f64 / s)
}

fn resized(rig: &mut Rig, i: usize) -> bool {
    rig.requests_on(i).iter().any(|r| matches!(r, Request::Resize(_)))
}

fn left_press(rig: &mut Rig, at: (f64, f64)) {
    rig.pointer(at, Pointer::Press(Some(mouse::Button::Left)));
}

fn left_release(rig: &mut Rig, at: (f64, f64)) {
    rig.pointer(at, Pointer::Release(Some(mouse::Button::Left)));
}

fn sizes(rig: &mut Rig, i: usize) -> Vec<Size> {
    rig.requests_on(i).into_iter().filter_map(|r| if let Request::Resize(size) = r { Some(size) } else { None }).collect()
}

/// The panes whose screens show, in front order.
fn shown(rig: &Rig) -> Vec<PaneId> {
    rig.view.arranged().tiles.iter().filter(|(_, t)| !t.folded).map(|(id, _)| *id).collect()
}

fn with(rig: &mut Rig, m: Modifiers, sym: Keysym) {
    rig.hold(m);
    press_key(rig, sym);
    rig.hold(Modifiers::default());
}

fn listened(rig: &mut Rig) -> usize {
    rig.view.effects().iter().filter(|e| matches!(e, Effect::Listen(..))).count()
}

/// Session `s` beside the list, with `b` and `c` after it, their ids 1 to 3; and the surface
/// point of the middle of a session's first row.
fn three_beside() -> (Rig, impl Fn(&Rig, &str) -> (f64, f64)) {
    let mut rig = Rig::sided(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    let list = [("s", 1), ("b", 0), ("c", 0)].iter().zip(1..).map(|((name, attached), id)| proto::SessionInfo {
        id: SessionId(id),
        attached: *attached,
        ..info(name)
    });
    rig.window(Notice::Sessions(list.collect()));
    rig.drain();
    let at = |rig: &Rig, name: &str| side_point(rig, side_row(rig, &format!(" {name} ")), 4.5);
    (rig, at)
}

/// The height of a row of the list, in surface points.
fn row_height(rig: &Rig) -> f64 {
    rig.view.shared.fonts.cell_height as f64 / 2.0
}

/// The hold the window asked for last looked at, if any: its id and number.
fn hold_asked(rig: &mut Rig) -> Option<(i32, u64)> {
    rig.view.effects().into_iter().find_map(|e| if let Effect::Hold { id, hold, .. } = e { Some((id, hold)) } else { None })
}

/// Session `s` (id 1) beside the list, `b` (2) and `c` (3) under it, and `x` (4) alone; `b` named
/// `b` and attached `b_attached` times, and `ended` those of them whose program ended.
fn tree_list(b: &str, b_attached: u32, ended: &[&str]) -> Vec<proto::SessionInfo> {
    let s = |name: &str, id: u64, parent: Option<u64>, attached: u32| proto::SessionInfo {
        id: SessionId(id),
        parent: parent.map(SessionId),
        attached,
        ended: ended.contains(&name).then_some(Exit { code: Some(0) }),
        ..info(name)
    };
    vec![s("s", 1, None, 1), s(b, 2, Some(1), b_attached), s("c", 3, Some(1), 0), s("x", 4, None, 0)]
}

/// What a window is opened on by `restore` with layout `shown` alone.
fn restore(shown: proto::SavedLayout) -> panes::Restore {
    panes::Restore { shown: shown.into(), left: Vec::new(), retile: false, follow: None }
}

fn windows_opened(rig: &mut Rig) -> Vec<Vec<String>> {
    rig.view.effects().into_iter().filter_map(|e| if let Effect::NewWindow { args, .. } = e { Some(args) } else { None }).collect()
}

/// The list beside the panes as drawn, without the keys: a line for each row.
fn side_text(rig: &Rig) -> Vec<String> {
    rig.view.sidebar.list.side_screen(rig.view.side_shown() as u16, rig.view.full_grid().rows, false).text()
}

/// The row of the list beside the panes that shows `text`.
fn side_row(rig: &Rig, text: &str) -> usize {
    let side = side_text(rig);
    side.iter().position(|l| l.contains(text)).unwrap_or_else(|| panic!("no {text:?} in {side:#?}"))
}

/// The surface point at column `col` (a fraction of cells) of the list's row `row`, its middle
/// down.
fn side_point(rig: &Rig, row: usize, col: f64) -> (f64, f64) {
    let (cw, ch) = (rig.view.shared.fonts.cell_width as f64 / 2.0, rig.view.shared.fonts.cell_height as f64 / 2.0);
    let (ox, oy) = rig.view.side_origin();
    (ox as f64 / 2.0 + col * cw, oy as f64 / 2.0 + (row as f64 + 0.5) * ch)
}

/// Which way the layout's root splits, none when one pane is the whole of it.
fn root_dir(rig: &Rig) -> Option<panes::Dir> {
    match rig.view.panes.tree.root() {
        panes::Node::Split { dir, .. } => Some(*dir),
        panes::Node::Pane(_) => None,
    }
}
