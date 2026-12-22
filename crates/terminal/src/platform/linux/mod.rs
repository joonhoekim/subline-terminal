//! The window on Wayland: smithay-client-toolkit for the window and its input, GLES on EGL. It
//! hands the input to the view and does what the view asks.

use std::{io, time::Duration};

use smithay_client_toolkit::{
    activation::{ActivationHandler, ActivationState, RequestData},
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
use subline_terminal_core::{
    config,
    keys::{Key, Modifiers},
    mouse,
    start::Start,
    view::{self, Effect, Pointer, View},
    window::{self, DEFAULT_SIZE, MIN_SIZE, listen, machine_window, new_window, open_with, probe, spawn_detached},
};
use subline_terminal_proto::Notice;
use wayland_client::{
    Connection, QueueHandle,
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_surface, wl_touch},
};
use wayland_protocols::wp::{
    pointer_gestures::zv1::client::zwp_pointer_gestures_v1::ZwpPointerGesturesV1, text_input::zv3::client::zwp_text_input_manager_v3::ZwpTextInputManagerV3,
};

use render::{Gpu, Renderer};

mod appearance;
mod chromium;
mod clipboard;
mod cursor;
mod gestures;
mod ime;
mod notify;
mod open;
mod picker;
mod picking;
mod render;
mod scale;
mod sheet;

/// Where a program started finds its activation token.
const TOKEN: &str = "XDG_ACTIVATION_TOKEN";
const APP_ID: &str = "io.github.joonhoekim.SublineTerminal";

struct App {
    conn: Connection,
    registry: RegistryState,
    seats: SeatState,
    outputs: OutputState,
    _compositor: CompositorState,
    window: Window,
    loop_handle: LoopHandle<'static, App>,
    qh: QueueHandle<App>,
    notices: channel::Sender<(view::ConnId, Option<Notice>)>,
    notifier: notify::Notifier,
    activation: Option<ActivationState>,
    /// The token the window was started with, until it is first drawn.
    token: Option<String>,
    gpu: Option<(Gpu, Renderer)>,
    /// Drawn at a fractional scale through a viewport, when the compositor offers it.
    fractional: Option<scale::Fractional>,
    frame_pending: bool,
    web: Option<sheet::Sheet>,
    web_shortcut: Option<Keysym>,
    web_close_press: bool,
    focused: bool,
    title: String,
    seat: Option<wl_seat::WlSeat>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    /// The modifiers held, as the seat last told them: they go with each key and pointer event.
    modifiers: Modifiers,
    /// Where the pointer last was on the window: a pinch has no point of its own.
    pointer_at: (f64, f64),
    cursor: cursor::Cursor,
    gestures: Option<ZwpPointerGesturesV1>,
    pinch: gestures::Pinch,
    /// Two fingers are scrolling on a touchpad, which Wayland tells only by their first move.
    panning: bool,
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
    /// The view is done (`Effect::Close`): the event loop ends.
    closed: bool,
}

impl App {
    /// Does what the view asked, until it asks nothing more.
    fn apply(&mut self) {
        if let Some(link) = subline_terminal::web::automatic(&mut self.view)
            && self.web.as_ref().is_none_or(|web| web.folded)
            && let Ok(page) = subline_terminal::web::resolve(&link)
        {
            self.preview(link, page, true);
        }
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

    /// A test's question answered: the state. The frame is not drawn off screen here; a test
    /// takes a screenshot from the compositor.
    fn answer(&mut self, asked: probe::Asked) {
        let textures = self.gpu.as_ref().map(|(_, renderer)| renderer.pictures()).unwrap_or_default();
        asked.answer(&mut self.view, textures, |_| Err("the Wayland window draws no PNG".to_owned()));
    }

    fn effect(&mut self, effect: Effect) {
        match effect {
            Effect::Redraw => {
                if !self.frame_pending && self.web.as_ref().is_none_or(sheet::Sheet::in_place) {
                    self.draw();
                }
            }
            Effect::Title(title) => {
                self.title = title;
                if self.web.is_none() {
                    self.window.set_title(self.title.clone());
                }
            }
            Effect::Clipboard(text) => self.set_clipboard(text),
            Effect::Primary(text) => self.set_primary(text),
            Effect::Paste(view::PasteSource::Clipboard) => self.paste_clipboard(),
            Effect::Paste(view::PasteSource::Primary) => self.paste_primary(),
            Effect::Web(link) => match subline_terminal::web::resolve(&link) {
                Ok(page) => self.preview(link, page, false),
                Err(error) => self.view.failed(error),
            },
            Effect::Open(target) => open::open(target),
            Effect::Run { setting, words } => open_with(&mut self.view, setting, &words),
            Effect::Notify { title, body, session } => self.notifier.post(title, body, session),
            Effect::Activate(token) => {
                if let (Some(activation), Some(token)) = (&self.activation, token) {
                    activation.activate::<App>(self.window.wl_surface(), token);
                }
            }
            Effect::ImeCursor(rect) => self.ime.set_cursor(rect),
            Effect::DiscardComposing => self.ime.discard(),
            Effect::MoveWindow => {
                if let Some(seat) = &self.seat {
                    self.window.move_(seat, self.serial);
                }
            }
            Effect::Close => self.closed = true,
            // The compositor's title bar is its own, and a topbar is drawn inside the window.
            Effect::Colors { .. } | Effect::Topbar(_) => {}
            Effect::NewWindow { args, cwd, token } => {
                let mut new = new_window(self.view.program(), args, cwd);
                if let Some(token) = token {
                    new.env(TOKEN, token);
                }
                drop(spawn_detached(&mut new));
            }
            Effect::OpenMachine(host) => drop(spawn_detached(&mut machine_window(self.view.program(), host.as_deref()))),
            Effect::Become(exe, args) => {
                use std::os::unix::process::CommandExt;
                let err = std::process::Command::new(&exe).args(args).exec();
                window::error(&format!("could not become {}: {err}", exe.display()));
                self.view.reconnect();
            }
            Effect::Listen(link, reader) => {
                let notices = self.notices.clone();
                listen(link, reader, move |link, notice| drop(notices.send((link, notice))));
            }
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
            // Another process's window: Wayland brings it to the front only with a token of a
            // press in it.
            Effect::Raise(name) => self.view.open_in_this_window(name),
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
        if self.web.as_mut().is_some_and(|web| !web.place(&self.view)) {
            self.end_web(false);
        }
        let Some((gpu, renderer)) = &mut self.gpu else {
            return;
        };
        let surface = self.window.wl_surface();
        surface.frame(&self.qh, FrameCallbackData(surface.clone()));
        let size = self.view.buffer_size();
        let view = &mut self.view;
        if self.web.as_ref().is_none_or(sheet::Sheet::in_place) {
            renderer.draw(&gpu.gl, size, |atlas, texture| view.frame(atlas, texture));
        }
        view.page_drawn(self.web.as_ref().is_some_and(|web| web.loaded && !web.folded));
        if let Some(web) = self.web.as_mut().filter(|web| !web.folded) {
            web.stale = false;
            let clip = renderer.draw_web(&gpu.gl, size, view.logical_size(), web);
            let [x, y, w, h, _, _] = web.area;
            let place = ([x, y, w, h], sheet::BAR as f64, web.bar_buttons(), web.grip());
            web.picking
                .text(web.size, |text, scroll| renderer.draw_over(&gpu.gl, size, clip, |atlas, texture| view.page_text(atlas, texture, place, text, scroll)));
        }
        gpu.swap();
        self.frame_pending = true;
        // A window with nothing in it yet is none to bring to the front.
        if let Some(token) = self.token.take() {
            self.effect(Effect::Activate(Some(token)));
        }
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
        if self.web.as_ref().is_none_or(sheet::Sheet::in_place) && self.view.animate(std::time::Instant::now())
            || self.web.as_ref().is_some_and(|web| !web.folded && (web.frame.is_some() || web.stale))
        {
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
                    window::error(&err.to_string());
                    self.view.close();
                    return;
                }
            }
        }
        self.view.visible(!configure.state.contains(smithay_client_toolkit::reexports::csd_frame::WindowState::SUSPENDED));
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
                if !app.web_key(&event, true, true) {
                    app.view.key_repeat(&key(&event), app.modifiers);
                }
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
        self.focused = true;
        if self.web.as_ref().is_none_or(|web| !web.keys) {
            self.view.focus(true);
        }
        self.apply();
    }

    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32) {
        self.focused = false;
        self.web_shortcut = None;
        self.view.focus(false);
        self.apply();
    }

    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, serial: u32, event: KeyEvent) {
        self.serial = serial;
        if !self.web_key(&event, true, false) {
            self.view.key(&key(&event), self.modifiers);
        }
        self.apply();
    }

    fn repeat_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, event: KeyEvent) {
        if !self.web_key(&event, true, true) {
            self.view.key(&key(&event), self.modifiers);
        }
        self.apply();
    }

    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, event: KeyEvent) {
        if !self.web_key(&event, false, false) {
            self.view.key_release(&key(&event), self.modifiers);
        }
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
        self.modifiers = Modifiers { ctrl, alt, shift, caps_lock, logo, num_lock };
        self.view.modifiers_changed(self.modifiers);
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
            if self.web_pointer(event) {
                self.apply();
                continue;
            }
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
                    self.pan_end(0);
                    Pointer::Leave
                }
            };
            self.view.pointer(event.position, kind, self.modifiers);
            self.apply();
        }
    }
}

impl App {
    /// Two fingers scrolling on a touchpad move the page as one finger on the screen would, and
    /// the terminal slides it on when they lift (the scroll's stop).
    fn finger_axis(&mut self, at: (f64, f64), time: u32, horizontal: AxisScroll, vertical: AxisScroll) {
        // Down the history is a positive turn: the fingers going up.
        let by = (-horizontal.absolute, -vertical.absolute);
        if by != (0.0, 0.0) {
            if !std::mem::replace(&mut self.panning, true) {
                self.view.pan_begin(at);
            }
            self.view.pan_by(by, time);
        } else if horizontal.stop || vertical.stop {
            self.pan_end(time);
        }
        self.apply();
    }

    fn pan_end(&mut self, time: u32) {
        if std::mem::take(&mut self.panning) {
            self.view.pan_end(time);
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
        if self.web.is_some() {
            return;
        }
        self.view.touch_down(id, position);
        self.apply();
    }

    fn up(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: u32, time: u32, id: i32) {
        if self.web.is_some() {
            return;
        }
        self.view.touch_up(id, time);
        self.apply();
    }

    fn motion(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, time: u32, id: i32, position: (f64, f64)) {
        if self.web.is_some() {
            return;
        }
        self.view.touch_motion(id, time, position);
        self.apply();
    }

    fn shape(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: i32, _: f64, _: f64) {}

    fn orientation(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: i32, _: f64) {}

    fn cancel(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch) {
        if self.web.is_some() {
            return;
        }
        self.view.touch_cancel();
        self.apply();
    }
}

impl ActivationHandler for App {
    type RequestUdata = ();
    fn new_token(&mut self, _: String, _: &RequestData<()>) {}
}

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

delegate_registry!(App);
smithay_client_toolkit::delegate_dispatch2!(App);

pub fn run(start: Start) -> Result<(), Box<dyn std::error::Error>> {
    // An activation token is for the window started with it, not for what the window opens:
    // an app given one raises its own window, on whatever screen that is.
    let token = std::env::var(TOKEN).ok().filter(|t| !t.is_empty());
    // Safety: no other thread has started yet.
    unsafe {
        std::env::remove_var(TOKEN);
        std::env::remove_var("DESKTOP_STARTUP_ID");
    }
    let (modes, mode_changed) = channel::channel::<config::Appearance>();
    let config = config::Config::for_window(appearance::watch(modes));
    let view = View::new(start, config, Box::new(view::Daemon), view::Abilities::default(), DEFAULT_SIZE)?;
    let conn = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init(&conn)?;
    let qh = queue.handle();
    let mut event_loop: EventLoop<App> = EventLoop::try_new()?;
    let loop_handle = event_loop.handle();
    WaylandSource::new(conn.clone(), queue).insert(loop_handle.clone()).map_err(|e| e.error)?;

    let (notices, received) = channel::channel::<(view::ConnId, Option<Notice>)>();
    loop_handle
        .insert_source(received, |event, _, app: &mut App| {
            if let channel::Event::Msg((link, notice)) = event {
                app.view.heard(link, notice);
            }
            app.apply();
        })
        .map_err(|e| io::Error::other(e.to_string()))?;

    let (clicks, clicked) = channel::channel::<notify::Click>();
    loop_handle
        .insert_source(clicked, |event, (), app: &mut App| {
            if let channel::Event::Msg(click) = event {
                app.view.notification_clicked(click.session, click.token);
            }
            app.apply();
        })
        .map_err(|e| io::Error::other(e.to_string()))?;

    loop_handle
        .insert_source(mode_changed, |event, (), app: &mut App| {
            if let channel::Event::Msg(mode) = event {
                app.view.set_appearance(mode);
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
    window.set_min_size(Some(MIN_SIZE));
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
        notifier: notify::Notifier::new(clicks),
        activation: ActivationState::bind(&globals, &qh).ok(),
        token,
        gpu: None,
        fractional,
        frame_pending: false,
        web: None,
        web_shortcut: None,
        web_close_press: false,
        focused: false,
        title: "subline-terminal".into(),
        seat: None,
        keyboard: None,
        pointer: None,
        modifiers: Modifiers::default(),
        pointer_at: (0.0, 0.0),
        cursor,
        gestures,
        pinch: gestures::Pinch::default(),
        panning: false,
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
        closed: false,
    };
    // The view's first connections are read from now.
    app.apply();
    let (asked, probes) = channel::channel::<probe::Asked>();
    app.loop_handle
        .insert_source(probes, |event, (), app: &mut App| {
            if let channel::Event::Msg(asked) = event {
                app.answer(asked);
            }
        })
        .map_err(|e| io::Error::other(e.to_string()))?;
    probe::serve(move |question| drop(asked.send(question)));
    app.loop_handle
        .insert_source(Timer::from_duration(view::TICK), |_, _, app: &mut App| {
            app.web_timeout();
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
    while !app.closed {
        event_loop.dispatch(Duration::from_millis(100), &mut app)?;
        app.apply();
    }
    app.finish_web();
    Ok(())
}
