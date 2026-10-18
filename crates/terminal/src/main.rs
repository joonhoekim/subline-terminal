//! subline-terminal: a window on one session that subline-terminald keeps. Closing the window
//! leaves the session running; `subline-terminal attach NAME` shows it again.

mod bindings;
mod boxes;
mod clipboard;
mod config;
mod find;
mod font;
mod ime;
mod keys;
mod lang;
mod links;
mod menu;
mod mouse;
mod palette;
mod picker;
mod probe;
mod prompt;
mod render;
mod scale;
mod schemes;
mod scroll;
mod scrollbar;
mod selection;
mod settings;
mod tui;

use std::{io, os::unix::net::UnixStream, time::Duration};

use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, FrameCallbackData},
    data_device_manager::{DataDeviceManagerState, data_device::DataDevice},
    delegate_registry,
    output::{OutputHandler, OutputState},
    primary_selection::{PrimarySelectionManagerState, device::PrimarySelectionDevice, selection::PrimarySelectionSource},
    reexports::{
        calloop::{
            EventLoop, LoopHandle, RegistrationToken, channel,
            timer::{TimeoutAction, Timer},
        },
        calloop_wayland_source::WaylandSource,
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers},
        pointer::{BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, PointerEvent, PointerEventKind, PointerHandler},
        touch::TouchHandler,
    },
    shell::{
        WaylandSurface,
        xdg::{
            XdgShell,
            window::{Window, WindowConfigure, WindowDecorations, WindowHandler},
        },
    },
};
use subline_terminal_proto::{self as proto, Notice, Request, Screen, Size};
use wayland_client::{
    Connection, QueueHandle,
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_surface, wl_touch},
};
use wayland_protocols::wp::text_input::zv3::client::zwp_text_input_manager_v3::ZwpTextInputManagerV3;

use crate::{
    font::Fonts,
    palette::Palette,
    render::{Gpu, Layout, Renderer},
};

const APP_ID: &str = "io.github.joonhoekim.SublineTerminal";
const FONT_STEP: f32 = 1.0;
const DEFAULT_SIZE: (u32, u32) = (900, 560);

enum Start {
    /// As the settings' `start` says.
    Chosen,
    /// The session picker when there are sessions, else a new one.
    Pick,
    New(Option<String>),
    Attach(String),
    /// A new session running this program and its arguments.
    Run(Vec<String>),
}

/// A finger on the window: where it went down and is, whether it moved past a tap, whether it
/// has held long enough to select, and the timer that tells.
struct Finger {
    id: i32,
    start: (f64, f64),
    last: (f64, f64),
    moved: bool,
    selecting: bool,
    hold: Option<RegistrationToken>,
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

const MAX_ZOOM: f32 = 4.0;
/// How long the scrollbar stays after the view stops.
const BAR_LINGER: Duration = Duration::from_millis(1200);
/// A blinking cursor's half period.
const BLINK: Duration = Duration::from_millis(530);
/// The title bar's height, logical pixels, when the window draws one.
const BAR: f32 = 30.0;

struct App {
    conn: Connection,
    registry: RegistryState,
    seats: SeatState,
    outputs: OutputState,
    _compositor: CompositorState,
    window: Window,
    loop_handle: LoopHandle<'static, App>,
    qh: QueueHandle<App>,
    daemon: UnixStream,
    notices: channel::Sender<Option<Notice>>,
    start: Option<Start>,
    gpu: Option<(Gpu, Renderer)>,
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
    /// Drawn at a fractional scale through a viewport, when the compositor offers it.
    fractional: Option<scale::Fractional>,
    sent: Option<Size>,
    dirty: bool,
    frame_pending: bool,
    focused: bool,
    /// A blinking cursor's phase: shown or not.
    blink_on: bool,
    modifiers: Modifiers,
    seat: Option<wl_seat::WlSeat>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    touch: Option<wl_touch::WlTouch>,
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
    /// The latest input serial, which setting the clipboard needs.
    serial: u32,
    /// What this window put on the clipboard, while it is there.
    copied: Option<(smithay_client_toolkit::data_device_manager::data_source::CopyPasteSource, String)>,
    /// Lines up from the bottom this window looks, as last asked of the daemon, and whether it
    /// was asked for the line above too; the wheel's leftover on a full-screen program.
    offset: usize,
    asked_above: bool,
    /// Output came while looking back, and has not been seen.
    unseen: bool,
    /// The find bar, while it is up.
    find: Option<find::Find>,
    /// The prompts' lines up from the bottom, for the scrollbar's ticks.
    prompt_lines: Vec<usize>,
    /// The scrollbar's thumb held, this far below its top (buffer pixels); when it goes away.
    bar_drag: Option<f32>,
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
    data_devices: Option<DataDeviceManagerState>,
    data_device: Option<DataDevice>,
    primary: Option<PrimarySelectionManagerState>,
    primary_device: Option<PrimarySelectionDevice>,
    /// What this window made the primary selection, while it is.
    primary_text: Option<(PrimarySelectionSource, String)>,
    ime: ime::Ime,
    /// Choosing a session, rather than showing one.
    picker: Option<picker::Picker>,
    text_inputs: Option<ZwpTextInputManagerV3>,
    /// This program's file, and its size and time when it started.
    exe: (std::path::PathBuf, String),
    exit: bool,
}

impl App {
    fn send(&mut self, request: Request) {
        if proto::write(&mut self.daemon, &request).is_err() {
            eprintln!("subline-terminal: the daemon went away");
            self.exit = true;
        }
    }

    fn layout(&self) -> Layout {
        let shift = match (&self.screen, &self.picker) {
            (Some(screen), None) => (self.scroller.px - screen.offset as f64 * self.fonts.cell_height as f64) as f32,
            _ => 0.0,
        };
        let pad = self.config.padding * self.scale as f32;
        let top = self.bar_height();
        let along = self.hscroll.px.clamp(0.0, self.max_hscroll()) as f32;
        Layout { origin: (pad - along, pad + top), pad, top, cell: (self.fonts.cell_width, self.fonts.cell_height), scale: self.scale as f32, shift }
    }

    fn buffer_size(&self) -> (i32, i32) {
        ((self.size.0 as f64 * self.scale).round() as i32, (self.size.1 as f64 * self.scale).round() as i32)
    }

    /// The grid that fits the window.
    fn grid(&self) -> Size {
        let (w, h) = self.buffer_size();
        let l = self.layout();
        let cols = ((w as f32 - 2.0 * l.pad) / l.cell.0).floor().max(2.0) as u16;
        let rows = ((h as f32 - 2.0 * l.pad - l.top) / l.cell.1).floor().max(1.0) as u16;
        Size { cols, rows, cell_width: l.cell.0 as u16, cell_height: l.cell.1 as u16 }
    }

    fn fit(&mut self) {
        let size = self.grid();
        if let Some(start) = self.start.take() {
            let cwd = std::env::current_dir().ok();
            let request = match start {
                Start::Chosen => unreachable!("chosen when the window opens"),
                Start::Pick => {
                    self.picker = Some(picker::Picker::default());
                    self.set_title();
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
    fn badge(&self) -> Option<render::Label> {
        if !self.unseen || self.picker.is_some() {
            return None;
        }
        let text = lang::t().new_output.to_owned();
        let (cw, ch) = (self.fonts.cell_width, self.fonts.cell_height);
        let (w, h) = (unicode_width::UnicodeWidthStr::width(text.as_str()) as f32 * cw + 2.0 * cw, ch * 1.6);
        let (bw, bh) = self.buffer_size();
        let margin = 2.0 * self.config.padding * self.scale as f32;
        let rect = (bw as f32 - w - margin, bh as f32 - h - margin, w, h);
        Some(render::Label { text, rect, bg: self.palette.cursor, fg: self.palette.background, bold: true, alpha: 1.0 })
    }

    /// The title bar the window draws itself with `window.decorations = "client"`, buffer pixels.
    fn bar_height(&self) -> f32 {
        match self.config.decorations {
            config::Decorations::Client => (BAR * self.scale as f32).max(self.fonts.cell_height * 1.4).round(),
            config::Decorations::None => 0.0,
        }
    }

    /// The title bar and its close button.
    fn bar(&self) -> Option<(render::Label, render::Label)> {
        let h = self.bar_height();
        if h == 0.0 {
            return None;
        }
        let (w, _) = self.buffer_size();
        let p = &self.palette;
        let shade = |v: [f32; 3], by: f32| v.map(|c| c + (1.0 - c) * by);
        let title = render::Label {
            text: self.window_title.clone(),
            rect: (0.0, 0.0, w as f32 - h, h),
            bg: shade(p.background, 0.08),
            fg: p.foreground,
            bold: false,
            alpha: 1.0,
        };
        let close =
            render::Label { text: "×".into(), rect: (w as f32 - h, 0.0, h, h), bg: shade(p.background, 0.08), fg: p.foreground, bold: true, alpha: 1.0 };
        Some((title, close))
    }

    fn labels(&self) -> Vec<render::Label> {
        let bar = self.bar().map(|(t, c)| [t, c]).into_iter().flatten();
        bar.chain(self.scrollbar_labels()).chain(self.badge()).chain(self.find_bar()).chain(self.menu_labels()).collect()
    }

    fn menu_labels(&self) -> Vec<render::Label> {
        let p = &self.palette;
        let shade = |v: [f32; 3], by: f32| v.map(|c| c + (1.0 - c) * by);
        self.menu
            .iter()
            .flat_map(|m| &m.items)
            .map(|(item, rect)| render::Label {
                text: item.words().into(),
                rect: *rect,
                bg: shade(p.background, 0.16),
                fg: p.foreground,
                bold: false,
                alpha: 0.97,
            })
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
        let qh = self.qh.clone();
        self.changed(&qh);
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
        let qh = self.qh.clone();
        self.changed(&qh);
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
        let view = bw as f64 - 2.0 * pad as f64;
        Some(scrollbar::Along {
            track: (pad, bh as f32 - h - margin, bw as f32 - pad - 2.0 * margin - 6.0 * s, h),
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
        let qh = self.qh.clone();
        self.changed(&qh);
    }

    fn scrollbar_labels(&self) -> Vec<render::Label> {
        let along = self.along_bar().map(|bar| {
            let (left, width) = bar.thumb(self.hscroll.px);
            let (_, y, _, h) = bar.track;
            let p = &self.palette;
            render::Label {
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

    fn scrollbar_labels_up(&self) -> Vec<render::Label> {
        let Some(bar) = self.scrollbar() else { return Vec::new() };
        let p = &self.palette;
        let (x, _, w, _) = bar.track;
        let s = self.scale as f32;
        let patch = |rect, bg, alpha| render::Label { text: String::new(), rect, bg, fg: bg, bold: false, alpha };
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
        let qh = self.qh.clone();
        self.changed(&qh);
    }

    /// The find bar at the top right while finding.
    fn find_bar(&self) -> Option<render::Label> {
        let text = self.find.as_ref().filter(|_| self.picker.is_none())?.label();
        let (cw, ch) = (self.fonts.cell_width, self.fonts.cell_height);
        let (bw, _) = self.buffer_size();
        let w = ((unicode_width::UnicodeWidthStr::width(text.as_str()) as f32 + 2.0) * cw).max(24.0 * cw).min(bw as f32);
        let pad = self.config.padding * self.scale as f32;
        let p = &self.palette;
        Some(render::Label {
            text,
            rect: (bw as f32 - w - pad, pad + self.bar_height(), w, ch * 1.6),
            bg: p.rgb(subline_terminal_proto::Color::Indexed(8)),
            fg: p.foreground,
            bold: false,
            alpha: 1.0,
        })
    }

    /// Keys while the find bar is up.
    fn find_key(&mut self, event: &KeyEvent) {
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
        let qh = self.qh.clone();
        self.changed(&qh);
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

    /// Scrolls so that line `up` (up from the bottom) is in sight: at the top when asked, else
    /// in the middle unless it is already shown.
    fn show_line(&mut self, up: usize, at_top: bool) {
        let Some(screen) = &self.screen else { return };
        let rows = (screen.rows - screen.above) as usize;
        let offset = if at_top {
            up.saturating_sub(rows - 1)
        } else if up >= self.offset && up < self.offset + rows {
            return;
        } else {
            up.saturating_sub(rows / 2)
        };
        let offset = offset.min(screen.history);
        self.scroller.jump(offset as f64 * self.fonts.cell_height as f64 - self.scroller.px, self.max_scroll());
        self.follow_scroll();
        let qh = self.qh.clone();
        self.changed(&qh);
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
    fn bar_press(&mut self, at: (f64, f64), serial: u32) -> bool {
        let Some((title, close)) = self.bar() else { return false };
        if self.inside(at, close.rect) {
            self.send(Request::Detach);
            self.exit = true;
        } else if self.inside(at, title.rect) {
            if let Some(seat) = &self.seat {
                self.window.move_(seat, serial);
            }
        } else {
            return false;
        }
        true
    }

    /// Back to the live screen.
    fn to_bottom(&mut self) {
        self.scroller.reset();
        self.follow_scroll();
        let qh = self.qh.clone();
        self.changed(&qh);
    }

    fn draw(&mut self, qh: &QueueHandle<Self>) {
        if self.hscroll.px != self.along_seen {
            self.along_seen = self.hscroll.px;
            self.along_until = Some(std::time::Instant::now() + BAR_LINGER);
        }
        let labels = self.labels();
        let grid = self.grid();
        let size = self.buffer_size();
        let layout = self.layout();
        // The cursor told to the input method (and the compositor, which may lift the window to
        // keep it above an on-screen keyboard) only while it is in sight: looking back in the
        // history it is far below the window.
        if let Some(c) = self.screen.as_ref().map(|s| s.cursor).filter(|c| c.visible && self.offset == 0) {
            let s = self.scale as f32;
            let x = (layout.origin.0 + c.col as f32 * layout.cell.0) / s;
            let above = self.screen.as_ref().map_or(0.0, |s| s.above as f32);
            let y = (layout.origin.1 + (c.row as f32 - above) * layout.cell.1 + layout.shift) / s;
            self.ime.set_cursor((x as i32, y as i32, (layout.cell.0 / s) as i32, (layout.cell.1 / s) as i32));
        }
        let Some((gpu, renderer)) = &mut self.gpu else {
            return;
        };
        let surface = self.window.wl_surface();
        surface.frame(qh, FrameCallbackData(surface.clone()));
        let picked = self.picker.as_ref().map(|p| {
            let mut screen = p.screen(grid.cols, grid.rows);
            let (b, f) = (self.palette.background, self.palette.foreground);
            let [r, g, bl] = [0, 1, 2].map(|i| ((b[i] + (f[i] - b[i]) * 0.12) * 255.0).round() as u8);
            for cell in &mut screen.cells {
                for c in [&mut cell.bg, &mut cell.fg] {
                    if *c == tui::SURFACE {
                        *c = proto::Color::Rgb(r, g, bl);
                    }
                }
            }
            screen
        });
        let screen = picked.as_ref().or(self.screen.as_ref());
        let selected = self.selection.filter(|_| picked.is_none()).zip(screen).map(|(sel, screen)| sel.span(screen));
        let found = self.find.as_ref().zip(screen.filter(|_| picked.is_none())).map(|(f, s)| f.on_screen(s)).unwrap_or_default();
        let sharp = self.sharp && self.pinch.is_none() && self.zoom != 1.0;
        let (layout, view, fonts) = if sharp {
            let z = self.zoom;
            let at = |v: f32, pan: f32| v * z + pan;
            let zoomed = Layout {
                origin: (at(layout.origin.0, self.pan.0), at(layout.origin.1, self.pan.1)),
                pad: layout.pad,
                top: layout.top,
                cell: (layout.cell.0 * z, layout.cell.1 * z),
                scale: layout.scale * z,
                shift: layout.shift * z,
            };
            self.fonts.draw = self.fonts.size * z;
            (zoomed, (1.0, 0.0, 0.0), &mut self.fonts)
        } else {
            self.fonts.draw = self.fonts.size;
            (layout, (self.zoom, self.pan.0, self.pan.1), &mut self.fonts)
        };
        let cursor_on = self.blink_on || picked.is_some();
        renderer.draw(&gpu.gl, fonts, &self.palette, screen, size, layout, self.focused, cursor_on, &self.ime.preedit, selected, &found, view, &labels);
        gpu.swap();
        self.frames += 1;
        self.frame_pending = true;
        self.dirty = false;
    }

    fn changed(&mut self, qh: &QueueHandle<Self>) {
        self.dirty = true;
        if !self.frame_pending {
            self.draw(qh);
        }
    }

    fn set_title(&mut self) {
        let title = match () {
            _ if self.picker.is_some() => lang::t().picker_title.to_owned(),
            _ if self.title.is_empty() => self.name.clone(),
            _ => format!("{} — {}", self.name, self.title),
        };
        self.window.set_title(title.clone());
        self.window_title = title;
        if self.bar_height() > 0.0 {
            let qh = self.qh.clone();
            self.changed(&qh);
        }
    }

    fn notice(&mut self, notice: Notice, qh: &QueueHandle<Self>) {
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
                self.changed(qh);
            }
            Notice::Attached { name } => {
                if let Some(current) = self.picker.as_mut().and_then(|p| p.current.as_mut()) {
                    current.clone_from(&name);
                }
                self.name = name;
                self.set_title();
            }
            Notice::Title(title) => {
                self.title = title;
                self.set_title();
            }
            // The session shown ended (from the list over it): the list stays, for another.
            Notice::Exited { .. } if self.picker.is_some() => {
                let name = std::mem::take(&mut self.name);
                self.send(Request::Kill { name });
                self.screen = None;
                self.title.clear();
                if let Some(picker) = &mut self.picker {
                    picker.current = None;
                }
                self.send(Request::List);
                self.set_title();
            }
            Notice::Exited { .. } => {
                // The program ending here is the session's end: it is not kept in the list.
                let name = self.name.clone();
                self.send(Request::Kill { name });
                self.exit = true;
            }
            Notice::Sessions(sessions) => {
                if let Some(picker) = &mut self.picker {
                    picker.set_sessions(sessions);
                    if !picker.worth_showing() {
                        self.choose(picker::Choice::New(None));
                    }
                    self.changed(qh);
                }
            }
            // Refused while choosing (a name taken): told on the list.
            Notice::Error(err) if self.picker.is_some() => {
                if let Some(picker) = &mut self.picker {
                    picker.error(err);
                }
                self.changed(qh);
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
                    self.changed(qh);
                }
            }
            Notice::Prompts(prompts) => {
                self.prompt_lines = prompts.clone();
                self.jump_to_prompt(prompts);
                self.changed(qh);
            }
            Notice::CommandOutput(text) => self.set_clipboard(text),
            Notice::Cwd(cwd) => {
                let mut new = std::process::Command::new(&self.exe.0);
                new.arg("new");
                if let Some(cwd) = cwd.filter(|d| d.is_dir()) {
                    new.current_dir(cwd);
                }
                if let Ok(mut child) = new.spawn() {
                    std::thread::spawn(move || child.wait());
                }
            }
            Notice::Notify { title, body } => self.notify(title, body),
            Notice::Bell => self.notify(String::new(), lang::t().bell.into()),
            Notice::Redrawn(done) => {
                if let Some(picker) = &mut self.picker {
                    picker.redrawn(done);
                    self.changed(qh);
                }
            }
            Notice::Hello { .. } | Notice::Rows(_) => {}
        }
    }

    /// The output's scale changed: the buffer, the glyphs and the grid follow.
    pub fn set_scale(&mut self, scale: f64, qh: &QueueHandle<Self>) {
        if scale == self.scale || scale <= 0.0 {
            return;
        }
        self.scale = scale;
        self.resized();
        self.set_font_size(self.font_size, qh);
    }

    /// The buffer at the window's size and scale, and the viewport showing it at the size.
    fn resized(&mut self) {
        let (w, h) = self.buffer_size();
        if let Some((gpu, _)) = &self.gpu {
            gpu.resize(w, h);
        }
        if let Some(f) = &self.fractional {
            f.viewport.set_destination(self.size.0 as i32, self.size.1 as i32);
        }
    }

    fn set_font_size(&mut self, size: f32, qh: &QueueHandle<Self>) {
        self.font_size = size.clamp(6.0, 72.0);
        self.fonts.set_size(self.font_size * self.scale as f32);
        self.fit();
        self.changed(qh);
    }

    fn choose(&mut self, choice: picker::Choice) {
        let size = self.grid();
        let cwd = std::env::current_dir().ok();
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
                if let Ok(mut child) = std::process::Command::new(&self.exe.0).args(["attach", &name]).spawn() {
                    std::thread::spawn(move || child.wait());
                }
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
            picker::Choice::Close if current.is_some() => self.picker = None,
            picker::Choice::Close => self.exit = true,
        }
        self.set_title();
    }

    /// The settings file in the desktop's editor, made first if missing.
    fn open_config_file(&self) {
        let path = config::path();
        if !path.exists() {
            let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
            let _ = std::fs::write(&path, "# subline-terminal's settings: `subline-terminal config schema` lists them.\n");
        }
        let _ = std::process::Command::new("xdg-open").arg(&path).spawn().map(|mut c| std::thread::spawn(move || c.wait()));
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

    /// The daemon went, as an upgrade does: connect again (to the new one) and show what was shown.
    /// When this program was installed anew too, the new one takes the window's place.
    fn reconnect(&mut self) {
        if proto::stamp(&self.exe.0) != self.exe.1 {
            use std::os::unix::process::CommandExt;
            let mut again = std::process::Command::new(&self.exe.0);
            match self.name.is_empty() || self.picker.is_some() {
                true => again.arg("pick"),
                false => again.args(["attach", &self.name]),
            };
            let err = again.exec();
            eprintln!("subline-terminal: could not become {}: {err}", self.exe.0.display());
        }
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
        listen(reader, self.notices.clone());
        let size = self.grid();
        self.sent = Some(size);
        self.offset = 0;
        self.asked_above = false;
        self.scroller.reset();
        if self.picker.is_some() {
            self.send(Request::List);
        } else if !self.name.is_empty() {
            let name = self.name.clone();
            self.send(Request::Attach { name, size });
            self.attached_prefs();
        }
    }

    /// Back to choosing, leaving the session running.
    /// The sessions over the one shown, which stays attached until another is chosen.
    fn sessions(&mut self) {
        self.picker = Some(if self.name.is_empty() { picker::Picker::default() } else { picker::Picker::over(&self.name) });
        self.set_title();
        self.send(Request::List);
        let qh = self.qh.clone();
        self.changed(&qh);
    }

    /// A desktop notification for what the program asked, while the window is not looked at.
    fn notify(&mut self, title: String, body: String) {
        if self.focused {
            return;
        }
        let title = if title.is_empty() { self.name.clone() } else { title };
        let spawned = std::process::Command::new("notify-send").args(["--app-name=subline-terminal", "--", &title, &body]).spawn();
        if let Ok(mut child) = spawned {
            std::thread::spawn(move || child.wait());
        }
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
        let qh = self.qh.clone();
        self.changed(&qh);
    }

    /// The view is moved along sideways: long lines are shown whole and are wider than it.
    fn max_hscroll(&self) -> f64 {
        let Some(screen) = self.screen.as_ref().filter(|s| self.unwrap && !s.modes.alt_screen && self.picker.is_none()) else { return 0.0 };
        let (bw, _) = self.buffer_size();
        let pad = (self.config.padding * self.scale as f32) as f64;
        (screen.cols as f64 * self.fonts.cell_width as f64 - (bw as f64 - 2.0 * pad)).max(0.0)
    }

    /// Moves along to show `col`, when it is out of sight.
    fn show_col(&mut self, col: usize) {
        let (bw, _) = self.buffer_size();
        let pad = (self.config.padding * self.scale as f32) as f64;
        let (cw, view) = (self.fonts.cell_width as f64, bw as f64 - 2.0 * pad);
        let (x, now) = (col as f64 * cw, self.hscroll.px);
        let to = if x < now {
            (x - 4.0 * cw).max(0.0)
        } else if x + cw > now + view {
            x + 4.0 * cw - view
        } else {
            return;
        };
        self.hscroll.jump(to - now, self.max_hscroll());
        let qh = self.qh.clone();
        self.changed(&qh);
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

    fn key(&mut self, event: &KeyEvent) {
        let m = self.modifiers;
        if self.menu.take().is_some() {
            let qh = self.qh.clone();
            self.changed(&qh);
        }
        if let Some(picker) = &mut self.picker {
            // The keys that open a page go to it while the overlay is up.
            let page = match self.config.keys.action(event.keysym, &m) {
                Some(bindings::Action::OpenConfig) => Some(picker::Tab::Settings),
                Some(bindings::Action::Sessions | bindings::Action::PickSession) => Some(picker::Tab::Sessions),
                _ => None,
            };
            if let Some(tab) = page {
                if picker.tab != tab {
                    picker.show(tab);
                }
            } else if let Some(choice) = picker.key(event, &m) {
                self.choose(choice);
            }
            self.preview_kept();
            let qh = self.qh.clone();
            self.changed(&qh);
            return;
        }
        let action = self.config.keys.action(event.keysym, &m);
        if self.find.is_some() && action != Some(bindings::Action::Find) {
            return self.find_key(event);
        }
        if let Some(action) = action
            && self.perform(action)
        {
            return;
        }
        self.key_to_session(event);
    }

    /// Does what a key of the terminal's own asks; false leaves the key to the program.
    fn perform(&mut self, action: bindings::Action) -> bool {
        use bindings::Action;
        let qh = self.qh.clone();
        let alt_screen = self.screen.as_ref().is_some_and(|s| s.modes.alt_screen);
        match action {
            Action::Copy => self.copy_selection(),
            Action::Paste => self.paste_clipboard(),
            Action::FontBigger => self.set_font_size(self.font_size + FONT_STEP, &qh),
            Action::FontSmaller => self.set_font_size(self.font_size - FONT_STEP, &qh),
            Action::FontReset => self.set_font_size(self.config.size, &qh),
            // In the session's folder, once the daemon tells it.
            Action::NewWindow => self.send(Request::Cwd),
            Action::Find => {
                self.find = match self.find.take() {
                    Some(_) => None,
                    None => Some(find::Find::default()),
                };
                self.changed(&qh);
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
            Action::PickSession | Action::Sessions => self.sessions(),
            Action::CloseWindow => {
                self.send(Request::Detach);
                self.exit = true;
            }
            Action::RenameSession => {
                let name = self.name.clone();
                self.sessions();
                if let Some(picker) = &mut self.picker {
                    picker.rename(&name);
                }
                self.changed(&qh);
            }
            Action::ScrollPageUp | Action::ScrollPageDown | Action::ScrollTop | Action::ScrollBottom if alt_screen => return false,
            Action::ScrollPageUp | Action::ScrollPageDown => {
                let page = self.screen.as_ref().map_or(1.0, |s| (s.rows - s.above).max(2) as f64 - 1.0);
                self.scroll(if action == Action::ScrollPageUp { -page } else { page }, self.pointer_at);
            }
            Action::ScrollTop => {
                self.scroller.jump(self.max_scroll(), self.max_scroll());
                self.follow_scroll();
                self.changed(&qh);
            }
            Action::ScrollBottom => self.to_bottom(),
            Action::SelectAll => {
                if let Some(s) = &self.screen {
                    let mut all = selection::Selection::new((s.above as usize, 0), selection::Unit::Line);
                    all.head = (s.rows as usize - 1, s.cols as usize - 1);
                    self.selection = Some(all);
                    self.selected();
                    self.changed(&qh);
                }
            }
            Action::OpenConfig => {
                self.sessions();
                if let Some(picker) = &mut self.picker {
                    picker.show(picker::Tab::Settings);
                }
                self.changed(&qh);
            }
        }
        true
    }

    /// The settings file changed: what it says now, at once.
    fn reload(&mut self) {
        let stamp = proto::stamp(&config::path());
        if stamp == self.config_stamp {
            return;
        }
        self.config_stamp = stamp;
        let (config, warnings) = config::Config::load();
        for w in &warnings {
            eprintln!("subline-terminal: {}: {w}", config::path().display());
        }
        if config.font != self.config.font {
            self.fonts = Fonts::new(config.font.as_deref(), self.font_size * self.scale as f32, config.line_height);
            if let Some((gpu, renderer)) = &mut self.gpu {
                renderer.forget_glyphs(&gpu.gl);
            }
        }
        let size = if config.size != self.config.size { config.size } else { self.font_size };
        self.fonts.line = config.line_height;
        let wrap = (config.wrap != self.config.wrap).then_some(!config.wrap);
        self.palette = config.palette.clone();
        lang::set(lang::resolve(&config.language));
        self.config = config;
        self.send_colors();
        if let Some(unwrap) = wrap {
            self.set_unwrap(unwrap);
        }
        let qh = self.qh.clone();
        self.set_font_size(size, &qh);
        self.set_title();
    }

    fn key_to_session(&mut self, event: &KeyEvent) {
        self.key_as(event, keys::Kind::Press);
    }

    fn key_as(&mut self, event: &KeyEvent, kind: keys::Kind) {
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
    fn key_repeat(&mut self, event: &KeyEvent) {
        if self.picker.is_some() || self.config.keys.action(event.keysym, &self.modifiers).is_some() {
            return self.key(event);
        }
        self.key_as(event, keys::Kind::Repeat);
    }

    /// Focus came or went: the program hears it when it asked to.
    fn focus(&mut self, on: bool) {
        self.focused = on;
        self.blink_on = true;
        if self.picker.is_none() && self.screen.as_ref().is_some_and(|s| s.modes.focus_events) {
            self.send(Request::Input(if on { b"\x1b[I".to_vec() } else { b"\x1b[O".to_vec() }));
        }
        let qh = self.qh.clone();
        self.changed(&qh);
    }

    /// What was typed goes to the session, and the window back to the live screen.
    fn typed(&mut self, bytes: Vec<u8>) {
        self.selection = None;
        self.blink_on = true;
        self.follow_cursor = self.unwrap;
        if let Some(picker) = &mut self.picker {
            if let Some(choice) = picker.typed(&String::from_utf8_lossy(&bytes)) {
                self.choose(choice);
            }
            self.preview_kept();
            let qh = self.qh.clone();
            return self.changed(&qh);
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
        let z = self.zoom;
        self.pan = ((self.pan.0).clamp(w as f32 * (1.0 - z), 0.0), (self.pan.1).clamp(h as f32 * (1.0 - z), 0.0));
    }

    /// How far the zoomed page can move, across and down, buffer pixels.
    fn pan_range(&self) -> [f64; 2] {
        let (w, h) = self.buffer_size();
        let z = self.zoom as f64 - 1.0;
        [w as f64 * z, h as f64 * z]
    }

    fn pinch_moved(&mut self) {
        let Some(p) = &self.pinch else { return };
        let s = self.scale as f64;
        let middle = ((p.at[0].0 + p.at[1].0) / 2.0 * s, (p.at[0].1 + p.at[1].1) / 2.0 * s);
        let distance = ((p.at[0].0 - p.at[1].0).hypot(p.at[0].1 - p.at[1].1)).max(1.0);
        let z = (p.zoom as f64 * distance / p.distance).clamp(1.0, MAX_ZOOM as f64);
        // The point of the page under the fingers' middle when they began stays under it.
        let page = ((p.middle.0 * s - p.pan.0 as f64) / p.zoom as f64, (p.middle.1 * s - p.pan.1 as f64) / p.zoom as f64);
        self.zoom = z as f32;
        self.pan = ((middle.0 - page.0 * z) as f32, (middle.1 - page.1 * z) as f32);
        self.clamp_pan();
        let qh = self.qh.clone();
        self.changed(&qh);
    }

    /// After a pinch: back to none when nearly none, else the font at the zoom for sharp glyphs.
    fn zoom_settled(&mut self) {
        if self.zoom < 1.05 {
            self.zoom = 1.0;
            self.pan = (0.0, 0.0);
        }
        self.panner.iter_mut().for_each(scroll::Scroller::reset);
        self.sharp = self.zoom != 1.0;
        let qh = self.qh.clone();
        self.changed(&qh);
    }

    /// The cell under a surface point, kept on the screen.
    fn cell_at(&self, (x, y): (f64, f64)) -> Option<selection::Point> {
        let screen = self.screen.as_ref()?;
        let l = self.layout();
        let x = (x * self.scale as f64 - self.pan.0 as f64) / self.zoom as f64 / self.scale as f64;
        let y = (y * self.scale as f64 - self.pan.1 as f64) / self.zoom as f64 / self.scale as f64;
        let col = ((x * self.scale as f64 - l.origin.0 as f64) / l.cell.0 as f64).floor().clamp(0.0, screen.cols as f64 - 1.0);
        let row = ((y * self.scale as f64 - l.origin.1 as f64 - l.shift as f64) / l.cell.1 as f64).floor() + screen.above as f64;
        Some((row.clamp(screen.above as f64, screen.rows as f64 - 1.0) as usize, col as usize))
    }

    fn select_from(&mut self, at: (f64, f64), unit: selection::Unit) {
        self.selection = self.cell_at(at).map(|cell| selection::Selection::new(cell, unit));
        let qh = self.qh.clone();
        self.changed(&qh);
    }

    fn select_to(&mut self, at: (f64, f64)) {
        let Some(cell) = self.cell_at(at) else { return };
        if let Some(sel) = &mut self.selection
            && sel.head != cell
        {
            sel.head = cell;
            let qh = self.qh.clone();
            self.changed(&qh);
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

    fn open(&self, link: &str) {
        if let Ok(mut child) = std::process::Command::new("xdg-open").arg(link).spawn() {
            std::thread::spawn(move || child.wait());
        }
    }

    /// The selection's text onto the clipboard.
    fn copy_selection(&mut self) {
        let (Some(sel), Some(screen)) = (&self.selection, &self.screen) else { return };
        let text = sel.text(screen);
        self.set_clipboard(text);
    }

    fn set_clipboard(&mut self, text: String) {
        let (Some(manager), Some(device)) = (&self.data_devices, &self.data_device) else { return };
        if text.is_empty() {
            return;
        }
        let source = manager.create_copy_paste_source(&self.qh, clipboard::TEXT.iter().copied());
        source.set_selection(device, self.serial);
        self.copied = Some((source, text));
    }

    /// A click or a tap at a surface point: on the picker, a choice.
    fn tap(&mut self, (x, y): (f64, f64)) {
        if self.on_badge((x, y)) {
            return self.to_bottom();
        }
        let l = self.layout();
        let row = ((y * self.scale as f64 - l.origin.1 as f64) / l.cell.1 as f64).floor();
        let col = ((x * self.scale as f64 - l.origin.0 as f64) / l.cell.0 as f64).floor().max(0.0) as usize;
        let (grid, shift) = (self.grid(), self.modifiers.shift);
        let Some(picker) = &mut self.picker else { return };
        if row < 0.0 {
            return;
        }
        if let Some(choice) = picker.tap(row as usize, col, grid.cols, grid.rows, shift) {
            self.choose(choice);
        }
        self.preview_kept();
        let qh = self.qh.clone();
        self.changed(&qh);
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
        let qh = self.qh.clone();
        self.changed(&qh);
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, qh: &QueueHandle<Self>, surface: &wl_surface::WlSurface, factor: i32) {
        if self.fractional.is_some() || factor < 1 {
            return;
        }
        surface.set_buffer_scale(factor);
        self.set_scale(factor as f64, qh);
    }

    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}

    fn frame(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {
        self.frame_pending = false;
        let now = std::time::Instant::now();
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
        if self.dirty {
            self.draw(qh);
        }
    }

    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}

    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl WindowHandler for App {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window) {
        self.send(Request::Detach);
        self.exit = true;
    }

    fn configure(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &Window, configure: WindowConfigure, _: u32) {
        let w = configure.new_size.0.map_or(self.size.0, |v| v.get());
        let h = configure.new_size.1.map_or(self.size.1, |v| v.get());
        self.size = (w, h);
        let (bw, bh) = self.buffer_size();
        if let Some(f) = &self.fractional {
            f.viewport.set_destination(w as i32, h as i32);
        }
        match &self.gpu {
            Some((gpu, _)) => gpu.resize(bw, bh),
            None => {
                let display = self.conn.backend().display_ptr() as *mut std::ffi::c_void;
                let made = Gpu::new(display, self.window.wl_surface(), bw, bh).and_then(|gpu| Renderer::new(&gpu.gl).map(|r| (gpu, r)));
                match made {
                    Ok(made) => self.gpu = Some(made),
                    Err(err) => {
                        eprintln!("subline-terminal: {err}");
                        self.exit = true;
                        return;
                    }
                }
            }
        }
        self.fit();
        self.dirty = true;
        self.draw(qh);
    }
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}

    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, capability: Capability) {
        self.seat.get_or_insert_with(|| seat.clone());
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            let repeat = Box::new(|app: &mut App, _: &wl_keyboard::WlKeyboard, event: KeyEvent| app.key_repeat(&event));
            self.keyboard = self.seats.get_keyboard_with_repeat(qh, &seat, None, self.loop_handle.clone(), repeat).ok();
            if let Some(manager) = &self.data_devices {
                self.data_device = Some(manager.get_data_device(qh, &seat));
            }
            if let Some(manager) = &self.primary {
                self.primary_device = Some(manager.get_selection_device(qh, &seat));
            }
            if let Some(manager) = &self.text_inputs {
                self.ime.input = Some(manager.get_text_input(&seat, qh, ime::TextInputData));
            }
        }
        if capability == Capability::Touch && self.touch.is_none() {
            self.touch = self.seats.get_touch(qh, &seat).ok();
        }
        if capability == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seats.get_pointer(qh, &seat).ok();
        }
    }

    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, capability: Capability) {
        if capability == Capability::Keyboard
            && let Some(k) = self.keyboard.take()
        {
            k.release();
        }
        if capability == Capability::Pointer
            && let Some(p) = self.pointer.take()
        {
            p.release();
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl KeyboardHandler for App {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32, _: &[u32], _: &[Keysym]) {
        self.focus(true);
    }

    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32) {
        self.focus(false);
    }

    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, serial: u32, event: KeyEvent) {
        self.serial = serial;
        self.key(&event);
    }

    fn repeat_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, event: KeyEvent) {
        self.key(&event);
    }

    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, event: KeyEvent) {
        if self.picker.is_none() {
            self.key_as(&event, keys::Kind::Release);
        }
    }

    fn update_modifiers(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, modifiers: Modifiers, _: RawModifiers, _: u32) {
        self.modifiers = modifiers;
    }
}

impl PointerHandler for App {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for event in events {
            self.pointer_at = event.position;
            if matches!(event.kind, PointerEventKind::Axis { .. }) && self.menu.take().is_some() {
                let qh = self.qh.clone();
                self.changed(&qh);
            }
            let button = |b: u32| match b {
                BTN_LEFT => Some(mouse::Button::Left),
                BTN_MIDDLE => Some(mouse::Button::Middle),
                BTN_RIGHT => Some(mouse::Button::Right),
                _ => None,
            };
            match event.kind {
                PointerEventKind::Press { button: b, serial, .. } => {
                    self.serial = serial;
                    let Some(b) = button(b) else { continue };
                    if self.menu.is_some() {
                        let item = self.menu_item_at(event.position);
                        self.menu_do(item);
                        continue;
                    }
                    if b == mouse::Button::Left && self.bar_press(event.position, serial) {
                        continue;
                    }
                    if b == mouse::Button::Left && !self.on_badge(event.position) && (self.bar_grab(event.position) || self.along_grab(event.position)) {
                        continue;
                    }
                    if self.picker.is_some() || self.on_badge(event.position) {
                        if b == mouse::Button::Left {
                            self.tap(event.position);
                        }
                        continue;
                    }
                    if self.report(b, mouse::Event::Press, event.position) {
                        self.mouse_held = Some(b);
                        continue;
                    }
                    match b {
                        mouse::Button::Left if self.modifiers.ctrl => {
                            if let Some(link) = self.link_at(event.position) {
                                self.open(&link);
                            }
                        }
                        mouse::Button::Left => self.click(event.position),
                        mouse::Button::Middle => self.paste_primary(),
                        mouse::Button::Right => {
                            let link = self.link_at(event.position);
                            self.show_menu(event.position, link);
                        }
                        _ => {}
                    }
                }
                PointerEventKind::Motion { .. } if self.bar_drag.is_some() => self.bar_drag_to(event.position.1),
                PointerEventKind::Motion { .. } if self.along_drag.is_some() => self.along_drag_to(event.position.0),
                PointerEventKind::Motion { .. } => {
                    let held = self.mouse_held.unwrap_or(mouse::Button::None);
                    let cell = self.screen_cell(event.position);
                    if cell != self.mouse_cell && self.report(held, mouse::Event::Motion, event.position) {
                        self.mouse_cell = cell;
                    } else if self.selecting_with_pointer {
                        self.select_to(event.position);
                    }
                }
                PointerEventKind::Release { .. } if self.bar_drag.take().is_some() || self.along_drag.take().is_some() => {
                    let qh = self.qh.clone();
                    self.changed(&qh);
                }
                PointerEventKind::Release { button: b, .. } => {
                    let Some(b) = button(b) else { continue };
                    if self.mouse_held == Some(b) {
                        self.mouse_held = None;
                        self.report(b, mouse::Event::Release, event.position);
                        continue;
                    }
                    if b == mouse::Button::Left && std::mem::take(&mut self.selecting_with_pointer) {
                        if self.selection.is_some_and(|s| s.unit == selection::Unit::Char && s.anchor == s.head) {
                            self.selection = None;
                            let qh = self.qh.clone();
                            self.changed(&qh);
                        } else {
                            self.selected();
                        }
                    }
                }
                PointerEventKind::Axis { horizontal, vertical, .. } if self.max_hscroll() > 0.0 && (horizontal.absolute != 0.0 || self.modifiers.shift) => {
                    // Sideways, or Shift and the wheel, along the long lines.
                    let by = if horizontal.absolute != 0.0 { horizontal.absolute } else { vertical.absolute } * self.scale;
                    self.hscroll.jump(by, self.max_hscroll());
                    let qh = self.qh.clone();
                    self.changed(&qh);
                }
                PointerEventKind::Axis { vertical, .. } => {
                    let lines = if vertical.discrete != 0 {
                        vertical.discrete as f64 * 3.0
                    } else {
                        vertical.absolute / (self.fonts.cell_height as f64 / self.scale as f64)
                    };
                    self.scroll(lines, event.position);
                }
                _ => {}
            }
        }
    }
}

/// Logical pixels a finger may move and still tap.
const TAP_SLOP: f64 = 12.0;
/// How long a finger rests before it selects.
const HOLD: Duration = Duration::from_millis(450);

impl TouchHandler for App {
    fn down(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_touch::WlTouch,
        serial: u32,
        _: u32,
        _: wl_surface::WlSurface,
        id: i32,
        position: (f64, f64),
    ) {
        if let Some(f) = &mut self.finger {
            if self.pinch.is_none() && self.picker.is_none() {
                if let Some(hold) = f.hold.take() {
                    self.loop_handle.remove(hold);
                }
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
        self.serial = serial;
        if self.menu.is_some() {
            self.menu_press = Some(self.menu_item_at(position));
            return;
        }
        if self.bar_press(position, serial) {
            return;
        }
        if !self.on_badge(position) && (self.bar_grab(position) || self.along_grab(position)) {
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
        let hold = (self.picker.is_none())
            .then(|| {
                self.loop_handle
                    .insert_source(Timer::from_duration(HOLD), move |_, _, app: &mut App| {
                        if let Some(f) = app.finger.as_mut().filter(|f| f.id == id && !f.moved) {
                            f.selecting = true;
                            f.hold = None;
                            let at = f.start;
                            app.select_from(at, selection::Unit::Word);
                        }
                        TimeoutAction::Drop
                    })
                    .ok()
            })
            .flatten();
        self.finger =
            Some(Finger { id, start: position, last: position, moved: false, selecting: false, hold, into_history: false, sideways: None, into_along: false });
    }

    fn up(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: u32, time: u32, id: i32) {
        if self.pinch.as_ref().is_some_and(|p| p.ids.contains(&id)) {
            self.pinch = None;
            self.zoom_settled();
            return;
        }
        if let Some(press) = self.menu_press.take() {
            return self.menu_do(press);
        }
        let Some(finger) = self.finger.take_if(|f| f.id == id) else { return };
        if self.bar_drag.take().is_some() || self.along_drag.take().is_some() {
            let qh = self.qh.clone();
            return self.changed(&qh);
        }
        if let Some(hold) = finger.hold {
            self.loop_handle.remove(hold);
        }
        if finger.selecting {
            // Let go: the menu, with the link when it was held on one and not moved.
            let link = self.link_at(finger.start).filter(|_| !finger.moved);
            self.selected();
            self.show_menu(if finger.moved { finger.last } else { finger.start }, link);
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
            let qh = self.qh.clone();
            self.changed(&qh);
        } else if finger.moved && finger.sideways == Some(true) {
            self.hscroll.release(time as f64 / 1000.0, std::time::Instant::now());
            let qh = self.qh.clone();
            self.changed(&qh);
        } else if finger.moved {
            self.scroller.release(time as f64 / 1000.0, std::time::Instant::now());
            let qh = self.qh.clone();
            self.changed(&qh);
        } else {
            if self.selection.take().is_some() {
                let qh = self.qh.clone();
                self.changed(&qh);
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

    fn motion(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, time: u32, id: i32, position: (f64, f64)) {
        if let Some(p) = &mut self.pinch {
            if let Some(i) = p.ids.iter().position(|&f| f == id) {
                p.at[i] = position;
                self.pinch_moved();
            }
            return;
        }
        if self.bar_drag.is_some() && self.finger.as_ref().is_some_and(|f| f.id == id) {
            return self.bar_drag_to(position.1);
        }
        if self.along_drag.is_some() && self.finger.as_ref().is_some_and(|f| f.id == id) {
            return self.along_drag_to(position.0);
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
            if let Some(hold) = f.hold.take() {
                self.loop_handle.remove(hold);
            }
        }
        let hmax = self.max_hscroll();
        let Some(f) = self.finger.as_mut().filter(|f| f.moved) else { return };
        let (dx, dy) = (position.0 - f.last.0, position.1 - f.last.1);
        f.last = position;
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
            let qh = self.qh.clone();
            self.changed(&qh);
            return;
        }
        let sideways = *f.sideways.get_or_insert_with(|| hmax > 0.0 && (position.0 - f.start.0).abs() > (position.1 - f.start.1).abs());
        if sideways {
            // Along the long lines, as the finger first went: following it, sliding on.
            self.hscroll.drag(-dx * self.scale as f64, hmax, time as f64 / 1000.0);
            let qh = self.qh.clone();
            self.changed(&qh);
            return;
        }
        if self.screen.as_ref().is_some_and(|s| s.modes.alt_screen || s.modes.mouse) {
            self.scroll(-dy / (self.fonts.cell_height as f64 / self.scale as f64), position);
            return;
        }
        // Pulling the page down shows what was above, as on paper.
        self.scroller.drag(dy * self.scale as f64, self.max_scroll(), time as f64 / 1000.0);
        self.follow_scroll();
        let qh = self.qh.clone();
        self.changed(&qh);
    }

    fn shape(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: i32, _: f64, _: f64) {}

    fn orientation(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: i32, _: f64) {}

    fn cancel(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch) {
        self.finger = None;
        if self.pinch.take().is_some() {
            self.zoom_settled();
        }
    }
}

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

delegate_registry!(App);
smithay_client_toolkit::delegate_dispatch2!(App);

/// The daemon's notices, read on a thread of their own; `None` when it went (an upgrade).
fn listen(mut reader: UnixStream, notices: channel::Sender<Option<Notice>>) {
    std::thread::spawn(move || {
        while let Ok(Some(notice)) = proto::read::<Notice>(&mut reader) {
            if notices.send(Some(notice)).is_err() {
                return;
            }
        }
        let _ = notices.send(None);
    });
}

fn run(start: Start) -> Result<(), Box<dyn std::error::Error>> {
    let (config, warnings) = config::Config::load();
    for w in &warnings {
        eprintln!("subline-terminal: {}: {w}", config::path().display());
    }
    let start = match start {
        Start::Chosen if config.start == "pick" => Start::Pick,
        Start::Chosen => Start::New(None),
        start => start,
    };
    lang::set(lang::resolve(&config.language));
    let font_size = config.size;
    let wrap = config.wrap;
    let daemon = proto::connect_or_start()?;
    let reader = daemon.try_clone()?;
    let conn = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init(&conn)?;
    let qh = queue.handle();
    let mut event_loop: EventLoop<App> = EventLoop::try_new()?;
    let loop_handle = event_loop.handle();
    WaylandSource::new(conn.clone(), queue).insert(loop_handle.clone()).map_err(|e| e.error)?;

    let (notices, received) = channel::channel::<Option<Notice>>();
    listen(reader, notices.clone());
    loop_handle
        .insert_source(received, |event, _, app: &mut App| {
            let qh = app.qh.clone();
            match event {
                channel::Event::Msg(Some(notice)) => app.notice(notice, &qh),
                channel::Event::Msg(None) => app.reconnect(),
                channel::Event::Closed => {}
            }
        })
        .map_err(|e| io::Error::other(e.to_string()))?;

    let compositor = CompositorState::bind(&globals, &qh)?;
    let data_devices = DataDeviceManagerState::bind(&globals, &qh).ok();
    let primary = PrimarySelectionManagerState::bind(&globals, &qh).ok();
    let text_inputs = globals.bind::<ZwpTextInputManagerV3, App, ime::TextInputData>(&qh, 1..=1, ime::TextInputData).ok();
    let xdg = XdgShell::bind(&globals, &qh)?;
    let surface = compositor.create_surface(&qh);
    let fractional = globals
        .bind::<wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1, App, scale::ScaleData>(
            &qh,
            1..=1,
            scale::ScaleData,
        )
        .ok()
        .zip(globals.bind::<wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter, App, scale::ScaleData>(&qh, 1..=1, scale::ScaleData).ok())
        .map(|(manager, viewporter)| scale::Fractional {
            _scale: manager.get_fractional_scale(&surface, &qh, scale::ScaleData),
            viewport: viewporter.get_viewport(&surface, &qh, scale::ScaleData),
        });
    let window = xdg.create_window(surface, WindowDecorations::RequestServer, &qh);
    window.set_app_id(APP_ID);
    window.set_title("subline-terminal");
    window.set_min_size(Some((200, 120)));
    window.commit();

    let mut app = App {
        conn: conn.clone(),
        registry: RegistryState::new(&globals),
        seats: SeatState::new(&globals, &qh),
        outputs: OutputState::new(&globals, &qh),
        _compositor: compositor,
        window,
        loop_handle,
        qh: qh.clone(),
        daemon,
        notices,
        start: Some(start),
        gpu: None,
        fonts: Fonts::new(config.font.as_deref(), font_size, config.line_height),
        font_size,
        palette: config.palette.clone(),
        config_stamp: proto::stamp(&config::path()),
        config,
        screen: None,
        name: String::new(),
        title: String::new(),
        window_title: String::new(),
        frames: 0,
        size: DEFAULT_SIZE,
        scale: 1.0,
        fractional,
        sent: None,
        dirty: true,
        frame_pending: false,
        focused: false,
        blink_on: true,
        modifiers: Modifiers::default(),
        seat: None,
        keyboard: None,
        pointer: None,
        touch: None,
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
        serial: 0,
        copied: None,
        offset: 0,
        asked_above: false,
        unseen: false,
        find: None,
        prompt_lines: Vec::new(),
        bar_drag: None,
        bar_until: None,
        pending_jump: None,
        scroller: scroll::Scroller::default(),
        panner: Default::default(),
        unwrap: !wrap,
        hscroll: scroll::Scroller::default(),
        follow_cursor: false,
        along_drag: None,
        along_until: None,
        along_seen: 0.0,
        wheel: 0.0,
        data_devices,
        data_device: None,
        primary,
        primary_device: None,
        primary_text: None,
        ime: ime::Ime::default(),
        picker: None,
        text_inputs,
        exe: std::env::current_exe().map(|p| (p.clone(), proto::stamp(&p))).unwrap_or_default(),
        exit: false,
    };
    probe::listen(&app.loop_handle);
    app.loop_handle
        .insert_source(Timer::from_duration(Duration::from_millis(500)), |_, _, app: &mut App| {
            app.reload();
            // The scrollbar's prompts kept up while it shows, and the bar let go after it lingered.
            if app.scrollbar().is_some() {
                app.send(Request::Prompts);
            }
            if app.along_until.is_some_and(|t| t <= std::time::Instant::now()) {
                app.along_until = None;
                let qh = app.qh.clone();
                app.changed(&qh);
            }
            if app.bar_until.is_some_and(|t| t <= std::time::Instant::now()) {
                app.bar_until = None;
                let qh = app.qh.clone();
                app.changed(&qh);
            }
            TimeoutAction::ToDuration(Duration::from_millis(500))
        })
        .map_err(|e| io::Error::other(e.to_string()))?;
    app.loop_handle
        .insert_source(Timer::from_duration(BLINK), |_, _, app: &mut App| {
            if app.focused && app.screen.as_ref().is_some_and(|s| s.cursor.blinking && s.cursor.visible) {
                app.blink_on = !app.blink_on;
                let qh = app.qh.clone();
                app.changed(&qh);
            }
            TimeoutAction::ToDuration(BLINK)
        })
        .map_err(|e| io::Error::other(e.to_string()))?;
    while !app.exit {
        event_loop.dispatch(Duration::from_millis(100), &mut app)?;
    }
    Ok(())
}

fn list() -> Result<(), Box<dyn std::error::Error>> {
    let Ok(mut daemon) = proto::connect() else {
        return Ok(());
    };
    proto::write(&mut daemon, &Request::List)?;
    while let Some(notice) = proto::read::<Notice>(&mut daemon)? {
        if let Notice::Sessions(sessions) = notice {
            for s in sessions {
                let state = match (s.ended, s.attached) {
                    (Some(Some(code)), _) => format!("ended ({code})"),
                    (Some(None), _) => "ended".to_owned(),
                    (None, 0) => "detached".to_owned(),
                    (None, n) => format!("attached ({n})"),
                };
                println!("{}\t{state}\t{}", s.name, s.title);
            }
            break;
        }
    }
    Ok(())
}

/// A new session with no window on it, at 80 × 24 until one shows it; its name is printed.
fn detached(name: Option<String>, command: Option<Vec<String>>) -> Result<(), Box<dyn std::error::Error>> {
    let mut daemon = proto::connect_or_start()?;
    let size = proto::Size { cols: 80, rows: 24, cell_width: 0, cell_height: 0 };
    let cwd = std::env::current_dir().ok();
    let request = match command {
        Some(command) => Request::Run { name, size, cwd, command },
        None => Request::New { name, size, cwd },
    };
    proto::write(&mut daemon, &request)?;
    while let Some(notice) = proto::read::<Notice>(&mut daemon)? {
        match notice {
            Notice::Error(err) => return Err(err.into()),
            Notice::Attached { name } => {
                println!("{name}");
                return Ok(());
            }
            _ => {}
        }
    }
    Err("the daemon hung up".into())
}

fn kill(name: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mut daemon = proto::connect()?;
    proto::write(&mut daemon, &Request::Kill { name: name.to_owned() })?;
    proto::write(&mut daemon, &Request::List)?;
    while let Some(notice) = proto::read::<Notice>(&mut daemon)? {
        match notice {
            Notice::Error(err) => return Err(err.into()),
            Notice::Sessions(_) => break,
            _ => {}
        }
    }
    Ok(())
}

fn send(name: &str, text: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mut daemon = proto::connect()?;
    proto::write(&mut daemon, &Request::Send { name: name.to_owned(), bytes: text.as_bytes().to_vec() })?;
    proto::write(&mut daemon, &Request::List)?;
    while let Some(notice) = proto::read::<Notice>(&mut daemon)? {
        match notice {
            Notice::Error(err) => return Err(err.into()),
            Notice::Sessions(_) => break,
            _ => {}
        }
    }
    Ok(())
}

const USAGE: &str = "usage: subline-terminal [pick | new [-d] [NAME] | attach NAME | run [-d] [--] PROGRAM [ARGS...] | ls | kill NAME | send NAME TEXT | upgrade | config schema | config check [FILE] | shell-integration bash]";

/// The PS1 of the settings' prompt.theme for `prompt --status N --duration MS`; nothing for
/// "shell", the prompt bash has.
fn prompt_for(args: &[&str]) -> String {
    let arg = |name: &str| args.iter().position(|a| *a == name).and_then(|i| args.get(i + 1)).copied();
    let (config, _) = config::Config::load();
    let Some(theme) = prompt::theme(&config.prompt_theme) else { return String::new() };
    let status = arg("--status").and_then(|s| s.parse().ok()).unwrap_or(0);
    let duration = arg("--duration").and_then(|s| s.parse().ok());
    prompt::render(&theme, &prompt::Context::here(status, duration))
}

/// The settings file's warnings; none is success.
fn check(file: Option<std::path::PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    let path = file.unwrap_or_else(config::path);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (_, warnings) = config::Config::parse(&text);
    for w in &warnings {
        println!("{}: {w}", path.display());
    }
    if warnings.is_empty() { Ok(()) } else { Err(format!("{} warnings", warnings.len()).into()) }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] => run(Start::Chosen),
        ["pick"] => run(Start::Pick),
        ["new", "-d" | "--detached"] => detached(None, None),
        ["new", "-d" | "--detached", name] => detached(Some(name.to_string()), None),
        ["run", "-d" | "--detached", "--", command @ ..] if !command.is_empty() => detached(None, Some(command.iter().map(|c| c.to_string()).collect())),
        ["run", "-d" | "--detached", command @ ..] if command.first().is_some_and(|c| *c != "--") => {
            detached(None, Some(command.iter().map(|c| c.to_string()).collect()))
        }
        ["new"] => run(Start::New(None)),
        ["new", name] => run(Start::New(Some(name.to_string()))),
        ["attach", name] => run(Start::Attach(name.to_string())),
        ["run", "--", command @ ..] if !command.is_empty() => run(Start::Run(command.iter().map(|c| c.to_string()).collect())),
        ["run", command @ ..] if command.first().is_some_and(|c| *c != "--") => run(Start::Run(command.iter().map(|c| c.to_string()).collect())),
        ["ls"] => list(),
        ["kill", name] => kill(name),
        ["send", name, text] => send(name, text),
        ["upgrade"] => proto::connect_or_start().map(drop).map_err(Into::into),
        ["prompt", "--demo", names @ ..] => {
            print!("{}", prompt::demo(names));
            Ok(())
        }
        ["prompt", rest @ ..] => {
            print!("{}", prompt_for(rest));
            Ok(())
        }
        ["shell-integration", "bash"] => {
            print!("{}", proto::BASH);
            Ok(())
        }
        ["config", "schema"] => {
            print!("{}", config::schema());
            Ok(())
        }
        ["config", "check", rest @ ..] if rest.len() <= 1 => check(rest.first().map(std::path::PathBuf::from)),
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    };
    if let Err(err) = result {
        eprintln!("subline-terminal: {err}");
        std::process::exit(1);
    }
}
