//! The window on Windows: Win32 for the window and its input (IMM32 for the input method),
//! Direct3D 11 for drawing. One window to a process, as on Linux. It hands the input to the view
//! and does what the view asks; the daemon's notices and the probe's questions come from their
//! threads as posted messages.
//!
//! The window procedure may be called again while the window is busy (a title set, the input
//! method told to commit): the window is borrowed only around the view, and a call that comes
//! while it is goes to DefWindowProc, or waits its turn when it is a notice or a probe's question.

mod clipboard;
mod ime;
mod keyboard;
mod render;
mod sheet;
mod touchpad;

use std::{cell::RefCell, collections::HashMap, os::windows::process::CommandExt, sync::mpsc};

use subline_terminal_core::{
    config,
    keys::{Key, Modifiers},
    mouse, opener,
    palette::Rgb,
    start::Start,
    view::{self, Abilities, Effect, Kept, Pointer, Primary, View},
    window::{DEFAULT_SIZE, MIN_SIZE, listen, machine_window, new_window, open_with, probe, spawn_detached},
};
use subline_terminal_proto::Notice;
use windows_sys::{
    Win32::{
        Foundation::{ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
            Gdi::{InvalidateRect, ScreenToClient, ValidateRect},
        },
        System::{
            Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx},
            LibraryLoader::GetModuleHandleW,
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
            Threading::CREATE_NO_WINDOW,
        },
        UI::{
            Controls::{FEEDBACK_GESTURE_PRESSANDTAP, FEEDBACK_TOUCH_CONTACTVISUALIZATION, SetWindowFeedbackSetting},
            HiDpi::{AdjustWindowRectExForDpi, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext},
            Input::{KeyboardAndMouse::*, Pointer::*},
            Shell::ShellExecuteW,
            WindowsAndMessaging::*,
        },
    },
    w,
};

use keyboard::Route;
use render::Renderer;

const CLASS: windows_sys::core::PCWSTR = w!("SublineTerminal");
const WM_NOTICE: u32 = WM_APP;
const WM_PROBE: u32 = WM_APP + 1;
const WM_TOUCHPAD: u32 = WM_APP + 2;
/// WinUser.h's, which windows-sys keeps with the common controls and the system services.
const WM_MOUSELEAVE: u32 = 0x02a3;
const MK_BUTTONS: u32 = 0x0001 | 0x0002 | 0x0010 | 0x0020 | 0x0040;
const TICK: usize = 1;
const BLINK: usize = 2;
/// Timers from here on are the view's holds.
const HOLDS: usize = 16;

/// The system's cursor for a shape: the text's one over the window as usual.
fn cursor(shape: view::PointerShape) -> HCURSOR {
    let name = match shape {
        view::PointerShape::Usual => IDC_IBEAM,
        view::PointerShape::Columns => IDC_SIZEWE,
        view::PointerShape::Rows => IDC_SIZENS,
    };
    // Safety: a system cursor, by its name.
    unsafe { LoadCursorW(std::ptr::null_mut(), name) }
}

struct App {
    hwnd: HWND,
    sheet: Option<std::rc::Rc<sheet::Sheet>>,
    resizing: bool,
    view: View,
    /// The pointer's shape over the client area.
    pointer: view::PointerShape,
    renderer: Renderer,
    ime: ime::Ime,
    /// The output's scale, as the view has it.
    scale: f64,
    /// The client area, pixels.
    client: (u32, u32),
    notices: mpsc::Sender<(view::ConnId, Option<Notice>)>,
    received: mpsc::Receiver<(view::ConnId, Option<Notice>)>,
    probes: mpsc::Receiver<probe::Asked>,
    holds: HashMap<usize, (i32, u64)>,
    next_hold: usize,
    /// The first half of a character beyond the BMP, from WM_CHAR.
    surrogate: Option<u16>,
    /// The pointer's leaving is asked to be told.
    tracking: bool,
    touchpad: Option<touchpad::Touchpad>,
    /// How far the touchpad's two fingers have gone since they began, logical pixels.
    panned: (f64, f64),
    /// The touch screen's and pens' contacts down on the window.
    touching: Vec<u32>,
    /// The view is done (`Effect::Close`): the message loop destroys the window once the
    /// message that ended it is handled, the window no longer borrowed.
    closed: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// `f` on the window, then what its view asked done; none while the window is busy.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| {
        let mut slot = cell.try_borrow_mut().ok()?;
        let app = slot.as_mut()?;
        let r = f(app);
        app.apply();
        Some(r)
    })
}

impl App {
    /// Does what the view asked, until it asks nothing more.
    fn apply(&mut self) {
        loop {
            if let Some(link) = subline_terminal::web::automatic(&mut self.view)
                && self.sheet.as_ref().is_none_or(|sheet| sheet.folded())
                && let Ok(page) = subline_terminal::web::resolve(&link)
            {
                self.sheet = sheet::show(self.hwnd, page, link, &mut self.view, self.scale, true);
            }
            let effects = self.view.effects();
            if effects.is_empty() {
                break;
            }
            for effect in effects {
                self.effect(effect);
            }
        }
        if self.view.moving() || self.touchpad.as_ref().is_some_and(touchpad::Touchpad::interacting) {
            self.redraw();
        }
    }

    /// The system's title bar in the theme's colours: Windows 11 takes them as they are,
    /// Windows 10 only whether it is dark.
    fn frame(&self, colors: (Rgb, Rgb)) {
        for (attribute, value) in frame_attributes(colors) {
            // Safety: a value of the size the attribute takes; a Windows that knows it not says so, harmlessly.
            unsafe { DwmSetWindowAttribute(self.hwnd, attribute as u32, (&raw const value).cast(), size_of::<u32>() as u32) };
        }
    }

    fn redraw(&self) {
        // Safety: the window is this one's.
        unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
    }

    fn effect(&mut self, effect: Effect) {
        match effect {
            Effect::Redraw => self.redraw(),
            Effect::Title(title) => {
                let title = wide(&title);
                // Safety: a NUL-ended title.
                unsafe { SetWindowTextW(self.hwnd, title.as_ptr()) };
            }
            Effect::Clipboard(text) => clipboard::set(self.hwnd, &text),
            // The view keeps the primary selection itself (`Primary::Kept`).
            Effect::Primary(_) => {}
            Effect::Paste(_) => {
                let mut sources = if self.view.on_another_machine() { clipboard::files(self.hwnd) } else { Vec::new() };
                if sources.is_empty() {
                    sources.extend(clipboard::picture(self.hwnd));
                }
                if crate::attachment::paste_all(sources, &mut self.view, None) {
                    return;
                }
                if let Some(text) = clipboard::get(self.hwnd) {
                    self.view.paste(text);
                }
            }
            Effect::Web(link) => match subline_terminal::web::resolve(&link) {
                Ok(page) => {
                    if !self.sheet.as_ref().is_some_and(|sheet| sheet.modal()) {
                        if self.sheet.as_ref().is_some_and(|sheet| sheet.resume(&page, &link, &mut self.view, self.scale)) {
                            self.view.focus(false);
                            return;
                        }
                        self.sheet = None;
                        self.view.set_inline_web(None);
                        self.sheet = sheet::show(self.hwnd, page, link, &mut self.view, self.scale, false);
                        if self.sheet.as_ref().is_some_and(|sheet| sheet.visible()) {
                            self.view.focus(false);
                        }
                    }
                }
                Err(error) => self.view.failed(error),
            },
            Effect::Open(target) => open(target),
            Effect::Run { setting, words } => open_with(&mut self.view, setting, &words),
            Effect::Notify { .. } => self.flash(),
            // Nothing clicked asks for it here: the taskbar's button brings the window itself.
            Effect::Activate(_) => {}
            Effect::ImeCursor((x, y, w, h)) => {
                let s = |v: i32| (v as f64 * self.scale).round() as i32;
                self.ime.set_cursor(self.hwnd, (s(x), s(y), s(w), s(h)));
            }
            Effect::DiscardComposing => {
                self.ime.preedit.clear();
                ime::cancel(self.hwnd);
            }
            Effect::MoveWindow => {
                // Safety: the move is posted, to run in DefWindowProc once this is done.
                unsafe {
                    ReleaseCapture();
                    PostMessageW(self.hwnd, WM_SYSCOMMAND, (SC_MOVE | HTCAPTION) as usize, 0);
                }
            }
            Effect::Close => self.closed = true,
            Effect::Colors { background, foreground } => self.frame((background, foreground)),
            // The system's title bar stays above a topbar.
            Effect::Topbar(_) => {}
            Effect::NewWindow { args, cwd, .. } => drop(spawn_detached(new_window(self.view.program(), args, cwd).creation_flags(CREATE_NO_WINDOW))),
            Effect::OpenMachine(host) => drop(spawn_detached(machine_window(self.view.program(), host.as_deref()).creation_flags(CREATE_NO_WINDOW))),
            Effect::Become(exe, args) => match std::process::Command::new(&exe).args(&args).creation_flags(CREATE_NO_WINDOW).spawn() {
                Ok(_) => std::process::exit(0),
                Err(err) => {
                    eprintln!("subline-terminal: could not start {}: {err}", exe.display());
                    self.view.reconnect();
                }
            },
            Effect::Listen(link, reader) => {
                let (notices, hwnd) = (self.notices.clone(), self.hwnd as usize);
                listen(link, reader, move |link, notice| {
                    if notices.send((link, notice)).is_ok() {
                        // Safety: posting to a window that may have gone is harmless.
                        unsafe { PostMessageW(hwnd as HWND, WM_NOTICE, 0, 0) };
                    }
                });
            }
            Effect::ForgetGlyphs => self.renderer.forget_glyphs(),
            // The swap chain follows the client area (WM_SIZE); the view draws into its part.
            Effect::Resized => {}
            Effect::Menu => {}
            Effect::Pointer(shape) => {
                self.pointer = shape;
                // Safety: one of the system's cursors.
                unsafe { SetCursor(cursor(shape)) };
            }
            // Another process's window, which Windows keeps from taking the foreground from this one.
            Effect::Raise(name) => self.view.open_in_this_window(name),
            Effect::Hold { id, hold, after } => {
                let timer = HOLDS + self.next_hold;
                self.next_hold = (self.next_hold + 1) % 1024;
                self.holds.insert(timer, (id, hold));
                // Safety: a timer of this window's.
                unsafe { SetTimer(self.hwnd, timer, after.as_millis().max(1) as u32, None) };
            }
        }
    }

    /// The taskbar's button flashes while the window is not in front.
    fn flash(&self) {
        // Safety: a plain query and a flash of this window.
        unsafe {
            if GetForegroundWindow() == self.hwnd {
                return;
            }
            let info = FLASHWINFO { cbSize: size_of::<FLASHWINFO>() as u32, hwnd: self.hwnd, dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG, uCount: 0, dwTimeout: 0 };
            FlashWindowEx(&info);
        }
    }

    fn draw(&mut self) {
        if let Some(touchpad) = self.touchpad.as_ref().filter(|t| t.interacting()) {
            touchpad.update();
            self.gestures();
        }
        self.view.animate(std::time::Instant::now());
        if let Some(sheet) = &self.sheet
            && !sheet.modal()
        {
            let keep = sheet.resize(&self.view, self.scale, self.resizing);
            if !keep || !sheet.visible() {
                // Safety: when a focused child leaves the screen its parent takes the keys.
                unsafe {
                    if GetForegroundWindow() == self.hwnd && GetFocus() != self.hwnd {
                        SetFocus(self.hwnd);
                        self.view.focus(true);
                    }
                }
            }
            if !keep {
                self.sheet = None;
                self.view.set_inline_web(None);
            }
        }
        let size = self.view.buffer_size();
        let view = &mut self.view;
        if self.renderer.draw(size, |atlas, texture| view.frame(atlas, texture)) {
            self.redraw();
        }
    }

    /// The tests' questions answered: the state, or the frame as it would be drawn now.
    fn answer_probes(&mut self) {
        while let Ok(asked) = self.probes.try_recv() {
            let renderer = &mut self.renderer;
            let textures = renderer.pictures();
            asked.answer(&mut self.view, textures, |view| {
                renderer.snapshot(view.buffer_size(), |atlas, texture| view.frame(atlas, texture)).ok_or_else(|| "nothing drawn".to_owned())
            });
        }
    }

    /// A logical point from a message's client pixels.
    fn at(&self, lparam: LPARAM) -> (f64, f64) {
        let (x, y) = ((lparam & 0xffff) as u16 as i16, ((lparam >> 16) & 0xffff) as u16 as i16);
        (x as f64 / self.scale, y as f64 / self.scale)
    }

    fn logical(&self, (w, h): (u32, u32)) -> (u32, u32) {
        ((w as f64 / self.scale).round().max(1.0) as u32, (h as f64 / self.scale).round().max(1.0) as u32)
    }

    fn resized(&mut self, client: (u32, u32)) {
        self.client = client;
        if let Some(sheet) = &self.sheet
            && sheet.modal()
        {
            sheet.resize(&self.view, self.scale, self.resizing);
        }
        if self.renderer.resize(client) {
            self.redraw();
        }
        if let Some(touchpad) = &self.touchpad {
            touchpad.resize(client);
        }
        let logical = self.logical(client);
        self.view.set_size(logical);
    }

    /// A key pressed with `m` held; a key the terminal has no name for only tells the modifiers.
    fn press(&mut self, key: Option<Key>, repeat: bool, m: Modifiers) {
        match key {
            Some(key) if repeat => self.view.key_repeat(&key, m),
            Some(key) => self.view.key(&key, m),
            None => self.view.modifiers_changed(m),
        }
    }

    fn typed(&mut self, unit: u16, repeat: bool) {
        let c = match self.surrogate.take() {
            Some(high) => char::decode_utf16([high, unit]).next().and_then(Result::ok),
            None if (0xd800..0xdc00).contains(&unit) => {
                self.surrogate = Some(unit);
                return;
            }
            None => char::from_u32(unit as u32),
        };
        if let Some(key) = c.and_then(keyboard::typed) {
            self.press(Some(key), repeat, modifiers());
        }
    }

    fn mouse(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) {
        let at = self.at(lparam);
        let kind = match message {
            WM_LBUTTONDOWN => Pointer::Press(Some(mouse::Button::Left)),
            WM_MBUTTONDOWN => Pointer::Press(Some(mouse::Button::Middle)),
            WM_RBUTTONDOWN => Pointer::Press(Some(mouse::Button::Right)),
            WM_XBUTTONDOWN => Pointer::Press(None),
            WM_LBUTTONUP => Pointer::Release(Some(mouse::Button::Left)),
            WM_MBUTTONUP => Pointer::Release(Some(mouse::Button::Middle)),
            WM_RBUTTONUP => Pointer::Release(Some(mouse::Button::Right)),
            WM_XBUTTONUP => Pointer::Release(None),
            _ => Pointer::Motion,
        };
        // Safety: capture and tracking of this window's pointer.
        unsafe {
            match kind {
                Pointer::Press(_) => {
                    SetCapture(self.hwnd);
                }
                Pointer::Release(_) if wparam as u32 & MK_BUTTONS == 0 => {
                    ReleaseCapture();
                }
                Pointer::Motion if !self.tracking => {
                    let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
                    self.tracking = TrackMouseEvent(&mut track) != 0;
                }
                _ => {}
            }
        }
        self.view.pointer(at, kind, modifiers());
    }

    /// A wheel's turn: whole notches as Wayland's discrete steps, a finer wheel's or a touchpad's
    /// smaller turns as lines' heights.
    fn wheel(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) {
        let delta = ((wparam >> 16) & 0xffff) as u16 as i16 as i32;
        let mut p = POINT { x: (lparam & 0xffff) as u16 as i16 as i32, y: ((lparam >> 16) & 0xffff) as u16 as i16 as i32 };
        // Safety: a point of this window's.
        unsafe { ScreenToClient(self.hwnd, &mut p) };
        let at = (p.x as f64 / self.scale, p.y as f64 / self.scale);
        let lines = delta as f64 / WHEEL_DELTA as f64 * 3.0 * self.view.line_height();
        // Down the history is a positive turn, as Wayland counts it; Windows counts the other way.
        let kind = if message == WM_MOUSEWHEEL {
            let discrete = if delta % WHEEL_DELTA as i32 == 0 { -delta / WHEEL_DELTA as i32 } else { 0 };
            Pointer::Axis { horizontal: 0.0, vertical: -lines, discrete }
        } else {
            Pointer::Axis { horizontal: lines, vertical: 0.0, discrete: 0 }
        };
        self.view.pointer(at, kind, modifiers());
    }

    /// A touch screen's or a pen's contact; false for other pointers, which Windows has as the
    /// mouse.
    fn touch(&mut self, message: u32, wparam: WPARAM) -> bool {
        let id = (wparam & 0xffff) as u32;
        let mut info = POINTER_INFO::default();
        // Safety: a plain query of the message's pointer.
        if unsafe { GetPointerInfo(id, &mut info) } == 0 || !matches!(info.pointerType, PT_TOUCH | PT_PEN) {
            return false;
        }
        let mut p = info.ptPixelLocation;
        // Safety: a point of this window's.
        unsafe { ScreenToClient(self.hwnd, &mut p) };
        let at = (p.x as f64 / self.scale, p.y as f64 / self.scale);
        let time = millis(info.PerformanceCount);
        let down = self.touching.contains(&id);
        match message {
            WM_POINTERDOWN if !down => {
                self.touching.push(id);
                self.view.touch_down(id as i32, at);
            }
            WM_POINTERUPDATE if down => self.view.touch_motion(id as i32, time, at),
            // A pen above the screen points as the mouse.
            WM_POINTERUPDATE => return info.pointerFlags & POINTER_FLAG_INCONTACT != 0,
            WM_POINTERUP if down && info.pointerFlags & POINTER_FLAG_CANCELED != 0 => self.cancel_touches(),
            WM_POINTERUP if down => {
                self.touching.retain(|&t| t != id);
                self.view.touch_up(id as i32, time);
            }
            _ => {}
        }
        true
    }

    fn cancel_touches(&mut self) {
        self.touching.clear();
        self.view.touch_cancel();
    }

    /// What the touchpad's fingers did since last asked.
    fn gestures(&mut self) {
        let Some(touchpad) = &self.touchpad else { return };
        for gesture in touchpad.take() {
            let time = millis(0);
            match gesture {
                touchpad::Gesture::Begin => {
                    self.panned = (0.0, 0.0);
                    self.view.pan_begin(self.view_pointer());
                }
                touchpad::Gesture::Pan(x, y) => {
                    let to = (x / self.scale, y / self.scale);
                    let by = (to.0 - self.panned.0, to.1 - self.panned.1);
                    self.panned = to;
                    self.view.pan_by(by, time);
                }
                touchpad::Gesture::Lift => self.view.pan_end(time),
                touchpad::Gesture::MagnifyBegin => self.view.magnify_begin(self.view_pointer()),
                touchpad::Gesture::Magnify(by) => self.view.magnify(by),
                touchpad::Gesture::MagnifyEnd => self.view.magnify_end(),
            }
        }
    }

    fn timer(&mut self, id: usize) {
        match id {
            TICK => self.view.tick(),
            BLINK => self.view.blink(),
            id => {
                // Safety: the timer is this window's, and fires once.
                unsafe { KillTimer(self.hwnd, id) };
                if let Some((finger, hold)) = self.holds.remove(&id) {
                    self.view.hold_elapsed(finger, hold);
                }
            }
        }
    }

    fn notices(&mut self) {
        while let Ok((link, notice)) = self.received.try_recv() {
            self.view.heard(link, notice);
        }
    }

    fn set_dpi(&mut self, dpi: u32) {
        self.scale = dpi as f64 / 96.0;
        self.view.set_scale(self.scale);
        let logical = self.logical(self.client);
        self.view.set_size(logical);
    }
}

/// The title bar's attributes for a background and foreground: dark or not, and the colours as
/// COLORREFs.
fn frame_attributes((background, foreground): (Rgb, Rgb)) -> [(i32, u32); 3] {
    let colorref = |c: Rgb| {
        let [r, g, b] = c.map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u32);
        r | g << 8 | b << 16
    };
    let dark = 0.2126 * background[0] + 0.7152 * background[1] + 0.0722 * background[2] < 0.5;
    [(DWMWA_USE_IMMERSIVE_DARK_MODE, dark as u32), (DWMWA_CAPTION_COLOR, colorref(background)), (DWMWA_TEXT_COLOR, colorref(foreground))]
}

/// Milliseconds of the performance counter, at `count` or, for 0, now.
fn millis(count: u64) -> u32 {
    let (mut now, mut frequency) = (count as i64, 0);
    // Safety: plain queries of the counter.
    unsafe {
        if now == 0 {
            QueryPerformanceCounter(&mut now);
        }
        QueryPerformanceFrequency(&mut frequency);
    }
    (now as u128 * 1000 / frequency.max(1) as u128) as u32
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// What a link or the settings' file opens in.
#[derive(Debug, PartialEq)]
enum Opening {
    /// What the desktop has for it: the browser, the mail program.
    Address(String),
    /// A folder in Explorer, a file in Notepad: a link to a program never runs it.
    Path(std::path::PathBuf),
}

fn opening(target: &str) -> Option<Opening> {
    match opener::target(target) {
        opener::Target::File(path) => {
            let path = std::path::PathBuf::from(path.to_string_lossy().replace('/', "\\"));
            path.is_absolute().then_some(Opening::Path(path))
        }
        opener::Target::Url(address) => {
            let lower = address.to_ascii_lowercase();
            ["http://", "https://", "mailto:"].iter().any(|s| lower.starts_with(s)).then_some(Opening::Address(address))
        }
    }
}

/// On a thread of its own: the shell may take its time.
fn open(target: String) {
    let Some(opening) = opening(&target) else { return };
    launch(opening, false);
}

fn launch(opening: Opening, web: bool) {
    std::thread::spawn(move || {
        let shell = |verb: windows_sys::core::PCWSTR, file: &std::ffi::OsStr| {
            let file: Vec<u16> = std::os::windows::ffi::OsStrExt::encode_wide(file).chain([0]).collect();
            // Safety: COM for the shell on this thread, and NUL-ended strings.
            unsafe {
                CoInitializeEx(std::ptr::null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
                ShellExecuteW(std::ptr::null_mut(), verb, file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
            }
        };
        match opening {
            Opening::Address(address) => shell(w!("open"), address.as_ref()),
            Opening::Path(path) if web => shell(w!("open"), path.as_os_str()),
            Opening::Path(path) if path.is_dir() => shell(w!("explore"), path.as_os_str()),
            Opening::Path(path) if path.is_file() => drop(spawn_detached(std::process::Command::new("notepad.exe").arg(&path))),
            Opening::Path(_) => {}
        }
    });
}

fn key_state(vk: u16) -> i16 {
    // Safety: a plain query of the thread's keyboard state.
    unsafe { GetKeyState(vk as i32) }
}

/// The modifiers held, as of the message being handled.
fn modifiers() -> Modifiers {
    keyboard::modifiers(|vk| key_state(vk) as u16 & 0x8000 != 0, |vk| key_state(vk) & 1 != 0)
}

/// What the key is on the layout with Shift (and Caps Lock) alone.
fn layout_char(vk: u16, scan: u32, m: &Modifiers) -> Option<char> {
    let mut state = [0u8; 256];
    if m.shift {
        state[VK_SHIFT as usize] = 0x80;
    }
    if m.caps_lock {
        state[VK_CAPITAL as usize] = 0x01;
    }
    let mut out = [0u16; 8];
    // Safety: the buffers are as long as said; flag 4 leaves the keyboard's state (a dead key
    // pending) as it was.
    let n = unsafe { ToUnicodeEx(vk as u32, scan, state.as_ptr(), out.as_mut_ptr(), out.len() as i32, 4, GetKeyboardLayout(0)) };
    (n > 0).then(|| char::decode_utf16(out[..n as usize].iter().copied()).next()).flatten().and_then(Result::ok)
}

/// A key message, before it is dispatched; true when it was handled.
fn key_message(msg: &MSG) -> bool {
    let vk = msg.wParam as u16;
    let flags = msg.lParam as usize;
    let scan = ((flags >> 16) & 0xff) as u32;
    let extended = flags & (1 << 24) != 0;
    let repeat = flags & (1 << 30) != 0;
    let m = modifiers();
    let raw = |vk: u16| keyboard::key(vk, extended, scan, layout_char(vk, scan, &m), &m);
    // Safety: the message as GetMessage gave it.
    let translate = || unsafe { TranslateMessage(msg) };
    if matches!(msg.message, WM_KEYUP | WM_SYSKEYUP) {
        if vk == VK_PROCESSKEY {
            translate();
            return false;
        }
        let key = raw(vk);
        with_app(|app| match key {
            Some(key) => app.view.key_release(&key, m),
            None => app.view.modifiers_changed(m),
        });
        return true;
    }
    let real = if vk == VK_PROCESSKEY { ime::virtual_key(msg.hwnd) } else { vk };
    let composing = with_app(|app| app.ime.composing()).unwrap_or(false);
    match keyboard::route(vk, real, extended, &m, composing, composing && ime::korean()) {
        Route::InputMethod | Route::Text => {
            translate();
            false
        }
        Route::Windows => false,
        Route::Terminal => {
            with_app(|app| app.press(raw(vk), repeat, m));
            true
        }
        Route::CommitThen => {
            ime::complete(msg.hwnd);
            // What the input method did not commit as asked, committed here.
            let left = with_app(|app| std::mem::take(&mut app.ime.preedit)).unwrap_or_default();
            if !left.is_empty() {
                ime::cancel(msg.hwnd);
            }
            let key = raw(real);
            with_app(|app| {
                if !left.is_empty() {
                    app.view.input_method(String::new(), Some(left));
                }
                app.press(key, repeat, m);
            });
            true
        }
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match handle(hwnd, message, wparam, lparam) {
        Some(result) => result,
        // Safety: the message as the window got it.
        None => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

/// A message to the window; none for DefWindowProc's.
fn handle(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    match message {
        sheet::MESSAGE => {
            sheet::command(hwnd, wparam, lparam as HWND);
            Some(0)
        }
        WM_MOVE => sheet::current().map(|sheet| {
            sheet.moved();
            0
        }),
        WM_SETFOCUS if sheet::modal() => sheet::current().map(|sheet| {
            sheet.focus();
            0
        }),
        WM_MOUSEFIRST..=WM_MOUSELAST
        | WM_CHAR
        | WM_SYSCHAR
        | WM_IME_STARTCOMPOSITION
        | WM_IME_COMPOSITION
        | WM_IME_ENDCOMPOSITION
        | WM_POINTERDOWN
        | WM_POINTERUPDATE
        | WM_POINTERUP
        | DM_POINTERHITTEST
            if sheet::modal() =>
        {
            Some(0)
        }
        WM_DROPFILES => {
            use windows_sys::Win32::UI::Shell::{DragFinish, DragQueryPoint, HDROP};
            let drop = wparam as HDROP;
            if sheet::modal() {
                // Safety: WM_DROPFILES transfers the handle to the window.
                unsafe { DragFinish(drop) };
                return Some(0);
            }
            let mut point = POINT::default();
            // Safety: WM_DROPFILES supplies the handle, which is released after its last use.
            let files = unsafe {
                let files = clipboard::files_of(drop);
                DragQueryPoint(drop, &mut point);
                DragFinish(drop);
                files
            };
            with_app(|app| {
                let at = (point.x as f64 / app.scale, point.y as f64 / app.scale);
                crate::attachment::paste_all(files, &mut app.view, Some(at));
            })
            .map(|()| 0)
        }
        WM_CLOSE => with_app(|app| app.view.close()).map(|()| 0),
        WM_DESTROY => {
            // Safety: the thread's own message loop ends.
            unsafe { PostQuitMessage(0) };
            Some(0)
        }
        WM_ERASEBKGND => Some(1),
        // Windows sets the class's cursor at every move over the client area.
        WM_SETCURSOR if (lparam & 0xffff) as u32 == HTCLIENT => with_app(|app| {
            // Safety: one of the system's cursors.
            unsafe { SetCursor(cursor(app.pointer)) };
        })
        .map(|()| 1),
        WM_PAINT => {
            // Safety: the window is this one's.
            unsafe { ValidateRect(hwnd, std::ptr::null()) };
            with_app(App::draw).map(|()| 0)
        }
        WM_ENTERSIZEMOVE | WM_EXITSIZEMOVE => with_app(|app| {
            app.resizing = message == WM_ENTERSIZEMOVE;
            if !app.resizing && app.sheet.is_some() {
                app.redraw();
            }
        })
        .map(|()| 0),
        WM_SIZE if wparam as u32 != SIZE_MINIMIZED => {
            let client = ((lparam & 0xffff) as u32, ((lparam >> 16) & 0xffff) as u32);
            with_app(|app| {
                app.view.visible(true);
                app.resized(client);
            })
            .map(|()| 0)
        }
        WM_SIZE => with_app(|app| app.view.visible(false)).map(|()| 0),
        WM_DPICHANGED => {
            with_app(|app| app.set_dpi((wparam & 0xffff) as u32))?;
            // Safety: the rectangle Windows suggests, in the message.
            unsafe {
                let r = &*(lparam as *const RECT);
                SetWindowPos(hwnd, std::ptr::null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            Some(0)
        }
        WM_GETMINMAXINFO => {
            // Safety: the window's own DPI, and the structure the message points at.
            unsafe {
                windows_sys::Win32::UI::Shell::DragAcceptFiles(hwnd, 1);
                let dpi = GetDpiForWindow(hwnd).max(96);
                let s = dpi as f64 / 96.0;
                let mut r = RECT { left: 0, top: 0, right: (MIN_SIZE.0 as f64 * s) as i32, bottom: (MIN_SIZE.1 as f64 * s) as i32 };
                AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPEDWINDOW, 0, 0, dpi);
                let info = &mut *(lparam as *mut MINMAXINFO);
                info.ptMinTrackSize = POINT { x: r.right - r.left, y: r.bottom - r.top };
            }
            Some(0)
        }
        // Every top-level window is told when a setting of the system changes; the apps' mode is
        // one ("ImmersiveColorSet"), and reading it again is cheaper than telling which.
        WM_SETTINGCHANGE => {
            with_app(|app| app.view.set_appearance(appearance()));
            None
        }
        WM_SETFOCUS => with_app(|app| app.view.focus(true)).map(|()| 0),
        WM_KILLFOCUS => with_app(|app| app.view.focus(false)).map(|()| 0),
        WM_CHAR | WM_SYSCHAR => with_app(|app| app.typed(wparam as u16, lparam as usize & (1 << 30) != 0)).map(|()| 0),
        WM_DEADCHAR | WM_SYSDEADCHAR => Some(0),
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MBUTTONDOWN | WM_MBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_XBUTTONDOWN | WM_XBUTTONUP => {
            if matches!(message, WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_RBUTTONDOWN) && sheet::current().is_some() {
                // Safety: a click outside the inline page gives the terminal the keyboard.
                unsafe { SetFocus(hwnd) };
            }
            with_app(|app| app.mouse(message, wparam, lparam)).map(|()| 0)
        }
        WM_MOUSELEAVE => with_app(|app| {
            app.tracking = false;
            app.view.pointer(app.view_pointer(), Pointer::Leave, modifiers());
        })
        .map(|()| 0),
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => with_app(|app| app.wheel(message, wparam, lparam)).map(|()| 0),
        WM_TIMER => with_app(|app| app.timer(wparam)).map(|()| 0),
        // Not to DefWindowProc: it would make them the mouse's too.
        WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP => with_app(|app| app.touch(message, wparam)).filter(|&t| t).map(|_| 0),
        WM_POINTERCAPTURECHANGED => {
            with_app(|app| {
                if app.touching.contains(&((wparam & 0xffff) as u32)) {
                    app.cancel_touches();
                }
            });
            None
        }
        DM_POINTERHITTEST => {
            let id = (wparam & 0xffff) as u32;
            let mut kind = 0;
            // Safety: a plain query of the message's pointer.
            if unsafe { GetPointerType(id, &mut kind) } != 0 && kind == PT_TOUCHPAD {
                with_app(|app| app.touchpad.as_ref().map(|t| t.contact(id)));
            }
            None
        }
        WM_NOTICE | WM_PROBE | WM_TOUCHPAD => {
            let done = match message {
                WM_NOTICE => with_app(App::notices),
                WM_PROBE => with_app(App::answer_probes),
                _ => with_app(App::gestures),
            };
            if done.is_none() {
                // Busy: what came waits in its channel for this again.
                // Safety: a message to this window.
                unsafe { PostMessageW(hwnd, message, 0, 0) };
            }
            Some(0)
        }
        WM_IME_SETCONTEXT => {
            // Safety: the message as the window got it, the composition window left out.
            Some(unsafe { DefWindowProcW(hwnd, message, wparam, ime::context_flags(lparam)) })
        }
        WM_IME_STARTCOMPOSITION => with_app(|app| app.ime.place(hwnd)).map(|()| 0),
        WM_IME_COMPOSITION => {
            let (preedit, commit) = ime::composition(hwnd, lparam as u32);
            with_app(|app| {
                app.ime.preedit.clone_from(&preedit);
                app.view.input_method(preedit, commit);
                app.ime.place(hwnd);
            })
            .map(|()| 0)
        }
        WM_IME_ENDCOMPOSITION => with_app(|app| {
            app.ime.preedit.clear();
            app.view.input_method_gone();
        })
        .map(|()| 0),
        _ => None,
    }
}

impl App {
    /// Where the pointer was last seen, logical pixels.
    fn view_pointer(&self) -> (f64, f64) {
        let mut p = POINT::default();
        // Safety: plain queries of the cursor and this window.
        unsafe {
            GetCursorPos(&mut p);
            ScreenToClient(self.hwnd, &mut p);
        }
        (p.x as f64 / self.scale, p.y as f64 / self.scale)
    }
}

fn client_size(hwnd: HWND) -> (u32, u32) {
    let mut r = RECT::default();
    // Safety: a plain query of this window.
    unsafe { GetClientRect(hwnd, &mut r) };
    ((r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32)
}

/// The window, hidden, `DEFAULT_SIZE` at its monitor's scale; and that scale's DPI.
fn create_window() -> Result<(HWND, u32), Box<dyn std::error::Error>> {
    // Safety: a class of this module's procedure, and a window of it; the size set before it
    // shows.
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_IBEAM),
            // The program's icon (build.rs); Windows picks the small one from the same resource.
            hIcon: LoadIconW(instance, 1 as _),
            lpszClassName: CLASS,
            ..std::mem::zeroed()
        };
        RegisterClassExW(&class);
        // A probed window never takes the keyboard: the first ShowWindow does as the starter's
        // STARTUPINFO says, whatever it is asked.
        let style = if probe::probed() { WS_EX_NOACTIVATE } else { 0 };
        let hwnd = CreateWindowExW(
            style,
            CLASS,
            w!("subline-terminal"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            DEFAULT_SIZE.0 as i32,
            DEFAULT_SIZE.1 as i32,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        windows_sys::Win32::UI::Shell::DragAcceptFiles(hwnd, 1);
        let dpi = GetDpiForWindow(hwnd).max(96);
        let s = dpi as f64 / 96.0;
        let mut r = RECT { left: 0, top: 0, right: (DEFAULT_SIZE.0 as f64 * s).round() as i32, bottom: (DEFAULT_SIZE.1 as f64 * s).round() as i32 };
        AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPEDWINDOW, 0, 0, dpi);
        SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, r.right - r.left, r.bottom - r.top, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        // Touches are the terminal's: no rings drawn under them, no press and hold for a right
        // click.
        let off = 0i32;
        for feedback in FEEDBACK_TOUCH_CONTACTVISUALIZATION..=FEEDBACK_GESTURE_PRESSANDTAP {
            SetWindowFeedbackSetting(hwnd, feedback, 0, size_of::<i32>() as u32, (&raw const off).cast());
        }
        Ok((hwnd, dpi))
    }
}

/// The OS's light or dark mode for apps: `AppsUseLightTheme` in the user's personalisation,
/// 0 for dark. Not there (before Windows 10's dark mode): not known.
fn appearance() -> config::Appearance {
    let mut light = 0u32;
    let mut size = size_of::<u32>() as u32;
    // Safety: the names end in NUL, and the value is a DWORD, which `light` has room for.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut light).cast(),
            &mut size,
        )
    };
    match (read, light) {
        (ERROR_SUCCESS, 0) => config::Appearance::Dark,
        (ERROR_SUCCESS, _) => config::Appearance::Light,
        _ => config::Appearance::Unknown,
    }
}

pub fn run(start: Start) -> Result<(), Box<dyn std::error::Error>> {
    let config = config::Config::for_window(appearance());
    // Safety: before any window; a manifest that set it already makes this fail, harmlessly.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let (hwnd, dpi) = create_window()?;
    let scale = dpi as f64 / 96.0;
    let client = client_size(hwnd);
    let renderer = Renderer::new(::windows::Win32::Foundation::HWND(hwnd), client)?;
    let logical = ((client.0 as f64 / scale).round() as u32, (client.1 as f64 / scale).round() as u32);
    let mut view = View::new(start, config, Box::new(view::Daemon), Abilities { primary: Primary::Kept(Kept::default()) }, logical)?;
    view.set_scale(scale);
    view.set_size(logical);
    let (notices, received) = mpsc::channel();
    let (asked, probes) = mpsc::channel();
    let mut app = App {
        pointer: view::PointerShape::Usual,
        hwnd,
        sheet: None,
        resizing: false,
        view,
        renderer,
        ime: ime::Ime::default(),
        scale,
        client,
        notices,
        received,
        probes,
        holds: HashMap::new(),
        next_hold: 0,
        surrogate: None,
        tracking: false,
        touchpad: None,
        panned: (0.0, 0.0),
        touching: Vec::new(),
        closed: false,
    };
    // The view's first connections are read from now.
    app.apply();
    APP.with(|cell| *cell.borrow_mut() = Some(app));
    let at = hwnd as usize;
    // Safety: posting to a window that may have gone is harmless.
    let wake = move || unsafe {
        PostMessageW(at as HWND, WM_TOUCHPAD, 0, 0);
    };
    match touchpad::Touchpad::new(::windows::Win32::Foundation::HWND(hwnd), client, wake) {
        Ok(touchpad) => with_app(|app| app.touchpad = Some(touchpad)),
        Err(err) => {
            eprintln!("subline-terminal: no DirectManipulation, the touchpad scrolls as a wheel: {err}");
            None
        }
    };
    let at = hwnd as usize;
    probe::serve(move |question| {
        if asked.send(question).is_ok() {
            // Safety: posting to a window that may have gone is harmless.
            unsafe { PostMessageW(at as HWND, WM_PROBE, 0, 0) };
        }
    });
    // Safety: the window's timers, and showing it.
    unsafe {
        SetTimer(hwnd, TICK, view::TICK.as_millis() as u32, None);
        SetTimer(hwnd, BLINK, view::BLINK.as_millis() as u32, None);
        if probe::probed() {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            SetWindowPos(hwnd, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        } else {
            ShowWindow(hwnd, SW_SHOWNORMAL);
        }
    }
    with_app(|_| {});
    let mut closing = false;
    // Safety: the thread's message loop; the window is destroyed once, when the view is done.
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            let keys = matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP);
            if keys
                && let Some(sheet) = sheet::current()
                && (msg.hwnd != hwnd || sheet.modal())
            {
                if msg.message == WM_KEYDOWN && sheet::dismiss(msg.wParam as u16) {
                    sheet.close();
                } else {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            } else if !(keys && msg.hwnd == hwnd && key_message(&msg)) {
                DispatchMessageW(&msg);
            }
            if !closing && with_app(|app| app.closed).unwrap_or(false) {
                closing = true;
                drop(with_app(|app| app.sheet.take()));
                DestroyWindow(hwnd);
            }
        }
    }
    APP.with(|cell| cell.borrow_mut().take());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, Opening, frame_attributes, opening};

    #[test]
    fn the_title_bar_takes_the_themes_background_and_foreground() {
        let mocha = ([0x1e as f32 / 255.0, 0x1e as f32 / 255.0, 0x2e as f32 / 255.0], [0xcd as f32 / 255.0, 0xd6 as f32 / 255.0, 0xf4 as f32 / 255.0]);
        assert_eq!(frame_attributes(mocha), [(DWMWA_USE_IMMERSIVE_DARK_MODE, 1), (DWMWA_CAPTION_COLOR, 0x2e1e1e), (DWMWA_TEXT_COLOR, 0xf4d6cd)]);
        let light = ([1.0, 1.0, 1.0], [0.2, 0.2, 0.2]);
        assert_eq!(frame_attributes(light)[0], (DWMWA_USE_IMMERSIVE_DARK_MODE, 0));
    }

    #[test]
    fn only_addresses_go_to_the_shell_and_files_are_never_run() {
        let path = |p: &str| Some(Opening::Path(p.into()));
        assert_eq!(opening("https://example.com/a?b"), Some(Opening::Address("https://example.com/a?b".into())));
        assert_eq!(opening("HTTP://x.org"), Some(Opening::Address("HTTP://x.org".into())));
        assert_eq!(opening("mailto:a@b.c"), Some(Opening::Address("mailto:a@b.c".into())));
        assert_eq!(opening(r"C:\Users\a\a.bat"), path(r"C:\Users\a\a.bat"));
        assert_eq!(opening("file:///C:/x.exe"), path(r"C:\x.exe"));
        assert_eq!(opening("file://localhost/C:/My%20Files/a.txt"), path(r"C:\My Files\a.txt"));
        assert_eq!(opening("file://server/share/a.txt"), path(r"\\server\share\a.txt"));
        for never in ["ftp://x.org", "ms-settings:display", "calc.exe", r"..\a.bat", r"\a.bat", "file:///x", "file:///C:/%zz", "javascript:1", "C:a.bat"] {
            assert_eq!(opening(never), None, "{never}");
        }
    }
}
