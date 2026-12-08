//! The window's own part, whatever shows it: the screen the daemon sends, scrolling, zoom,
//! selection, the menu, finding, the session picker, and what keys, the pointer and fingers do
//! to them. The platform's window feeds it input and does what it asks (`Effect`), and draws
//! the frames it builds (`scene.rs`).

use std::{
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};

use subline_terminal_proto::{self as proto, Notice, Request, Screen, Size};

use crate::{
    bindings, color_themes, config, context_menu, find,
    font::Fonts,
    keys::{self, Key, Keysym, Modifiers},
    lang, links, mouse, opener,
    palette::{Palette, Rgb},
    panes::{self, Rect},
    picker,
    scene::{self, Label, Layout},
    scroll, scrollbar, selection,
    start::Start,
    tui,
};

mod drag;
mod draw;
mod input;
mod link;
mod overlays;
mod pane;
mod pointer;
pub mod probe;
mod resize;
mod scrolling;
mod select;
mod session;
mod sidebar;
mod split;
#[cfg(test)]
mod tests;
mod touch;

pub use link::{Connector, Daemon, LinkId, LinkKind};
use link::{Link, Links};
use pane::{CwdFor, History, OutputTo, Pane, PaneId, Place};
use split::{Placement, Told};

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
/// How long the window goes on trying to connect again to a daemon that went.
const RECONNECT_FOR: Duration = Duration::from_secs(10);
/// The finger a trackpad's two-finger scrolling stands for (`View::pan_begin`).
const DRAG: i32 = -3;
/// The hold a topbar button's tooltip waits on, as a finger's would.
const TIP: i32 = -4;
/// The hold the panes' sizes wait on after a key of `resize-panes`.
const SETTLE: i32 = -5;
/// How long the pointer rests on a topbar button before its tooltip shows.
const TIP_AFTER: Duration = Duration::from_millis(500);
/// The two fingers a trackpad's pinch stands for are this far apart when it begins.
const MAGNIFY_SPAN: f64 = 200.0;

/// A finger on the window: the pane it went down on, where it went down and is, whether it moved
/// past a tap, whether it has held long enough to select, and the hold it waits for.
struct Finger {
    id: i32,
    pane: Option<PaneId>,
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
    fn new(id: i32, pane: Option<PaneId>, at: (f64, f64), moved: bool, hold: Option<u64>) -> Self {
        Self { id, pane, start: at, last: at, moved, selecting: false, hold, into_history: false, sideways: None, into_along: false }
    }
}

/// Two fingers zooming a pane's view: the pane, where they are, and the zoom, pan, middle and
/// distance when they began.
struct Pinch {
    pane: PaneId,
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

/// What the window's system does for the view, which the view does itself where it does not.
#[derive(Default)]
pub struct Abilities {
    pub primary: Primary,
}

/// Where what was last selected is kept for a middle click to paste.
#[derive(Default)]
pub enum Primary {
    /// The system has a primary selection: the window sets it (`Effect::Primary`) and reads it
    /// (`Effect::Paste`).
    #[default]
    System,
    /// The system has none: the view keeps the text and pastes it, and the window hears of
    /// neither.
    Kept(Kept),
}

/// The text last selected, which the windows given the same one share.
#[derive(Clone, Default)]
pub struct Kept(std::rc::Rc<std::cell::RefCell<Option<String>>>);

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
    /// A link or a file, in the program setting `setting` names for it: `words` are the program
    /// and its arguments, run by `window::open_with`; what kept it from starting goes to
    /// `View::failed`.
    Run {
        setting: &'static str,
        words: Vec<String>,
    },
    Notify {
        title: String,
        body: String,
    },
    /// Where the cursor is (logical x, y, width, height), for the input method's candidates.
    ImeCursor((i32, i32, i32, i32)),
    /// The input method drops what it composes: the view took it as typed, into the pane that
    /// had the keys.
    DiscardComposing,
    /// The title bar was pressed: the window moves with the pointer.
    MoveWindow,
    /// The view is done: the window closes.
    Close,
    /// The colours a frame the system draws around the window takes: at first, and when they
    /// change.
    Colors {
        background: Rgb,
        foreground: Rgb,
    },
    /// Whether the view draws a topbar, which a window may make its title bar
    /// (`View::set_title_lead`): at first, and when it changes.
    Topbar(bool),
    /// Another window: `subline-terminal ARGS`, in `cwd`.
    NewWindow {
        args: Vec<String>,
        cwd: Option<PathBuf>,
    },
    /// This program was installed anew: its new file takes the window's place with these
    /// arguments. When that fails, `View::reconnect`.
    Become(PathBuf, Vec<String>),
    /// The daemon's notices to come from this connection: read (`window::listen`) and handed to
    /// `View::heard` with its id, its end too.
    Listen(LinkId, proto::Stream),
    /// Another font: the glyphs drawn are no longer right.
    ForgetGlyphs,
    /// The buffer's size changed: the size or the scale.
    Resized,
    /// The keys or the language changed: a menu bar the platform keeps says them anew.
    Menu,
    /// The pointer's shape over the window from now on.
    Pointer(PointerShape),
    /// `View::hold_elapsed(id, hold)` after this long: a finger resting, the pointer on a topbar
    /// button, or the keys sizing the panes resting.
    Hold {
        id: i32,
        hold: u64,
        after: Duration,
    },
}

/// What the pointer looks like: the platform's usual one, or one that says a press here drags
/// a line across (between columns) or up and down (between rows).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PointerShape {
    #[default]
    Usual,
    Columns,
    Rows,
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

/// Something held down and dragged: what the pointer or a finger moves until let go.
#[derive(Debug, Clone, PartialEq)]
enum Grab {
    /// A pane's scrollbar's thumb, this far below its top (buffer pixels).
    Bar(PaneId, f32),
    /// The thumb of the bar along a pane's bottom, this far right of its left.
    Along(PaneId, f32),
    /// The list's right edge.
    Edge,
    /// The left button over a pane's screen, selecting.
    Select(PaneId),
    /// A button the program in a pane hears of.
    Mouse(PaneId, mouse::Button),
    /// A border between panes: its split's place in the tree, the child before it, and how far
    /// from its line it is held (buffer pixels).
    Border { node: Vec<usize>, after: usize, offset: f32 },
    /// A pane's header pressed where, not yet moved far enough to drag the pane.
    Header(PaneId, (f64, f64)),
    /// A pane dragged by its header, over a surface point, to dock where it is let go.
    Dock { pane: PaneId, at: (f64, f64), finger: bool },
    /// A running session pressed in the sidebar where, not yet moved far enough to drag it.
    Session { name: String, from: (f64, f64), finger: bool },
    /// A session dragged in the sidebar, to the place among the others where it is let go.
    Reorder,
}

/// What the window was last told of the view's own, to be told again when it changes
/// (`Effect::Colors`, `Effect::Topbar`).
#[derive(Default)]
struct Shown {
    colors: Option<(Rgb, Rgb)>,
    topbar: Option<bool>,
}

/// What the window and each of its panes use: the text's fonts, the settings, the colours, the
/// output's scale, what the window is to do (in order, taken by `View::effects`), and whether a
/// frame is wanted.
struct Shared {
    fonts: Fonts,
    config: config::Config,
    palette: Palette,
    scale: f64,
    out: Vec<Effect>,
    dirty: bool,
    primary: Primary,
    /// What this window last put on the clipboard and made the primary selection.
    copied: Option<String>,
    selected: Option<String>,
}

impl Shared {
    /// Something shown changed: a frame is wanted.
    fn changed(&mut self) {
        self.dirty = true;
        self.out.push(Effect::Redraw);
    }

    /// The margin round the text, physical pixels.
    fn pad(&self) -> f32 {
        self.config.padding * self.scale as f32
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

    fn set_clipboard(&mut self, text: String) {
        if !text.is_empty() {
            self.copied = Some(text.clone());
            self.out.push(Effect::Clipboard(text));
        }
    }

    /// The selection's text as the primary selection.
    fn set_primary(&mut self, text: String) {
        if text.is_empty() {
            return;
        }
        self.selected = Some(text.clone());
        match &self.primary {
            Primary::System => self.out.push(Effect::Primary(text)),
            Primary::Kept(kept) => *kept.0.borrow_mut() = Some(text),
        }
    }

    /// In what the settings name for it, else the desktop's.
    fn open(&mut self, link: &str) {
        self.open_at(link, None);
    }

    fn open_at(&mut self, link: &str, place: Option<links::Place>) {
        self.out.push(match opener::chosen(link, place, &self.config.open_url, &self.config.open_file) {
            Some((setting, words)) => Effect::Run { setting, words },
            None => Effect::Open(link.to_owned()),
        });
    }
}

pub struct View {
    shared: Shared,
    links: Links,
    /// The window's own connection: the list, and what is done to sessions not shown.
    window: Link,
    /// The sessions shown, how they share the terminal area, and the one that has the keys.
    panes: HashMap<PaneId, Pane>,
    tree: panes::Layout<PaneId>,
    focus: PaneId,
    /// The panes by when they last had the keys, the latest first.
    recent: Vec<PaneId>,
    /// The focused pane alone over the terminal area (`zoom-pane`): kept from a layout restored,
    /// and handed on with it.
    zoomed: bool,
    /// The keys size and place the panes (`resize-panes`), on the focused pane's line.
    resizing: bool,
    /// The hold after which the panes' sessions are told the sizes the keys gave them.
    settle: Option<u64>,
    /// The key that ended `resize-panes`: the program, which did not hear it pressed, does not
    /// hear it let go.
    ended_by: Option<Keysym>,
    /// The number the next pane takes.
    next_pane: u32,
    start: Option<Start>,
    /// The panes to show again once the sessions are known (`Start::Restore`).
    restoring: Option<proto::Layout>,
    /// What the window's line says for a while: a refusal, or what a change to the panes did.
    told: Option<Told>,
    /// The sessions this window asked the daemon to end, by id: their going from the list is
    /// not another's doing.
    ending: Vec<u64>,
    /// The sessions of this window's panes that went from the list by another's doing, and
    /// where in it each was: the nearest to there is what its pane shows next.
    went: Vec<(String, usize)>,
    /// Where the hints shown once are written down.
    state_file: PathBuf,
    /// Logical pixels: the one the font keys change.
    font_size: f32,
    /// The size and time of the settings file and its colour theme's, to see them change.
    config_stamp: String,
    /// What the window's title was set to.
    window_title: String,
    /// Frames drawn.
    frames: u64,
    /// Logical size.
    size: (u32, u32),
    focused: bool,
    /// A blinking cursor's phase: shown or not.
    blink_on: bool,
    /// The modifiers held as of the last key, pointer event or change of them.
    modifiers: Modifiers,
    finger: Option<Finger>,
    pinch: Option<Pinch>,
    last_tap: Option<std::time::Instant>,
    /// Held down and being dragged.
    grab: Option<Grab>,
    /// When a border was last pressed, and which: pressed again soon, its split is made even.
    border_pressed: Option<(std::time::Instant, Vec<usize>, usize)>,
    /// When a header was last pressed, and whose: pressed again soon, the pane shows alone.
    header_pressed: Option<(std::time::Instant, PaneId)>,
    /// The menu up after a hold or a right click, and the press on it (an item, or beside it)
    /// waiting for its release.
    menu: Option<context_menu::Menu>,
    menu_press: Option<Option<context_menu::Item>>,
    /// The text is in a family being tried from the settings' list, not the settings' own.
    font_previewed: bool,
    pointer_at: (f64, f64),
    pointer_shape: PointerShape,
    /// The topbar is the window's title bar: this much of its left (logical pixels) is the
    /// window's own buttons'.
    title_lead: Option<f64>,
    /// When and where the last click was, and how many came in a row there.
    last_click: Option<(std::time::Instant, selection::Point, u8)>,
    /// The command palette, while it is up.
    commands: Option<crate::command_palette::Commands>,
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
    /// The window waits for the sessions to choose the one it starts on.
    starting: bool,
    /// The window waits for the layouts kept to take one back (`Start::Recent`).
    taking: bool,
    /// This program's file, and its size and time when it started.
    exe: (std::path::PathBuf, String),
    /// The window was told to close (`Effect::Close`).
    exit: bool,
    /// The daemon went and no connection is open: until when they are tried again.
    reconnecting: Option<Instant>,
    shown: Shown,
    /// Being composed in the input method, shown at the cursor.
    pub(crate) preedit: String,
    /// The cursor's rectangle as last told to the input method.
    ime_cursor: Option<(i32, i32, i32, i32)>,
    /// Holds told of: the latest's number.
    holds: u64,
    /// What the pointer is over, what a press (the pointer's or a finger's) holds, and the
    /// topbar tooltip's hold and whether it shows.
    hover: Option<Target>,
    pressed: Option<Target>,
    tip: Option<(u64, bool)>,
    /// The pane the paste asked for goes to once the text comes, and where it comes from.
    paste_to: Option<(PaneId, Selection)>,
    /// The folder new sessions start in, when not the program's.
    cwd: Option<std::path::PathBuf>,
    /// The environment new sessions start with, when not the program's.
    env: Option<Vec<Vec<u8>>>,
    /// The panes' sessions were told an environment (the window's, or the shell's from the
    /// settings): a pane's new connection is told it too. Until then they start in the daemon's.
    env_told: bool,
}

impl View {
    /// A window starting on `start`, its connections to the daemon opened by `connector`.
    pub fn new(start: Start, config: config::Config, connector: Box<dyn Connector>, abilities: Abilities, size: (u32, u32)) -> std::io::Result<Self> {
        let font_size = config.size;
        let expanded = config.sidebar;
        let mut list = picker::Picker::default();
        list.set_keymap(&config.keys);
        list.preview = config.preview_lines;
        list.simple = config.simple;
        let mut shared = Shared {
            fonts: Fonts::new(config.font.as_deref(), font_size, config.line_height),
            palette: config.palette.clone(),
            scale: 1.0,
            out: Vec::new(),
            dirty: true,
            primary: abilities.primary,
            copied: None,
            selected: None,
            config,
        };
        let mut links = Links::new(connector);
        let window = links.open(LinkKind::Window, None, &mut shared.out)?;
        let link = links.open(LinkKind::Pane, None, &mut shared.out)?;
        let focus = PaneId(0);
        let pane = Pane::new(link, !shared.config.wrap);
        let mode = shared.config.layout;
        Ok(Self {
            config_stamp: color_themes::stamp(&shared.config.color_theme),
            shared,
            links,
            window,
            panes: HashMap::from([(focus, pane)]),
            tree: panes::Layout::new(mode, focus),
            focus,
            recent: vec![focus],
            zoomed: false,
            resizing: false,
            settle: None,
            ended_by: None,
            next_pane: focus.0 + 1,
            start: Some(start),
            restoring: None,
            told: None,
            ending: Vec::new(),
            went: Vec::new(),
            state_file: config::state_path(),
            font_size,
            window_title: String::new(),
            frames: 0,
            size,
            focused: false,
            blink_on: true,
            modifiers: Modifiers::default(),
            finger: None,
            pinch: None,
            last_tap: None,
            grab: None,
            border_pressed: None,
            header_pressed: None,
            menu: None,
            menu_press: None,
            font_previewed: false,
            pointer_at: (0.0, 0.0),
            pointer_shape: PointerShape::Usual,
            title_lead: None,
            last_click: None,
            commands: None,
            picker: None,
            list,
            expanded,
            drawer: false,
            side_focus: false,
            browse: None,
            starting: false,
            taking: false,
            exe: std::env::current_exe().map(|p| (p.clone(), proto::stamp(&p))).unwrap_or_default(),
            exit: false,
            reconnecting: None,
            shown: Shown::default(),
            preedit: String::new(),
            ime_cursor: None,
            holds: 0,
            hover: None,
            pressed: None,
            tip: None,
            paste_to: None,
            cwd: None,
            env: None,
            env_told: false,
        })
    }

    /// What the window is to do, in the order asked.
    pub fn effects(&mut self) -> Vec<Effect> {
        let colors = (self.shared.palette.background, self.shared.palette.foreground);
        if self.shown.colors.replace(colors) != Some(colors) {
            self.shared.out.push(Effect::Colors { background: colors.0, foreground: colors.1 });
        }
        let topbar = self.bar_height() > 0.0;
        if self.shown.topbar.replace(topbar) != Some(topbar) {
            self.shared.out.push(Effect::Topbar(topbar));
        }
        std::mem::take(&mut self.shared.out)
    }

    /// The view is done: the window is told to close, once.
    fn exit(&mut self) {
        if !std::mem::replace(&mut self.exit, true) {
            self.shared.out.push(Effect::Close);
        }
    }

    #[cfg(test)]
    fn exited(&self) -> bool {
        self.exit
    }

    /// Whether a frame is wanted.
    pub fn dirty(&self) -> bool {
        self.shared.dirty
    }

    /// The window's buffer, pixels at the scale.
    pub fn buffer_size(&self) -> (i32, i32) {
        self.buffer_size_at(self.size)
    }

    /// The buffer for a window of `size` logical pixels, at the scale.
    pub fn buffer_size_at(&self, size: (u32, u32)) -> (i32, i32) {
        let scale = self.shared.scale;
        ((size.0 as f64 * scale).round() as i32, (size.1 as f64 * scale).round() as i32)
    }

    pub fn logical_size(&self) -> (u32, u32) {
        self.size
    }

    /// A line's height, logical pixels: what a wheel that turns finer than its notches is
    /// counted in.
    pub fn line_height(&self) -> f64 {
        self.shared.fonts.cell_height as f64 / self.shared.scale
    }

    /// This program's file as it was when it started.
    pub fn program(&self) -> &std::path::Path {
        &self.exe.0
    }

    /// The window closes: the sessions go on without it, and the daemon keeps its layout when
    /// it has panes to lay out. A window already closing is left as it is.
    pub fn close(&mut self) {
        if self.exit {
            return;
        }
        if let Some(layout) = self.kept_layout() {
            self.keep_layouts(vec![layout]);
        }
        self.leave();
    }

    /// The window closes with the others, whose layouts are kept together (`keep_layouts`).
    fn leave(&mut self) {
        for pane in self.panes.values_mut() {
            pane.send(Request::Detach);
        }
        self.exit();
    }

    /// The layout the window hands on as it closes: none for a single pane, which opens again
    /// as the settings' `start` says.
    pub(crate) fn kept_layout(&self) -> Option<proto::Layout> {
        (self.panes.len() > 1).then(|| self.handed_on())
    }

    /// The panes as they are handed on, each by its session's name.
    fn handed_on(&self) -> proto::Layout {
        self.tree.to_proto(self.focus, self.zoomed, |p| self.panes[&p].name.clone())
    }

    /// The windows close together (the app quits): every window's layout, of a single pane too,
    /// is kept in one batch in the order given, for the next window opened as the settings'
    /// `start = recent` says to open again, each in a window of its own. A window already
    /// closing has no part in it.
    pub fn close_together<'a>(views: impl IntoIterator<Item = &'a mut View>) {
        let mut open: Vec<&mut View> = views.into_iter().filter(|v| !v.exit).collect();
        let batch = open.iter().map(|v| v.handed_on()).collect();
        if let Some(first) = open.first_mut() {
            first.keep_layouts(batch);
        }
        for view in open {
            view.leave();
        }
    }

    /// Windows' layouts, closed together, for the daemon to keep until a window takes them back.
    fn keep_layouts(&mut self, batch: Vec<proto::Layout>) {
        if !batch.is_empty() {
            self.window.send(&Request::KeepLayouts(batch));
        }
    }

    /// Moves what moves by itself (the scrollers sliding on, the page settling) on to `now`;
    /// true when a frame is wanted.
    pub fn animate(&mut self, now: std::time::Instant) -> bool {
        for id in self.tree.panes() {
            let place = self.place_of(id);
            if let Some(pane) = self.panes.get_mut(&id) {
                pane.animate(&mut self.shared, &place, now);
            }
        }
        self.shared.dirty
    }

    /// Every TICK: the settings file read again when it changed, the session looked at from the
    /// list asked for again, and what the panes keep up.
    pub fn tick(&mut self) {
        self.reconnect_now();
        self.reload();
        self.ask_browse();
        self.told_lapsed();
        for id in self.tree.panes() {
            let place = self.place_of(id);
            if let Some(pane) = self.panes.get_mut(&id) {
                pane.tick(&mut self.shared, &place);
            }
        }
    }

    /// Every BLINK: a blinking cursor's phase.
    pub fn blink(&mut self) {
        if self.focused && self.pane().screen.as_ref().is_some_and(|s| s.cursor.blinking && s.cursor.visible) {
            self.blink_on = !self.blink_on;
            self.changed();
        }
    }

    /// The modifiers held changed with no key or pointer event to say so: what fingers do next
    /// goes by them.
    pub fn modifiers_changed(&mut self, modifiers: Modifiers) {
        self.modifiers = modifiers;
    }

    /// A key let go, with the modifiers held as it was: the program hears of it when it asked
    /// (the kitty protocol), unless the keys size the panes or it ended that.
    pub fn key_release(&mut self, event: &Key, modifiers: Modifiers) {
        self.modifiers = modifiers;
        if self.ended_by.take_if(|k| *k == event.keysym).is_some() {
            return;
        }
        if self.picker.is_none() && !self.resizing {
            self.key_as(event, keys::Kind::Release);
        }
    }

    /// The input method's text: being composed, and what it committed. While the keys size the
    /// panes or select, text is no key of theirs: it ends them and is dropped.
    pub fn input_method(&mut self, preedit: String, commit: Option<String>) {
        if (self.resizing || self.pane().select.is_some()) && (!preedit.is_empty() || commit.is_some()) {
            self.preedit.clear();
            self.shared.out.push(Effect::DiscardComposing);
            self.keys_away();
            self.pane_mut().select = None;
            return self.changed();
        }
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
    Split,
    History,
    Find,
    More,
    Close,
}

impl TopButton {
    fn icon(self) -> char {
        match self {
            Self::Sidebar => crate::boxes::SIDEBAR,
            Self::Split => crate::boxes::SPLIT,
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
            Self::Split => "split",
            Self::History => "history",
            Self::Find => "find",
            Self::More => "palette",
            Self::Close => "close",
        }
    }

    fn action(self) -> bindings::Action {
        match self {
            Self::Sidebar => bindings::Action::Sidebar,
            Self::Split => bindings::Action::Split,
            Self::History => bindings::Action::History,
            Self::Find => bindings::Action::Find,
            Self::More => bindings::Action::Palette,
            Self::Close => bindings::Action::CloseWindow,
        }
    }
}

/// What a context line is up for: a pane's (what has its keys for a moment, or its session
/// ended) along its bottom, or the window's along the terminal area's. Where the window's lies
/// over a pane's, the one first here shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Line {
    Paste,
    Select,
    Hints,
    Palette,
    History,
    Find,
    /// The list's refusals, questions and a name being typed.
    List,
    /// What the window says for a while (`View::told`).
    Told,
    /// The keys sizing and placing the panes; the window's line saying why one did nothing
    /// shows over it.
    Resize,
    Browse,
    ListKeys,
    Ended,
}

/// The context lines shown: the window's, and the panes' that it does not lie over.
struct Lines {
    window: Option<(Line, Rect)>,
    panes: Vec<(PaneId, Line, Rect)>,
}

impl Lines {
    /// The line along the bottom of pane `id`: its own, or the window's over it.
    fn over(&self, id: PaneId, tile: &panes::Tile) -> Option<(Line, Rect)> {
        let own = self.panes.iter().find(|(p, ..)| *p == id).map(|&(_, line, rect)| (line, rect));
        own.or(self.window.filter(|(_, rect)| rect.meets(&tile.body)))
    }
}

/// Where each pane is and the context lines over them, worked out once for what needs them
/// together.
struct Arrangement {
    tiles: panes::Arranged<PaneId>,
    lines: Lines,
}

impl Arrangement {
    fn tile(&self, id: PaneId) -> &panes::Tile {
        self.tiles.tile(id).expect("every pane is in the layout")
    }
}

/// A context line shown: the pane it is of (none, the window's), what it says, and its labels.
struct ShownLine {
    pane: Option<PaneId>,
    context: Context,
    labels: Vec<Label>,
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
    if let Err(why) = crate::settings::Settings::write(key, value.into()) {
        eprintln!("subline-terminal: {key} is not written to {}: {why}", config::path().display());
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
    /// The pane that has the keys.
    fn pane(&self) -> &Pane {
        &self.panes[&self.focus]
    }

    fn pane_mut(&mut self) -> &mut Pane {
        self.panes.get_mut(&self.focus).expect("the focused pane is the window's")
    }

    /// The pane that has the keys, and what it is handed of the window's.
    fn parts(&mut self) -> (&mut Pane, &mut Shared) {
        (self.panes.get_mut(&self.focus).expect("the focused pane is the window's"), &mut self.shared)
    }

    /// The pane a connection is of.
    fn pane_of(&self, link: LinkId) -> Option<PaneId> {
        self.panes.iter().find(|(_, p)| p.link.is(link)).map(|(id, _)| *id)
    }

    /// Whether this window shows session `name`.
    fn shows(&self, name: &str) -> bool {
        self.panes.values().any(|p| p.name == name)
    }

    /// Where the focused pane is, and what lies over it.
    fn place(&self) -> Place {
        self.place_of(self.focus)
    }

    /// Where pane `id` is, and what lies over it.
    fn place_of(&self, id: PaneId) -> Place {
        self.place_in(&self.arrangement(), id)
    }

    fn place_in(&self, a: &Arrangement, id: PaneId) -> Place {
        let tile = a.tile(id);
        let covered = a.lines.over(id, tile).map_or(0, |(_, r)| (r.h / self.shared.fonts.cell_height).ceil() as usize);
        Place {
            body: tile.body,
            text: tile.text,
            covered,
            overlaid: self.picker.is_some(),
            bar_held: matches!(self.grab, Some(Grab::Bar(held, _)) if held == id),
            along_held: matches!(self.grab, Some(Grab::Along(held, _)) if held == id),
        }
    }

    /// The window less the topbar and the sidebar beside it, buffer pixels: what the panes share.
    fn area(&self) -> Rect {
        let (w, h) = self.buffer_size();
        let top = self.bar_height();
        // The sidebar's cells begin a margin in from the window's edge: the area begins a margin
        // before they end, so that a pane's margin puts its cells right after them.
        let left = self.side_cols() as f32 * self.shared.fonts.cell_width;
        Rect { x: left, y: top, w: (w as f32 - left).max(0.0), h: (h as f32 - top).max(0.0) }
    }

    /// What the panes share.
    fn room(&self) -> panes::Room {
        let cell = (self.shared.fonts.cell_width, self.shared.fonts.cell_height);
        panes::Room { area: self.area(), cell, pad: self.pad() }
    }

    /// Where each pane shown is, and the borders between them: the focused one alone while it
    /// is zoomed or the window too narrow for every pane.
    fn arranged(&self) -> panes::Arranged<PaneId> {
        let room = self.room();
        if self.alone() { self.tree.arrange_alone(self.focus, room) } else { self.tree.arrange(room) }
    }

    /// Where each pane is and the context lines over them.
    fn arrangement(&self) -> Arrangement {
        let tiles = self.arranged();
        let lines = self.lines_in(&tiles);
        Arrangement { tiles, lines }
    }

    /// The grid that fits pane `id`, as its session is told it.
    fn grid_of(&self, id: PaneId) -> Size {
        self.grid_in(self.arranged().tile(id).expect("every pane is in the layout"))
    }

    fn grid_in(&self, tile: &panes::Tile) -> Size {
        let fonts = &self.shared.fonts;
        Size { cols: tile.cols, rows: tile.rows, cell_width: fonts.cell_width as u16, cell_height: fonts.cell_height as u16 }
    }

    /// The environment sessions started from this window take: its own when it was given one,
    /// else the program's; the shell as the settings say.
    fn session_env(&self) -> Vec<Vec<u8>> {
        self.env.clone().map_or_else(proto::environment, proto::with_shell)
    }

    /// The margin round the text, physical pixels.
    fn pad(&self) -> f32 {
        self.shared.pad()
    }

    /// Where the screen drawn goes: the settings' over the whole window, else the focused
    /// pane's.
    fn layout(&self) -> Layout {
        self.layout_in(&self.arrangement())
    }

    fn layout_in(&self, a: &Arrangement) -> Layout {
        if self.picker.is_some() { self.window_layout() } else { self.pane_layout_in(a, self.focus) }
    }

    /// Cells from the window's top left, inside the margin and below the topbar.
    fn window_layout(&self) -> Layout {
        let cell = (self.shared.fonts.cell_width, self.shared.fonts.cell_height);
        let (pad, top) = (self.pad(), self.bar_height());
        Layout { origin: (pad, pad + top), pad, top, cell, scale: self.shared.scale as f32, shift: 0.0 }
    }

    /// Where pane `id`'s screen goes: its cells, scrolled and moved along.
    fn pane_layout_in(&self, a: &Arrangement, id: PaneId) -> Layout {
        let pane = &self.panes[&id];
        let place = self.place_in(a, id);
        let window = self.window_layout();
        let browsed = id == self.focus && self.browse.is_some();
        let shift = match (&pane.screen, &self.picker) {
            (Some(screen), None) if !browsed => (pane.scroller.px - screen.offset as f64 * window.cell.1 as f64) as f32,
            _ => 0.0,
        };
        let along = pane.hscroll.px.clamp(0.0, pane.max_hscroll(&self.shared, &place)) as f32;
        Layout { origin: (place.text.x - along, place.text.y), shift, ..window }
    }

    /// Cells the sidebar takes at the left: none when it is collapsed, or the window has no
    /// room for it and the least the terminal takes beside it.
    fn side_cols(&self) -> usize {
        let w = self.shared.config.sidebar_width as usize;
        if self.expanded && w <= self.side_room() { w } else { 0 }
    }

    /// The most cells the sidebar can take and leave the terminal the least it takes: 40 cells
    /// for one pane, the panes' least for more.
    fn side_room(&self) -> usize {
        let (cell, pad) = ((self.shared.fonts.cell_width, self.shared.fonts.cell_height), self.pad());
        let least = if self.panes.len() > 1 { self.tree.least(cell, pad).0 } else { 40.0 * cell.0 + 2.0 * pad };
        let (w, _) = self.buffer_size();
        ((w as f32 - least) / cell.0 + 1e-3).floor().max(0.0) as usize
    }

    /// Cells the list is drawn in at the left: beside the session, or over it as a drawer.
    fn side_shown(&self) -> usize {
        match self.side_cols() {
            0 if self.drawer => (self.shared.config.sidebar_width as usize).min(self.full_grid().cols as usize),
            cols => cols,
        }
    }

    /// The list's column across from a surface point, a fraction of one too.
    fn side_col(&self, x: f64) -> f64 {
        (x * self.shared.scale - self.pad() as f64) / self.shared.fonts.cell_width as f64
    }

    /// The sidebar's place: where its first cell is, buffer pixels.
    fn side_origin(&self) -> (f32, f32) {
        self.window_layout().origin
    }

    /// The sidebar's cell at a surface point, when it is shown there and the list is not over it.
    fn side_cell(&self, (x, y): (f64, f64)) -> Option<(usize, usize)> {
        let cols = self.side_shown();
        if cols == 0 || self.picker.is_some() {
            return None;
        }
        let (ox, oy) = self.side_origin();
        let l = self.window_layout();
        let col = (x * self.shared.scale - ox as f64) / l.cell.0 as f64;
        let row = (y * self.shared.scale - oy as f64) / l.cell.1 as f64;
        (col >= 0.0 && row >= 0.0 && (col as usize) < cols).then_some((row as usize, col as usize))
    }

    /// The grid that fits the window.
    fn full_grid(&self) -> Size {
        let (w, h) = self.buffer_size();
        let (pad, top, cell) = (self.pad(), self.bar_height(), (self.shared.fonts.cell_width, self.shared.fonts.cell_height));
        let cols = ((w as f32 - 2.0 * pad) / cell.0).floor().max(2.0) as u16;
        let rows = ((h as f32 - 2.0 * pad - top) / cell.1).floor().max(1.0) as u16;
        Size { cols, rows, cell_width: cell.0 as u16, cell_height: cell.1 as u16 }
    }

    pub(crate) fn fit(&mut self) {
        let overlaid = self.picker.is_some();
        if let Some(start) = self.start.take() {
            let size = self.grid_of(self.focus);
            self.window.send(&Request::Subscribe);
            let cwd = self.cwd();
            let request = match start {
                Start::Chosen => unreachable!("chosen when the window opens"),
                // The session to start on is chosen once the sessions are known: the list
                // comes as the window subscribes.
                Start::Pick => {
                    self.starting = true;
                    None
                }
                // Answered after the sessions, which the layouts are shown with.
                Start::Recent => {
                    self.taking = true;
                    self.window.send(&Request::TakeLayouts);
                    None
                }
                Start::New(name) => Some(Request::New { name, size, cwd }),
                Start::Attach(name) => Some(Request::Attach { name, size }),
                Start::Run { name, command } => Some(Request::Run { name, size, cwd, command }),
                // The panes whose sessions are still there, once the sessions are known.
                Start::Restore(saved) => {
                    self.restoring = Some(saved);
                    None
                }
            };
            let (pane, shared) = self.parts();
            if let Some(request) = request {
                pane.send(request);
            }
            pane.attached_prefs(shared, overlaid);
            pane.sent = Some(size);
        } else if !overlaid {
            for (id, tile) in self.arranged().tiles {
                let size = self.grid_in(&tile);
                let Some(pane) = self.panes.get_mut(&id).filter(|p| p.sent != Some(size)) else { continue };
                pane.send(Request::Resize(size));
                pane.sent = Some(size);
            }
        }
    }

    /// The topbar's height, buffer pixels: none when it is off and the window manager draws
    /// the title bar.
    fn bar_height(&self) -> f32 {
        self.shared.bar_height()
    }

    /// The session shown as the list has it.
    fn shown_info(&self) -> Option<&proto::SessionInfo> {
        self.info_of(self.focus)
    }

    /// Pane `id`'s session as the list has it.
    fn info_of(&self, id: PaneId) -> Option<&proto::SessionInfo> {
        let name = &self.panes[&id].name;
        self.list.sessions.iter().find(|s| s.name == *name)
    }

    /// Whether a surface point falls in a rectangle of buffer pixels.
    fn inside(&self, (x, y): (f64, f64), r: panes::Rect) -> bool {
        let s = self.shared.scale;
        let (x, y) = ((x * s) as f32, (y * s) as f32);
        x >= r.x && x <= r.right() && y >= r.y && y <= r.bottom()
    }

    /// Something shown changed: a frame is wanted.
    pub(crate) fn changed(&mut self) {
        self.shared.changed();
    }

    /// How far the focused pane can be moved along.
    #[cfg(test)]
    fn max_hscroll(&self) -> f64 {
        self.max_hscroll_of(self.focus)
    }

    /// How far pane `id` can be moved along.
    fn max_hscroll_of(&self, id: PaneId) -> f64 {
        self.panes[&id].max_hscroll(&self.shared, &self.place_of(id))
    }

    /// The row and column of pane `id` under a surface point, with how far into the cell it is,
    /// kept on its screen.
    fn grid_at(&self, id: PaneId, (x, y): (f64, f64)) -> Option<(f64, f64)> {
        let pane = &self.panes[&id];
        let screen = pane.screen.as_ref()?;
        let a = self.arrangement();
        let (l, body) = (self.pane_layout_in(&a, id), a.tile(id).body);
        let s = self.shared.scale;
        let (x, y) = (
            (x * s - body.x as f64 - pane.pan.0 as f64) / pane.zoom as f64 + body.x as f64,
            (y * s - body.y as f64 - pane.pan.1 as f64) / pane.zoom as f64 + body.y as f64,
        );
        let col = ((x - l.origin.0 as f64) / l.cell.0 as f64).clamp(0.0, screen.cols as f64 - 0.001);
        let row = (y - l.origin.1 as f64 - l.shift as f64) / l.cell.1 as f64 + screen.above as f64;
        Some((row.clamp(screen.above as f64, screen.rows as f64 - 0.001), col))
    }

    fn cell_at(&self, id: PaneId, at: (f64, f64)) -> Option<selection::Point> {
        self.grid_at(id, at).map(|(row, col)| (row as usize, col as usize))
    }

    /// The cell of pane `id` under a surface point as a program counts it: on the screen shown,
    /// from 0.
    fn screen_cell(&self, id: PaneId, at: (f64, f64)) -> Option<(usize, usize)> {
        let above = self.panes[&id].screen.as_ref()?.above as usize;
        self.cell_at(id, at).map(|(row, col)| (col, row - above))
    }

    /// Where the mouse is as the program in pane `id` hears it: the cell, or the pixel of the
    /// cells as their size was told when it asked for pixels (1016).
    fn mouse_at(&self, id: PaneId, at: (f64, f64)) -> Option<(usize, usize)> {
        let screen = self.panes[&id].screen.as_ref()?;
        if !screen.modes.sgr_pixels {
            return self.screen_cell(id, at);
        }
        let (row, col) = self.grid_at(id, at)?;
        let cell = self.grid_of(id);
        Some(((col * cell.cell_width as f64) as usize, ((row - screen.above as f64) * cell.cell_height as f64) as usize))
    }
}
