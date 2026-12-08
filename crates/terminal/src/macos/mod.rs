//! The windows on macOS: AppKit through objc2 for each window and its input (the view is the
//! input method's client itself), Metal for drawing. One process keeps every window, each with
//! its view (`crate::view`) and its connection to the daemon; it hands each window's input to
//! its view and does what that view asks. Everything runs on the main thread; the daemon's
//! notices and the timers come to it through the main dispatch queue.
//!
//! `subline-terminal` run while the app is up hands its window to it (`app.sock` by the daemon's
//! socket) with the folder and the environment it was run in, and ends.

mod keyboard;
mod menu;
mod notify;
mod probe;
mod render;
mod view;

use std::{
    cell::RefCell,
    collections::BTreeMap,
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    time::Duration,
};

use dispatch2::{DispatchQueue, DispatchTime};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, ProtocolObject},
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSBackingStoreType, NSMenuItem, NSPasteboard, NSPasteboardTypeString, NSWindow,
    NSWindowButton, NSWindowDelegate, NSWindowStyleMask, NSWindowTitleVisibility, NSWorkspace,
};
use objc2_foundation::{NSArray, NSDictionary, NSNotification, NSNumber, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL, NSUserDefaults};
use serde::{Deserialize, Serialize};
use subline_terminal_proto::{self as proto, Notice};

use crate::{
    Start, config, lang,
    view::{self as core, Effect, View},
};
use render::Renderer;
use view::TermView;

const DEFAULT_SIZE: (u32, u32) = (900, 560);
/// The windows to open as well when a new install takes the app's place: each one's `ARGS`, a
/// JSON array of arrays.
const REOPEN: &str = "SUBLINE_TERMINAL_REOPEN";

/// A window asked of the app: `subline-terminal WORDS`, run in `cwd` with `env`.
#[derive(Serialize, Deserialize)]
struct Open {
    words: Vec<String>,
    cwd: Option<PathBuf>,
    env: Vec<Vec<u8>>,
}

pub struct Window {
    pub view: View,
    ns: Retained<NSWindow>,
    content: Retained<TermView>,
    renderer: Renderer,
    /// What this window last put on the clipboard.
    copied: Option<String>,
    /// A frame is due to animate what moves.
    animating: bool,
    _delegate: Retained<WindowDelegate>,
}

pub struct App {
    windows: BTreeMap<u64, Window>,
    next: u64,
    /// What was last selected in any window: a middle click pastes it (macOS has no primary
    /// selection).
    primary: Option<String>,
    /// The window to open once launching is done, unless the app was launched to open files.
    pending: Option<Start>,
    mtm: MainThreadMarker,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` on the app, then does what the views asked. AppKit may call back into a view while
/// the app is busy (a window resized as its title changes): then `f` waits its turn on the main
/// queue.
pub fn app(f: impl FnOnce(&mut App) + Send + 'static) {
    let ran = APP.with(|cell| {
        let Ok(mut slot) = cell.try_borrow_mut() else { return Err(f) };
        if let Some(app) = slot.as_mut() {
            f(app);
            app.apply_all();
        }
        Ok(())
    });
    if let Err(f) = ran {
        DispatchQueue::main().exec_async(move || app(f));
    }
}

/// `f` on the window `id`, while it is open.
pub fn window(id: u64, f: impl FnOnce(&mut Window) + Send + 'static) {
    app(move |app| {
        if let Some(w) = app.windows.get_mut(&id) {
            f(w);
        }
    });
}

/// Whether window `id` takes `key` with `m` as its own; true while the app is busy, and the key
/// waits its turn.
pub fn takes_key(id: u64, key: crate::keys::Keysym, m: &crate::keys::Modifiers) -> bool {
    APP.with(|cell| match cell.try_borrow() {
        Ok(slot) => slot.as_ref().and_then(|app| app.windows.get(&id)).is_some_and(|w| w.view.takes_key(key, m)),
        Err(_) => true,
    })
}

/// `f` on the app after `delay`.
fn after(delay: Duration, f: impl FnOnce(&mut App) + Send + 'static) {
    let when = DispatchTime::try_from(delay).unwrap_or(DispatchTime::NOW);
    let _ = DispatchQueue::main().after(when, move || app(f));
}

impl App {
    fn launched(&mut self) {
        let Some(start) = self.pending.take() else { return };
        if let Err(err) = self.open(start, None, None) {
            eprintln!("subline-terminal: {err}");
            if self.windows.is_empty() {
                NSApplication::sharedApplication(self.mtm).terminate(None);
            }
        }
    }

    /// The app quits (⌘Q): every window's layout is kept in one batch, in the order the windows
    /// opened, for the next window opened as the settings' `start = recent` says to open again,
    /// each in a window of its own.
    fn quit(&mut self) {
        let batch = View::closing_together(self.windows.values().map(|w| &w.view));
        if let Some(w) = self.windows.values_mut().find(|w| !w.view.exited()) {
            w.view.keep_layouts(batch);
        }
        for w in self.windows.values_mut() {
            w.view.leave();
        }
    }

    /// Files opened with the app (a script double-clicked in the Finder): each runs in a window
    /// of its own, in its folder.
    fn open_files(&mut self, paths: Vec<PathBuf>) {
        self.pending = None;
        for path in paths {
            let (command, cwd) = script(&path, is_executable(&path));
            if let Err(err) = self.open(Start::Run { name: None, command }, cwd, None) {
                eprintln!("subline-terminal: {}: {err}", path.display());
            }
        }
    }

    fn apply_all(&mut self) {
        let ids: Vec<u64> = self.windows.keys().copied().collect();
        for id in ids {
            self.apply(id);
        }
    }

    /// Does what the window's view asked, until it asks nothing more; one frame for all the
    /// redraws.
    fn apply(&mut self, id: u64) {
        let mut redraw = false;
        loop {
            let Some(w) = self.windows.get_mut(&id) else { return };
            w.titlebar();
            let effects = w.view.effects();
            if effects.is_empty() {
                break;
            }
            for effect in effects {
                match effect {
                    Effect::Redraw => redraw = true,
                    other => self.effect(id, other),
                }
            }
            if redraw && let Some(w) = self.windows.get_mut(&id) {
                redraw = false;
                w.draw();
            }
        }
        let Some(w) = self.windows.get_mut(&id) else { return };
        if w.view.exited() {
            w.ns.close();
        }
        if w.view.moving() && !w.animating {
            w.animating = true;
            after(Duration::from_millis(8), move |app| {
                if let Some(w) = app.windows.get_mut(&id) {
                    w.animating = false;
                    if w.view.animate(std::time::Instant::now()) {
                        w.draw();
                    }
                }
            });
        }
    }

    fn effect(&mut self, id: u64, effect: Effect) {
        match effect {
            Effect::Primary(text) => return self.primary = Some(text),
            Effect::Paste(core::Selection::Primary) => {
                if let (Some(text), Some(w)) = (self.primary.clone(), self.windows.get_mut(&id)) {
                    w.view.paste(text);
                }
                return;
            }
            Effect::NewWindow { args, cwd } => {
                let words: Vec<&str> = args.iter().map(String::as_str).collect();
                if let Some(start) = crate::window(&words)
                    && let Err(err) = self.open(start, cwd, None)
                {
                    eprintln!("subline-terminal: {err}");
                }
                return;
            }
            Effect::Become(exe, args) => return self.become_(id, exe, args),
            _ => {}
        }
        let Some(w) = self.windows.get_mut(&id) else { return };
        match effect {
            Effect::Redraw => w.draw(),
            Effect::Title(title) => w.ns.setTitle(&NSString::from_str(&title)),
            Effect::Clipboard(text) => {
                let board = NSPasteboard::generalPasteboard();
                board.clearContents();
                // Safety: the pasteboard type is AppKit's constant.
                board.setString_forType(&NSString::from_str(&text), unsafe { NSPasteboardTypeString });
                w.copied = Some(text);
            }
            Effect::Paste(_) => {
                // Safety: the pasteboard type is AppKit's constant.
                let text = NSPasteboard::generalPasteboard().stringForType(unsafe { NSPasteboardTypeString });
                if let Some(text) = text {
                    w.view.paste(text.to_string());
                }
            }
            Effect::Open(target) => open(&target),
            Effect::Notify { title, body } => notify::post(&title, &body, id),
            Effect::ImeCursor(rect) => w.content.set_cursor(rect),
            Effect::DiscardComposing => w.content.discard_composing(),
            Effect::MoveWindow => {
                if let Some(event) = NSApplication::sharedApplication(self.mtm).currentEvent() {
                    if event.clickCount() == 2 { w.title_pressed_twice() } else { w.ns.performWindowDragWithEvent(&event) }
                }
            }
            Effect::Listen(link, reader) => listen(link, reader, id),
            Effect::ForgetGlyphs => w.renderer.forget_glyphs(),
            Effect::Resized => w.layer_size(),
            Effect::Menu => menu::build(self.mtm, w.view.keymap()),
            Effect::Pointer(shape) => w.content.set_pointer(shape),
            Effect::Hold { id: finger, hold, after: delay } => after(delay, move |app| {
                if let Some(w) = app.windows.get_mut(&id) {
                    w.view.hold_elapsed(finger, hold);
                }
            }),
            Effect::Primary(_) | Effect::NewWindow { .. } | Effect::Become(..) => {}
        }
    }

    /// Window `id` in front, the app too.
    fn bring(&mut self, id: u64) {
        if let Some(w) = self.windows.get(&id) {
            w.ns.makeKeyAndOrderFront(None);
            #[allow(deprecated)]
            NSApplication::sharedApplication(self.mtm).activateIgnoringOtherApps(true);
        }
    }

    /// A new install takes the app's place: it opens window `id` with `args`, and the others
    /// again as they are, and this app ends. It is a new process: AppKit exec'd in place has
    /// died later in the system's own services (EXC_GUARD on a mach port).
    fn become_(&mut self, id: u64, exe: PathBuf, args: Vec<String>) {
        use std::os::unix::process::CommandExt;
        let others: Vec<Vec<String>> = self.windows.iter().filter(|(other, _)| **other != id).map(|(_, w)| w.view.reopen_args()).collect();
        // The new app is not to hand its windows over to this one.
        if let Ok(path) = app_socket() {
            let _ = std::fs::remove_file(path);
        }
        let mut new = std::process::Command::new(&exe);
        new.args(&args).env(REOPEN, serde_json::to_string(&others).unwrap_or_default()).stdin(std::process::Stdio::null());
        // Safety: setsid is async-signal-safe and only changes the child.
        unsafe {
            new.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        match new.spawn() {
            Ok(_) => {
                eprintln!("subline-terminal: {} takes over", exe.display());
                std::process::exit(0);
            }
            Err(err) => {
                eprintln!("subline-terminal: could not start {}: {err}", exe.display());
                if let Ok(path) = app_socket()
                    && let Claim::App(Some(listener)) = claim_at(&path, || false)
                {
                    serve(listener);
                }
                for w in self.windows.values_mut() {
                    w.view.reconnect();
                }
            }
        }
    }

    /// A window on a new connection to the daemon: `start` in it, new sessions in `cwd` with
    /// `env` (the program's own when not given).
    fn open(&mut self, start: Start, cwd: Option<PathBuf>, env: Option<Vec<Vec<u8>>>) -> Result<(), Box<dyn std::error::Error>> {
        let mtm = self.mtm;
        let (config, warnings) = config::Config::load();
        for w in &warnings {
            eprintln!("subline-terminal: {}: {w}", config::path().display());
        }
        let start = start.as_set(&config.start);
        lang::set(lang::resolve(&config.language));
        menu::build(mtm, &config.keys);
        config.for_sessions();

        let id = self.next;
        self.next += 1;
        let frame = NSRect::new(NSPoint::new(200.0, 200.0), NSSize::new(DEFAULT_SIZE.0 as f64, DEFAULT_SIZE.1 as f64));
        // Safety: a new window, kept by the app.
        let ns = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                frame,
                NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Resizable | NSWindowStyleMask::Miniaturizable,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        // Safety: the app keeps the window; closing it only orders it out.
        unsafe { ns.setReleasedWhenClosed(false) };
        ns.setTitle(&NSString::from_str("subline-terminal"));
        ns.setMinSize(NSSize::new(200.0, 120.0));
        let delegate = WindowDelegate::new(mtm, id);
        ns.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        let content = TermView::new(mtm, frame, id);
        ns.setContentView(Some(&content));
        ns.makeFirstResponder(Some(&content));
        let renderer = Renderer::new()?;
        if let Some(layer) = content.metal_layer() {
            layer.setDevice(Some(&renderer.device));
        }
        let mut view = View::new(start, config, Box::new(core::Daemon), DEFAULT_SIZE)?;
        if let Some(env) = env {
            view.set_env(env);
        }
        // An app opened from the Dock or Finder, or a window asked from a key of the window
        // manager's, is in /: its sessions start at home, as Terminal's do.
        let at_root = |d: &PathBuf| d.parent().is_none();
        let home = || std::env::var_os("HOME").map(PathBuf::from);
        let cwd = cwd.or_else(|| std::env::current_dir().ok()).map(|d| if at_root(&d) { home().unwrap_or(d) } else { d });
        if let Some(cwd) = cwd {
            view.set_cwd(cwd);
        }
        view.set_scale(ns.backingScaleFactor());

        // Each window below and right of the one before, as Terminal does.
        match self.windows.values().next_back() {
            Some(last) => {
                let corner = last.ns.frame();
                let top_left = NSPoint::new(corner.origin.x, corner.origin.y + corner.size.height);
                ns.cascadeTopLeftFromPoint(ns.cascadeTopLeftFromPoint(top_left));
            }
            None => ns.center(),
        }
        let mut w = Window { view, ns: ns.clone(), content, renderer, copied: None, animating: false, _delegate: delegate };
        w.titlebar();
        let size = w.content.frame().size;
        w.layer_size();
        w.view.set_size((size.width as u32, size.height as u32));
        self.windows.insert(id, w);
        if probe::probed() {
            ns.orderBack(None);
        } else {
            ns.makeKeyAndOrderFront(None);
            #[allow(deprecated)]
            NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        }
        Ok(())
    }
}

impl Window {
    /// The topbar, while it is shown, is the window's title bar: the system's is see-through
    /// over it, and the window's buttons have the bar's left. A full screen window has none.
    fn titlebar(&mut self) {
        let mask = self.ns.styleMask();
        let merged = self.view.has_topbar();
        if mask.contains(NSWindowStyleMask::FullSizeContentView) != merged {
            self.ns.setStyleMask(if merged { mask | NSWindowStyleMask::FullSizeContentView } else { mask - NSWindowStyleMask::FullSizeContentView });
            self.ns.setTitlebarAppearsTransparent(merged);
            self.ns.setTitleVisibility(if merged { NSWindowTitleVisibility::Hidden } else { NSWindowTitleVisibility::Visible });
        }
        let buttons = || {
            let first = self.ns.standardWindowButton(NSWindowButton::CloseButton)?.frame();
            let last = self.ns.standardWindowButton(NSWindowButton::ZoomButton)?.frame();
            Some(last.origin.x + last.size.width + first.origin.x)
        };
        let lead = (merged && !mask.contains(NSWindowStyleMask::FullScreen)).then(|| buttons().unwrap_or(0.0));
        self.view.set_title_lead(lead);
    }

    /// What the system does for a title bar pressed twice, as its settings say.
    fn title_pressed_twice(&self) {
        let action = NSUserDefaults::standardUserDefaults().stringForKey(&NSString::from_str("AppleActionOnDoubleClick")).map(|s| s.to_string());
        match action.as_deref() {
            Some("None") => {}
            Some("Minimize") => self.ns.performMiniaturize(None),
            _ => self.ns.performZoom(None),
        }
    }

    /// The layer's pixels follow the view's size and the window's scale.
    fn layer_size(&mut self) {
        let Some(layer) = self.content.metal_layer() else { return };
        let (w, h) = self.view.buffer_size();
        layer.setContentsScale(self.ns.backingScaleFactor());
        layer.setDrawableSize(objc2_core_foundation::CGSize::new(w.max(1) as f64, h.max(1) as f64));
    }

    /// The frame as it would be drawn now, as a PNG.
    fn snapshot(&mut self, path: &str) -> Result<(), Box<dyn std::error::Error>> {
        let size = self.view.buffer_size();
        let view = &mut self.view;
        let pixels = self.renderer.snapshot(size, |atlas, texture| view.frame(atlas, texture)).ok_or("nothing drawn")?;
        let mut png = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path)?), size.0 as u32, size.1 as u32);
        png.set_color(png::ColorType::Rgba);
        png.write_header()?.write_image_data(&pixels)?;
        Ok(())
    }

    fn draw(&mut self) {
        let Some(layer) = self.content.metal_layer() else { return };
        let size = self.view.buffer_size();
        let view = &mut self.view;
        self.renderer.draw(&layer, size, |atlas, texture| view.frame(atlas, texture));
    }
}

/// A program of the desktop's, waited for on a thread of its own.
fn spawn(command: &mut std::process::Command) {
    if let Ok(mut child) = command.spawn() {
        std::thread::spawn(move || child.wait());
    }
}

/// A link in the browser it is for; a file in the text editor (`open` would take a .toml to
/// Xcode).
fn open(target: &str) {
    if target.starts_with('/') {
        spawn(std::process::Command::new("open").args(["-t", target]));
    } else if let Some(url) = NSURL::URLWithString(&NSString::from_str(target)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

/// The daemon's notices on window `id`'s connection `link`, read on a thread of their own and
/// handed to the main thread; the end of them when the connection closed or the daemon went (an
/// upgrade).
fn listen(link: core::LinkId, mut reader: UnixStream, id: u64) {
    std::thread::spawn(move || {
        while let Ok(Some(notice)) = proto::read::<Notice>(&mut reader) {
            DispatchQueue::main().exec_async(move || window(id, move |w| w.view.notice(link, notice)));
        }
        DispatchQueue::main().exec_async(move || window(id, move |w| w.view.link_ended(link)));
    });
}

fn tick(app_: &mut App) {
    app_.windows.values_mut().for_each(|w| w.view.tick());
    after(core::TICK, tick);
}

fn blink(app_: &mut App) {
    app_.windows.values_mut().for_each(|w| w.view.blink());
    after(core::BLINK, blink);
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; Delegate does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SublineTerminalAppDelegate"]
    struct AppDelegate;

    unsafe impl NSObjectProtocol for AppDelegate {}

    unsafe impl NSApplicationDelegate for AppDelegate {
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn should_terminate_after_last_window_closed(&self, _: &NSApplication) -> bool {
            true
        }

        // At launch the files come before this, so the window asked for at launch waits for it.
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _: &NSNotification) {
            app(App::launched);
        }

        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _: &NSNotification) {
            app(App::quit);
        }

        #[unsafe(method(application:openURLs:))]
        fn open_urls(&self, _: &NSApplication, urls: &NSArray<NSURL>) {
            let paths: Vec<PathBuf> = urls.iter().filter_map(|url| url.to_file_path()).collect();
            app(move |app| app.open_files(paths));
        }
    }

    impl AppDelegate {
        // An item of the terminal's in the menu bar: the window in front does it.
        #[unsafe(method(menuAction:))]
        fn menu_action(&self, item: &NSMenuItem) {
            if let Some(action) = menu::chosen(self.mtm(), item) {
                app(move |app| {
                    if let Some(w) = app.windows.values_mut().find(|w| w.ns.isKeyWindow()) {
                        w.view.act(action);
                    }
                });
            }
        }
    }
);

impl AppDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        // Safety: NSObject's init.
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; WindowDelegate does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SublineTerminalWindowDelegate"]
    #[ivars = u64]
    struct WindowDelegate;

    unsafe impl NSObjectProtocol for WindowDelegate {}

    unsafe impl NSWindowDelegate for WindowDelegate {
        #[unsafe(method(windowDidBecomeKey:))]
        fn did_become_key(&self, _: &NSNotification) {
            window(*self.ivars(), |w| w.view.focus(true));
        }

        #[unsafe(method(windowDidResignKey:))]
        fn did_resign_key(&self, _: &NSNotification) {
            window(*self.ivars(), |w| w.view.focus(false));
        }

        #[unsafe(method(windowDidEnterFullScreen:))]
        fn did_enter_full_screen(&self, _: &NSNotification) {
            window(*self.ivars(), |_| {});
        }

        #[unsafe(method(windowDidExitFullScreen:))]
        fn did_exit_full_screen(&self, _: &NSNotification) {
            window(*self.ivars(), |_| {});
        }

        #[unsafe(method(windowWillClose:))]
        fn will_close(&self, _: &NSNotification) {
            let id = *self.ivars();
            app(move |app| {
                if let Some(mut w) = app.windows.remove(&id)
                    && !w.view.exited()
                {
                    w.view.close();
                }
            });
        }
    }
);

impl WindowDelegate {
    fn new(mtm: MainThreadMarker, id: u64) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(id);
        // Safety: NSObject's init.
        unsafe { msg_send![super(this), init] }
    }
}

/// The windows `REOPEN` names: JSON, or one a line and tab-separated as builds before wrote it.
fn reopened(text: &str) -> Vec<Vec<String>> {
    serde_json::from_str(text).unwrap_or_else(|_| text.lines().filter(|l| !l.is_empty()).map(|l| l.split('\t').map(str::to_owned).collect()).collect())
}

/// The words that open `start`'s window.
fn words(start: &Start) -> Vec<String> {
    match start {
        // Each the app's settings choose.
        Start::Chosen | Start::Recent => vec![],
        Start::Pick => vec!["pick".into()],
        Start::New(None) => vec!["new".into()],
        Start::New(Some(name)) => vec!["new".into(), name.clone()],
        Start::Attach(name) => vec!["attach".into(), name.clone()],
        Start::Run { name, command } => {
            let name = name.iter().flat_map(|name| ["--name".to_owned(), name.clone()]);
            ["run".to_owned()].into_iter().chain(name).chain(["--".to_owned()]).chain(command.iter().cloned()).collect()
        }
        Start::Restore(layout) => crate::panes::write_args(layout),
    }
}

/// What runs an opened script, and where: the script itself when it can be run, else the shell its
/// name says, in the script's folder.
fn script(path: &Path, executable: bool) -> (Vec<String>, Option<PathBuf>) {
    let file = path.to_string_lossy().into_owned();
    let command = match (executable, path.extension().and_then(|e| e.to_str())) {
        (true, _) => vec![file],
        (false, Some(shell @ ("bash" | "zsh" | "ksh" | "csh" | "tcsh"))) => vec![shell.to_owned(), file],
        (false, _) => vec!["sh".to_owned(), file],
    };
    (command, path.parent().map(Path::to_path_buf))
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

fn app_socket() -> std::io::Result<PathBuf> {
    Ok(proto::socket_dir()?.join("app.sock"))
}

/// The window to the app already up, when there is one; false when there is none.
fn hand_over(path: &Path, start: &Start) -> bool {
    let Ok(mut stream) = UnixStream::connect(path) else { return false };
    use std::os::unix::ffi::OsStrExt;
    let env = std::env::vars_os().map(|(k, v)| [k.as_bytes(), b"=", v.as_bytes()].concat()).collect();
    let open = Open { words: words(start), cwd: std::env::current_dir().ok(), env };
    proto::write(&mut stream, &open).is_ok()
}

enum Claim {
    HandedOver,
    App(Option<UnixListener>),
}

/// This process becomes the app, its socket bound before any window opens, or it hands its window
/// to the app already up.
fn claim(start: &Start) -> Claim {
    let Ok(path) = app_socket() else { return Claim::App(None) };
    claim_at(&path, || hand_over(&path, start))
}

/// Of processes started together, one binds and the others find it bound: the check and the bind
/// are one step under a lock beside the socket.
fn claim_at(path: &Path, hand_over: impl FnOnce() -> bool) -> Claim {
    use std::os::fd::AsRawFd;
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path.with_extension("lock"));
    if let Ok(file) = &lock {
        // Safety: a descriptor of our own; the lock goes when the file is dropped.
        unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) };
    }
    if hand_over() {
        return Claim::HandedOver;
    }
    let _ = std::fs::remove_file(path);
    Claim::App(UnixListener::bind(path).ok())
}

/// Windows other `subline-terminal`s hand over, opened as they come.
fn serve(listener: UnixListener) {
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let Ok(Some(open)) = proto::read::<Open>(&mut stream) else { continue };
            DispatchQueue::main().exec_async(move || {
                app(move |app| {
                    let words: Vec<&str> = open.words.iter().map(String::as_str).collect();
                    let Some(start) = crate::window(&words) else { return };
                    if let Err(err) = app.open(start, open.cwd, Some(open.env)) {
                        eprintln!("subline-terminal: {err}");
                    }
                })
            });
        }
    });
}

/// Where the app's own messages go when it has no terminal to say them in (opened from the
/// Finder or the Dock): `terminal.log` beside the daemon's socket, a panic's backtrace too.
fn log_to_file() {
    // Safety: isatty only looks at the descriptor.
    if unsafe { libc::isatty(2) } == 1 {
        return;
    }
    let Ok(file) = proto::terminal_log() else { return };
    use std::os::fd::AsRawFd;
    // Safety: both descriptors are open; 2 is replaced by the file.
    unsafe { libc::dup2(file.as_raw_fd(), 2) };
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        default(info);
        eprintln!("{}", std::backtrace::Backtrace::force_capture());
    }));
    let args: Vec<String> = std::env::args().skip(1).collect();
    eprintln!("subline-terminal: started {}, pid {}, {args:?}", local_time(), std::process::id());
}

fn local_time() -> String {
    let mut buf = [0u8; 32];
    // Safety: a time_t and a tm of our own, and strftime writes within the buffer it is given.
    let n = unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        libc::strftime(buf.as_mut_ptr().cast(), buf.len(), c"%Y-%m-%d %H:%M:%S".as_ptr(), &tm)
    };
    String::from_utf8_lossy(&buf[..n]).into_owned()
}

pub fn run(start: Start) -> Result<(), Box<dyn std::error::Error>> {
    let listener = match claim(&start) {
        Claim::HandedOver => return Ok(()),
        Claim::App(listener) => listener,
    };
    log_to_file();
    let reopen = reopened(&std::env::var(REOPEN).unwrap_or_default());
    // Safety: no other thread has started yet.
    unsafe { std::env::remove_var(REOPEN) };
    let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;

    // Held keys repeat, rather than offering accented letters.
    let defaults = NSUserDefaults::standardUserDefaults();
    let off = NSNumber::new_bool(false);
    let key = NSString::from_str("ApplePressAndHoldEnabled");
    // Safety: a dictionary of a string to a number, as registerDefaults: takes.
    unsafe { defaults.registerDefaults(&NSDictionary::from_slices(&[&*key], &[&*off as &objc2::runtime::AnyObject])) };

    let ns_app = NSApplication::sharedApplication(mtm);
    ns_app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let delegate = AppDelegate::new(mtm);
    ns_app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    menu::build(mtm, &crate::bindings::Keymap::default());
    NSWindow::setAllowsAutomaticWindowTabbing(false, mtm);

    // A bare start is what the Finder and the Dock launch with, files to open or not: its window
    // waits for launching to finish (App::launched).
    let (now, pending) = match start {
        Start::Chosen if reopen.is_empty() => (None, Some(Start::Chosen)),
        start => (Some(start), None),
    };
    APP.with(|cell| *cell.borrow_mut() = Some(App { windows: BTreeMap::new(), next: 0, primary: None, pending, mtm }));
    let opened = APP.with(|cell| {
        let mut slot = cell.borrow_mut();
        let app = slot.as_mut().expect("the app");
        let first = now.map_or(Ok(()), |start| app.open(start, None, None));
        for words in &reopen {
            let words: Vec<&str> = words.iter().map(String::as_str).collect();
            if let Some(start) = crate::window(&words)
                && let Err(err) = app.open(start, None, None)
            {
                eprintln!("subline-terminal: {err}");
            }
        }
        first
    });
    opened?;
    app(|_| {});
    if let Some(listener) = listener {
        serve(listener);
    }
    probe::listen();
    notify::listen(mtm);
    after(core::TICK, tick);
    after(core::BLINK, blink);
    ns_app.run();
    drop(delegate);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_opened_script_runs_in_its_folder() {
        let (command, cwd) = script(Path::new("/a/b/build.command"), true);
        assert_eq!((command, cwd), (vec!["/a/b/build.command".to_owned()], Some(PathBuf::from("/a/b"))));
    }

    #[test]
    fn a_script_that_cannot_be_run_goes_to_the_shell_its_name_says() {
        let run = |name: &str| script(Path::new(name), false).0;
        assert_eq!(run("/x/a.zsh"), ["zsh", "/x/a.zsh"]);
        assert_eq!(run("/x/a.bash"), ["bash", "/x/a.bash"]);
        assert_eq!(run("/x/a.tcsh"), ["tcsh", "/x/a.tcsh"]);
        assert_eq!(run("/x/a.sh"), ["sh", "/x/a.sh"]);
        assert_eq!(run("/x/a.command"), ["sh", "/x/a.command"]);
    }

    #[test]
    fn the_windows_to_open_again_are_json_and_the_old_form_is_still_read() {
        let windows = vec![vec!["restore".to_owned(), "bsp".into(), "pane".into(), "a\tb\nc".into()], vec!["attach".into(), "x".into()]];
        assert_eq!(reopened(&serde_json::to_string(&windows).unwrap()), windows, "a name with a tab and a newline");
        assert_eq!(reopened("attach\tx\npick\n"), [vec!["attach".to_owned(), "x".into()], vec!["pick".into()]]);
        assert!(reopened("").is_empty());
    }

    #[test]
    fn of_processes_started_together_one_becomes_the_app() {
        let dir = std::env::temp_dir().join(format!("subline-terminal-claim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("app.sock");
        let claims: Vec<Claim> = (0..8)
            .map(|_| {
                let path = path.clone();
                std::thread::spawn(move || claim_at(&path, || UnixStream::connect(&path).is_ok()))
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|t| t.join().unwrap())
            .collect();
        let apps = claims.iter().filter(|c| matches!(c, Claim::App(Some(_)))).count();
        let handed = claims.iter().filter(|c| matches!(c, Claim::HandedOver)).count();
        assert_eq!((apps, handed), (1, 7));
        drop(claims);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
