//! The window on macOS: AppKit through objc2 for the window and its input (the view is the
//! input method's client itself), Metal for drawing. It hands the input to the view and does
//! what the view asks. Everything runs on the main thread; the daemon's notices and the timers
//! come to it through the main dispatch queue.

mod keyboard;
mod probe;
mod render;
mod view;

use std::{cell::RefCell, os::unix::net::UnixStream, time::Duration};

use dispatch2::{DispatchQueue, DispatchTime};
use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSBackingStoreType, NSMenu, NSMenuItem, NSPasteboard, NSPasteboardTypeString,
    NSWindow, NSWindowDelegate, NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{NSDictionary, NSNotification, NSNumber, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL, NSUserDefaults};
use subline_terminal_proto::{self as proto, Notice};

use crate::{
    Start, config, lang,
    view::{self as core, Effect, View},
};
use render::Renderer;
use view::TermView;

const DEFAULT_SIZE: (u32, u32) = (900, 560);

pub struct App {
    pub view: View,
    window: Retained<NSWindow>,
    content: Retained<TermView>,
    renderer: Renderer,
    /// What was last selected here: a middle click pastes it (macOS has no primary selection).
    primary: Option<String>,
    /// What this window last put on the clipboard.
    copied: Option<String>,
    /// A frame is due to animate what moves.
    animating: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` on the app, then does what the view asked. AppKit may call back into the view while
/// the app is busy (a window resized as its title changes): then `f` waits its turn on the main
/// queue.
pub fn app(f: impl FnOnce(&mut App) + Send + 'static) {
    let ran = APP.with(|cell| {
        let Ok(mut slot) = cell.try_borrow_mut() else { return Err(f) };
        if let Some(app) = slot.as_mut() {
            f(app);
            app.apply();
        }
        Ok(())
    });
    if let Err(f) = ran {
        DispatchQueue::main().exec_async(move || app(f));
    }
}

/// `f` on the app after `delay`.
fn after(delay: Duration, f: impl FnOnce(&mut App) + Send + 'static) {
    let when = DispatchTime::try_from(delay).unwrap_or(DispatchTime::NOW);
    let _ = DispatchQueue::main().after(when, move || app(f));
}

impl App {
    /// Does what the view asked, until it asks nothing more; one frame for all the redraws.
    fn apply(&mut self) {
        let mut redraw = false;
        loop {
            let effects = self.view.effects();
            if effects.is_empty() {
                break;
            }
            for effect in effects {
                match effect {
                    Effect::Redraw => redraw = true,
                    other => self.effect(other),
                }
            }
            if redraw {
                redraw = false;
                self.draw();
            }
        }
        if self.view.exited() {
            self.window.close();
        }
        if self.view.moving() && !self.animating {
            self.animating = true;
            after(Duration::from_millis(8), App::animate);
        }
    }

    fn animate(&mut self) {
        self.animating = false;
        if self.view.animate(std::time::Instant::now()) {
            self.draw();
        }
    }

    fn effect(&mut self, effect: Effect) {
        match effect {
            Effect::Redraw => self.draw(),
            Effect::Title(title) => self.window.setTitle(&NSString::from_str(&title)),
            Effect::Clipboard(text) => {
                let board = NSPasteboard::generalPasteboard();
                board.clearContents();
                // Safety: the pasteboard type is AppKit's constant.
                board.setString_forType(&NSString::from_str(&text), unsafe { NSPasteboardTypeString });
                self.copied = Some(text);
            }
            Effect::Primary(text) => self.primary = Some(text),
            Effect::Paste(core::Selection::Clipboard) => {
                // Safety: the pasteboard type is AppKit's constant.
                let text = NSPasteboard::generalPasteboard().stringForType(unsafe { NSPasteboardTypeString });
                if let Some(text) = text {
                    self.view.paste(text.to_string());
                }
            }
            Effect::Paste(core::Selection::Primary) => {
                if let Some(text) = self.primary.clone() {
                    self.view.paste(text);
                }
            }
            Effect::Open(target) => open(&target),
            Effect::Notify { title, body } => notify(&title, &body),
            Effect::ImeCursor(rect) => self.content.set_cursor(rect),
            Effect::MoveWindow => {
                if let Some(event) = NSApplication::sharedApplication(MainThreadMarker::from(&*self.window)).currentEvent() {
                    self.window.performWindowDragWithEvent(&event);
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
            Effect::Listen(reader) => listen(reader),
            Effect::ForgetGlyphs => self.renderer.forget_glyphs(),
            Effect::Resized => self.layer_size(),
            Effect::Hold { id, hold, after: delay } => after(delay, move |app| app.view.hold_elapsed(id, hold)),
        }
    }

    /// The layer's pixels follow the view's size and the window's scale.
    fn layer_size(&mut self) {
        let Some(layer) = self.content.metal_layer() else { return };
        let (w, h) = self.view.buffer_size();
        layer.setContentsScale(self.window.backingScaleFactor());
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

/// A notification through AppleScript, until there is an app bundle to post them as.
// TODO(미결): UNUserNotificationCenter once the app is bundled and signed (M5).
fn notify(title: &str, body: &str) {
    let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    let script = format!("display notification {} with title {}", quote(body), quote(title));
    spawn(std::process::Command::new("osascript").args(["-e", &script]));
}

/// The daemon's notices, read on a thread of their own and handed to the main thread; the end
/// of them when the daemon went (an upgrade).
fn listen(mut reader: UnixStream) {
    std::thread::spawn(move || {
        while let Ok(Some(notice)) = proto::read::<Notice>(&mut reader) {
            DispatchQueue::main().exec_async(move || app(move |app| app.view.notice(notice)));
        }
        DispatchQueue::main().exec_async(|| app(|app| app.view.daemon_gone()));
    });
}

fn tick(app_: &mut App) {
    app_.view.tick();
    after(core::TICK, tick);
}

fn blink(app_: &mut App) {
    app_.view.blink();
    after(core::BLINK, blink);
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; Delegate does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SublineTerminalDelegate"]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn should_terminate_after_last_window_closed(&self, _: &NSApplication) -> bool {
            true
        }
    }

    unsafe impl NSWindowDelegate for Delegate {
        #[unsafe(method(windowDidBecomeKey:))]
        fn did_become_key(&self, _: &NSNotification) {
            app(|app| app.view.focus(true));
        }

        #[unsafe(method(windowDidResignKey:))]
        fn did_resign_key(&self, _: &NSNotification) {
            app(|app| app.view.focus(false));
        }

        #[unsafe(method(windowWillClose:))]
        fn will_close(&self, _: &NSNotification) {
            app(|app| {
                if !app.view.exited() {
                    app.view.close();
                }
            });
        }
    }
);

impl Delegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        // Safety: NSObject's init.
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

/// The menu bar: the app's menu (Hide, Quit) and the Window menu, whose keys come first.
fn menu(mtm: MainThreadMarker, app: &NSApplication) {
    let item = |title: &str, action: Option<objc2::runtime::Sel>, key: &str| {
        // Safety: a new menu item with an action the responder chain answers.
        unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &NSString::from_str(title), action, &NSString::from_str(key)) }
    };
    let bar = NSMenu::new(mtm);
    let app_menu = NSMenu::new(mtm);
    app_menu.addItem(&item("Hide subline-terminal", Some(sel!(hide:)), "h"));
    app_menu.addItem(&NSMenuItem::separatorItem(mtm));
    app_menu.addItem(&item("Quit subline-terminal", Some(sel!(terminate:)), "q"));
    let app_item = item("", None, "");
    app_item.setSubmenu(Some(&app_menu));
    bar.addItem(&app_item);
    let window_menu = NSMenu::new(mtm);
    window_menu.setTitle(&NSString::from_str("Window"));
    window_menu.addItem(&item("Minimize", Some(sel!(performMiniaturize:)), "m"));
    window_menu.addItem(&item("Zoom", Some(sel!(performZoom:)), ""));
    let window_item = item("Window", None, "");
    window_item.setSubmenu(Some(&window_menu));
    bar.addItem(&window_item);
    app.setMainMenu(Some(&bar));
    app.setWindowsMenu(Some(&window_menu));
}

pub fn run(start: Start) -> Result<(), Box<dyn std::error::Error>> {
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
    let daemon = proto::connect_or_start()?;
    let reader = daemon.try_clone()?;
    let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;

    // Held keys repeat, rather than offering accented letters.
    let defaults = NSUserDefaults::standardUserDefaults();
    let off = NSNumber::new_bool(false);
    let key = NSString::from_str("ApplePressAndHoldEnabled");
    // Safety: a dictionary of a string to a number, as registerDefaults: takes.
    unsafe { defaults.registerDefaults(&NSDictionary::from_slices(&[&*key], &[&*off as &objc2::runtime::AnyObject])) };

    let ns_app = NSApplication::sharedApplication(mtm);
    ns_app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let delegate = Delegate::new(mtm);
    ns_app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    menu(mtm, &ns_app);
    NSWindow::setAllowsAutomaticWindowTabbing(false, mtm);

    let frame = NSRect::new(NSPoint::new(200.0, 200.0), NSSize::new(DEFAULT_SIZE.0 as f64, DEFAULT_SIZE.1 as f64));
    // Safety: a new window, kept by the app.
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            frame,
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Resizable | NSWindowStyleMask::Miniaturizable,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    // Safety: the app keeps the window; closing it only orders it out.
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&NSString::from_str("subline-terminal"));
    window.setMinSize(NSSize::new(200.0, 120.0));
    window.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    let content = TermView::new(mtm, frame);
    window.setContentView(Some(&content));
    window.makeFirstResponder(Some(&content));

    let renderer = Renderer::new()?;
    if let Some(layer) = content.metal_layer() {
        layer.setDevice(Some(&renderer.device));
    }
    let mut view = View::new(start, config, daemon, DEFAULT_SIZE);
    view.set_scale(window.backingScaleFactor());
    let size = content.frame().size;
    APP.with(|cell| {
        *cell.borrow_mut() = Some(App { view, window: window.clone(), content: content.clone(), renderer, primary: None, copied: None, animating: false });
    });
    listen(reader);
    app(move |app| {
        app.layer_size();
        app.view.set_size((size.width as u32, size.height as u32));
    });
    after(core::TICK, tick);
    after(core::BLINK, blink);

    window.center();
    probe::listen();
    if probe::probed() {
        window.orderBack(None);
    } else {
        window.makeKeyAndOrderFront(None);
        #[allow(deprecated)]
        ns_app.activateIgnoringOtherApps(true);
    }
    ns_app.run();
    drop(delegate);
    Ok(())
}
