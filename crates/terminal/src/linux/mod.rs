//! The window on Wayland: smithay-client-toolkit for the window and its input, GLES on EGL. It
//! hands the input to the view and does what the view asks.

use std::{io, os::unix::net::UnixStream, time::Duration};

use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, FrameCallbackData},
    data_device_manager::{DataDeviceManagerState, data_device::DataDevice},
    delegate_registry,
    output::{OutputHandler, OutputState},
    primary_selection::{PrimarySelectionManagerState, device::PrimarySelectionDevice, selection::PrimarySelectionSource},
    reexports::{
        calloop::{
            EventLoop, LoopHandle, channel,
            timer::{TimeoutAction, Timer},
        },
        calloop_wayland_source::WaylandSource,
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers as SeatModifiers, RawModifiers},
        pointer::{AxisScroll, BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, PointerEvent, PointerEventKind, PointerHandler},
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
use subline_terminal_proto::{self as proto, Notice};
use wayland_client::{
    Connection, QueueHandle,
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_surface, wl_touch},
};
use wayland_protocols::wp::{
    pointer_gestures::zv1::client::zwp_pointer_gestures_v1::ZwpPointerGesturesV1, text_input::zv3::client::zwp_text_input_manager_v3::ZwpTextInputManagerV3,
};

use crate::{
    Start, config,
    keys::{Key, Modifiers},
    lang, mouse,
    view::{self, Effect, Pointer, View},
};
use render::{Gpu, Renderer};

mod clipboard;
mod cursor;
mod gestures;
mod ime;
mod probe;
mod render;
mod scale;

const APP_ID: &str = "io.github.joonhoekim.SublineTerminal";
const DEFAULT_SIZE: (u32, u32) = (900, 560);

struct App {
    conn: Connection,
    registry: RegistryState,
    seats: SeatState,
    outputs: OutputState,
    _compositor: CompositorState,
    window: Window,
    loop_handle: LoopHandle<'static, App>,
    qh: QueueHandle<App>,
    notices: channel::Sender<(view::LinkId, Option<Notice>)>,
    gpu: Option<(Gpu, Renderer)>,
    /// Drawn at a fractional scale through a viewport, when the compositor offers it.
    fractional: Option<scale::Fractional>,
    frame_pending: bool,
    seat: Option<wl_seat::WlSeat>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    /// Where the pointer last was on the window: a pinch has no point of its own.
    pointer_at: (f64, f64),
    cursor: cursor::Cursor,
    gestures: Option<ZwpPointerGesturesV1>,
    pinch: gestures::Pinch,
    /// Two fingers scrolling on a touchpad: the finger on the screen they stand for, or none
    /// when they turn the wheel instead (over the picker or the sidebar).
    drag: Option<Drag>,
    touch: Option<wl_touch::WlTouch>,
    /// The latest input serial, which setting the clipboard needs.
    serial: u32,
    /// What this window put on the clipboard, while it is there.
    copied: Option<(smithay_client_toolkit::data_device_manager::data_source::CopyPasteSource, String)>,
    data_devices: Option<DataDeviceManagerState>,
    data_device: Option<DataDevice>,
    primary: Option<PrimarySelectionManagerState>,
    primary_device: Option<PrimarySelectionDevice>,
    /// What this window made the primary selection, while it is.
    primary_text: Option<(PrimarySelectionSource, String)>,
    ime: ime::Ime,
    text_inputs: Option<ZwpTextInputManagerV3>,
    view: View,
}

#[derive(Clone, Copy)]
struct Drag {
    finger: (f64, f64),
    wheel: bool,
}

impl App {
    /// Does what the view asked, until it asks nothing more.
    fn apply(&mut self) {
        loop {
            let effects = self.view.effects();
            if effects.is_empty() {
                return;
            }
            for effect in effects {
                self.effect(effect);
            }
        }
    }

    fn effect(&mut self, effect: Effect) {
        match effect {
            Effect::Redraw => {
                if !self.frame_pending {
                    self.draw();
                }
            }
            Effect::Title(title) => self.window.set_title(title),
            Effect::Clipboard(text) => self.set_clipboard(text),
            Effect::Primary(text) => self.set_primary(text),
            Effect::Paste(view::Selection::Clipboard) => self.paste_clipboard(),
            Effect::Paste(view::Selection::Primary) => self.paste_primary(),
            Effect::Open(target) => spawn(std::process::Command::new("xdg-open").arg(target)),
            Effect::Notify { title, body } => spawn(std::process::Command::new("notify-send").args(["--app-name=subline-terminal", "--", &title, &body])),
            Effect::ImeCursor(rect) => self.ime.set_cursor(rect),
            Effect::DiscardComposing => self.ime.discard(),
            Effect::MoveWindow => {
                if let Some(seat) = &self.seat {
                    self.window.move_(seat, self.serial);
                }
            }
            Effect::NewWindow { args, cwd } => {
                let mut new = std::process::Command::new(self.view.program());
                new.args(args);
                if let Some(cwd) = cwd {
                    new.current_dir(cwd);
                }
                spawn(&mut new);
            }
            Effect::Become(exe, args) => {
                use std::os::unix::process::CommandExt;
                let err = std::process::Command::new(&exe).args(args).exec();
                eprintln!("subline-terminal: could not become {}: {err}", exe.display());
                self.view.reconnect();
            }
            Effect::Listen(link, reader) => listen(link, reader, self.notices.clone()),
            Effect::ForgetGlyphs => {
                if let Some((gpu, renderer)) = &mut self.gpu {
                    renderer.forget_glyphs(&gpu.gl);
                }
            }
            Effect::Menu => {}
            Effect::Pointer(shape) => self.cursor.shape(shape),
            Effect::Resized => {
                let (w, h) = self.view.buffer_size();
                if let Some((gpu, _)) = &self.gpu {
                    gpu.resize(w, h);
                }
                if let Some(f) = &self.fractional {
                    let (lw, lh) = self.view.logical_size();
                    f.viewport.set_destination(lw as i32, lh as i32);
                }
            }
            Effect::Hold { id, hold, after } => {
                let _ = self.loop_handle.insert_source(Timer::from_duration(after), move |_, _, app: &mut App| {
                    app.view.hold_elapsed(id, hold);
                    app.apply();
                    TimeoutAction::Drop
                });
            }
        }
    }

    fn draw(&mut self) {
        let Some((gpu, renderer)) = &mut self.gpu else {
            return;
        };
        let surface = self.window.wl_surface();
        surface.frame(&self.qh, FrameCallbackData(surface.clone()));
        let size = self.view.buffer_size();
        let view = &mut self.view;
        renderer.draw(&gpu.gl, size, |atlas, texture| view.frame(atlas, texture));
        gpu.swap();
        self.frame_pending = true;
    }
}

/// A program of the desktop's, waited for on a thread of its own.
fn spawn(command: &mut std::process::Command) {
    if let Ok(mut child) = command.spawn() {
        std::thread::spawn(move || child.wait());
    }
}

fn key(event: &KeyEvent) -> Key {
    Key { keysym: event.keysym, utf8: event.utf8.clone() }
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &wl_surface::WlSurface, factor: i32) {
        if self.fractional.is_some() || factor < 1 {
            return;
        }
        surface.set_buffer_scale(factor);
        self.view.set_scale(factor as f64);
        self.apply();
    }

    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {
        self.frame_pending = false;
        if self.view.animate(std::time::Instant::now()) {
            self.draw();
        }
        self.apply();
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
        self.view.close();
    }

    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window, configure: WindowConfigure, _: u32) {
        let (lw, lh) = self.view.logical_size();
        let w = configure.new_size.0.map_or(lw, |v| v.get());
        let h = configure.new_size.1.map_or(lh, |v| v.get());
        if self.gpu.is_none() {
            let (bw, bh) = self.view.buffer_size_at((w, h));
            let display = self.conn.backend().display_ptr() as *mut std::ffi::c_void;
            let made = Gpu::new(display, self.window.wl_surface(), bw, bh).and_then(|gpu| Renderer::new(&gpu.gl).map(|r| (gpu, r)));
            match made {
                Ok(made) => self.gpu = Some(made),
                Err(err) => {
                    eprintln!("subline-terminal: {err}");
                    self.view.close();
                    return;
                }
            }
        }
        self.view.set_size((w, h));
        self.apply();
        // A configured window draws at once, even with a frame pending.
        if self.view.dirty() {
            self.draw();
            self.apply();
        }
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
            let repeat = Box::new(|app: &mut App, _: &wl_keyboard::WlKeyboard, event: KeyEvent| {
                app.view.key_repeat(&key(&event));
                app.apply();
            });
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
            if let Some(pointer) = &self.pointer {
                self.cursor.attach(pointer, qh);
            }
            if let (Some(pointer), Some(gestures)) = (&self.pointer, &self.gestures) {
                self.pinch.object = Some(gestures.get_pinch_gesture(pointer, qh, gestures::GestureData));
            }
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
            if let Some(pinch) = self.pinch.object.take() {
                pinch.destroy();
            }
            self.cursor.detach();
            p.release();
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl KeyboardHandler for App {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32, _: &[u32], _: &[Keysym]) {
        self.view.focus(true);
        self.apply();
    }

    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32) {
        self.view.focus(false);
        self.apply();
    }

    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, serial: u32, event: KeyEvent) {
        self.serial = serial;
        self.view.key(&key(&event));
        self.apply();
    }

    fn repeat_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, event: KeyEvent) {
        self.view.key(&key(&event));
        self.apply();
    }

    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, event: KeyEvent) {
        self.view.key_release(&key(&event));
        self.apply();
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        modifiers: SeatModifiers,
        _: RawModifiers,
        _: u32,
    ) {
        let SeatModifiers { ctrl, alt, shift, caps_lock, logo, num_lock } = modifiers;
        self.view.set_modifiers(Modifiers { ctrl, alt, shift, caps_lock, logo, num_lock });
    }
}

impl PointerHandler for App {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        let button = |b: u32| match b {
            BTN_LEFT => Some(mouse::Button::Left),
            BTN_MIDDLE => Some(mouse::Button::Middle),
            BTN_RIGHT => Some(mouse::Button::Right),
            _ => None,
        };
        for event in events {
            self.pointer_at = event.position;
            let kind = match event.kind {
                PointerEventKind::Press { button: b, serial, .. } => {
                    self.serial = serial;
                    Pointer::Press(button(b))
                }
                PointerEventKind::Release { button: b, .. } => Pointer::Release(button(b)),
                PointerEventKind::Motion { .. } => Pointer::Motion,
                PointerEventKind::Axis { time, horizontal, vertical, source: Some(wl_pointer::AxisSource::Finger) } => {
                    self.finger_axis(event.position, time, horizontal, vertical);
                    continue;
                }
                PointerEventKind::Axis { horizontal, vertical, .. } => {
                    Pointer::Axis { horizontal: horizontal.absolute, vertical: vertical.absolute, discrete: vertical.discrete }
                }
                PointerEventKind::Enter { serial } => {
                    self.cursor.entered(serial);
                    Pointer::Over
                }
                PointerEventKind::Leave { .. } => {
                    self.drag_end(0);
                    Pointer::Leave
                }
            };
            self.view.pointer(event.position, kind);
            self.apply();
        }
    }
}

impl App {
    /// Two fingers scrolling on a touchpad move the page as one finger on the screen would, and
    /// the terminal slides it on when they lift (the scroll's stop).
    fn finger_axis(&mut self, at: (f64, f64), time: u32, horizontal: AxisScroll, vertical: AxisScroll) {
        let by = (horizontal.absolute, vertical.absolute);
        let moving = by != (0.0, 0.0);
        if self.drag.is_none() && moving {
            let wheel = !self.view.drag_begin(at);
            self.drag = Some(Drag { finger: at, wheel });
        }
        let Some(mut drag) = self.drag else { return };
        if moving && drag.wheel {
            self.view.pointer(at, Pointer::Axis { horizontal: by.0, vertical: by.1, discrete: 0 });
        } else if moving {
            // Down the history is a positive turn: the finger going up.
            drag.finger = (drag.finger.0 - by.0, drag.finger.1 - by.1);
            self.drag = Some(drag);
            self.view.touch_motion(view::DRAG, time, drag.finger);
        } else if horizontal.stop || vertical.stop {
            self.drag_end(time);
        }
        self.apply();
    }

    fn drag_end(&mut self, time: u32) {
        if self.drag.take().is_some_and(|d| !d.wheel) {
            self.view.touch_up(view::DRAG, time);
        }
    }
}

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
        self.serial = serial;
        self.view.touch_down(id, position);
        self.apply();
    }

    fn up(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: u32, time: u32, id: i32) {
        self.view.touch_up(id, time);
        self.apply();
    }

    fn motion(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, time: u32, id: i32, position: (f64, f64)) {
        self.view.touch_motion(id, time, position);
        self.apply();
    }

    fn shape(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: i32, _: f64, _: f64) {}

    fn orientation(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: i32, _: f64) {}

    fn cancel(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch) {
        self.view.touch_cancel();
        self.apply();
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

/// The daemon's notices on connection `link`, read on a thread of their own; `None` when the
/// connection closed or the daemon went (an upgrade).
fn listen(link: view::LinkId, mut reader: UnixStream, notices: channel::Sender<(view::LinkId, Option<Notice>)>) {
    std::thread::spawn(move || {
        while let Ok(Some(notice)) = proto::read::<Notice>(&mut reader) {
            if notices.send((link, Some(notice))).is_err() {
                return;
            }
        }
        let _ = notices.send((link, None));
    });
}

pub fn run(start: Start) -> Result<(), Box<dyn std::error::Error>> {
    let (config, warnings) = config::Config::load();
    for w in &warnings {
        eprintln!("subline-terminal: {}: {w}", config::path().display());
    }
    let start = start.as_set(&config.start);
    lang::set(lang::resolve(&config.language));
    let view = View::new(start, config, Box::new(view::Daemon), DEFAULT_SIZE)?;
    let conn = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init(&conn)?;
    let qh = queue.handle();
    let mut event_loop: EventLoop<App> = EventLoop::try_new()?;
    let loop_handle = event_loop.handle();
    WaylandSource::new(conn.clone(), queue).insert(loop_handle.clone()).map_err(|e| e.error)?;

    let (notices, received) = channel::channel::<(view::LinkId, Option<Notice>)>();
    loop_handle
        .insert_source(received, |event, _, app: &mut App| {
            match event {
                channel::Event::Msg((link, Some(notice))) => app.view.notice(link, notice),
                channel::Event::Msg((link, None)) => app.view.link_ended(link),
                channel::Event::Closed => {}
            }
            app.apply();
        })
        .map_err(|e| io::Error::other(e.to_string()))?;

    let compositor = CompositorState::bind(&globals, &qh)?;
    let data_devices = DataDeviceManagerState::bind(&globals, &qh).ok();
    let primary = PrimarySelectionManagerState::bind(&globals, &qh).ok();
    let text_inputs = globals.bind::<ZwpTextInputManagerV3, App, ime::TextInputData>(&qh, 1..=1, ime::TextInputData).ok();
    let gestures = globals.bind::<ZwpPointerGesturesV1, App, gestures::GestureData>(&qh, 1..=3, gestures::GestureData).ok();
    let cursor = cursor::Cursor::bind(&globals, &qh);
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
        notices,
        gpu: None,
        fractional,
        frame_pending: false,
        seat: None,
        keyboard: None,
        pointer: None,
        pointer_at: (0.0, 0.0),
        cursor,
        gestures,
        pinch: gestures::Pinch::default(),
        drag: None,
        touch: None,
        serial: 0,
        copied: None,
        data_devices,
        data_device: None,
        primary,
        primary_device: None,
        primary_text: None,
        ime: ime::Ime::default(),
        text_inputs,
        view,
    };
    // The view's first connections are read from now.
    app.apply();
    probe::listen(&app.loop_handle);
    app.loop_handle
        .insert_source(Timer::from_duration(view::TICK), |_, _, app: &mut App| {
            app.view.tick();
            app.apply();
            TimeoutAction::ToDuration(view::TICK)
        })
        .map_err(|e| io::Error::other(e.to_string()))?;
    app.loop_handle
        .insert_source(Timer::from_duration(view::BLINK), |_, _, app: &mut App| {
            app.view.blink();
            app.apply();
            TimeoutAction::ToDuration(view::BLINK)
        })
        .map_err(|e| io::Error::other(e.to_string()))?;
    while !app.view.exited() {
        event_loop.dispatch(Duration::from_millis(100), &mut app)?;
        app.apply();
    }
    Ok(())
}
