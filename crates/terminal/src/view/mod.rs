//! The window's own part, whatever shows it: the screen the daemon sends, scrolling, zoom,
//! selection, the menu, finding, the session picker, and what keys, the pointer and fingers do
//! to them. The platform's window feeds it input and does what it asks (`Effect`), and draws
//! the frames it builds (`scene.rs`).

use std::{path::PathBuf, time::Duration};

use subline_terminal_proto::{self as proto, Notice, Request, Screen, Size};

use crate::{
    Start, bindings, config, find,
    font::Fonts,
    keys::{self, Key, Keysym, Modifiers},
    lang, links, menu, mouse, opener,
    palette::Palette,
    picker,
    scene::{self, Label, Layout},
    schemes, scroll, scrollbar, selection, tui,
};

mod probe;
#[cfg(test)]
mod tests;

const FONT_STEP: f32 = 1.0;
const MAX_ZOOM: f32 = 4.0;
/// How long the scrollbar stays after the view stops.
const BAR_LINGER: Duration = Duration::from_millis(1200);
/// A blinking cursor's half period.
pub const BLINK: Duration = Duration::from_millis(530);
/// How often the settings file and the scrollbar's prompts are looked at.
pub const TICK: Duration = Duration::from_millis(500);
/// The title bar's height, logical pixels, when the window draws one.
const BAR: f32 = 30.0;
/// Logical pixels a finger may move and still tap.
const TAP_SLOP: f64 = 12.0;
/// How long a finger rests before it selects.
const HOLD: Duration = Duration::from_millis(450);
/// The finger a trackpad's two-finger scrolling stands for.
pub const DRAG: i32 = -3;
/// The hold a topbar button's tooltip waits on, as a finger's would.
const TIP: i32 = -4;
/// How long the pointer rests on a topbar button before its tooltip shows.
const TIP_AFTER: Duration = Duration::from_millis(500);
/// The two fingers a trackpad's pinch stands for are this far apart when it begins.
#[cfg_attr(target_os = "linux", allow(dead_code))]
const MAGNIFY_SPAN: f64 = 200.0;

/// A finger on the window: where it went down and is, whether it moved past a tap, whether it
/// has held long enough to select, and the hold it waits for.
struct Finger {
    id: i32,
    start: (f64, f64),
    last: (f64, f64),
    moved: bool,
    selecting: bool,
    hold: Option<u64>,
    /// Zoomed, the finger last went past the page's top or bottom into the history.
    into_history: bool,
    /// Moving along sideways (long lines shown whole) rather than up and down, as it first
    /// went.
    sideways: Option<bool>,
    /// Zoomed, the finger last went past the page's side along the long lines.
    into_along: bool,
}

/// Two fingers zooming the view: where they are, and the zoom, pan, middle and distance when
/// they began.
struct Pinch {
    ids: [i32; 2],
    at: [(f64, f64); 2],
    zoom: f32,
    pan: (f32, f32),
    middle: (f64, f64),
    distance: f64,
}

/// Where pasted text comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    Clipboard,
    /// What was last selected anywhere (X11's and Wayland's primary selection).
    Primary,
}

/// What the view asks of the window it is in.
#[derive(Debug)]
pub enum Effect {
    /// Something shown changed: a frame when the next one may be drawn.
    Redraw,
    Title(String),
    Clipboard(String),
    Primary(String),
    /// Read it, then hand the text to `View::paste`.
    Paste(Selection),
    /// A link or a file, in what the desktop opens it with.
    Open(String),
    Notify {
        title: String,
        body: String,
    },
    /// Where the cursor is (logical x, y, width, height), for the input method's candidates.
    ImeCursor((i32, i32, i32, i32)),
    /// The title bar was pressed: the window moves with the pointer.
    MoveWindow,
    /// Another window: `subline-terminal ARGS`, in `cwd`.
    NewWindow {
        args: Vec<String>,
        cwd: Option<PathBuf>,
    },
    /// This program was installed anew: its new file takes the window's place with these
    /// arguments. When that fails, `View::reconnect`.
    Become(PathBuf, Vec<String>),
    /// The daemon's notices to come from this connection: read them and hand them to
    /// `View::notice`, `View::daemon_gone` when it ends.
    Listen(proto::Stream),
    /// Another font: the glyphs drawn are no longer right.
    ForgetGlyphs,
    /// The buffer's size changed: the size or the scale.
    Resized,
    /// `View::hold_elapsed(id, hold)` after this long, unless the finger went.
    Hold {
        id: i32,
        hold: u64,
        after: Duration,
    },
}

/// The pointer's input at a point.
#[derive(Debug, Clone, Copy)]
pub enum Pointer {
    /// A button the terminal knows of, or another (`None`).
    Press(Option<mouse::Button>),
    Motion,
    Release(Option<mouse::Button>),
    /// It came onto the window.
    Over,
    Leave,
    /// Turned: logical pixels across and down, and whole notches of a wheel.
    Axis {
        horizontal: f64,
        vertical: f64,
        discrete: i32,
    },
}

pub struct View {
    daemon: proto::Stream,
    start: Option<Start>,
    fonts: Fonts,
    /// Logical pixels: the one the font keys change.
    font_size: f32,
    config: config::Config,
    /// The settings file's size and time, to see it change.
    config_stamp: String,
    palette: Palette,
    screen: Option<Screen>,
    name: String,
    title: String,
    /// What the window's title was set to.
    window_title: String,
    /// Frames drawn.
    frames: u64,
    /// Logical size, and the output scale.
    size: (u32, u32),
    scale: f64,
    sent: Option<Size>,
    dirty: bool,
    focused: bool,
    /// A blinking cursor's phase: shown or not.
    blink_on: bool,
    modifiers: Modifiers,
    finger: Option<Finger>,
    pinch: Option<Pinch>,
    /// The view's zoom (1 is none) and where the zoomed page sits, in buffer pixels; the PTY's
    /// size stays as it is.
    zoom: f32,
    pan: (f32, f32),
    /// Glyphs are drawn at the zoom once a pinch has settled, sharp.
    sharp: bool,
    last_tap: Option<std::time::Instant>,
    selection: Option<selection::Selection>,
    /// The left button is held over the screen, selecting.
    selecting_with_pointer: bool,
    /// The menu up after a hold or a right click, and the press on it (an item, or beside it)
    /// waiting for its release.
    menu: Option<menu::Menu>,
    menu_press: Option<Option<menu::Item>>,
    /// A button held that the program hears of, and the cell it last heard of.
    mouse_held: Option<mouse::Button>,
    mouse_cell: Option<(usize, usize)>,
    pointer_at: (f64, f64),
    /// When and where the last click was, and how many came in a row there.
    last_click: Option<(std::time::Instant, selection::Point, u8)>,
    /// Lines up from the bottom this window looks, as last asked of the daemon, and whether it
    /// was asked for the line above too; the wheel's leftover on a full-screen program.
    offset: usize,
    asked_above: bool,
    /// Output came while looking back, and has not been seen.
    unseen: bool,
    /// The find bar, while it is up.
    find: Option<find::Find>,
    /// The command palette, while it is up.
    commands: Option<crate::commands::Commands>,
    /// The commands typed in the session, over its right side, while they are shown.
    history: Option<History>,
    /// The prompts' lines up from the bottom, for the scrollbar's ticks.
    prompt_lines: Vec<usize>,
    /// The scrollbar's thumb held, this far below its top (buffer pixels); when it goes away.
    bar_drag: Option<f32>,
    /// The list's right edge is being dragged.
    edge_drag: bool,
    bar_until: Option<std::time::Instant>,
    /// A jump to a prompt waiting for the daemon's prompts: up, or down.
    pending_jump: Option<bool>,
    scroller: scroll::Scroller,
    /// The zoomed page moved about by a finger, across and down, as paper: `px` is minus the pan.
    panner: [scroll::Scroller; 2],
    /// Long lines shown whole (the daemon joins what it wrapped), and how far along the view is,
    /// buffer pixels; the cursor followed sideways after typing.
    unwrap: bool,
    hscroll: scroll::Scroller,
    follow_cursor: bool,
    /// The bar along the bottom: its thumb held (this far right of its left), when it goes
    /// away, and where the view was along when last drawn.
    along_drag: Option<f32>,
    along_until: Option<std::time::Instant>,
    along_seen: f64,
    wheel: f64,
    /// Choosing a session, rather than showing one.
    picker: Option<picker::Picker>,
    /// The sessions at the window's left.
    list: picker::Picker,
    /// The list beside the session; false, the session maximized. Each window's own.
    expanded: bool,
    /// The list over the session for now (collapsed or narrow), until the keys go back.
    drawer: bool,
    /// The keys go to the list.
    side_focus: bool,
    /// The session the list's chosen one is looked at in for now, and its screen once peeked.
    browse: Option<(String, Option<Screen>)>,
    /// The session shown ended, with this code: its last screen stays under a bar.
    ended: Option<Option<i32>>,
    /// The window waits for the sessions to choose the one it starts on.
    starting: bool,
    /// This program's file, and its size and time when it started.
    exe: (std::path::PathBuf, String),
    exit: bool,
    /// Being composed in the input method, shown at the cursor.
    pub preedit: String,
    /// The cursor's rectangle as last told to the input method.
    ime_cursor: Option<(i32, i32, i32, i32)>,
    /// Holds told of: the latest's number.
    holds: u64,
    /// What the pointer is over, what a press (the pointer's or a finger's) holds, and the
    /// topbar tooltip's hold and whether it shows.
    hover: Option<Target>,
    pressed: Option<Target>,
    tip: Option<(u64, bool)>,
    /// What the window is to do, in order, taken by `effects`.
    out: Vec<Effect>,
    /// The folder new sessions start in, when not the program's.
    cwd: Option<std::path::PathBuf>,
    /// The environment new sessions start with, when not the program's.
    env: Option<Vec<Vec<u8>>>,
}

impl View {
    pub fn new(start: Start, config: config::Config, daemon: proto::Stream, size: (u32, u32)) -> Self {
        let font_size = config.size;
        let expanded = config.sidebar;
        let mut list = picker::Picker::default();
        list.keys = picker::SideKeys::of(&config.keys);
        Self {
            daemon,
            start: Some(start),
            fonts: Fonts::new(config.font.as_deref(), font_size, config.line_height),
            font_size,
            palette: config.palette.clone(),
            config_stamp: proto::stamp(&config::path()),
            unwrap: !config.wrap,
            config,
            screen: None,
            name: String::new(),
            title: String::new(),
            window_title: String::new(),
            frames: 0,
            size,
            scale: 1.0,
            sent: None,
            dirty: true,
            focused: false,
            blink_on: true,
            modifiers: Modifiers::default(),
            finger: None,
            pinch: None,
            zoom: 1.0,
            pan: (0.0, 0.0),
            sharp: false,
            last_tap: None,
            selection: None,
            selecting_with_pointer: false,
            menu: None,
            menu_press: None,
            mouse_held: None,
            mouse_cell: None,
            pointer_at: (0.0, 0.0),
            last_click: None,
            offset: 0,
            asked_above: false,
            unseen: false,
            find: None,
            commands: None,
            history: None,
            prompt_lines: Vec::new(),
            bar_drag: None,
            edge_drag: false,
            bar_until: None,
            pending_jump: None,
            scroller: scroll::Scroller::default(),
            panner: Default::default(),
            hscroll: scroll::Scroller::default(),
            follow_cursor: false,
            along_drag: None,
            along_until: None,
            along_seen: 0.0,
            wheel: 0.0,
            picker: None,
            list,
            expanded,
            drawer: false,
            side_focus: false,
            browse: None,
            ended: None,
            starting: false,
            exe: std::env::current_exe().map(|p| (p.clone(), proto::stamp(&p))).unwrap_or_default(),
            exit: false,
            preedit: String::new(),
            ime_cursor: None,
            holds: 0,
            hover: None,
            pressed: None,
            tip: None,
            out: Vec::new(),
            cwd: None,
            env: None,
        }
    }

    /// What the window is to do, in the order asked.
    pub fn effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.out)
    }

    /// The window is to close.
    pub fn exited(&self) -> bool {
        self.exit
    }

    /// Whether a frame is wanted.
    pub fn dirty(&self) -> bool {
        self.dirty
    }

    /// The window's buffer, pixels at the scale.
    pub fn buffer_size(&self) -> (i32, i32) {
        self.buffer_size_at(self.size)
    }

    /// The buffer for a window of `size` logical pixels, at the scale.
    pub fn buffer_size_at(&self, size: (u32, u32)) -> (i32, i32) {
        ((size.0 as f64 * self.scale).round() as i32, (size.1 as f64 * self.scale).round() as i32)
    }

    pub fn logical_size(&self) -> (u32, u32) {
        self.size
    }

    /// A line's height, logical pixels: what a wheel that turns finer than its notches is
    /// counted in.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn line_height(&self) -> f64 {
        self.fonts.cell_height as f64 / self.scale
    }

    /// This program's file as it was when it started.
    pub fn program(&self) -> &std::path::Path {
        &self.exe.0
    }

    /// The window closed: the session goes on without it.
    pub fn close(&mut self) {
        self.send(Request::Detach);
        self.exit = true;
    }

    /// Moves what moves by itself (the scrollers sliding on, the page settling) on to `now`;
    /// true when a frame is wanted.
    pub fn animate(&mut self, now: std::time::Instant) -> bool {
        if self.scroller.is_moving() {
            self.scroller.step(self.max_scroll(), now);
            self.follow_scroll();
            self.dirty = true;
        }
        if self.hscroll.is_moving() {
            self.hscroll.step(self.max_hscroll(), now);
            self.dirty = true;
        }
        if self.panner.iter().any(scroll::Scroller::is_moving) {
            let range = self.pan_range();
            for (p, max) in self.panner.iter_mut().zip(range) {
                p.step(max, now);
            }
            self.pan = (-self.panner[0].px as f32, -self.panner[1].px as f32);
            self.dirty = true;
        }
        self.dirty
    }

    /// Every TICK: the settings file read again when it changed, the scrollbar's prompts kept
    /// up while it shows, and the bars let go after they lingered.
    pub fn tick(&mut self) {
        self.reload();
        self.ask_browse();
        if self.scrollbar().is_some() {
            self.send(Request::Prompts);
        }
        if self.history.is_some() {
            self.send(Request::History);
        }
        if self.along_until.is_some_and(|t| t <= std::time::Instant::now()) {
            self.along_until = None;
            self.changed();
        }
        if self.bar_until.is_some_and(|t| t <= std::time::Instant::now()) {
            self.bar_until = None;
            self.changed();
        }
    }

    /// Every BLINK: a blinking cursor's phase.
    pub fn blink(&mut self) {
        if self.focused && self.screen.as_ref().is_some_and(|s| s.cursor.blinking && s.cursor.visible) {
            self.blink_on = !self.blink_on;
            self.changed();
        }
    }

    pub fn set_modifiers(&mut self, modifiers: Modifiers) {
        self.modifiers = modifiers;
    }

    /// A key let go: the program hears of it when it asked (the kitty protocol).
    pub fn key_release(&mut self, event: &Key) {
        if self.picker.is_none() {
            self.key_as(event, keys::Kind::Release);
        }
    }

    /// The input method's text: being composed, and what it committed.
    pub fn input_method(&mut self, preedit: String, commit: Option<String>) {
        self.preedit = preedit;
        if let Some(text) = commit {
            self.typed(text.into_bytes());
        }
        self.changed();
    }

    /// The input method went away: nothing is being composed.
    pub fn input_method_gone(&mut self) {
        self.preedit.clear();
        self.changed();
    }
}

/// The commands typed in the session as shown over its right side: the newest first, as the
/// daemon tells them; which is chosen.
#[derive(Debug, Default)]
struct History {
    commands: Vec<proto::Command>,
    selected: usize,
    /// The daemon has answered: until then no commands is not yet none.
    heard: bool,
}

/// A row of the history: which command, its labels (the row, its words, its time and the copy
/// button).
struct HistoryRow {
    index: usize,
    labels: [Label; 4],
}

/// The topbar: its background and words, then its buttons.
struct Topbar {
    words: Vec<Label>,
    buttons: Vec<(TopButton, Label)>,
}

/// What a press lands on, drawn lifted while the pointer is over it or a press holds it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Target {
    Top(TopButton),
    Palette(usize),
    Side(picker::Hit),
    Picker(picker::Hit),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum TopButton {
    Sidebar,
    History,
    Find,
    More,
    Close,
}

impl TopButton {
    fn icon(self) -> char {
        match self {
            Self::Sidebar => crate::boxes::SIDEBAR,
            Self::History => crate::boxes::HISTORY,
            Self::Find => crate::boxes::FIND,
            Self::More => crate::boxes::PALETTE,
            Self::Close => crate::boxes::CLOSE,
        }
    }

    /// What the probe calls it.
    fn name(self) -> &'static str {
        match self {
            Self::Sidebar => "sidebar",
            Self::History => "history",
            Self::Find => "find",
            Self::More => "palette",
            Self::Close => "close",
        }
    }

    fn action(self) -> bindings::Action {
        match self {
            Self::Sidebar => bindings::Action::Sidebar,
            Self::History => bindings::Action::History,
            Self::Find => bindings::Action::Find,
            Self::More => bindings::Action::Palette,
            Self::Close => bindings::Action::CloseWindow,
        }
    }
}

/// What the context line says, and the words before where typing goes when it takes it.
struct Context {
    words: String,
    right: String,
    tone: Tone,
    caret: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tone {
    Plain,
    Look,
    Alarm,
    Ended,
}

/// How long a command ran, short: 840ms, 1.2s, 3m 5s, 2h 4m.
fn took(ms: u64) -> String {
    match ms {
        0..1000 => format!("{ms}ms"),
        1000..60_000 => format!("{:.1}s", ms as f64 / 1000.0),
        60_000..3_600_000 => format!("{}m {}s", ms / 60_000, ms / 1000 % 60),
        _ => format!("{}h {}m", ms / 3_600_000, ms / 60_000 % 60),
    }
}

impl View {
    fn send(&mut self, request: Request) {
        if proto::write(&mut self.daemon, &request).is_err() {
            eprintln!("subline-terminal: the daemon went away");
            self.exit = true;
        }
    }

    /// Where the session's screen goes: right of the sidebar, unless the list is over it.
    fn layout(&self) -> Layout {
        let mut l = self.base_layout();
        if self.picker.is_none() {
            l.origin.0 += self.side_cols() as f32 * l.cell.0;
        }
        l
    }

    /// Cells the sidebar takes at the left: none when it is collapsed, or the window has no
    /// room for it and 40 cells of terminal.
    fn side_cols(&self) -> usize {
        if !self.expanded {
            return 0;
        }
        let w = self.config.sidebar_width as usize;
        if self.full_grid().cols as usize >= w + 40 { w } else { 0 }
    }

    /// Cells the list is drawn in at the left: beside the session, or over it as a drawer.
    fn side_shown(&self) -> usize {
        match self.side_cols() {
            0 if self.drawer => (self.config.sidebar_width as usize).min(self.full_grid().cols as usize),
            cols => cols,
        }
    }

    /// Where the session's pane begins across, buffer pixels: right of the sidebar, else the
    /// window's edge. Zoom keeps to the pane, about this edge.
    fn pane_left(&self) -> f32 {
        let cols = if self.picker.is_none() { self.side_cols() } else { 0 };
        if cols == 0 {
            return 0.0;
        }
        self.config.padding * self.scale as f32 + cols as f32 * self.fonts.cell_width
    }

    /// The width the session's lines are shown in, buffer pixels.
    fn pane_width(&self) -> f64 {
        let (bw, _) = self.buffer_size();
        let pad = (self.config.padding * self.scale as f32) as f64;
        let side = if self.pane_left() > 0.0 { self.pane_left() as f64 - pad } else { 0.0 };
        bw as f64 - 2.0 * pad - side
    }

    /// The list's column across from a surface point, a fraction of one too.
    fn side_col(&self, x: f64) -> f64 {
        (x * self.scale - (self.config.padding * self.scale as f32) as f64) / self.fonts.cell_width as f64
    }

    /// A press on the list's right edge, or `slop` columns from it, takes it to drag.
    fn edge_press(&mut self, (x, y): (f64, f64), slop: usize) -> bool {
        let cols = self.side_cols();
        let row = (y * self.scale - self.side_origin().1 as f64) / self.fonts.cell_height as f64;
        let col = self.side_col(x);
        self.edge_drag = cols > 0 && row >= 0.0 && col >= 0.0 && (col as usize).abs_diff(cols - 1) <= slop;
        self.edge_drag
    }

    /// The edge dragged across: the list follows, the session keeps its size until let go.
    fn edge_drag_to(&mut self, (x, _): (f64, f64)) {
        let full = self.full_grid().cols as f64;
        self.config.sidebar_width = (self.side_col(x) + 0.5).round().clamp(16.0, 60.0_f64.min(full - 40.0).max(16.0)) as f32;
        self.changed();
    }

    /// The edge let go: the session takes the rest, and the width is written down.
    fn edge_done(&mut self) {
        self.edge_drag = false;
        self.fit();
        let width = self.config.sidebar_width as i64;
        if !crate::settings::Settings::write("sessions.sidebar_width", toml_edit::Value::from(width)) {
            eprintln!("subline-terminal: cannot write sessions.sidebar_width to {}", config::path().display());
        }
        self.changed();
    }

    /// The sidebar's place: where its first cell is, buffer pixels.
    fn side_origin(&self) -> (f32, f32) {
        let l = self.base_layout();
        (l.pad, l.pad + l.top)
    }

    /// The sidebar's cell at a surface point, when it is shown there and the list is not over it.
    fn side_cell(&self, (x, y): (f64, f64)) -> Option<(usize, usize)> {
        let cols = self.side_shown();
        if cols == 0 || self.picker.is_some() {
            return None;
        }
        let (ox, oy) = self.side_origin();
        let l = self.base_layout();
        let col = (x * self.scale - ox as f64) / l.cell.0 as f64;
        let row = (y * self.scale - oy as f64) / l.cell.1 as f64;
        (col >= 0.0 && row >= 0.0 && (col as usize) < cols).then_some((row as usize, col as usize))
    }

    fn base_layout(&self) -> Layout {
        let shift = match (&self.screen, &self.picker) {
            (Some(screen), None) if self.browse.is_none() => (self.scroller.px - screen.offset as f64 * self.fonts.cell_height as f64) as f32,
            _ => 0.0,
        };
        let pad = self.config.padding * self.scale as f32;
        let top = self.bar_height();
        let along = self.hscroll.px.clamp(0.0, self.max_hscroll()) as f32;
        Layout { origin: (pad - along, pad + top), pad, top, cell: (self.fonts.cell_width, self.fonts.cell_height), scale: self.scale as f32, shift }
    }

    /// The session's grid: the window's, less the sidebar.
    fn grid(&self) -> Size {
        let mut size = self.full_grid();
        size.cols -= self.side_cols() as u16;
        size
    }

    /// The grid that fits the window.
    fn full_grid(&self) -> Size {
        let (w, h) = self.buffer_size();
        let (pad, top, cell) = (self.config.padding * self.scale as f32, self.bar_height(), (self.fonts.cell_width, self.fonts.cell_height));
        let cols = ((w as f32 - 2.0 * pad) / cell.0).floor().max(2.0) as u16;
        let rows = ((h as f32 - 2.0 * pad - top) / cell.1).floor().max(1.0) as u16;
        Size { cols, rows, cell_width: cell.0 as u16, cell_height: cell.1 as u16 }
    }

    pub fn fit(&mut self) {
        let size = self.grid();
        if let Some(start) = self.start.take() {
            self.send(Request::Subscribe);
            let cwd = self.cwd();
            let request = match start {
                Start::Chosen => unreachable!("chosen when the window opens"),
                // The session to start on is chosen once the sessions are known.
                Start::Pick => {
                    self.starting = true;
                    Request::List
                }
                Start::New(name) => Request::New { name, size, cwd },
                Start::Attach(name) => Request::Attach { name, size },
                Start::Run(command) => Request::Run { name: None, size, cwd, command },
            };
            self.send(request);
            self.attached_prefs();
            self.sent = Some(size);
        } else if self.picker.is_none() && self.sent != Some(size) {
            self.send(Request::Resize(size));
            self.sent = Some(size);
        }
    }

    /// "New output" at the bottom right while looking back, buffer pixels.
    fn badge(&self) -> Option<Label> {
        if !self.unseen || self.picker.is_some() {
            return None;
        }
        let text = lang::t().new_output.to_owned();
        let (cw, ch) = (self.fonts.cell_width, self.fonts.cell_height);
        let (w, h) = (unicode_width::UnicodeWidthStr::width(text.as_str()) as f32 * cw + 2.0 * cw, ch * 1.6);
        let (bw, bh) = self.buffer_size();
        let margin = 2.0 * self.config.padding * self.scale as f32;
        let above = self.context_line().map_or(0.0, |l| bh as f32 - l[0].rect.1);
        let rect = (bw as f32 - w - margin, bh as f32 - h - margin - above, w, h);
        Some(Label { text, rect, bg: self.palette.cursor, fg: self.palette.background, bold: true, alpha: 1.0 })
    }

    /// What the line along the pane's bottom says: what has the keys for a moment (finding,
    /// the list's refusals, questions and a name being typed), else the session looked at from
    /// the list, the list's keys, or the session shown ended.
    fn context(&self) -> Option<Context> {
        if self.picker.is_some() {
            return None;
        }
        let t = lang::t();
        let preedit = self.preedit.as_str();
        if let Some(commands) = &self.commands {
            let caret = format!("{}{}", t.palette_label, commands.query);
            return Some(Context { words: format!("{caret}{preedit}▏"), right: t.palette_keys.into(), tone: Tone::Plain, caret: Some(caret) });
        }
        if let Some(h) = &self.history {
            return Some(Context { words: (t.history_title)(h.commands.len()), right: t.history_keys.into(), tone: Tone::Plain, caret: None });
        }
        if let Some(find) = &self.find {
            let words = find.label(preedit);
            let caret = words[..words.find('▏').unwrap_or(words.len())].trim_end_matches(preedit).to_owned();
            return Some(Context { words, right: t.find_keys.into(), tone: Tone::Plain, caret: Some(caret) });
        }
        let say = (self.side_focus && self.side_shown() > 0).then(|| self.list.say());
        match say {
            Some(picker::Say::Alarm(words)) => return Some(Context { words, right: String::new(), tone: Tone::Alarm, caret: None }),
            Some(picker::Say::Typing { label, text, why }) => {
                let caret = format!("{label}{text}");
                let words = format!("{caret}{preedit}▏");
                return Some(Context { words, right: why.map(|w| format!("⚠ {w}")).unwrap_or_default(), tone: Tone::Plain, caret: Some(caret) });
            }
            _ => {}
        }
        if let Some((name, _)) = &self.browse {
            return Some(Context { words: (t.browse_bar)(name), right: String::new(), tone: Tone::Look, caret: None });
        }
        if let Some(picker::Say::Keys(keys)) = say {
            return Some(Context { words: keys.into(), right: String::new(), tone: Tone::Plain, caret: None });
        }
        let code = self.ended?;
        Some(Context { words: (t.ended_bar)(code), right: t.dismiss.into(), tone: Tone::Ended, caret: None })
    }

    /// The context line: the bar, its words, and at the right the keys, why, or the button.
    fn context_line(&self) -> Option<Vec<Label>> {
        let Context { words, right, tone, .. } = self.context()?;
        let p = &self.palette;
        let (bg, fg) = match tone {
            Tone::Plain => (p.mix(0.12), p.foreground),
            Tone::Look => (p.cursor, p.background),
            Tone::Alarm | Tone::Ended => (p.rgb(proto::Color::Indexed(1)), p.background),
        };
        let (cw, ch) = (self.fonts.cell_width, self.fonts.cell_height);
        let (bw, bh) = self.buffer_size();
        let pad = self.config.padding * self.scale as f32;
        let left = self.pane_left().max(pad);
        let h = (ch * 1.6).round();
        let rect = (left, bh as f32 - h - pad, bw as f32 - left - pad, h);
        let width = |s: &str| unicode_width::UnicodeWidthStr::width(s) as f32 * cw;
        let right_w = if right.is_empty() { 0.0 } else { width(&right) + 2.0 * cw };
        let text_w = (width(&words) + 2.0 * cw).min(rect.2 - right_w).max(0.0);
        let mut out = vec![
            Label { text: String::new(), rect, bg, fg, bold: false, alpha: 0.95 },
            Label { text: words, rect: (rect.0, rect.1, text_w, h), bg, fg, bold: true, alpha: 0.0 },
        ];
        if right_w > 0.0 && right_w + text_w <= rect.2 {
            out.push(match tone {
                Tone::Ended => Label {
                    text: right,
                    rect: (rect.0 + rect.2 - right_w - cw, rect.1 + 0.1 * h, right_w, 0.8 * h),
                    bg: p.background,
                    fg: p.foreground,
                    bold: true,
                    alpha: 1.0,
                },
                _ if right.starts_with('⚠') => Label {
                    text: right,
                    rect: (rect.0 + rect.2 - right_w, rect.1, right_w, h),
                    bg,
                    fg: p.rgb(proto::Color::Indexed(1)),
                    bold: true,
                    alpha: 0.0,
                },
                _ => Label { text: right, rect: (rect.0 + rect.2 - right_w, rect.1, right_w, h), bg, fg: p.mix(0.55), bold: false, alpha: 0.0 },
            });
        }
        Some(out)
    }

    /// Where the input method composes when the context line takes what is typed, surface
    /// pixels.
    fn context_caret(&self) -> Option<(i32, i32, i32, i32)> {
        let caret = self.context()?.caret?;
        let line = self.context_line()?;
        let (cw, s) = (self.fonts.cell_width, self.scale as f32);
        let x = line[0].rect.0 + cw * (1.0 + unicode_width::UnicodeWidthStr::width(caret.as_str()) as f32);
        let y = line[0].rect.1 + (line[0].rect.3 - self.fonts.cell_height) / 2.0;
        Some(((x / s) as i32, (y / s) as i32, (cw / s) as i32, (self.fonts.cell_height / s) as i32))
    }

    /// The commands typed in the session over its right side, with the keys.
    fn open_history(&mut self) {
        self.side_unfocus();
        self.find = None;
        self.commands = None;
        self.history = Some(History::default());
        self.send(Request::History);
        self.changed();
    }

    fn history_key(&mut self, event: &Key, action: Option<bindings::Action>) {
        use bindings::Action;
        let Some(h) = &mut self.history else { return };
        let n = h.commands.len();
        match (event.keysym, action) {
            (_, Some(Action::History)) | (Keysym::Escape, _) => self.history = None,
            (_, Some(action @ (Action::FontBigger | Action::FontSmaller | Action::FontReset | Action::CloseWindow | Action::Palette))) => {
                self.perform(action);
            }
            // The newest is lowest: Up goes to older ones.
            (Keysym::Up, _) if n > 0 => h.selected = (h.selected + 1).min(n - 1),
            (Keysym::Down, _) => h.selected = h.selected.saturating_sub(1),
            (Keysym::Return | Keysym::KP_Enter, _) => self.history_go(None),
            (Keysym::c | Keysym::C, _) if self.modifiers.ctrl => self.history_copy(None),
            _ => {}
        }
        self.changed();
    }

    /// Scrolls to command `i` (the chosen one when none), its prompt at the top; the history goes.
    fn history_go(&mut self, i: Option<usize>) {
        let Some(h) = self.history.take() else { return };
        if let Some(c) = h.commands.get(i.unwrap_or(h.selected)) {
            self.show_line(c.line, true);
        }
        self.changed();
    }

    /// Copies command `i`'s output (the chosen one's when none).
    fn history_copy(&mut self, i: Option<usize>) {
        let Some(line) = self.history.as_ref().and_then(|h| h.commands.get(i.unwrap_or(h.selected))).map(|c| c.line) else { return };
        self.send(Request::CommandOutput { below: line });
    }

    /// Where the history lies over the session's right side, buffer pixels.
    fn history_rect(&self) -> Option<(f32, f32, f32, f32)> {
        self.history.as_ref()?;
        let (bw, bh) = self.buffer_size();
        let pad = self.config.padding * self.scale as f32;
        let top = self.bar_height() + pad;
        let bottom = self.context_line().map_or(bh as f32 - pad, |l| l[0].rect.1);
        let pane = bw as f32 - self.pane_left().max(pad) - pad;
        let w = (48.0 * self.fonts.cell_width).min(pane * 0.6).max(pane.min(24.0 * self.fonts.cell_width));
        Some((bw as f32 - pad - w, top, w, (bottom - top).max(0.0)))
    }

    /// The history's rows, the newest lowest, those that fit around the chosen one.
    fn history_rows(&self) -> Option<Vec<HistoryRow>> {
        let h = self.history.as_ref()?;
        let rect = self.history_rect()?;
        let (cw, ch) = (self.fonts.cell_width, self.fonts.cell_height);
        let row_h = (ch * 1.5).round();
        let fit = ((rect.3 / row_h).floor() as usize).max(1);
        let first = h.selected.saturating_sub(fit - 1);
        let p = &self.palette;
        let width = |s: &str| unicode_width::UnicodeWidthStr::width(s) as f32 * cw;
        let rows = h
            .commands
            .iter()
            .enumerate()
            .skip(first)
            .take(fit)
            .enumerate()
            .map(|(k, (i, c))| {
                let chosen = i == h.selected;
                let bg = if chosen { p.mix(0.24) } else { p.mix(0.1) };
                let y = rect.1 + rect.3 - row_h * (k + 1) as f32;
                let (mark, colour) = match (c.done, c.status) {
                    (false, _) => ("…".to_owned(), p.rgb(proto::Color::Indexed(3))),
                    (true, Some(0)) => ("✓".to_owned(), p.rgb(proto::Color::Indexed(2))),
                    (true, Some(s)) => (format!("✗{s}"), p.rgb(proto::Color::Indexed(1))),
                    (true, None) => ("·".to_owned(), p.mix(0.55)),
                };
                let time = match (c.done, c.ms) {
                    (false, _) => lang::t().running.to_owned(),
                    (true, Some(ms)) => took(ms),
                    (true, None) => String::new(),
                };
                let copy = lang::t().copy.to_owned();
                let copy_w = width(&copy) + 2.0 * cw;
                let time_w = if time.is_empty() { 0.0 } else { width(&time) + cw };
                let mark_w = 5.0 * cw;
                let text_w = (rect.2 - mark_w - time_w - copy_w).max(0.0);
                let room = (text_w / cw).floor().max(1.0) as usize - 1;
                let text = crate::tui::fit(&c.text, room);
                let text = format!("{text}{}", " ".repeat(room.saturating_sub(unicode_width::UnicodeWidthStr::width(text.as_str()))));
                HistoryRow {
                    index: i,
                    labels: [
                        Label { text: mark, rect: (rect.0, y, mark_w, row_h), bg, fg: colour, bold: true, alpha: 0.97 },
                        // Labels centre their words: each is as wide as its words, the row's
                        // background drawn under the words'.
                        Label { text: text.clone(), rect: (rect.0 + mark_w, y, rect.2 - mark_w - copy_w, row_h), bg, fg: p.foreground, bold: chosen, alpha: 0.97 },
                        Label { text: time, rect: (rect.0 + rect.2 - copy_w - time_w, y, time_w, row_h), bg, fg: p.mix(0.55), bold: false, alpha: 0.0 },
                        Label { text: copy, rect: (rect.0 + rect.2 - copy_w, y, copy_w, row_h), bg: p.mix(0.18), fg: p.foreground, bold: false, alpha: 0.97 },
                    ],
                }
            })
            .collect();
        Some(rows)
    }

    /// The history's ground, under its rows: with nothing in it, why.
    fn history_body(&self) -> Option<Label> {
        let rect = self.history_rect()?;
        let empty = self.history.as_ref().is_some_and(|h| h.heard && h.commands.is_empty());
        let mut text = if empty { lang::t().history_empty } else { "" };
        if unicode_width::UnicodeWidthStr::width(text) as f32 * self.fonts.cell_width > rect.2 {
            text = text.split(" · ").next().unwrap_or_default();
        }
        let (text, fg) = (text.to_owned(), self.palette.mix(0.55));
        Some(Label { text, rect, bg: self.palette.mix(0.06), fg, bold: false, alpha: 0.97 })
    }

    /// A press while the history is shown: a row goes to its command, its button copies the
    /// output, the line keeps it, elsewhere puts it away.
    fn history_press(&mut self, at: (f64, f64)) {
        let rows = self.history_rows().unwrap_or_default();
        if let Some(row) = rows.iter().find(|r| self.inside(at, (r.labels[0].rect.0, r.labels[0].rect.1, r.labels[3].rect.0 + r.labels[3].rect.2 - r.labels[0].rect.0, r.labels[0].rect.3))) {
            if self.inside(at, row.labels[3].rect) {
                return self.history_copy(Some(row.index));
            }
            return self.history_go(Some(row.index));
        }
        if self.history_rect().is_some_and(|r| self.inside(at, r)) || self.context_line().is_some_and(|l| self.inside(at, l[0].rect)) {
            return;
        }
        self.history = None;
        self.changed();
    }

    /// The command palette up, with the keys.
    fn open_palette(&mut self) {
        self.side_unfocus();
        self.find = None;
        self.history = None;
        let sessions: Vec<String> = self.list.sessions.iter().filter(|s| s.name != self.name && s.ended.is_none()).map(|s| s.name.clone()).collect();
        self.commands = Some(crate::commands::Commands::new(&self.config.keys, &sessions, crate::schemes::names()));
        self.changed();
    }

    /// A key while the palette is up: the keys that change the window go on doing so.
    fn palette_key(&mut self, event: &Key, action: Option<bindings::Action>) {
        use bindings::Action;
        if let Some(action @ (Action::FontBigger | Action::FontSmaller | Action::FontReset | Action::CloseWindow)) = action {
            self.perform(action);
            return;
        }
        if action == Some(Action::Palette) {
            self.commands = None;
            return self.changed();
        }
        let m = self.modifiers;
        let done = self.commands.as_mut().and_then(|c| c.key(event, &m));
        self.palette_done(done);
    }

    fn palette_done(&mut self, done: Option<crate::commands::Done>) {
        use crate::commands::{Done, Entry};
        match done {
            None => {}
            Some(Done::Close) => self.commands = None,
            Some(Done::Run(entry)) => {
                self.commands = None;
                match entry {
                    Entry::Action(action) => {
                        self.perform(action);
                    }
                    Entry::Session(name) => self.choose(picker::Choice::Attach(name)),
                    Entry::Setting(key) => {
                        self.open_settings();
                        if let Some(page) = &mut self.picker {
                            page.typed(key);
                        }
                    }
                    Entry::Theme(name) => {
                        if !crate::settings::Settings::write("colors.theme", toml_edit::Value::from(name.as_str())) {
                            eprintln!("subline-terminal: cannot write colors.theme to {}", config::path().display());
                        }
                    }
                }
            }
        }
        self.changed();
    }

    /// What the palette finds, as rows over the pane above the context line, the chosen one
    /// marked: each row's place in what is found, and its words and side.
    fn palette_rows(&self) -> Option<Vec<(usize, [Label; 3])>> {
        let commands = self.commands.as_ref()?;
        let line = self.context_line()?[0].rect;
        let found = commands.found();
        let (cw, ch) = (self.fonts.cell_width, self.fonts.cell_height);
        let h = (ch * 1.5).round();
        let top = self.bar_height() + self.config.padding * self.scale as f32;
        let fit = (((line.1 - top) / h).floor().max(1.0) as usize).min(10);
        let first = commands.selected.saturating_sub(fit - 1);
        let p = &self.palette;
        let width = |s: &str| unicode_width::UnicodeWidthStr::width(s) as f32 * cw;
        let shown: Vec<_> = found.iter().enumerate().skip(first).take(fit).collect();
        let rows = shown
            .iter()
            .rev()
            .enumerate()
            .map(|(k, (i, (item, _)))| {
                let chosen = *i == commands.selected;
                let bg = match (self.pressed, self.hover) {
                    (Some(Target::Palette(h)), _) if h == *i => p.mix(0.32),
                    _ if chosen => p.mix(0.24),
                    (None, Some(Target::Palette(h))) if h == *i => p.mix(0.16),
                    _ => p.mix(0.1),
                };
                let rect = (line.0, line.1 - h * (k + 1) as f32, line.2, h);
                let side_w = (width(&item.side) + 2.0 * cw).min(rect.2 / 2.0);
                let words_w = (width(&item.words) + 2.0 * cw).min(rect.2 - side_w);
                (*i, [
                    Label { text: String::new(), rect, bg, fg: p.foreground, bold: false, alpha: 0.97 },
                    Label { text: item.words.clone(), rect: (rect.0, rect.1, words_w, h), bg, fg: p.foreground, bold: chosen, alpha: 0.0 },
                    Label { text: item.side.clone(), rect: (rect.0 + rect.2 - side_w, rect.1, side_w, h), bg, fg: p.mix(0.55), bold: false, alpha: 0.0 },
                ])
            })
            .collect();
        Some(rows)
    }

    /// A press while the palette is up: a row is done, the line keeps it, elsewhere puts it away.
    fn palette_press(&mut self, at: (f64, f64)) {
        let row = self.palette_rows().unwrap_or_default().into_iter().find(|(_, l)| self.inside(at, l[0].rect)).map(|(i, _)| i);
        if let Some(i) = row {
            let done = self.commands.as_mut().and_then(|c| c.press(i));
            return self.palette_done(done);
        }
        if self.context_line().is_some_and(|l| self.inside(at, l[0].rect)) {
            return;
        }
        self.commands = None;
        self.changed();
    }

    /// Rows of the session the context line lies over.
    fn covered_rows(&self) -> usize {
        self.context_line().map_or(0, |l| (l[0].rect.3 / self.fonts.cell_height).ceil() as usize)
    }

    /// A press on the context line: taken by it, the ended session cleared away by its button.
    fn context_press(&mut self, at: (f64, f64)) -> bool {
        let Some(line) = self.context_line() else { return false };
        if !self.inside(at, line[0].rect) {
            return false;
        }
        if self.context().is_some_and(|c| c.tone == Tone::Ended) && line.get(2).is_some_and(|b| self.inside(at, b.rect)) {
            self.dismiss();
        }
        true
    }

    /// The topbar's height, buffer pixels: none when it is off and the window manager draws
    /// the title bar.
    fn bar_height(&self) -> f32 {
        if self.config.topbar || self.config.decorations == config::Decorations::Client {
            (BAR * self.scale as f32).max(self.fonts.cell_height * 1.4).round()
        } else {
            0.0
        }
    }

    /// The session shown as the list has it.
    fn shown_info(&self) -> Option<&proto::SessionInfo> {
        self.list.sessions.iter().find(|s| s.name == self.name)
    }

    /// The topbar: the session's name, folder, the program in front and how it stands, the
    /// other sessions' marks while the list is folded away, and the buttons; buffer pixels.
    fn topbar(&self) -> Option<Topbar> {
        let h = self.bar_height();
        if h == 0.0 {
            return None;
        }
        let (w, _) = self.buffer_size();
        let w = w as f32;
        let p = &self.palette;
        let bg = p.mix(0.08);
        let dim = p.mix(0.55);
        let cw = self.fonts.cell_width;
        let width = |s: &str| unicode_width::UnicodeWidthStr::width(s) as f32 * cw;
        let lit = |which| p.mix(if self.pressed == Some(Target::Top(which)) { 0.26 } else { 0.16 });
        let button = |at: f32, which: TopButton| {
            let bg = if self.pressed.or(self.hover) == Some(Target::Top(which)) { lit(which) } else { bg };
            (which, Label { text: which.icon().into(), rect: (at, 0.0, h, h), bg, fg: p.foreground, bold: true, alpha: 1.0 })
        };
        let mut buttons = vec![button(0.0, TopButton::Sidebar)];
        let mut right = vec![TopButton::History, TopButton::Find, TopButton::More];
        if self.config.decorations == config::Decorations::Client {
            right.push(TopButton::Close);
        }
        for (i, which) in right.iter().rev().enumerate() {
            buttons.push(button(w - h * (i + 1) as f32, *which));
        }
        let room = (w - h * (1 + right.len()) as f32 - cw).max(0.0);
        let info = self.shown_info();
        let name = if self.name.is_empty() { self.window_title.clone() } else { self.name.clone() };
        let home = std::env::var("HOME").unwrap_or_default();
        let cwd = info.and_then(|i| i.cwd.clone()).map(|c| match c.strip_prefix(&home) {
            Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => format!("~{rest}"),
            _ => c,
        });
        let program = info.and_then(|i| i.program.clone());
        let ended = self.ended.or(info.and_then(|i| i.ended)).map(lang::t().ended_bar);
        let marks = if self.side_cols() == 0 {
            let others = self.list.sessions.iter().filter(|s| s.name != self.name);
            let (bells, unseen) = others.fold((0, 0), |(b, u), s| (b + s.bell as usize, u + (s.unseen && !s.bell) as usize));
            [(bells > 0).then(|| format!("! {bells}")), (unseen > 0).then(|| format!("• {unseen}"))].into_iter().flatten().collect::<Vec<_>>().join("  ")
        } else {
            String::new()
        };
        // What does not fit goes: the folder's start, then the folder, then the program.
        let mut parts = [cwd, program, ended];
        let rest = loop {
            let rest: String = parts.iter().flatten().map(|p| format!(" · {p}")).collect();
            let marks_w = if marks.is_empty() { 0.0 } else { width(&marks) + 2.0 * cw };
            let over = width(&name) + width(&rest) + 2.0 * cw + marks_w - room;
            if over <= 0.0 {
                break rest;
            }
            let cells = |s: &str| unicode_width::UnicodeWidthStr::width(s);
            if let Some(cwd) = parts[0].as_mut().filter(|c| cells(c) > 12) {
                *cwd = tui::fit_end(cwd, cells(cwd).saturating_sub((over / cw).ceil() as usize).max(12));
                continue;
            }
            match parts[..2].iter_mut().find(|p| p.is_some()) {
                Some(p) => *p = None,
                None => break rest,
            }
        };
        let name_w = (width(&name) + 2.0 * cw).min(room);
        let rest_w = width(&rest).min((room - name_w).max(0.0));
        let mut words = vec![
            Label { text: String::new(), rect: (0.0, 0.0, w, h), bg, fg: p.foreground, bold: false, alpha: 1.0 },
            Label { text: name, rect: (h, 0.0, name_w, h), bg, fg: p.foreground, bold: true, alpha: 0.0 },
            Label { text: rest, rect: (h + name_w - cw, 0.0, rest_w, h), bg, fg: dim, bold: false, alpha: 0.0 },
        ];
        if !marks.is_empty() && h + name_w + rest_w + width(&marks) + cw <= h + room {
            let mw = width(&marks) + 2.0 * cw;
            words.push(Label { text: marks, rect: (h + room - mw, 0.0, mw, h), bg, fg: p.rgb(proto::Color::Indexed(3)), bold: true, alpha: 0.0 });
        }
        Some(Topbar { words, buttons })
    }

    fn labels(&self) -> Vec<Label> {
        let bar = self.topbar().into_iter().flat_map(|t| t.words.into_iter().chain(t.buttons.into_iter().map(|(_, l)| l)));
        bar.chain(self.scrollbar_labels()).chain(self.badge()).chain(self.palette_rows().into_iter().flatten().flat_map(|(_, l)| l)).chain(self.history_body()).chain(self.history_rows().into_iter().flatten().flat_map(|r| r.labels)).chain(self.context_line().into_iter().flatten()).chain(self.menu_labels()).chain(self.tip_label()).collect()
    }

    /// The tooltip under the topbar button the pointer rested on: what it does, and its key.
    fn tip_label(&self) -> Option<Label> {
        let Some(Target::Top(which)) = self.hover.filter(|_| self.tip.is_some_and(|(_, shown)| shown)) else { return None };
        let bar = self.topbar()?;
        let (_, button) = bar.buttons.iter().find(|(b, _)| *b == which)?;
        let name = (lang::t().action)(which.action());
        let text = match self.config.keys.short_of(which.action()) {
            Some(key) => format!("{name}  {key}"),
            None => name.to_owned(),
        };
        let (cw, ch) = (self.fonts.cell_width, self.fonts.cell_height);
        let (bw, _) = self.buffer_size();
        let w = ((unicode_width::UnicodeWidthStr::width(text.as_str()) + 2) as f32 * cw).min(bw as f32);
        let x = (button.rect.0 + (button.rect.2 - w) / 2.0).clamp(0.0, bw as f32 - w);
        let rect = (x, button.rect.1 + button.rect.3 + (ch * 0.25).round(), w, (ch * 1.5).round());
        let p = &self.palette;
        let bg = p.background.map(|c| c + (1.0 - c) * 0.16);
        Some(Label { text, rect, bg, fg: p.foreground, bold: false, alpha: 0.97 })
    }

    /// What a press at a surface point would land on, as the presses find it.
    fn target_at(&self, at: (f64, f64)) -> Option<Target> {
        if self.menu.is_some() {
            return None;
        }
        if let Some(bar) = self.topbar()
            && self.inside(at, bar.words[0].rect)
        {
            return bar.buttons.iter().find(|(_, l)| self.inside(at, l.rect)).map(|(b, _)| Target::Top(*b));
        }
        if self.commands.is_some() {
            return self.palette_rows()?.into_iter().find(|(_, l)| self.inside(at, l[0].rect)).map(|(i, _)| Target::Palette(i));
        }
        if self.history.is_some() {
            return None;
        }
        if let Some((row, col)) = self.side_cell(at) {
            return self.list.side_hit_at(row, col, self.side_shown() as u16, self.full_grid().rows).map(Target::Side);
        }
        let picker = self.picker.as_ref()?;
        let l = self.layout();
        let row = (at.1 * self.scale - l.origin.1 as f64) / l.cell.1 as f64;
        let col = ((at.0 * self.scale - l.origin.0 as f64) / l.cell.0 as f64).max(0.0);
        let grid = self.full_grid();
        (row >= 0.0).then(|| picker.hit_at(row as usize, col as usize, grid.cols, grid.rows)).flatten().map(Target::Picker)
    }

    /// What the pointer is over and what a press holds: drawn again when they change, the
    /// tooltip waited for anew on another topbar button.
    fn set_hover(&mut self, hover: Option<Target>, pressed: Option<Target>) {
        if hover != self.hover {
            self.tip = None;
            if let Some(Target::Top(_)) = hover {
                self.holds += 1;
                self.tip = Some((self.holds, false));
                self.out.push(Effect::Hold { id: TIP, hold: self.holds, after: TIP_AFTER });
            }
        }
        if (hover, pressed) != (self.hover, self.pressed) {
            (self.hover, self.pressed) = (hover, pressed);
            self.changed();
        }
    }

    /// The pointer's hover and press followed: during a drag (selecting, the scrollbars, the
    /// list's edge, a program's) it is over nothing.
    fn follow_pointer(&mut self, at: (f64, f64), kind: Pointer) {
        let dragging = self.selecting_with_pointer || self.mouse_held.is_some() || self.edge_drag || self.bar_drag.is_some() || self.along_drag.is_some();
        match kind {
            Pointer::Leave => self.set_hover(None, None),
            Pointer::Press(Some(mouse::Button::Left)) => {
                let target = self.target_at(at);
                self.set_hover(target, target);
            }
            Pointer::Release(_) => {
                let target = self.target_at(at);
                self.set_hover(target, None);
            }
            Pointer::Motion | Pointer::Over => {
                let target = self.target_at(at).filter(|_| !dragging);
                self.set_hover(target, self.pressed.filter(|p| Some(*p) == target));
            }
            _ => {}
        }
    }

    fn menu_labels(&self) -> Vec<Label> {
        let p = &self.palette;
        self.menu
            .iter()
            .flat_map(|m| &m.items)
            .map(|(item, rect)| Label { text: item.words().into(), rect: *rect, bg: p.mix(0.16), fg: p.foreground, bold: false, alpha: 0.97 })
            .collect()
    }

    /// The menu at a surface point: the link there, the selection, and what is always there.
    fn show_menu(&mut self, at: (f64, f64), link: Option<String>) {
        let mut items: Vec<menu::Item> = link.map(menu::Item::OpenLink).into_iter().collect();
        if self.selection.zip(self.screen.as_ref()).is_some_and(|(sel, s)| !sel.text(s).is_empty()) {
            items.push(menu::Item::Copy);
        }
        items.extend([menu::Item::Paste, menu::Item::NewWindow]);
        let (bw, bh) = self.buffer_size();
        let s = self.scale as f32;
        let cell = (self.fonts.cell_width, self.fonts.cell_height);
        self.menu = Some(menu::Menu::at(items, (at.0 as f32 * s, at.1 as f32 * s), cell, (bw as f32, bh as f32), self.bar_height(), s));
        self.changed();
    }

    fn menu_item_at(&self, at: (f64, f64)) -> Option<menu::Item> {
        let s = self.scale as f32;
        self.menu.as_ref()?.hit((at.0 as f32 * s, at.1 as f32 * s)).cloned()
    }

    /// An item of the menu done, or (none) the menu put away with the selection.
    fn menu_do(&mut self, item: Option<menu::Item>) {
        self.menu = None;
        match item {
            Some(menu::Item::OpenLink(link)) => self.open(&link),
            Some(menu::Item::Copy) => self.copy_selection(),
            Some(menu::Item::Paste) => self.paste_clipboard(),
            Some(menu::Item::NewWindow) => self.send(Request::Cwd),
            None => {}
        }
        self.selection = None;
        self.changed();
    }

    /// The scrollbar, while scrolling, looking back or a little after.
    fn scrollbar(&self) -> Option<scrollbar::Bar> {
        let screen = self.screen.as_ref().filter(|s| self.picker.is_none() && s.history > 0 && !s.modes.alt_screen)?;
        let shown = self.offset > 0 || self.scroller.is_moving() || self.bar_drag.is_some() || self.bar_until.is_some_and(|t| t > std::time::Instant::now());
        if !shown {
            return None;
        }
        let s = self.scale as f32;
        let (bw, bh) = self.buffer_size();
        let (w, margin) = ((6.0 * s).round(), (3.0 * s).round());
        let top = self.bar_height() + margin;
        Some(scrollbar::Bar {
            track: (bw as f32 - w - margin, top, w, bh as f32 - top - margin),
            history: screen.history,
            rows: (screen.rows - screen.above) as usize,
            min_thumb: 24.0 * s,
        })
    }

    /// The lines up the view is, part of one too.
    fn lines_up(&self) -> f64 {
        self.scroller.px.clamp(0.0, self.max_scroll()) / self.fonts.cell_height as f64
    }

    /// The bar along the bottom while long lines shown whole are moved along, or a little after.
    fn along_bar(&self) -> Option<scrollbar::Along> {
        let max = self.max_hscroll();
        let shown =
            self.hscroll.px > 0.0 || self.hscroll.is_moving() || self.along_drag.is_some() || self.along_until.is_some_and(|t| t > std::time::Instant::now());
        if max <= 0.0 || !shown {
            return None;
        }
        let s = self.scale as f32;
        let (bw, bh) = self.buffer_size();
        let (h, margin) = ((6.0 * s).round(), (3.0 * s).round());
        let pad = self.config.padding * s;
        let left = self.pane_left().max(pad);
        let view = self.pane_width();
        Some(scrollbar::Along {
            track: (left, bh as f32 - h - margin, bw as f32 - left - 2.0 * margin - 6.0 * s, h),
            total: view + max,
            view,
            min_thumb: 24.0 * s,
        })
    }

    fn along_grab(&mut self, (x, y): (f64, f64)) -> bool {
        let Some(bar) = self.along_bar() else { return false };
        let s = self.scale;
        let (bx, by) = ((x * s) as f32, (y * s) as f32);
        let (tx, ty, tw, th) = bar.track;
        if by < ty - 18.0 * s as f32 || by > ty + th || bx < tx || bx > tx + tw {
            return false;
        }
        let (left, width) = bar.thumb(self.hscroll.px);
        self.along_drag = Some(if bx >= left && bx <= left + width { bx - left } else { width / 2.0 });
        self.along_drag_to(x);
        true
    }

    fn along_drag_to(&mut self, x: f64) {
        let (Some(bar), Some(grab)) = (self.along_bar(), self.along_drag) else { return };
        let to = bar.at((x * self.scale) as f32 - grab);
        self.hscroll.jump(to - self.hscroll.px, self.max_hscroll());
        self.changed();
    }

    fn scrollbar_labels(&self) -> Vec<Label> {
        let along = self.along_bar().map(|bar| {
            let (left, width) = bar.thumb(self.hscroll.px);
            let (_, y, _, h) = bar.track;
            let p = &self.palette;
            Label {
                text: String::new(),
                rect: (left, y, width, h),
                bg: p.foreground,
                fg: p.foreground,
                bold: false,
                alpha: if self.along_drag.is_some() { 0.8 } else { 0.45 },
            }
        });
        let mut out = self.scrollbar_labels_up();
        out.extend(along);
        out
    }

    fn scrollbar_labels_up(&self) -> Vec<Label> {
        let Some(bar) = self.scrollbar() else { return Vec::new() };
        let p = &self.palette;
        let (x, _, w, _) = bar.track;
        let s = self.scale as f32;
        let patch = |rect, bg, alpha| Label { text: String::new(), rect, bg, fg: bg, bold: false, alpha };
        let mut out = Vec::new();
        let tick = |y: f32| (x - 3.0 * s, (y - s).round(), w + 3.0 * s, (2.0 * s).max(1.0));
        out.extend(self.prompt_lines.iter().map(|&l| patch(tick(bar.tick(l)), p.foreground, 0.5)));
        if let Some(find) = &self.find {
            for (i, m) in find.matches.iter().enumerate() {
                let current = i == find.current;
                out.push(patch(tick(bar.tick(m.line)), if current { p.cursor } else { p.rgb(subline_terminal_proto::Color::Indexed(3)) }, 1.0));
            }
        }
        let (top, height) = bar.thumb(self.lines_up());
        out.push(patch((x, top, w, height), p.foreground, if self.bar_drag.is_some() { 0.8 } else { 0.45 }));
        out
    }

    /// A press at a surface point on the scrollbar takes the thumb (at once to there, off it);
    /// false when it is not on it.
    fn bar_grab(&mut self, (x, y): (f64, f64)) -> bool {
        let Some(bar) = self.scrollbar() else { return false };
        let s = self.scale;
        let (bx, by) = ((x * s) as f32, (y * s) as f32);
        let (tx, ty, _, th) = bar.track;
        if bx < tx - 18.0 * s as f32 || by < ty || by > ty + th {
            return false;
        }
        let (top, height) = bar.thumb(self.lines_up());
        let grab = if by >= top && by <= top + height { by - top } else { height / 2.0 };
        self.bar_drag = Some(grab);
        self.bar_drag_to(y);
        true
    }

    fn bar_drag_to(&mut self, y: f64) {
        let (Some(bar), Some(grab)) = (self.scrollbar(), self.bar_drag) else { return };
        let up = bar.up_at((y * self.scale) as f32 - grab);
        self.scroller.jump(up * self.fonts.cell_height as f64 - self.scroller.px, self.max_scroll());
        self.follow_scroll();
        self.changed();
    }

    /// Keys while the find bar is up.
    fn find_key(&mut self, event: &Key) {
        let shift = self.modifiers.shift;
        let Some(find) = &mut self.find else { return };
        let mut search = None;
        match event.keysym {
            Keysym::Escape => self.find = None,
            Keysym::Return | Keysym::KP_Enter => {
                let n = find.matches.len();
                if n > 0 {
                    find.current = if shift { (find.current + n - 1) % n } else { (find.current + 1) % n };
                }
                self.show_found();
            }
            Keysym::BackSpace => {
                find.query.pop();
                search = Some(find.query.clone());
            }
            _ => {
                if let Some(t) = event.utf8.as_deref().filter(|t| !t.is_empty() && !t.chars().any(char::is_control)) {
                    find.query.push_str(t);
                    search = Some(find.query.clone());
                }
            }
        }
        if let Some(query) = search {
            self.send(Request::Find { query });
        }
        self.changed();
    }

    /// Scrolls to the match shown when it is out of sight.
    fn show_found(&mut self) {
        let Some(m) = self.find.as_ref().and_then(find::Find::shown) else { return };
        self.show_line(m.line, false);
        if self.unwrap {
            self.show_col(m.col as usize + m.len as usize);
            self.show_col(m.col as usize);
        }
    }

    /// Scrolls so that line `up` (up from the bottom) is in sight, not under the context line:
    /// at the top when asked, else in the middle unless it is already shown.
    fn show_line(&mut self, up: usize, at_top: bool) {
        let covered = self.covered_rows();
        let Some(screen) = &self.screen else { return };
        let rows = (screen.rows - screen.above) as usize;
        let offset = if at_top {
            up.saturating_sub(rows - 1)
        } else if up >= self.offset + covered && up < self.offset + rows {
            return;
        } else {
            up.saturating_sub((rows + covered) / 2)
        };
        let offset = offset.min(screen.history);
        self.scroller.jump(offset as f64 * self.fonts.cell_height as f64 - self.scroller.px, self.max_scroll());
        self.follow_scroll();
        self.changed();
    }

    /// The prompts came: to the one above the view's top, or below it.
    fn jump_to_prompt(&mut self, prompts: Vec<usize>) {
        let (Some(up), Some(screen)) = (self.pending_jump.take(), &self.screen) else { return };
        let top = self.offset + (screen.rows - screen.above) as usize - 1;
        let target = if up { prompts.iter().copied().filter(|&l| l > top).min() } else { prompts.iter().copied().filter(|&l| l < top).max() };
        match target {
            Some(line) => self.show_line(line, true),
            None if !up => self.to_bottom(),
            None => {}
        }
    }

    /// Whether a surface point falls in a rectangle of buffer pixels.
    fn inside(&self, (x, y): (f64, f64), (rx, ry, rw, rh): (f32, f32, f32, f32)) -> bool {
        let s = self.scale as f64;
        let (x, y) = ((x * s) as f32, (y * s) as f32);
        x >= rx && x <= rx + rw && y >= ry && y <= ry + rh
    }

    fn on_badge(&self, at: (f64, f64)) -> bool {
        self.badge().is_some_and(|b| self.inside(at, b.rect))
    }

    /// A press on the title bar: closing, or moving the window. False when it is not on it.
    fn bar_press(&mut self, at: (f64, f64)) -> bool {
        let Some(bar) = self.topbar() else { return false };
        if !self.inside(at, bar.words[0].rect) {
            return false;
        }
        match bar.buttons.iter().find(|(_, l)| self.inside(at, l.rect)).map(|(b, _)| *b) {
            Some(TopButton::Sidebar) => self.toggle_expanded(),
            Some(TopButton::Find) => {
                self.perform(bindings::Action::Find);
            }
            Some(TopButton::More) => self.open_palette(),
            Some(TopButton::History) => {
                if self.history.take().is_none() {
                    self.open_history();
                }
                self.changed();
            }
            Some(TopButton::Close) => {
                self.send(Request::Detach);
                self.exit = true;
            }
            None if self.config.decorations == config::Decorations::Client => self.out.push(Effect::MoveWindow),
            None => {}
        }
        true
    }

    /// Back to the live screen.
    fn to_bottom(&mut self) {
        self.scroller.reset();
        self.follow_scroll();
        self.changed();
    }

    /// The frame to draw now, glyphs put into the atlas on the way.
    pub fn frame(&mut self, atlas: &mut scene::Atlas, texture: &mut dyn scene::Texture) -> scene::Frame {
        if self.hscroll.px != self.along_seen {
            self.along_seen = self.hscroll.px;
            self.along_until = Some(std::time::Instant::now() + BAR_LINGER);
        }
        let labels = self.labels();
        let grid = self.full_grid();
        let size = self.buffer_size();
        let layout = self.layout();
        // The cursor told to the input method (and the compositor, which may lift the window to
        // keep it above an on-screen keyboard) only while it is in sight: looking back in the
        // history it is far below the window.
        let side_keys = self.side_focus && self.side_shown() > 0 && self.picker.is_none();
        let caret = self.context_caret();
        if let Some(rect) = caret {
            if self.ime_cursor != Some(rect) {
                self.ime_cursor = Some(rect);
                self.out.push(Effect::ImeCursor(rect));
            }
        } else if let Some(c) = self.screen.as_ref().map(|s| s.cursor).filter(|c| c.visible && self.offset == 0 && !side_keys) {
            let s = self.scale as f32;
            let x = (layout.origin.0 + c.col as f32 * layout.cell.0) / s;
            let above = self.screen.as_ref().map_or(0.0, |s| s.above as f32);
            let y = (layout.origin.1 + (c.row as f32 - above) * layout.cell.1 + layout.shift) / s;
            let rect = (x as i32, y as i32, (layout.cell.0 / s) as i32, (layout.cell.1 / s) as i32);
            if self.ime_cursor != Some(rect) {
                self.ime_cursor = Some(rect);
                self.out.push(Effect::ImeCursor(rect));
            }
        }
        let mix = |by: f32| {
            let [r, g, bl] = self.palette.mix(by).map(|v| (v * 255.0).round() as u8);
            proto::Color::Rgb(r, g, bl)
        };
        let (plain, raised, pressed) = (mix(0.12), mix(0.2), mix(0.28));
        let surface = |mut screen: Screen| {
            for cell in &mut screen.cells {
                for c in [&mut cell.bg, &mut cell.fg] {
                    match *c {
                        tui::SURFACE => *c = plain,
                        tui::RAISED => *c = raised,
                        tui::PRESSED => *c = pressed,
                        _ => {}
                    }
                }
            }
            screen
        };
        let lit = |side: bool| match self.pressed.map(|t| (t, true)).or(self.hover.map(|t| (t, false))) {
            Some((Target::Side(h), p)) if side => Some((h, p)),
            Some((Target::Picker(h), p)) if !side => Some((h, p)),
            _ => None,
        };
        self.list.lit = lit(true);
        if let Some(picker) = &mut self.picker {
            picker.lit = lit(false);
        }
        let picked = self.picker.as_ref().map(|p| surface(p.screen(grid.cols, grid.rows)));
        let side_cols = self.side_shown();
        let side = (side_cols > 0 && picked.is_none()).then(|| surface(self.list.side_screen(side_cols as u16, grid.rows, self.side_focus)));
        // The sidebar has the keys: the input method composes on its search line.
        if let Some(c) = side.as_ref().map(|s| s.cursor).filter(|_| side_keys && caret.is_none()) {
            let (s, (ox, oy), l) = (self.scale as f32, self.side_origin(), self.base_layout());
            let rect = (((ox + c.col as f32 * l.cell.0) / s) as i32, ((oy + c.row as f32 * l.cell.1) / s) as i32, (l.cell.0 / s) as i32, (l.cell.1 / s) as i32);
            if self.ime_cursor != Some(rect) {
                self.ime_cursor = Some(rect);
                self.out.push(Effect::ImeCursor(rect));
            }
        }
        let browsed = self.browse.as_ref().and_then(|(_, s)| s.as_ref()).filter(|_| picked.is_none());
        let live = picked.is_none() && self.browse.is_none();
        let screen = picked.as_ref().or(browsed).or(self.screen.as_ref().filter(|_| self.browse.is_none()));
        let selected = self.selection.filter(|_| live).zip(screen).map(|(sel, screen)| sel.span(screen));
        let found = self.find.as_ref().zip(screen.filter(|_| live)).map(|(f, s)| f.on_screen(s)).unwrap_or_default();
        let sharp = self.sharp && self.pinch.is_none() && self.zoom != 1.0;
        let left = self.pane_left();
        let (layout, view) = if sharp {
            let z = self.zoom;
            let at = |v: f32, pan: f32, from: f32| (v - from) * z + from + pan;
            let zoomed = Layout {
                origin: (at(layout.origin.0, self.pan.0, left), at(layout.origin.1, self.pan.1, 0.0)),
                pad: layout.pad,
                top: layout.top,
                cell: (layout.cell.0 * z, layout.cell.1 * z),
                scale: layout.scale * z,
                shift: layout.shift * z,
            };
            self.fonts.draw = self.fonts.size * z;
            (zoomed, (1.0, 0.0, 0.0))
        } else {
            self.fonts.draw = self.fonts.size;
            (layout, (self.zoom, self.pan.0 + left * (1.0 - self.zoom), self.pan.1))
        };
        let cursor_on = self.blink_on || picked.is_some();
        let side_layout = {
            let l = self.base_layout();
            scene::Layout { origin: self.side_origin(), shift: 0.0, ..l }
        };
        let focused = self.focused && !(self.side_focus && side.is_some()) && self.browse.is_none();
        let over = self.side_cols() == 0;
        let content = scene::Content {
            screen,
            size,
            layout,
            focused,
            cursor_on,
            preedit: if side_keys || caret.is_some() { "" } else { &self.preedit },
            selected,
            found: &found,
            view,
            labels: &labels,
            side: side.as_ref().map(|s| (s, side_layout, if side_keys && caret.is_none() { self.preedit.as_str() } else { "" }, over)),
        };
        let frame = scene::build(atlas, texture, &mut self.fonts, &self.palette, &content);
        self.frames += 1;
        self.dirty = false;
        frame
    }

    /// Something shown changed: a frame is wanted.
    pub fn changed(&mut self) {
        self.dirty = true;
        self.out.push(Effect::Redraw);
    }

    /// A press on the sidebar's cell: the keys come to it, and a session pressed is shown here.
    fn side_tap(&mut self, row: usize, col: usize) {
        let (cols, rows, shift) = (self.side_shown() as u16, self.full_grid().rows, self.modifiers.shift);
        self.side_focus = true;
        if let Some(choice) = self.list.side_tap(row, col, cols, rows, shift) {
            self.side_choose(choice);
        }
        self.changed();
    }

    fn set_title(&mut self) {
        let title = match () {
            _ if self.picker.is_some() => lang::t().picker_title.to_owned(),
            _ if self.title.is_empty() => self.name.clone(),
            _ => format!("{} — {}", self.name, self.title),
        };
        self.out.push(Effect::Title(title.clone()));
        self.window_title = title;
        if self.bar_height() > 0.0 {
            self.changed();
        }
    }

    pub fn notice(&mut self, notice: Notice) {
        let notice = match notice {
            // Rows of the screen shown, on it.
            Notice::Rows(rows) => {
                let Some(mut screen) = self.screen.take() else { return };
                if !screen.apply(rows) {
                    return;
                }
                Notice::Screen(screen)
            }
            n => n,
        };
        match notice {
            Notice::Screen(screen) => {
                // Output arrived while looking back: the daemon kept the view still by looking
                // further up, and the scroller follows.
                // (A screen answering an older place the window has since scrolled from is no
                // new output.)
                if self.offset > 0 && screen.scrolled > 0 {
                    self.scroller.px += screen.scrolled as f64 * self.fonts.cell_height as f64;
                    self.offset += screen.scrolled;
                    self.unseen = true;
                }
                let cursor = (screen.cursor.visible && screen.offset == 0).then_some(screen.cursor.col as usize);
                self.screen = Some(screen);
                if let Some(col) = cursor.filter(|_| std::mem::take(&mut self.follow_cursor)) {
                    self.show_col(col);
                }
                self.changed();
            }
            Notice::Attached { name } => {
                if let Some(current) = self.picker.as_mut().and_then(|p| p.current.as_mut()) {
                    current.clone_from(&name);
                }
                self.list.current = Some(name.clone());
                self.list.side_follow();
                if !self.side_focus {
                    self.list.choose_current();
                }
                (self.ended, self.browse) = (None, None);
                self.send(Request::List);
                self.name = name;
                self.set_title();
            }
            Notice::Title(title) => {
                self.title = title;
                self.set_title();
            }
            // The session shown ended: its last screen stays under a bar until another is
            // chosen or it is cleared away.
            Notice::Exited { code } => {
                self.ended = Some(code);
                self.send(Request::List);
                self.changed();
            }
            Notice::Sessions(sessions) => {
                self.list.set_sessions(sessions.clone());
                if !self.side_focus {
                    self.list.choose_current();
                }
                if let Some(picker) = &mut self.picker {
                    picker.set_sessions(sessions);
                }
                if std::mem::take(&mut self.starting) {
                    self.go_recent(None);
                }
                self.changed();
            }
            // Refused while choosing (a name taken): told on the list.
            Notice::Error(err) if self.picker.is_none() && self.side_focus => {
                self.list.error(err);
                self.changed();
            }
            Notice::Error(err) if self.picker.is_some() => {
                if let Some(picker) = &mut self.picker {
                    picker.error(err);
                }
                self.changed();
            }
            Notice::Error(err) => {
                eprintln!("subline-terminal: {err}");
                if self.screen.is_none() {
                    self.exit = true;
                }
            }
            Notice::Clipboard(text) => self.set_clipboard(text),
            Notice::Found(matches) => {
                if let Some(find) = &mut self.find {
                    find.matches = matches;
                    find.current = 0;
                    self.show_found();
                    self.changed();
                }
            }
            Notice::History(commands) => {
                if let Some(h) = &mut self.history {
                    h.commands = commands.clone();
                    h.heard = true;
                    h.selected = h.selected.min(commands.len().saturating_sub(1));
                    self.changed();
                }
            }
            Notice::Prompts(prompts) => {
                self.prompt_lines = prompts.clone();
                self.jump_to_prompt(prompts);
                self.changed();
            }
            Notice::CommandOutput(text) => self.set_clipboard(text),
            Notice::Cwd(cwd) => self.out.push(Effect::NewWindow { args: vec!["new".into()], cwd: cwd.filter(|d| d.is_dir()) }),
            Notice::Notify { title, body } => self.notify(title, body),
            Notice::Bell => self.notify(String::new(), lang::t().bell.into()),
            Notice::Redrawn(done) => {
                if let Some(picker) = &mut self.picker {
                    picker.redrawn(done);
                    self.changed();
                }
            }
            Notice::Peek { name, screen } => {
                if let Some((_, shown)) = self.browse.as_mut().filter(|(n, _)| *n == name) {
                    *shown = screen;
                    self.changed();
                }
            }
            // A session no window shows asked for a notification: told even while this window
            // has the keys, since it is not what the window shows.
            Notice::Elsewhere { name, title, body } => {
                let title = if title.is_empty() { name } else { format!("{name}: {title}") };
                self.out.push(Effect::Notify { title, body });
            }
            Notice::Hello { .. } | Notice::Rows(_) | Notice::Bytes(_) => {}
        }
    }

    /// The output's scale changed: the buffer, the glyphs and the grid follow.
    pub fn set_scale(&mut self, scale: f64) {
        if scale == self.scale || scale <= 0.0 {
            return;
        }
        self.scale = scale;
        self.out.push(Effect::Resized);
        self.set_font_size(self.font_size);
    }

    /// The window's new logical size: the grid follows.
    pub fn set_size(&mut self, size: (u32, u32)) {
        self.size = size;
        self.out.push(Effect::Resized);
        self.fit();
        self.changed();
    }

    fn set_font_size(&mut self, size: f32) {
        self.font_size = size.clamp(6.0, 72.0);
        self.fonts.set_size(self.font_size * self.scale as f32);
        self.fit();
        self.changed();
    }

    fn choose(&mut self, choice: picker::Choice) {
        let size = self.grid();
        let cwd = self.cwd();
        let current = self.picker.as_ref().and_then(|p| p.current.clone());
        match choice {
            picker::Choice::New(name) => {
                self.picker = None;
                self.switched();
                self.send(Request::New { name, size, cwd });
                self.attached_prefs();
                self.sent = Some(size);
            }
            // The list over the session shown, its own chosen: back to it as it was.
            picker::Choice::Attach(name) if current.as_ref() == Some(&name) => self.picker = None,
            picker::Choice::Attach(name) => {
                self.picker = None;
                self.switched();
                self.send(Request::Attach { name, size });
                self.attached_prefs();
                self.sent = Some(size);
            }
            picker::Choice::Open(name) => {
                self.out.push(Effect::NewWindow { args: vec!["attach".into(), name], cwd: None });
                if current.is_some() {
                    self.picker = None;
                }
            }
            picker::Choice::Kill(name) => {
                self.send(Request::Kill { name });
                self.send(Request::List);
            }
            picker::Choice::KillOthers(names) => {
                for name in names {
                    self.send(Request::Kill { name });
                }
                self.send(Request::List);
            }
            picker::Choice::Rename { from, to } => {
                self.send(Request::Rename { from, to });
                self.send(Request::List);
            }
            picker::Choice::Reload => self.reload(),
            picker::Choice::Prompt => {
                self.reload();
                self.send(Request::RedrawPrompts);
            }
            picker::Choice::Copy(text) => self.set_clipboard(text),
            picker::Choice::Preview(name) => {
                let previewed = name.and_then(|n| schemes::load(&n).ok()).and_then(|s| s.palette_of().ok());
                self.palette = previewed.unwrap_or_else(|| self.config.palette.clone());
                self.palette.opacity = self.config.palette.opacity;
            }
            picker::Choice::OpenConfig => self.open_config_file(),
            picker::Choice::Settings => self.open_settings(),
            picker::Choice::Collapse => self.toggle_expanded(),
            picker::Choice::Close if current.is_some() => self.picker = None,
            picker::Choice::Close => self.exit = true,
        }
        self.set_title();
    }

    /// The settings file in the desktop's editor, made first if missing.
    fn open_config_file(&mut self) {
        let path = config::path();
        if !path.exists() {
            let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
            let _ = std::fs::write(&path, "# subline-terminal's settings: `subline-terminal config schema` lists them.\n");
        }
        self.open(&path.to_string_lossy());
    }

    /// Another session is coming to this window: what the window kept of the one before goes.
    fn switched(&mut self) {
        self.offset = 0;
        self.asked_above = false;
        self.scroller.reset();
        self.hscroll.reset();
        self.selection = None;
        self.find = None;
        self.unseen = false;
        self.prompt_lines.clear();
    }

    /// The daemon went, as an upgrade does. When this program was installed anew too, the new
    /// one takes the window's place, or the client on PATH whose daemon now runs; else the
    /// window connects again.
    pub fn daemon_gone(&mut self) {
        if proto::stamp(&self.exe.0) != self.exe.1 {
            let args = self.reopen_args();
            self.out.push(Effect::Become(self.exe.0.clone(), args));
            return;
        }
        if let Some(client) = proto::client_of_running_daemon(&self.exe.0, std::env::var_os("PATH").as_deref()) {
            let args = self.reopen_args();
            self.out.push(Effect::Become(client, args));
            return;
        }
        self.reconnect();
    }

    /// What `subline-terminal` is given to show this window again: its session, or the picker.
    pub fn reopen_args(&self) -> Vec<String> {
        match self.name.is_empty() {
            true => vec!["pick".to_owned()],
            false => vec!["attach".to_owned(), self.name.clone()],
        }
    }

    /// The folder new sessions start in: this one's own when it was given one, else the
    /// program's.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn set_cwd(&mut self, cwd: std::path::PathBuf) {
        self.cwd = Some(cwd);
    }

    /// The environment new sessions start with, which the window told the daemon: this one's
    /// own when it was given one (`proto::with_shell` of it), else the program's.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn set_env(&mut self, env: Vec<Vec<u8>>) {
        self.env = Some(env);
    }

    fn cwd(&self) -> Option<std::path::PathBuf> {
        self.cwd.clone().or_else(|| std::env::current_dir().ok())
    }

    /// Connects again (to the new daemon) and shows what was shown.
    pub fn reconnect(&mut self) {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let stream = loop {
            match proto::connect_or_start() {
                Ok(stream) => break stream,
                Err(_) if std::time::Instant::now() < deadline => std::thread::sleep(Duration::from_millis(100)),
                Err(err) => {
                    eprintln!("subline-terminal: the daemon went away: {err}");
                    self.exit = true;
                    return;
                }
            }
        };
        let Ok(reader) = stream.try_clone() else { return };
        self.daemon = stream;
        self.out.push(Effect::Listen(reader));
        let size = self.grid();
        self.sent = Some(size);
        self.offset = 0;
        self.asked_above = false;
        self.scroller.reset();
        self.send(Request::Subscribe);
        if !self.name.is_empty() {
            let name = self.name.clone();
            self.send(Request::Attach { name, size });
            self.attached_prefs();
            self.send(Request::Focus(self.focused));
        }
    }

    /// The sidebar collapsed, the session alone, or brought back beside it.
    fn toggle_expanded(&mut self) {
        self.expanded = !self.expanded;
        self.side_unfocus();
        self.fit();
        self.changed();
    }

    /// The keys to the list, to search it and choose; over the session when it is collapsed.
    fn side_focus(&mut self) {
        self.drawer = self.side_cols() == 0;
        self.side_focus = true;
        self.list.side_follow();
        self.send(Request::List);
        self.changed();
    }

    /// The keys back to the session; the list marks the session shown, and what was looked
    /// at goes.
    fn side_unfocus(&mut self) {
        (self.side_focus, self.drawer, self.browse) = (false, false, None);
        self.list.choose_current();
        self.changed();
    }

    /// What was chosen on the list: as on the list over the window, but the list stays.
    fn side_choose(&mut self, choice: picker::Choice) {
        use picker::Choice;
        match choice {
            Choice::Close => self.side_unfocus(),
            Choice::Attach(name) if name == self.name => self.side_unfocus(),
            c @ (Choice::Attach(_) | Choice::New(_) | Choice::Open(_)) => {
                self.side_unfocus();
                self.choose(c);
            }
            Choice::Settings => self.open_settings(),
            Choice::Collapse => self.toggle_expanded(),
            c => self.choose(c),
        }
        self.follow_browse();
    }

    /// While the list has the keys, the session chosen on it is looked at, not attached, until
    /// it is taken up or the keys go back.
    fn follow_browse(&mut self) {
        let chosen = self.list.chosen_name().filter(|n| self.side_focus && *n != self.name);
        if chosen.as_ref() == self.browse.as_ref().map(|(n, _)| n) {
            return;
        }
        self.browse = chosen.map(|n| (n, None));
        self.ask_browse();
        self.changed();
    }

    /// The session looked at, asked for again.
    fn ask_browse(&mut self) {
        if let Some((name, _)) = &self.browse {
            let (name, rows) = (name.clone(), self.grid().rows);
            self.send(Request::Peek { name, offset: 0, rows });
        }
    }

    /// A key while the list has them: the terminal's keys that make sense there, the list's own
    /// otherwise.
    fn side_key(&mut self, event: &Key, action: Option<bindings::Action>) {
        use bindings::Action;
        let m = self.modifiers;
        match action {
            Some(Action::Sidebar) => self.toggle_expanded(),
            Some(Action::Sessions | Action::PickSession) => {}
            Some(
                action @ (Action::OpenConfig
                | Action::NewWindow
                | Action::CloseWindow
                | Action::Paste
                | Action::FontBigger
                | Action::FontSmaller
                | Action::FontReset
                | Action::NewSession
                | Action::NextSession
                | Action::PreviousSession
                | Action::GoTo(_)),
            ) => {
                self.perform(action);
            }
            _ => {
                self.list.side_follow();
                if let Some(choice) = self.list.key(event, &m) {
                    self.side_choose(choice);
                }
                self.follow_browse();
            }
        }
        self.changed();
    }

    /// The settings' page left for the sessions' (its tab, ^Tab): the list beside the session
    /// has the keys.
    fn page_left(&mut self) {
        if self.picker.as_ref().is_some_and(|p| p.tab == picker::Tab::Sessions) {
            self.picker = None;
            self.set_title();
            self.side_focus();
        }
    }

    /// The settings over the window.
    fn open_settings(&mut self) {
        self.side_unfocus();
        let mut page = picker::Picker::over(&self.name);
        page.show(picker::Tab::Settings);
        self.picker = Some(page);
        self.set_title();
        self.changed();
    }

    /// The session to start on, or the one to go to when `gone` is cleared away: the one used
    /// last that no window shows, else a new one.
    fn go_recent(&mut self, gone: Option<&str>) {
        let recent = self
            .list
            .sessions
            .iter()
            .filter(|s| s.ended.is_none() && s.attached == 0 && Some(s.name.as_str()) != gone)
            .max_by_key(|s| s.used_ms)
            .map(|s| s.name.clone());
        self.choose(match recent {
            Some(name) => picker::Choice::Attach(name),
            None => picker::Choice::New(None),
        });
    }

    /// The session shown, ended, cleared away: another comes in its place.
    fn dismiss(&mut self) {
        let name = self.name.clone();
        self.send(Request::Kill { name: name.clone() });
        self.go_recent(Some(&name));
    }

    /// The sessions running, in the list's order: another by `by` from the one shown.
    fn step_session(&mut self, by: isize) {
        let running = self.list.running();
        if running.is_empty() {
            return;
        }
        let at = running.iter().position(|n| *n == self.name).map_or(0, |i| i as isize);
        let to = (at + by).rem_euclid(running.len() as isize) as usize;
        self.choose(picker::Choice::Attach(running[to].clone()));
    }

    /// A desktop notification for what the program asked, while the window is not looked at.
    fn notify(&mut self, title: String, body: String) {
        if self.focused {
            return;
        }
        let title = if title.is_empty() { self.name.clone() } else { title };
        self.out.push(Effect::Notify { title, body });
    }

    /// What the session hears of this window once it is attached: its colours and how it shows
    /// long lines.
    fn attached_prefs(&mut self) {
        self.send_colors();
        if self.unwrap && self.picker.is_none() {
            self.send(Request::Unwrap(true));
        }
    }

    /// Long lines whole or wrapped: the view goes back to the bottom and the left.
    fn set_unwrap(&mut self, on: bool) {
        self.unwrap = on;
        self.hscroll.reset();
        self.scroller.reset();
        self.offset = 0;
        self.unseen = false;
        self.send(Request::Unwrap(on));
        self.changed();
    }

    /// The view is moved along sideways: long lines are shown whole and are wider than it.
    fn max_hscroll(&self) -> f64 {
        let Some(screen) = self.screen.as_ref().filter(|s| self.unwrap && !s.modes.alt_screen && self.picker.is_none()) else { return 0.0 };
        (screen.cols as f64 * self.fonts.cell_width as f64 - self.pane_width()).max(0.0)
    }

    /// Moves along to show `col`, when it is out of sight.
    fn show_col(&mut self, col: usize) {
        let (cw, view) = (self.fonts.cell_width as f64, self.pane_width());
        let (x, now) = (col as f64 * cw, self.hscroll.px);
        let to = if x < now {
            (x - 4.0 * cw).max(0.0)
        } else if x + cw > now + view {
            x + 4.0 * cw - view
        } else {
            return;
        };
        self.hscroll.jump(to - now, self.max_hscroll());
        self.changed();
    }

    /// The window's colours to the session, which answers programs that ask with them.
    fn send_colors(&mut self) {
        if self.picker.is_none() {
            let colors = self.palette.colors();
            self.send(Request::Colors(colors));
        }
    }

    /// The window's own colours again once no colour theme is being previewed (the list left
    /// another way than its Esc: another page, or the overlay closed).
    fn preview_kept(&mut self) {
        if !self.picker.as_ref().is_some_and(picker::Picker::previewing) {
            self.palette = self.config.palette.clone();
        }
    }

    pub fn key(&mut self, event: &Key) {
        if self.menu.take().is_some() {
            self.changed();
        }
        let action = self.action(event.keysym);
        if self.picker.is_some() {
            return self.picker_key(event, action);
        }
        if self.commands.is_some() {
            return self.palette_key(event, action);
        }
        if self.history.is_some() {
            return self.history_key(event, action);
        }
        if self.side_focus && self.side_shown() > 0 {
            return self.side_key(event, action);
        }
        // An ended session takes no keys: Enter clears it away.
        if self.ended.is_some() && action.is_none() {
            if matches!(event.keysym, Keysym::Return | Keysym::KP_Enter) {
                self.dismiss();
            }
            return;
        }
        if self.find.is_some() && action != Some(bindings::Action::Find) {
            if let Some(action) = action
                && self.perform(action)
            {
                return;
            }
            return self.find_key(event);
        }
        if let Some(action) = action
            && self.perform(action)
        {
            return;
        }
        self.key_to_session(event);
    }

    /// The terminal's own key `sym` is with the modifiers held, unless the settings await a key
    /// to write down.
    fn action(&self, sym: Keysym) -> Option<bindings::Action> {
        if self.picker.as_ref().is_some_and(picker::Picker::recording) {
            return None;
        }
        self.config.keys.action(sym, &self.modifiers)
    }

    /// Whether `sym` with `m` held is one of the terminal's own keys here, or the settings await
    /// it: the window keeps the others for the system.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn takes_key(&self, sym: Keysym, m: &Modifiers) -> bool {
        self.picker.as_ref().is_some_and(picker::Picker::recording) || self.config.keys.action(sym, m).is_some()
    }

    /// A key on the overlay: the terminal's keys that make sense over it, the overlay's own
    /// otherwise.
    fn picker_key(&mut self, event: &Key, action: Option<bindings::Action>) {
        use bindings::Action;
        let m = self.modifiers;
        match action {
            Some(Action::OpenConfig) => {}
            // The sessions: the settings go and the list beside the session has the keys.
            Some(Action::Sessions | Action::PickSession) => {
                if let Some(picker) = &mut self.picker {
                    picker.show(picker::Tab::Sessions);
                }
            }
            Some(action @ (Action::NewWindow | Action::CloseWindow | Action::Paste | Action::FontBigger | Action::FontSmaller | Action::FontReset)) => {
                self.perform(action);
            }
            _ => {
                if let Some(choice) = self.picker.as_mut().and_then(|p| p.key(event, &m)) {
                    self.choose(choice);
                }
            }
        }
        self.page_left();
        self.preview_kept();
        self.changed();
    }

    /// Does what a key of the terminal's own asks; false leaves the key to the program.
    fn perform(&mut self, action: bindings::Action) -> bool {
        use bindings::Action;
        let alt_screen = self.screen.as_ref().is_some_and(|s| s.modes.alt_screen);
        match action {
            Action::Copy => self.copy_selection(),
            Action::Paste => self.paste_clipboard(),
            Action::FontBigger => self.set_font_size(self.font_size + FONT_STEP),
            Action::FontSmaller => self.set_font_size(self.font_size - FONT_STEP),
            Action::FontReset => self.set_font_size(self.config.size),
            // In the session's folder, once the daemon tells it.
            Action::NewWindow => self.send(Request::Cwd),
            Action::Palette => self.open_palette(),
            Action::History => self.open_history(),
            Action::Find => {
                self.find = match self.find.take() {
                    Some(_) => None,
                    None => Some(find::Find::default()),
                };
                self.changed();
            }
            Action::PreviousCommand | Action::NextCommand => {
                self.pending_jump = Some(action == Action::PreviousCommand);
                self.send(Request::Prompts);
            }
            Action::ToggleWrap => self.set_unwrap(!self.unwrap),
            Action::CopyOutput => {
                let below = self.offset;
                self.send(Request::CommandOutput { below });
            }
            Action::PickSession | Action::Sessions => self.side_focus(),
            Action::Sidebar => self.toggle_expanded(),
            Action::NextSession => self.step_session(1),
            Action::PreviousSession => self.step_session(-1),
            Action::GoTo(n) => {
                if let Some(name) = self.list.running().get(n as usize - 1).cloned() {
                    self.choose(picker::Choice::Attach(name));
                }
            }
            Action::NewSession => self.choose(picker::Choice::New(None)),
            Action::CloseWindow => {
                self.send(Request::Detach);
                self.exit = true;
            }
            Action::RenameSession => {
                let name = self.name.clone();
                self.side_focus();
                self.list.rename(&name);
                self.changed();
            }
            Action::ScrollPageUp | Action::ScrollPageDown | Action::ScrollTop | Action::ScrollBottom if alt_screen => return false,
            Action::ScrollPageUp | Action::ScrollPageDown => {
                let page = self.screen.as_ref().map_or(1.0, |s| (s.rows - s.above).max(2) as f64 - 1.0);
                self.scroll(if action == Action::ScrollPageUp { -page } else { page }, self.pointer_at);
            }
            Action::ScrollTop => {
                self.scroller.jump(self.max_scroll(), self.max_scroll());
                self.follow_scroll();
                self.changed();
            }
            Action::ScrollBottom => self.to_bottom(),
            Action::LineStart
            | Action::LineEnd
            | Action::WordBack
            | Action::WordForward
            | Action::DeleteToLineStart
            | Action::DeleteToLineEnd
            | Action::DeleteWordForward
                if self.find.is_some() =>
            {
                return false;
            }
            Action::LineStart => self.send_key(Keysym::Home, None, Modifiers::default()),
            Action::LineEnd => self.send_key(Keysym::End, None, Modifiers::default()),
            Action::WordBack => self.send_key(Keysym::b, Some("b"), Modifiers { alt: true, ..Modifiers::default() }),
            Action::WordForward => self.send_key(Keysym::f, Some("f"), Modifiers { alt: true, ..Modifiers::default() }),
            Action::DeleteToLineStart => self.send_key(Keysym::u, Some("\x15"), Modifiers { ctrl: true, ..Modifiers::default() }),
            Action::DeleteToLineEnd => self.send_key(Keysym::k, Some("\x0b"), Modifiers { ctrl: true, ..Modifiers::default() }),
            Action::DeleteWordForward => self.send_key(Keysym::d, Some("d"), Modifiers { alt: true, ..Modifiers::default() }),
            Action::ClearHistory => {
                self.send(Request::ClearHistory);
                self.selection = None;
                self.to_bottom();
            }
            Action::SelectAll => {
                if let Some(s) = &self.screen {
                    let mut all = selection::Selection::new((s.above as usize, 0), selection::Unit::Line);
                    all.head = (s.rows as usize - 1, s.cols as usize - 1);
                    self.selection = Some(all);
                    self.selected();
                    self.changed();
                }
            }
            Action::OpenConfig => self.open_settings(),
        }
        true
    }

    /// `sym` sent to the program as if pressed with `m`, whatever is held.
    fn send_key(&mut self, sym: Keysym, text: Option<&str>, m: Modifiers) {
        let modes = self.screen.as_ref().map(|s| s.modes).unwrap_or_default();
        if let Some(bytes) = keys::encode_event(sym, text, &m, &modes, keys::Kind::Press) {
            self.typed(bytes);
        }
    }

    /// The settings file changed: what it says now, at once.
    fn reload(&mut self) {
        let stamp = proto::stamp(&config::path());
        if stamp == self.config_stamp {
            return;
        }
        self.config_stamp = stamp;
        let (mut config, warnings) = config::Config::load();
        for w in &warnings {
            eprintln!("subline-terminal: {}: {w}", config::path().display());
        }
        if config.font != self.config.font {
            self.fonts = Fonts::new(config.font.as_deref(), self.font_size * self.scale as f32, config.line_height);
            self.out.push(Effect::ForgetGlyphs);
        }
        let size = if config.size != self.config.size { config.size } else { self.font_size };
        self.fonts.line = config.line_height;
        let wrap = (config.wrap != self.config.wrap).then_some(!config.wrap);
        self.palette = config.palette.clone();
        lang::set(lang::resolve(&config.language));
        if self.edge_drag {
            config.sidebar_width = self.config.sidebar_width;
        }
        if config.shell != self.config.shell {
            proto::set_shell(&config.shell);
            let env = self.env.clone().map_or_else(proto::environment, proto::with_shell);
            self.send(Request::Environment(env));
        }
        self.list.keys = picker::SideKeys::of(&config.keys);
        self.config = config;
        self.send_colors();
        if let Some(unwrap) = wrap {
            self.set_unwrap(unwrap);
        }
        self.set_font_size(size);
        self.set_title();
    }

    fn key_to_session(&mut self, event: &Key) {
        self.key_as(event, keys::Kind::Press);
    }

    fn key_as(&mut self, event: &Key, kind: keys::Kind) {
        let modes = self.screen.as_ref().map(|s| s.modes).unwrap_or_default();
        let Some(bytes) = keys::encode_event(event.keysym, event.utf8.as_deref(), &self.modifiers, &modes, kind) else {
            return;
        };
        if kind == keys::Kind::Release {
            self.send(Request::Input(bytes));
        } else {
            self.typed(bytes);
        }
    }

    /// A key held down, repeating; the terminal's own keys repeat as pressed.
    pub fn key_repeat(&mut self, event: &Key) {
        if self.picker.is_some() || self.action(event.keysym).is_some() {
            return self.key(event);
        }
        self.key_as(event, keys::Kind::Repeat);
    }

    /// Focus came or went: the program hears it when it asked to.
    pub fn focus(&mut self, on: bool) {
        self.focused = on;
        self.blink_on = true;
        if !self.name.is_empty() {
            self.send(Request::Focus(on));
        }
        if self.picker.is_none() && self.screen.as_ref().is_some_and(|s| s.modes.focus_events) {
            self.send(Request::Input(if on { b"\x1b[I".to_vec() } else { b"\x1b[O".to_vec() }));
        }
        self.changed();
    }

    /// What was typed goes to the session, and the window back to the live screen.
    pub fn typed(&mut self, bytes: Vec<u8>) {
        self.selection = None;
        self.blink_on = true;
        self.follow_cursor = self.unwrap;
        if let Some(picker) = &mut self.picker {
            if let Some(choice) = picker.typed(&String::from_utf8_lossy(&bytes)) {
                self.choose(choice);
            }
            self.preview_kept();
            return self.changed();
        }
        if let Some(commands) = &mut self.commands {
            commands.typed(&String::from_utf8_lossy(&bytes));
            return self.changed();
        }
        if self.side_focus && self.side_shown() > 0 {
            if let Some(choice) = self.list.typed(&String::from_utf8_lossy(&bytes)) {
                self.side_choose(choice);
            }
            self.follow_browse();
            return self.changed();
        }
        if let Some(find) = &mut self.find {
            find.query.push_str(&String::from_utf8_lossy(&bytes));
            let query = find.query.clone();
            return self.send(Request::Find { query });
        }
        if self.offset != 0 || self.scroller.px != 0.0 {
            self.scroller.reset();
            self.follow_scroll();
        }
        self.send(Request::Input(bytes));
    }

    /// Keeps the zoomed page over the whole window.
    fn clamp_pan(&mut self) {
        let (w, h) = self.buffer_size();
        let (z, w) = (self.zoom, w as f32 - self.pane_left());
        self.pan = ((self.pan.0).clamp(w * (1.0 - z), 0.0), (self.pan.1).clamp(h as f32 * (1.0 - z), 0.0));
    }

    /// How far the zoomed page can move, across and down, buffer pixels.
    fn pan_range(&self) -> [f64; 2] {
        let (w, h) = self.buffer_size();
        let z = self.zoom as f64 - 1.0;
        [(w as f64 - self.pane_left() as f64) * z, h as f64 * z]
    }

    fn pinch_moved(&mut self) {
        let Some(p) = &self.pinch else { return };
        let (s, left) = (self.scale as f64, self.pane_left() as f64);
        let middle = ((p.at[0].0 + p.at[1].0) / 2.0 * s - left, (p.at[0].1 + p.at[1].1) / 2.0 * s);
        let distance = ((p.at[0].0 - p.at[1].0).hypot(p.at[0].1 - p.at[1].1)).max(1.0);
        let z = (p.zoom as f64 * distance / p.distance).clamp(1.0, MAX_ZOOM as f64);
        // The point of the page under the fingers' middle when they began stays under it.
        let page = ((p.middle.0 * s - left - p.pan.0 as f64) / p.zoom as f64, (p.middle.1 * s - p.pan.1 as f64) / p.zoom as f64);
        self.zoom = z as f32;
        self.pan = ((middle.0 - page.0 * z) as f32, (middle.1 - page.1 * z) as f32);
        self.clamp_pan();
        self.changed();
    }

    /// After a pinch: back to none when nearly none, else the font at the zoom for sharp glyphs.
    fn zoom_settled(&mut self) {
        if self.zoom < 1.05 {
            self.zoom = 1.0;
            self.pan = (0.0, 0.0);
        }
        self.panner.iter_mut().for_each(scroll::Scroller::reset);
        self.sharp = self.zoom != 1.0;
        self.changed();
    }

    /// The cell under a surface point, kept on the screen.
    fn cell_at(&self, (x, y): (f64, f64)) -> Option<selection::Point> {
        let screen = self.screen.as_ref()?;
        let l = self.layout();
        let left = self.pane_left() as f64;
        let x = ((x * self.scale as f64 - left - self.pan.0 as f64) / self.zoom as f64 + left) / self.scale as f64;
        let y = (y * self.scale as f64 - self.pan.1 as f64) / self.zoom as f64 / self.scale as f64;
        let col = ((x * self.scale as f64 - l.origin.0 as f64) / l.cell.0 as f64).floor().clamp(0.0, screen.cols as f64 - 1.0);
        let row = ((y * self.scale as f64 - l.origin.1 as f64 - l.shift as f64) / l.cell.1 as f64).floor() + screen.above as f64;
        Some((row.clamp(screen.above as f64, screen.rows as f64 - 1.0) as usize, col as usize))
    }

    fn select_from(&mut self, at: (f64, f64), unit: selection::Unit) {
        self.selection = self.cell_at(at).map(|cell| selection::Selection::new(cell, unit));
        self.changed();
    }

    fn select_to(&mut self, at: (f64, f64)) {
        let Some(cell) = self.cell_at(at) else { return };
        if let Some(sel) = &mut self.selection
            && sel.head != cell
        {
            sel.head = cell;
            self.changed();
        }
    }

    /// A click on the screen: a selection by characters, words or lines as the clicks come.
    fn click(&mut self, at: (f64, f64)) {
        let Some(cell) = self.cell_at(at) else { return };
        let now = std::time::Instant::now();
        let count = match self.last_click {
            Some((t, was, n)) if was == cell && now.duration_since(t).as_millis() < 400 => n % 3 + 1,
            _ => 1,
        };
        self.last_click = Some((now, cell, count));
        let unit = [selection::Unit::Char, selection::Unit::Word, selection::Unit::Line][count as usize - 1];
        self.select_from(at, unit);
        self.selecting_with_pointer = true;
    }

    /// A selection made: it is the primary selection, for a middle click to paste.
    fn selected(&mut self) {
        let (Some(sel), Some(screen)) = (&self.selection, &self.screen) else { return };
        let text = sel.text(screen);
        self.set_primary(text);
    }

    /// The cell under a surface point as a program counts it: on the screen shown, from 0.
    fn screen_cell(&self, at: (f64, f64)) -> Option<(usize, usize)> {
        let above = self.screen.as_ref()?.above as usize;
        self.cell_at(at).map(|(row, col)| (col, row - above))
    }

    /// Tells the program of the mouse when it asked and Shift is not held; false otherwise.
    fn report(&mut self, button: mouse::Button, event: mouse::Event, at: (f64, f64)) -> bool {
        let Some(screen) = self.screen.as_ref().filter(|s| s.modes.mouse && self.picker.is_none() && !self.modifiers.shift) else { return false };
        let Some(cell) = self.screen_cell(at) else { return false };
        let m = mouse::Mods { shift: false, alt: self.modifiers.alt, ctrl: self.modifiers.ctrl };
        match mouse::encode(button, event, cell, m, &screen.modes) {
            Some(bytes) => {
                self.send(Request::Input(bytes));
                true
            }
            None => event != mouse::Event::Press,
        }
    }

    fn link_at(&self, at: (f64, f64)) -> Option<String> {
        let screen = self.screen.as_ref()?;
        links::at(screen, self.cell_at(at)?)
    }

    /// In what the settings name for it, else the desktop's.
    fn open(&mut self, link: &str) {
        match opener::chosen(link, &self.config.open_url, &self.config.open_file) {
            Some((setting, words)) => opener::run(setting, &words),
            None => self.out.push(Effect::Open(link.to_owned())),
        }
    }

    /// The selection's text onto the clipboard.
    fn copy_selection(&mut self) {
        let (Some(sel), Some(screen)) = (&self.selection, &self.screen) else { return };
        let text = sel.text(screen);
        self.set_clipboard(text);
    }

    fn set_clipboard(&mut self, text: String) {
        if !text.is_empty() {
            self.out.push(Effect::Clipboard(text));
        }
    }

    /// The selection's text as the primary selection.
    fn set_primary(&mut self, text: String) {
        if !text.is_empty() {
            self.out.push(Effect::Primary(text));
        }
    }

    fn paste_clipboard(&mut self) {
        self.out.push(Effect::Paste(Selection::Clipboard));
    }

    fn paste_primary(&mut self) {
        self.out.push(Effect::Paste(Selection::Primary));
    }

    /// Pasted text as the program expects it: lines end in CR, and inside brackets when it
    /// asked for them (an end bracket in the text is dropped so it cannot end them early).
    pub fn paste(&mut self, text: String) {
        let to_session = self.picker.is_none() && self.find.is_none() && self.commands.is_none() && !(self.side_focus && self.side_shown() > 0);
        let bracketed = to_session && self.screen.as_ref().is_some_and(|s| s.modes.bracketed_paste);
        let text = text.replace("\r\n", "\r").replace('\n', "\r");
        let bytes = if bracketed { format!("\x1b[200~{}\x1b[201~", text.replace("\x1b[201~", "")) } else { text };
        self.typed(bytes.into_bytes());
    }

    /// A click or a tap at a surface point: on the picker, a choice.
    fn tap(&mut self, (x, y): (f64, f64)) {
        if self.on_badge((x, y)) {
            return self.to_bottom();
        }
        if let Some((row, col)) = self.side_cell((x, y)) {
            return self.side_tap(row, col);
        }
        if self.picker.is_none() {
            if self.side_focus {
                return self.side_unfocus();
            }
            if self.context_press((x, y)) {
                return;
            }
        }
        let l = self.layout();
        let row = ((y * self.scale as f64 - l.origin.1 as f64) / l.cell.1 as f64).floor();
        let col = ((x * self.scale as f64 - l.origin.0 as f64) / l.cell.0 as f64).floor().max(0.0) as usize;
        let (grid, shift) = (self.full_grid(), self.modifiers.shift);
        let Some(picker) = &mut self.picker else { return };
        if row < 0.0 {
            return;
        }
        if let Some(choice) = picker.tap(row as usize, col, grid.cols, grid.rows, shift) {
            self.choose(choice);
        }
        self.page_left();
        self.preview_kept();
        self.changed();
    }

    fn max_scroll(&self) -> f64 {
        self.screen.as_ref().map_or(0.0, |s| s.history as f64 * self.fonts.cell_height as f64)
    }

    /// Asks the daemon for the lines the scroller has come to.
    fn follow_scroll(&mut self) {
        if self.scrollbar().is_none() {
            // The bar comes up: with the prompts' ticks.
            self.send(Request::Prompts);
        }
        self.bar_until = Some(std::time::Instant::now() + BAR_LINGER);
        let lines = (self.scroller.px.clamp(0.0, self.max_scroll()) / self.fonts.cell_height as f64).floor() as usize;
        if lines == 0 {
            self.unseen = false;
        }
        if lines != self.offset || !self.asked_above {
            self.offset = lines;
            self.asked_above = true;
            self.send(Request::Scroll { offset: lines, above: 1 });
        }
    }

    /// Lines of wheel or finger: through the history, or as arrow keys to a full-screen program.
    fn scroll(&mut self, lines: f64, at: (f64, f64)) {
        let Some(screen) = &self.screen else { return };
        if screen.modes.mouse && !self.modifiers.shift {
            self.wheel += lines;
            let whole = self.wheel.trunc();
            self.wheel -= whole;
            let b = if whole < 0.0 { mouse::Button::WheelUp } else { mouse::Button::WheelDown };
            for _ in 0..whole.abs() as usize {
                self.report(b, mouse::Event::Press, at);
            }
            return;
        }
        if screen.modes.alt_screen {
            self.wheel += lines;
            let whole = self.wheel.trunc();
            self.wheel -= whole;
            let key = if whole < 0.0 { Keysym::Up } else { Keysym::Down };
            let bytes = keys::encode(key, None, &Modifiers::default(), &screen.modes).unwrap_or_default();
            for _ in 0..whole.abs() as usize {
                self.send(Request::Input(bytes.clone()));
            }
            return;
        }
        self.scroller.jump(-lines * self.fonts.cell_height as f64, self.max_scroll());
        self.follow_scroll();
        self.changed();
    }
}

impl View {
    /// The pointer at a surface point: pressed, moved, let go or turned.
    pub fn pointer(&mut self, position: (f64, f64), kind: Pointer) {
        {
            self.pointer_at = position;
            self.follow_pointer(position, kind);
            if matches!(kind, Pointer::Axis { .. }) && self.menu.take().is_some() {
                self.changed();
            }
            match kind {
                Pointer::Press(b) => {
                    let Some(b) = b else { return };
                    if self.menu.is_some() {
                        let item = self.menu_item_at(position);
                        self.menu_do(item);
                        return;
                    }
                    if b == mouse::Button::Left && self.bar_press(position) {
                        return;
                    }
                    if self.commands.is_some() {
                        if b == mouse::Button::Left {
                            self.palette_press(position);
                        }
                        return;
                    }
                    if self.history.is_some() {
                        if b == mouse::Button::Left {
                            self.history_press(position);
                        }
                        return;
                    }
                    if b == mouse::Button::Left && !self.on_badge(position) && (self.bar_grab(position) || self.along_grab(position)) {
                        return;
                    }
                    if self.picker.is_none() && b == mouse::Button::Left && self.edge_press(position, 0) {
                        return;
                    }
                    if let Some((row, col)) = self.side_cell(position) {
                        if b == mouse::Button::Left {
                            self.side_tap(row, col);
                        }
                        return;
                    }
                    // The first press while the list has the keys only gives them back.
                    if self.side_focus && self.picker.is_none() {
                        self.side_unfocus();
                        return;
                    }
                    if self.picker.is_none() && b == mouse::Button::Left && self.context_press(position) {
                        return;
                    }
                    if self.picker.is_some() || self.on_badge(position) {
                        if b == mouse::Button::Left {
                            self.tap(position);
                        }
                        return;
                    }
                    if self.report(b, mouse::Event::Press, position) {
                        self.mouse_held = Some(b);
                        return;
                    }
                    match b {
                        mouse::Button::Left if self.modifiers.ctrl => {
                            if let Some(link) = self.link_at(position) {
                                self.open(&link);
                            }
                        }
                        mouse::Button::Left => self.click(position),
                        mouse::Button::Middle => self.paste_primary(),
                        mouse::Button::Right => {
                            let link = self.link_at(position);
                            self.show_menu(position, link);
                        }
                        _ => {}
                    }
                }
                Pointer::Over | Pointer::Leave => {}
                Pointer::Motion if self.edge_drag => self.edge_drag_to(position),
                Pointer::Motion if self.bar_drag.is_some() => self.bar_drag_to(position.1),
                Pointer::Motion if self.along_drag.is_some() => self.along_drag_to(position.0),
                Pointer::Motion => {
                    let held = self.mouse_held.unwrap_or(mouse::Button::None);
                    let cell = self.screen_cell(position);
                    if cell != self.mouse_cell && self.report(held, mouse::Event::Motion, position) {
                        self.mouse_cell = cell;
                    } else if self.selecting_with_pointer {
                        self.select_to(position);
                    }
                }
                Pointer::Release(_) if self.edge_drag => self.edge_done(),
                Pointer::Release(_) if self.bar_drag.take().is_some() || self.along_drag.take().is_some() => {
                    self.changed();
                }
                Pointer::Release(b) => {
                    let Some(b) = b else { return };
                    if self.mouse_held == Some(b) {
                        self.mouse_held = None;
                        self.report(b, mouse::Event::Release, position);
                        return;
                    }
                    if b == mouse::Button::Left && std::mem::take(&mut self.selecting_with_pointer) {
                        if self.selection.is_some_and(|s| s.unit == selection::Unit::Char && s.anchor == s.head) {
                            self.selection = None;
                            self.changed();
                        } else {
                            self.selected();
                        }
                    }
                }
                Pointer::Axis { vertical, discrete, .. } if self.side_cell(position).is_some() => {
                    let lines = if discrete != 0 { discrete as f64 * 3.0 } else { vertical / (self.fonts.cell_height as f64 / self.scale as f64) };
                    self.list.scroll_side(lines);
                    self.changed();
                }
                Pointer::Axis { horizontal, vertical, .. } if self.max_hscroll() > 0.0 && (horizontal != 0.0 || self.modifiers.shift) => {
                    // Sideways, or Shift and the wheel, along the long lines.
                    let by = if horizontal != 0.0 { horizontal } else { vertical } * self.scale;
                    self.hscroll.jump(by, self.max_hscroll());
                    self.changed();
                }
                Pointer::Axis { vertical, discrete, .. } => {
                    let lines = if discrete != 0 { discrete as f64 * 3.0 } else { vertical / (self.fonts.cell_height as f64 / self.scale as f64) };
                    self.scroll(lines, position);
                }
            }
        }
    }
}

impl View {
    /// A finger down at a surface point.
    pub fn touch_down(&mut self, id: i32, position: (f64, f64)) {
        let on_side = self.side_cell(position).is_some() || self.finger.as_ref().is_some_and(|f| self.side_cell(f.start).is_some());
        if let Some(f) = &mut self.finger {
            if self.pinch.is_none() && self.picker.is_none() && !on_side {
                let (a, b) = (f.last, position);
                self.sharp = false;
                self.bar_drag = None;
                self.panner.iter_mut().for_each(scroll::Scroller::reset);
                self.pinch = Some(Pinch {
                    ids: [f.id, id],
                    at: [a, b],
                    zoom: self.zoom,
                    pan: self.pan,
                    middle: ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0),
                    distance: (a.0 - b.0).hypot(a.1 - b.1).max(1.0),
                });
                self.finger = None;
                self.selecting_with_pointer = false;
            }
            return;
        }
        if self.pinch.is_some() {
            return;
        }
        let target = self.target_at(position);
        self.set_hover(self.hover, target);
        if self.menu.is_some() {
            self.menu_press = Some(self.menu_item_at(position));
            return;
        }
        if self.bar_press(position) {
            return;
        }
        if self.commands.is_some() {
            return self.palette_press(position);
        }
        if self.history.is_some() {
            return self.history_press(position);
        }
        if (self.picker.is_none() && self.edge_press(position, 1)) || (!self.on_badge(position) && (self.bar_grab(position) || self.along_grab(position))) {
            self.finger = Some(Finger {
                id,
                start: position,
                last: position,
                moved: true,
                selecting: false,
                hold: None,
                into_history: false,
                sideways: None,
                into_along: false,
            });
            return;
        }
        let hold = (self.picker.is_none() && self.side_cell(position).is_none()).then(|| {
            self.holds += 1;
            self.out.push(Effect::Hold { id, hold: self.holds, after: HOLD });
            self.holds
        });
        self.finger =
            Some(Finger { id, start: position, last: position, moved: false, selecting: false, hold, into_history: false, sideways: None, into_along: false });
    }

    /// A finger rested where it went down: it selects the word there.
    pub fn hold_elapsed(&mut self, id: i32, hold: u64) {
        if id == TIP {
            if self.tip == Some((hold, false)) {
                self.tip = Some((hold, true));
                self.changed();
            }
            return;
        }
        if let Some(f) = self.finger.as_mut().filter(|f| f.id == id && !f.moved && f.hold == Some(hold)) {
            f.selecting = true;
            f.hold = None;
            let at = f.start;
            self.select_from(at, selection::Unit::Word);
        }
    }

    /// A finger up, at `time` (milliseconds, the input's own clock).
    pub fn touch_up(&mut self, id: i32, time: u32) {
        self.set_hover(self.hover, None);
        if self.pinch.as_ref().is_some_and(|p| p.ids.contains(&id)) {
            self.pinch = None;
            self.zoom_settled();
            return;
        }
        if let Some(press) = self.menu_press.take() {
            return self.menu_do(press);
        }
        let Some(finger) = self.finger.take_if(|f| f.id == id) else { return };
        if self.edge_drag {
            return self.edge_done();
        }
        if self.bar_drag.take().is_some() || self.along_drag.take().is_some() {
            return self.changed();
        }
        if finger.selecting {
            // Let go: the menu, with the link when it was held on one and not moved.
            let link = self.link_at(finger.start).filter(|_| !finger.moved);
            self.selected();
            self.show_menu(if finger.moved { finger.last } else { finger.start }, link);
        } else if finger.moved && (self.picker.is_some() || self.side_cell(finger.start).is_some()) {
            self.changed();
        } else if finger.moved && self.zoom != 1.0 {
            let now = std::time::Instant::now();
            self.panner.iter_mut().for_each(|p| p.release(time as f64 / 1000.0, now));
            if finger.into_history {
                // The slide goes on in the history, the page held at its edge.
                self.panner[1].reset();
                self.panner[1].px = -self.pan.1 as f64;
            }
            if finger.into_along {
                self.panner[0].reset();
                self.panner[0].px = -self.pan.0 as f64;
            }
            self.scroller.release(time as f64 / 1000.0, now);
            self.hscroll.release(time as f64 / 1000.0, now);
            self.changed();
        } else if finger.moved && finger.sideways == Some(true) {
            self.hscroll.release(time as f64 / 1000.0, std::time::Instant::now());
            self.changed();
        } else if finger.moved {
            self.scroller.release(time as f64 / 1000.0, std::time::Instant::now());
            self.changed();
        } else {
            if self.selection.take().is_some() {
                self.changed();
            }
            let now = std::time::Instant::now();
            if self.zoom != 1.0 && self.last_tap.is_some_and(|t| now.duration_since(t).as_millis() < 350) {
                self.zoom = 1.0;
                self.zoom_settled();
                self.last_tap = None;
                return;
            }
            self.last_tap = Some(now);
            if self.picker.is_none()
                && !self.on_badge(finger.start)
                && self.screen.as_ref().is_some_and(|s| s.modes.mouse)
                && self.report(mouse::Button::Left, mouse::Event::Press, finger.start)
            {
                self.report(mouse::Button::Left, mouse::Event::Release, finger.start);
                return;
            }
            self.tap(finger.start);
        }
    }

    /// A finger moved to a surface point, at `time` (milliseconds).
    pub fn touch_motion(&mut self, id: i32, time: u32, position: (f64, f64)) {
        if let Some(p) = &mut self.pinch {
            if let Some(i) = p.ids.iter().position(|&f| f == id) {
                p.at[i] = position;
                self.pinch_moved();
            }
            return;
        }
        if self.edge_drag && self.finger.as_ref().is_some_and(|f| f.id == id) {
            return self.edge_drag_to(position);
        }
        if self.bar_drag.is_some() && self.finger.as_ref().is_some_and(|f| f.id == id) {
            return self.bar_drag_to(position.1);
        }
        if self.along_drag.is_some() && self.finger.as_ref().is_some_and(|f| f.id == id) {
            return self.along_drag_to(position.0);
        }
        if self.pressed.is_some() && self.target_at(position) != self.pressed {
            self.set_hover(self.hover, None);
        }
        let Some(f) = self.finger.as_mut().filter(|f| f.id == id) else { return };
        if f.selecting {
            if (position.0 - f.start.0).hypot(position.1 - f.start.1) > TAP_SLOP {
                f.moved = true;
            }
            f.last = position;
            self.select_to(position);
            return;
        }
        if !f.moved && ((position.0 - f.start.0).powi(2) + (position.1 - f.start.1).powi(2)).sqrt() > TAP_SLOP {
            f.moved = true;
            f.hold = None;
        }
        let hmax = self.max_hscroll();
        if self.finger.as_ref().is_some_and(|f| self.side_cell(f.start).is_some()) {
            return;
        }
        let Some(f) = self.finger.as_mut().filter(|f| f.moved) else { return };
        let (dx, dy) = (position.0 - f.last.0, position.1 - f.last.1);
        f.last = position;
        if self.picker.is_some() {
            return;
        }
        if self.zoom != 1.0 {
            // Zoomed in, a finger moves the page about, as it scrolls: past the sides it gives,
            // and let go it slides on. Past the top or bottom the history goes on scrolling,
            // when there is one.
            let (s, t, range) = (self.scale as f64, time as f64 / 1000.0, self.pan_range());
            let pan = [self.pan.0 as f64, self.pan.1 as f64];
            let history = self.screen.as_ref().is_some_and(|s| !s.modes.alt_screen && !s.modes.mouse);
            for (i, d) in [dx, dy].into_iter().enumerate() {
                self.panner[i].px = -pan[i];
                let mut by = -d * s;
                if i == 0 && hmax > 0.0 {
                    // Past the page's side, along the long lines.
                    let to = (-pan[0] + by).clamp(0.0, range[0]);
                    let past = -pan[0] + by - to;
                    by = to + pan[0];
                    if let Some(f) = &mut self.finger {
                        f.into_along = past != 0.0;
                    }
                    if past != 0.0 {
                        self.hscroll.drag(past, hmax, t);
                    }
                }
                if i == 1 && history {
                    let to = (-pan[1] + by).clamp(0.0, range[1]);
                    let past = -pan[1] + by - to;
                    by = to + pan[1];
                    if let Some(f) = &mut self.finger {
                        f.into_history = past != 0.0;
                    }
                    if past != 0.0 {
                        self.scroller.drag(-past, self.max_scroll(), t);
                    }
                }
                self.panner[i].drag(by, range[i], t);
            }
            self.pan = (-self.panner[0].px as f32, -self.panner[1].px as f32);
            if history {
                self.follow_scroll();
            }
            self.changed();
            return;
        }
        let sideways = *f.sideways.get_or_insert_with(|| hmax > 0.0 && (position.0 - f.start.0).abs() > (position.1 - f.start.1).abs());
        if sideways {
            // Along the long lines, as the finger first went: following it, sliding on.
            self.hscroll.drag(-dx * self.scale as f64, hmax, time as f64 / 1000.0);
            self.changed();
            return;
        }
        if self.screen.as_ref().is_some_and(|s| s.modes.alt_screen || s.modes.mouse) {
            self.scroll(-dy / (self.fonts.cell_height as f64 / self.scale as f64), position);
            return;
        }
        // Pulling the page down shows what was above, as on paper.
        self.scroller.drag(dy * self.scale as f64, self.max_scroll(), time as f64 / 1000.0);
        self.follow_scroll();
        self.changed();
    }

    /// The touches taken by the compositor.
    pub fn touch_cancel(&mut self) {
        self.finger = None;
        self.set_hover(self.hover, None);
        if self.pinch.take().is_some() {
            self.zoom_settled();
        }
    }

    /// Two fingers on a trackpad began to move the page from a surface point: as one finger on
    /// the screen would, sliding on by the terminal's own physics when let go (`touch_motion` and
    /// `touch_up` with `DRAG`). False when the picker is up: the wheel's way then.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub fn drag_begin(&mut self, at: (f64, f64)) -> bool {
        if self.picker.is_some() || self.pinch.is_some() || self.side_cell(at).is_some() {
            return false;
        }
        self.finger =
            Some(Finger { id: DRAG, start: at, last: at, moved: true, selecting: false, hold: None, into_history: false, sideways: None, into_along: false });
        true
    }

    /// A trackpad's pinch began around a surface point: as two fingers would, either side of it.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub fn magnify_begin(&mut self, at: (f64, f64)) {
        if self.picker.is_some() || self.side_cell(at).is_some() {
            return;
        }
        self.sharp = false;
        self.bar_drag = None;
        self.finger = None;
        self.panner.iter_mut().for_each(scroll::Scroller::reset);
        let half = MAGNIFY_SPAN / 2.0;
        self.pinch =
            Some(Pinch { ids: [-1, -2], at: [(at.0 - half, at.1), (at.0 + half, at.1)], zoom: self.zoom, pan: self.pan, middle: at, distance: MAGNIFY_SPAN });
    }

    /// The pinch went on: `by` more of the size (0.1 is a tenth bigger).
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub fn magnify(&mut self, by: f64) {
        let Some(p) = &mut self.pinch else { return };
        let half = ((p.at[1].0 - p.at[0].0) * (1.0 + by)).max(1.0) / 2.0;
        p.at = [(p.middle.0 - half, p.middle.1), (p.middle.0 + half, p.middle.1)];
        self.pinch_moved();
    }

    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub fn magnify_end(&mut self) {
        if self.pinch.take().is_some() {
            self.zoom_settled();
        }
    }

    /// A trackpad's double tap with two fingers: a zoomed view back to its size.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn smart_magnify(&mut self) {
        if self.zoom != 1.0 {
            self.zoom = 1.0;
            self.zoom_settled();
        }
    }

    /// Whether something moves by itself, wanting frames (`animate`) until it stops.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub fn moving(&self) -> bool {
        self.scroller.is_moving() || self.hscroll.is_moving() || self.panner.iter().any(scroll::Scroller::is_moving)
    }
}
