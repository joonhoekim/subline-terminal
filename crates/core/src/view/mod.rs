//! The window's own part, whatever shows it: the screen the daemon sends, scrolling, magnifying,
//! selection, the menu, finding, the session list, the pages over the window, and what keys,
//! the pointer and fingers do to them. The platform's window feeds it input and does what it
//! asks (`Effect`), and draws the frames it builds ([`crate::scene`]).

use std::{
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};

use subline_terminal_proto::{self as proto, Act, Activity, Notice, Request, Screen, SessionId, Size, Ticket, env::SessionEnv};

use crate::{
    bindings, color_themes, config, context_menu, find,
    font::Fonts,
    hidden,
    keys::{self, Key, Keysym, Modifiers},
    lang, links, mouse, opener,
    palette::{Palette, Rgb},
    panes, picker,
    rect::Rect,
    scene::{self, CellGrid, Label},
    scroll::{self, BAR_LINGER},
    scrollbar, selection,
    start::Start,
    style::{Lettering, Ui},
    tui,
};

mod actions;
mod appearance;
mod arrange;
mod asking;
mod attachments;
mod conn;
mod context;
mod drag;
mod draw;
mod effect;
mod embedded;
mod far;
mod flow;
mod folding;
mod fresh;
mod geometry;
mod health;
mod ime;
mod input;
mod link_previews;
mod list;
mod lost;
mod opening;
mod overlays;
mod page_pick;
mod pane;
mod pointer;
mod presence;
mod press;
pub mod probe;
mod raise;
mod resize;
mod roles;
mod scrolling;
mod select;
mod sending;
mod session;
mod sidebar;
mod viewer;
mod web;
use sidebar::SidePoint;
mod instruments;
mod slc;
mod split;
#[cfg(test)]
mod tests;
mod told;
mod topbar;
mod touch;
mod uploads;
mod views;
mod window_args;

use conn::Conns;
pub use conn::{ConnId, ConnKind, Connector, Daemon};
use context::{Lines, ShownLine, Tone};
pub use effect::{Abilities, Effect, Kept, PasteSource, Pointer, PointerShape, Primary};
use flow::Flows;
use folding::Following;
use geometry::Arrangement;
use ime::Ime;
use input::KeysTo;
use list::ListChange;
use opening::Opening;
pub use page_pick::{PageOrigin, PageText};
use pane::{CommandHistory, CwdFor, Follow, OutputTo, Pane, PaneId, Place, TextFor};
use pointer::{By, Grab, PointerState, Target};
use resize::Resizing;
use roles::Part;
use sidebar::Sidebar;
use split::PaneSet;
use split::Placement;
use told::{TOLD_FOR, Told};
use topbar::TopButton;
use touch::Touch;

const FONT_STEP: f32 = 1.0;
const MAX_MAGNIFIED: f32 = 4.0;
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
/// A one-shot timer for the next visible activity frame.
const ACTIVITY: i32 = -6;
/// How long the pointer rests on a topbar button before its tooltip shows.
const TIP_AFTER: Duration = Duration::from_millis(500);
/// The two fingers a trackpad's pinch stands for are this far apart when it begins.
const MAGNIFY_SPAN: f64 = 200.0;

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
    /// The window puts notifications up: not one inside another window, whose host does not.
    notifies: bool,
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
    /// What the window's line says for a while: why something was not done, what a change to
    /// the panes did, a hint.
    told: Option<Told>,
    /// How this window last looked for something: a find opened later looks so too.
    find_by: proto::FindBy,
    /// What the window calls itself on each of its connections, for the daemon to know them for
    /// one window's.
    window: u64,
}

/// Only paint changes during a transition. The first animation frame supplies the clock.
#[derive(Default)]
struct FocusTransition {
    start: Option<Instant>,
    fraction: f32,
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
            match self.config.style {
                config::Style::Classic => (BAR * self.scale as f32).max(self.fonts.cell_height * 1.4).round(),
                config::Style::Editorial => (42.0 * self.scale as f32).round(),
                config::Style::Workstation => (34.0 * self.scale as f32).round(),
                config::Style::Silence if self.config.decorations != config::Decorations::Client => 0.0,
                config::Style::Silence | config::Style::Instrument => (30.0 * self.scale as f32).round(),
                config::Style::Garden => (44.0 * self.scale as f32).round(),
                config::Style::Gameboy => (38.0 * self.scale as f32).round(),
            }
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
        if link.starts_with("slt-web:") {
            if proto::web_key(link).is_some() {
                self.out.push(Effect::Web(link.to_owned()));
            }
            return;
        }
        self.out.push(match opener::chosen(link, place, &self.config.open_url, &self.config.open_file) {
            Some((setting, words)) => Effect::Run { setting, words },
            None => Effect::Open(link.to_owned()),
        });
    }
}

/// One window's state, whatever window shows it: the panes and what lies beside and over them,
/// what has the keys, the pointer and the fingers, and what the window was told of itself. The
/// window hands it what happened and does what it asks in return (`Effect`).
pub struct View {
    shared: Shared,
    conns: Conns,
    opening: Opening,
    panes: PaneSet,
    sidebar: Sidebar,
    /// The page over the window (the sessions, the settings, the help), rather than the panes.
    page: Option<picker::Picker>,
    /// The command palette, while it is up.
    palette: Option<crate::command_palette::Commands>,
    resize: Resizing,
    pointer: PointerState,
    touch: Touch,
    ime: Ime,
    /// Logical size.
    size: (u32, u32),
    focused: bool,
    presence: presence::Presence,
    /// A blinking cursor's phase: shown or not.
    blink_on: bool,
    /// The modifiers held as of the last key, pointer event or change of them.
    modifiers: Modifiers,
    /// The topbar is the window's title bar: this much of its left (logical pixels) is the
    /// window's own buttons'.
    title_lead: Option<f64>,
    /// The host provides the window controls instead of the view.
    embedded: bool,
    /// What the window's title was set to.
    window_title: String,
    /// The machine whose daemon the window is on, when it is another: before the name in the
    /// topbar and the title.
    machine: Option<String>,
    /// How the window stands with that machine.
    link: lost::Link,
    health: health::Health,
    /// A machine being reached to open a window on.
    reaching: Option<(conn::Apart<Result<(), String>>, String)>,
    /// What ssh asks, the first shown.
    asking: std::collections::VecDeque<asking::Asked>,
    /// Those of the machines whose ssh has its answer and is at work, the last answered last.
    answered: Vec<asking::Answered>,
    far: far::Far,
    shown: Shown,
    /// Frames drawn.
    frames: u64,
    /// Holds told of: the latest's number.
    holds: u64,
    /// The window was told to close (`Effect::Close`).
    exit: bool,
    /// Logical pixels: the one the font keys change.
    font_size: f32,
    /// The text is in a family being tried from the settings' list, not the settings' own.
    font_previewed: bool,
    /// The size and time of the settings file and its colour theme's, to see them change.
    config_stamp: String,
    /// Where the hints shown once are written down.
    state_file: PathBuf,
    /// This program's file, and its size and time when it started.
    exe: (std::path::PathBuf, String),
    /// The sessions of this window's panes that went from the list, and
    /// where in it each was: the nearest to there is what its pane shows next.
    went: Vec<(String, usize)>,
    /// The pane the paste asked for goes to once the text comes, and where it comes from.
    paste_to: Option<(PaneId, PasteSource)>,
    /// It was asked for where ssh reads a password.
    paste_secret: bool,
    /// Text selected on its way to another session.
    sending: sending::Sending,
    inline: web::Inline,
    /// What the web viewer says, for the probe.
    page_says: Option<String>,
    attachments: attachments::Recent,
    link_previews: link_previews::Previews,
    viewer: Option<viewer::Viewer>,
    viewer_escape: bool,
    /// The folder new sessions start in, when not the program's.
    cwd: Option<std::path::PathBuf>,
    /// The environment new sessions start with, when not the program's.
    env: Option<Vec<Vec<u8>>>,
    /// What passes between the panes' sessions, on its way along the borders.
    flows: Flows,
    focus_transition: Option<FocusTransition>,
    activity_start: Instant,
    activity_pending: Option<u64>,
    /// The views left, one for each tree, the latest first: their layouts, the panes detached.
    views: Vec<panes::Kept>,
    slc: slc::Slc,
    response: Option<(proto::SessionId, String)>,
    /// The session whose tree's other sessions the window shows as they come and go.
    following: Option<Following>,
    /// The focused pane's session, and the one that had the focus before it (`last-session`).
    seen: (String, Option<String>),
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
        let mut fonts = Fonts::new(config.font.as_deref(), font_size, config.line_height);
        fonts.set_ui(config.ui_font.as_deref(), config.ui_scale);
        let mut shared = Shared {
            notifies: true,
            fonts,
            palette: config.palette.clone(),
            scale: 1.0,
            out: Vec::new(),
            dirty: true,
            primary: abilities.primary,
            copied: None,
            selected: None,
            told: None,
            find_by: proto::FindBy::default(),
            window: std::hash::BuildHasher::hash_one(&std::hash::RandomState::new(), std::process::id()),
            config,
        };
        let env = shared.config.session_env();
        let mut conns = Conns::new(connector, &env, &mut shared.out)?;
        let conn = conns.open_pane(&env, &mut shared.out)?;
        let machine = conns.machine();
        list.machine = machine.clone();
        let focus = PaneId(0);
        let pane = Pane::new(conn, !shared.config.wrap);
        let mode = shared.config.layout;
        Ok(Self {
            config_stamp: color_themes::stamp(shared.config.theme_in_use()),
            shared,
            conns,
            panes: PaneSet::new(focus, pane, mode),
            resize: Resizing::default(),
            opening: Opening::Unsent(start),
            went: Vec::new(),
            state_file: config::state_path(),
            font_size,
            window_title: String::new(),
            response: None,
            slc: slc::Slc::new(machine.is_none()),
            machine,
            link: lost::Link::default(),
            health: health::Health::default(),
            reaching: None,
            asking: Default::default(),
            answered: Vec::new(),
            far: Default::default(),
            frames: 0,
            size,
            focused: false,
            presence: presence::Presence::default(),
            blink_on: true,
            modifiers: Modifiers::default(),
            touch: Touch::default(),
            pointer: PointerState::default(),
            font_previewed: false,
            title_lead: None,
            embedded: false,
            palette: None,
            page: None,
            sidebar: Sidebar { list, expanded, drawer: false, focused: false, browse: None },
            exe: std::env::current_exe().map(|p| (p.clone(), proto::program::stamp(&p))).unwrap_or_default(),
            exit: false,
            shown: Shown::default(),
            ime: Ime::default(),
            holds: 0,
            paste_to: None,
            paste_secret: false,
            inline: Default::default(),
            sending: Default::default(),
            page_says: None,
            attachments: Default::default(),
            link_previews: Default::default(),
            viewer: None,
            viewer_escape: false,
            cwd: None,
            env: None,
            flows: Flows::default(),
            focus_transition: None,
            activity_start: Instant::now(),
            activity_pending: None,
            views: Vec::new(),
            following: None,
            seen: (String::new(), None),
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
        for pane in self.panes.all.values_mut() {
            pane.send(Request::Detach);
        }
        self.exit();
    }

    /// The layout the window hands on as it closes: none for a single pane, which opens again
    /// as the settings' `start` says.
    pub(crate) fn kept_layout(&self) -> Option<proto::SavedLayout> {
        (self.panes.all.len() > 1).then(|| self.handed_on())
    }

    /// The panes as they are handed on, each by its session's name.
    fn handed_on(&self) -> proto::SavedLayout {
        self.panes.tree.to_saved(self.panes.focus, self.panes.zoomed, |p| self.panes.all[&p].name.clone())
    }

    /// The panes as the window hands them on to itself: with those folded, and the agents'.
    fn kept(&self) -> panes::Kept {
        let folded = self.panes.tree.folded().iter().map(|p| self.panes.all[p].name.clone()).collect();
        let agents = self.panes.tree.panes().iter().map(|p| &self.panes.all[p]).filter(|p| p.part == Part::Agent).map(|p| p.name.clone()).collect();
        panes::Kept { layout: self.handed_on(), folded, fold_new: self.panes.fold_new, agents }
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
    fn keep_layouts(&mut self, batch: Vec<proto::SavedLayout>) {
        if !batch.is_empty() {
            self.conns.window.send(&Request::KeepLayouts(batch));
        }
    }

    /// Moves what moves by itself (the scrollers sliding on, the page settling, the marks of
    /// what passes between panes) on to `now`; true when a frame is wanted.
    pub fn animate(&mut self, now: std::time::Instant) -> bool {
        let a = self.arrangement();
        for id in self.panes.tree.panes() {
            let place = self.place_in(&a, id);
            if let Some(pane) = self.panes.all.get_mut(&id) {
                pane.animate(&mut self.shared, &place, now);
            }
        }
        if let Some(t) = &mut self.focus_transition {
            let elapsed = now.saturating_duration_since(*t.start.get_or_insert(now));
            let duration = if self.shared.config.style == config::Style::Garden { 0.32 } else { 0.18 };
            let fraction = (elapsed.as_secs_f32() / duration).min(1.0);
            t.fraction = proto::activity::Motion::ease(fraction);
            if fraction == 1.0 {
                self.focus_transition = None;
            }
            self.shared.dirty = true;
        }
        if self.flows_step(now) {
            self.shared.dirty = true;
        }
        self.shared.dirty
    }

    fn activity_frame(&self) -> proto::activity::Motion {
        let config = &self.shared.config;
        proto::activity::Motion::at(self.activity_start.elapsed())
            .with_style(config.ui_activity_style)
            .with_text(config.ui_text_effect, config.ui_waiting_effect)
    }

    /// Only a frame that drew a moving label, mark or preview needs another.
    /// Input and terminal output can draw intervening frames on the same timer.
    fn schedule_activity(&mut self) {
        if self.activity_pending.is_some() || !self.shared.config.ui_motion {
            return;
        }
        if !self.sidebar.list.work_visible() && !self.page.as_ref().is_some_and(picker::Picker::work_visible) {
            return;
        }
        let delay = proto::activity::Motion::until_next(self.activity_start.elapsed());
        let after = Duration::from_millis(delay.as_nanos().div_ceil(1_000_000) as u64);
        self.holds += 1;
        self.activity_pending = Some(self.holds);
        self.shared.out.push(Effect::Hold { id: ACTIVITY, hold: self.holds, after });
    }

    fn refresh_activity(&mut self, hold: u64, next: proto::activity::Motion) {
        if self.activity_pending != Some(hold) {
            return;
        }
        self.activity_pending = None;
        if !self.shared.config.ui_motion {
            return;
        }
        if self.sidebar.list.work_changed(next) || self.page.as_ref().is_some_and(|page| page.work_changed(next)) {
            self.changed();
        } else {
            self.schedule_activity();
        }
    }

    /// Every TICK: the settings file read again when it changed, the session looked at from the
    /// list asked for again, and what the panes keep up.
    pub fn tick(&mut self) {
        self.reconnect_now();
        self.tick_link();
        self.tick_health();
        self.tick_uploads();
        self.tick_far();
        self.reload();
        self.tell_presence();
        self.tell_visible();
        self.ask_browse();
        self.told_lapsed();
        self.offered_picture();
        let response = self.shown_info().filter(|_| self.machine.is_none()).and_then(|s| proto::web_wait::pending(s.id).map(|link| (s.id, link)));
        if self.response != response {
            self.response = response;
            self.changed();
        }
        let a = self.arrangement();
        for id in self.panes.tree.panes() {
            let place = self.place_in(&a, id);
            if let Some(pane) = self.panes.all.get_mut(&id) {
                pane.tick(&mut self.shared, &place);
            }
        }
    }

    /// Every BLINK: a blinking cursor's phase.
    pub fn blink(&mut self) {
        if self.focused && self.pane().screen.as_ref().is_some_and(|s| s.cursor.visible && self.shared.config.blinks(&s.cursor)) {
            self.blink_on = !self.blink_on;
            self.changed();
        } else if !std::mem::replace(&mut self.blink_on, true) {
            // It stopped blinking while it was off.
            self.changed();
        }
    }

    /// Whether the cursor shows now. One no longer blinking does, whatever its phase was: no
    /// [`Self::blink`] turns that again.
    pub(crate) fn cursor_on(&self) -> bool {
        self.blink_on || !self.pane().screen.as_ref().is_some_and(|s| self.shared.config.blinks(&s.cursor))
    }

    /// The modifiers held changed with no key or pointer event to say so: what fingers do next
    /// goes by them.
    pub fn modifiers_changed(&mut self, modifiers: Modifiers) {
        self.modifiers = modifiers;
    }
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
    /// The pane that has the keys.
    fn pane(&self) -> &Pane {
        self.panes.focused()
    }

    fn pane_mut(&mut self) -> &mut Pane {
        self.panes.focused_mut()
    }

    /// The pane that has the keys, and what it is handed of the window's.
    fn parts(&mut self) -> (&mut Pane, &mut Shared) {
        (self.panes.focused_mut(), &mut self.shared)
    }

    /// The pane a connection is of.
    fn pane_of(&self, conn: ConnId) -> Option<PaneId> {
        self.panes.all.iter().find(|(_, p)| p.conn.is(conn)).map(|(id, _)| *id)
    }

    /// Whether this window shows session `name`.
    fn shows(&self, name: &str) -> bool {
        self.panes.all.values().any(|p| p.name == name)
    }

    /// The environment sessions started from this window take: its own when it was given one,
    /// else the program's; the shell as this window's settings say.
    fn session_env(&self) -> SessionEnv {
        SessionEnv { given: self.env.clone(), ..self.shared.config.session_env() }
    }

    /// Each pane's session told the size its pane has now, unless a page covers the panes, even's
    /// `auto` line first turned to follow the terminal area's size; at the first size, the window
    /// opens on what it was started with instead.
    pub(crate) fn fit(&mut self) {
        if self.begin() {
            return;
        }
        self.follow_area();
        // A border dragged tells the sizes once it is let go.
        if self.page.is_none() && !matches!(self.pointer.grab, Some(Grab::Border { .. })) {
            // A folded pane's session keeps the size it had.
            for (id, tile) in self.arranged().tiles.into_iter().filter(|(_, t)| !t.folded) {
                let size = self.grid_in(&tile);
                let Some(pane) = self.panes.all.get_mut(&id).filter(|p| p.sent != Some(size)) else { continue };
                pane.send(Request::Resize(size));
                pane.sent = Some(size);
            }
        }
    }

    /// The session shown as the list has it.
    fn shown_info(&self) -> Option<&proto::SessionInfo> {
        self.info_of(self.panes.focus)
    }

    /// Pane `id`'s session as the list has it.
    fn info_of(&self, id: PaneId) -> Option<&proto::SessionInfo> {
        let name = &self.panes.all[&id].name;
        self.sidebar.list.by_name(name)
    }

    /// Something shown changed: a frame is wanted.
    pub(crate) fn changed(&mut self) {
        self.shared.changed();
    }
}
