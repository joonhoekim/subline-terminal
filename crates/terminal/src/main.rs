//! subline-terminal: a window on one session that subline-terminald keeps. Closing the window
//! leaves the session running; `subline-terminal attach NAME` shows it again.

mod clipboard;
mod font;
mod ime;
mod keys;
mod palette;
mod render;

use std::{io, os::unix::net::UnixStream, time::Duration};

use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, FrameCallbackData},
    data_device_manager::{DataDeviceManagerState, data_device::DataDevice},
    delegate_registry,
    output::{OutputHandler, OutputState},
    reexports::{
        calloop::{EventLoop, LoopHandle, channel},
        calloop_wayland_source::WaylandSource,
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers},
        pointer::{PointerEvent, PointerEventKind, PointerHandler},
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
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_surface},
};
use wayland_protocols::wp::text_input::zv3::client::zwp_text_input_manager_v3::ZwpTextInputManagerV3;

use crate::{
    font::Fonts,
    palette::Palette,
    render::{Gpu, Layout, Renderer},
};

const APP_ID: &str = "io.github.joonhoekim.SublineTerminal";
/// Logical pixels.
const FONT_SIZE: f32 = 14.0;
const PAD: f32 = 8.0;
const DEFAULT_SIZE: (u32, u32) = (900, 560);

enum Start {
    New(Option<String>),
    Attach(String),
}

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
    start: Option<Start>,
    gpu: Option<(Gpu, Renderer)>,
    fonts: Fonts,
    palette: Palette,
    screen: Option<Screen>,
    name: String,
    title: String,
    /// Logical size, and the output scale.
    size: (u32, u32),
    scale: i32,
    sent: Option<Size>,
    dirty: bool,
    frame_pending: bool,
    focused: bool,
    modifiers: Modifiers,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    /// Lines up from the bottom this window looks, and the wheel's leftover.
    offset: usize,
    wheel: f64,
    data_devices: Option<DataDeviceManagerState>,
    data_device: Option<DataDevice>,
    ime: ime::Ime,
    text_inputs: Option<ZwpTextInputManagerV3>,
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
        Layout { pad: PAD * self.scale as f32, cell: (self.fonts.cell_width, self.fonts.cell_height), scale: self.scale as f32 }
    }

    fn buffer_size(&self) -> (i32, i32) {
        (self.size.0 as i32 * self.scale, self.size.1 as i32 * self.scale)
    }

    /// The grid that fits the window.
    fn grid(&self) -> Size {
        let (w, h) = self.buffer_size();
        let l = self.layout();
        let cols = ((w as f32 - 2.0 * l.pad) / l.cell.0).floor().max(2.0) as u16;
        let rows = ((h as f32 - 2.0 * l.pad) / l.cell.1).floor().max(1.0) as u16;
        Size { cols, rows, cell_width: l.cell.0 as u16, cell_height: l.cell.1 as u16 }
    }

    fn fit(&mut self) {
        let size = self.grid();
        if let Some(start) = self.start.take() {
            let cwd = std::env::current_dir().ok();
            let request = match start {
                Start::New(name) => Request::New { name, size, cwd },
                Start::Attach(name) => Request::Attach { name, size },
            };
            self.send(request);
            self.sent = Some(size);
        } else if self.sent != Some(size) {
            self.send(Request::Resize(size));
            self.sent = Some(size);
        }
    }

    fn draw(&mut self, qh: &QueueHandle<Self>) {
        let size = self.buffer_size();
        let layout = self.layout();
        if let Some(c) = self.screen.as_ref().map(|s| s.cursor) {
            let s = self.scale as f32;
            let x = (layout.pad + c.col as f32 * layout.cell.0) / s;
            let y = (layout.pad + c.row as f32 * layout.cell.1) / s;
            self.ime.set_cursor((x as i32, y as i32, (layout.cell.0 / s) as i32, (layout.cell.1 / s) as i32));
        }
        let Some((gpu, renderer)) = &mut self.gpu else {
            return;
        };
        let surface = self.window.wl_surface();
        surface.frame(qh, FrameCallbackData(surface.clone()));
        renderer.draw(&gpu.gl, &mut self.fonts, &self.palette, self.screen.as_ref(), size, layout, self.focused, &self.ime.preedit);
        gpu.swap();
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
        let title = if self.title.is_empty() { self.name.clone() } else { format!("{} — {}", self.name, self.title) };
        self.window.set_title(title);
    }

    fn notice(&mut self, notice: Notice, qh: &QueueHandle<Self>) {
        match notice {
            Notice::Screen(screen) => {
                self.screen = Some(screen);
                self.changed(qh);
            }
            Notice::Attached { name } => {
                self.name = name;
                self.set_title();
            }
            Notice::Title(title) => {
                self.title = title;
                self.set_title();
            }
            Notice::Exited { .. } => self.exit = true,
            Notice::Error(err) => {
                eprintln!("subline-terminal: {err}");
                if self.screen.is_none() {
                    self.exit = true;
                }
            }
            Notice::Hello { .. } | Notice::Sessions(_) | Notice::Bell => {}
        }
    }

    fn key(&mut self, event: &KeyEvent) {
        let m = self.modifiers;
        if (m.ctrl && m.shift && matches!(event.keysym, Keysym::V | Keysym::v)) || (m.shift && event.keysym == Keysym::Insert) {
            self.paste_clipboard();
            return;
        }
        let modes = self.screen.as_ref().map(|s| s.modes).unwrap_or_default();
        let Some(bytes) = keys::encode(event.keysym, event.utf8.as_deref(), &self.modifiers, &modes) else {
            return;
        };
        self.typed(bytes);
    }

    /// What was typed goes to the session, and the window back to the live screen.
    fn typed(&mut self, bytes: Vec<u8>) {
        if self.offset != 0 {
            self.offset = 0;
            self.send(Request::Scroll { offset: 0 });
        }
        self.send(Request::Input(bytes));
    }

    /// Lines of wheel: through the history, or as arrow keys to a full-screen program.
    fn scroll(&mut self, lines: i32) {
        let Some(screen) = &self.screen else { return };
        if screen.modes.alt_screen {
            let key = if lines < 0 { Keysym::Up } else { Keysym::Down };
            let modes = screen.modes;
            let bytes = keys::encode(key, None, &Modifiers::default(), &modes).unwrap_or_default();
            for _ in 0..lines.unsigned_abs() {
                self.send(Request::Input(bytes.clone()));
            }
            return;
        }
        let offset = (self.offset as i64 - lines as i64).clamp(0, screen.history as i64) as usize;
        if offset != self.offset {
            self.offset = offset;
            self.send(Request::Scroll { offset });
        }
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, qh: &QueueHandle<Self>, surface: &wl_surface::WlSurface, factor: i32) {
        if factor == self.scale || factor < 1 {
            return;
        }
        self.scale = factor;
        surface.set_buffer_scale(factor);
        self.fonts.set_size(FONT_SIZE * factor as f32);
        if let Some((gpu, _)) = &self.gpu {
            let (w, h) = self.buffer_size();
            gpu.resize(w, h);
        }
        self.fit();
        self.changed(qh);
    }

    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}

    fn frame(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {
        self.frame_pending = false;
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
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            let repeat = Box::new(|app: &mut App, _: &wl_keyboard::WlKeyboard, event: KeyEvent| app.key(&event));
            self.keyboard = self.seats.get_keyboard_with_repeat(qh, &seat, None, self.loop_handle.clone(), repeat).ok();
            if let Some(manager) = &self.data_devices {
                self.data_device = Some(manager.get_data_device(qh, &seat));
            }
            if let Some(manager) = &self.text_inputs {
                self.ime.input = Some(manager.get_text_input(&seat, qh, ime::TextInputData));
            }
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
    fn enter(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32, _: &[u32], _: &[Keysym]) {
        self.focused = true;
        self.changed(qh);
    }

    fn leave(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32) {
        self.focused = false;
        self.changed(qh);
    }

    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, event: KeyEvent) {
        self.key(&event);
    }

    fn repeat_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, event: KeyEvent) {
        self.key(&event);
    }

    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}

    fn update_modifiers(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, modifiers: Modifiers, _: RawModifiers, _: u32) {
        self.modifiers = modifiers;
    }
}

impl PointerHandler for App {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for event in events {
            if let PointerEventKind::Axis { vertical, .. } = event.kind {
                let lines = if vertical.discrete != 0 {
                    vertical.discrete as f64 * 3.0
                } else {
                    vertical.absolute / (self.fonts.cell_height as f64 / self.scale as f64)
                };
                self.wheel += lines;
                let whole = self.wheel.trunc();
                self.wheel -= whole;
                if whole != 0.0 {
                    self.scroll(whole as i32);
                }
            }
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

fn run(start: Start) -> Result<(), Box<dyn std::error::Error>> {
    let daemon = proto::connect_or_start()?;
    let reader = daemon.try_clone()?;
    let conn = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init(&conn)?;
    let qh = queue.handle();
    let mut event_loop: EventLoop<App> = EventLoop::try_new()?;
    let loop_handle = event_loop.handle();
    WaylandSource::new(conn.clone(), queue).insert(loop_handle.clone()).map_err(|e| e.error)?;

    let (notices, received) = channel::channel::<Notice>();
    std::thread::spawn(move || {
        let mut reader = reader;
        while let Ok(Some(notice)) = proto::read::<Notice>(&mut reader) {
            if notices.send(notice).is_err() {
                return;
            }
        }
        let _ = notices.send(Notice::Error("the daemon went away".into()));
    });
    loop_handle
        .insert_source(received, |event, _, app: &mut App| {
            if let channel::Event::Msg(notice) = event {
                let qh = app.qh.clone();
                app.notice(notice, &qh);
            }
        })
        .map_err(|e| io::Error::other(e.to_string()))?;

    let compositor = CompositorState::bind(&globals, &qh)?;
    let data_devices = DataDeviceManagerState::bind(&globals, &qh).ok();
    let text_inputs = globals.bind::<ZwpTextInputManagerV3, App, ime::TextInputData>(&qh, 1..=1, ime::TextInputData).ok();
    let xdg = XdgShell::bind(&globals, &qh)?;
    let surface = compositor.create_surface(&qh);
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
        start: Some(start),
        gpu: None,
        fonts: Fonts::new(None, FONT_SIZE),
        palette: Palette::default(),
        screen: None,
        name: String::new(),
        title: String::new(),
        size: DEFAULT_SIZE,
        scale: 1,
        sent: None,
        dirty: true,
        frame_pending: false,
        focused: false,
        modifiers: Modifiers::default(),
        keyboard: None,
        pointer: None,
        offset: 0,
        wheel: 0.0,
        data_devices,
        data_device: None,
        ime: ime::Ime::default(),
        text_inputs,
        exit: false,
    };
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

const USAGE: &str = "usage: subline-terminal [new [NAME] | attach NAME | ls | kill NAME | send NAME TEXT]";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] | ["new"] => run(Start::New(None)),
        ["new", name] => run(Start::New(Some(name.to_string()))),
        ["attach", name] => run(Start::Attach(name.to_string())),
        ["ls"] => list(),
        ["kill", name] => kill(name),
        ["send", name, text] => send(name, text),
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
