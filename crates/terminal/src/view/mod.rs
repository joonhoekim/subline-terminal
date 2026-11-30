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
    picker, picture,
    scene::{self, Label, Layout},
    schemes, scroll, scrollbar, selection, tui,
};

mod draw;
mod input;
mod overlays;
mod pointer;
mod probe;
mod scrolling;
mod select;
mod session;
mod sidebar;
#[cfg(test)]
mod tests;
mod touch;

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

impl Finger {
    fn new(id: i32, at: (f64, f64), moved: bool, hold: Option<u64>) -> Self {
        Self { id, start: at, last: at, moved, selecting: false, hold, into_history: false, sideways: None, into_along: false }
    }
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
    /// The pictures of the session shown that its screens named.
    pictures: picture::Pictures,
    name: String,
    /// The session this window showed before the one it shows.
    last: Option<String>,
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
    /// The text is in a family being tried from the settings' list, not the settings' own.
    font_previewed: bool,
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
    /// Selecting with the keys: its cursor and where selecting began.
    select: Option<select::Select>,
    /// A selection was copied and its rows are on their way.
    select_cut: Option<select::Cut>,
    /// The screen's links, paths and hashes labelled, waiting for a label to be typed.
    hints: Option<crate::hints::Hints>,
    /// Where the command output asked for goes when it comes.
    output_to: OutputTo,
    /// The whole history was asked for, to be opened as a file.
    scrollback_asked: bool,
    /// Text of many lines waiting to be pasted, asked about along the bottom.
    pending_paste: Option<String>,
    /// The paste asked for last was the primary selection's (a middle click).
    pasting_primary: bool,
    /// The link the pointer is over, underlined, and the cell it was looked for at.
    link_under: Option<links::Link>,
    link_cell: Option<(usize, usize)>,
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
        list.set_keymap(&config.keys);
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
            pictures: picture::Pictures::default(),
            name: String::new(),
            last: None,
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
            font_previewed: false,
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
            select: None,
            select_cut: None,
            hints: None,
            output_to: OutputTo::Clipboard,
            scrollback_asked: false,
            pending_paste: None,
            pasting_primary: false,
            link_under: None,
            link_cell: None,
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

    /// The background and foreground a frame the system draws around the window takes.
    #[cfg(windows)]
    pub fn frame_colors(&self) -> (crate::palette::Rgb, crate::palette::Rgb) {
        (self.palette.background, self.palette.foreground)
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

/// What is done with a command's output once the daemon sends it.
#[derive(Debug, Default, Clone, PartialEq)]
enum OutputTo {
    #[default]
    Clipboard,
    /// The clipboard, under the command it is of.
    ClipboardUnder(String),
    /// A file, opened in `open.file`'s program.
    File,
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
/// A setting written into the file, as the settings screen writes it; the window reads it back.
fn write_setting(key: &str, value: impl Into<toml_edit::Value>) {
    if !crate::settings::Settings::write(key, value.into()) {
        eprintln!("subline-terminal: cannot write {key} to {}", config::path().display());
    }
}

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

    /// The margin round the text, physical pixels.
    fn pad(&self) -> f32 {
        self.config.padding * self.scale as f32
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
        self.pad() + cols as f32 * self.fonts.cell_width
    }

    /// The width the session's lines are shown in, buffer pixels.
    fn pane_width(&self) -> f64 {
        let (bw, _) = self.buffer_size();
        let pad = self.pad() as f64;
        let side = if self.pane_left() > 0.0 { self.pane_left() as f64 - pad } else { 0.0 };
        bw as f64 - 2.0 * pad - side
    }

    /// The list's column across from a surface point, a fraction of one too.
    fn side_col(&self, x: f64) -> f64 {
        (x * self.scale - self.pad() as f64) / self.fonts.cell_width as f64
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
        let pad = self.pad();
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
        let (pad, top, cell) = (self.pad(), self.bar_height(), (self.fonts.cell_width, self.fonts.cell_height));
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

    /// Rows of the session the context line lies over.
    fn covered_rows(&self) -> usize {
        self.context_line().map_or(0, |l| (l[0].rect.3 / self.fonts.cell_height).ceil() as usize)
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

    /// Whether a surface point falls in a rectangle of buffer pixels.
    fn inside(&self, (x, y): (f64, f64), (rx, ry, rw, rh): (f32, f32, f32, f32)) -> bool {
        let s = self.scale;
        let (x, y) = ((x * s) as f32, (y * s) as f32);
        x >= rx && x <= rx + rw && y >= ry && y <= ry + rh
    }

    /// Something shown changed: a frame is wanted.
    pub fn changed(&mut self) {
        self.dirty = true;
        self.out.push(Effect::Redraw);
    }

    /// The view is moved along sideways: long lines are shown whole and are wider than it.
    fn max_hscroll(&self) -> f64 {
        let Some(screen) = self.screen.as_ref().filter(|s| self.unwrap && !s.modes.alt_screen && self.picker.is_none()) else { return 0.0 };
        (screen.cols as f64 * self.fonts.cell_width as f64 - self.pane_width()).max(0.0)
    }

    /// The cell under a surface point, kept on the screen.
    /// The row and column under a surface point, with how far into the cell it is.
    fn grid_at(&self, (x, y): (f64, f64)) -> Option<(f64, f64)> {
        let screen = self.screen.as_ref()?;
        let l = self.layout();
        let left = self.pane_left() as f64;
        let x = ((x * self.scale - left - self.pan.0 as f64) / self.zoom as f64 + left) / self.scale;
        let y = (y * self.scale - self.pan.1 as f64) / self.zoom as f64 / self.scale;
        let col = ((x * self.scale - l.origin.0 as f64) / l.cell.0 as f64).clamp(0.0, screen.cols as f64 - 0.001);
        let row = (y * self.scale - l.origin.1 as f64 - l.shift as f64) / l.cell.1 as f64 + screen.above as f64;
        Some((row.clamp(screen.above as f64, screen.rows as f64 - 0.001), col))
    }

    fn cell_at(&self, at: (f64, f64)) -> Option<selection::Point> {
        self.grid_at(at).map(|(row, col)| (row as usize, col as usize))
    }

    /// The cell under a surface point as a program counts it: on the screen shown, from 0.
    fn screen_cell(&self, at: (f64, f64)) -> Option<(usize, usize)> {
        let above = self.screen.as_ref()?.above as usize;
        self.cell_at(at).map(|(row, col)| (col, row - above))
    }

    /// Where the mouse is as the program hears it: the cell, or the pixel of the cells as
    /// their size was told when it asked for pixels (1016).
    fn mouse_at(&self, at: (f64, f64)) -> Option<(usize, usize)> {
        let screen = self.screen.as_ref()?;
        if !screen.modes.sgr_pixels {
            return self.screen_cell(at);
        }
        let (row, col) = self.grid_at(at)?;
        let cell = self.full_grid();
        Some(((col * cell.cell_width as f64) as usize, ((row - screen.above as f64) * cell.cell_height as f64) as usize))
    }

    fn max_scroll(&self) -> f64 {
        self.screen.as_ref().map_or(0.0, |s| s.history as f64 * self.fonts.cell_height as f64)
    }
}
