//! The window's view: a CAMetalLayer to draw on, and the input method's client. Keys go
//! through the input method (Hangul is composed there) unless Ctrl or the left Option is held;
//! what it commits and what it composes go to the view (`crate::view`), as do the keys it does
//! not take.

use std::cell::RefCell;

use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Sel},
    sel,
};
use objc2_app_kit::{
    NSEvent, NSEventModifierFlags, NSEventPhase, NSResponder, NSTextInputClient, NSTouchPhase, NSTouchTypeMask, NSTrackingArea, NSTrackingAreaOptions, NSView,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSAttributedStringKey, NSNotFound, NSObjectProtocol, NSPoint, NSRange, NSRangePointer, NSRect, NSSize, NSString, NSUInteger,
};
use objc2_metal::MTLPixelFormat;
use objc2_quartz_core::CAMetalLayer;

use super::keyboard;
use crate::{
    keys::{Key, Keysym, Modifiers},
    mouse,
    view::{self as core, Pointer},
};

/// What the input method did while it had a key.
#[derive(Default)]
struct Taken {
    inserted: String,
    marked: Option<String>,
    /// setMarkedText came: it composes.
    composed: bool,
    commands: usize,
}

#[derive(Default)]
pub struct Ivars {
    /// The window's, in the app's list.
    id: u64,
    /// Being composed, as the input method last said.
    marked: String,
    /// While a key is with the input method.
    taken: Option<Taken>,
    /// Where the cursor is, logical pixels in the view, for the candidates.
    cursor: (i32, i32, i32, i32),
    /// A key given to the input method again, and the keys come since, kept in order.
    waiting: Option<Vec<Retained<NSEvent>>>,
    /// The key is being given again, the how many-th time.
    again: Option<u32>,
    /// Where the finger that two on a trackpad stand for is, while they move the page.
    drag: Option<(f64, f64)>,
    /// While a pinch goes on: its fingers' middle on the trackpad and how many they are.
    pinch: Option<((f64, f64), usize)>,
}

define_class!(
    // SAFETY: NSView has no subclassing requirements; the view does not implement Drop.
    #[unsafe(super(NSView, NSResponder))]
    #[thread_kind = MainThreadOnly]
    #[name = "SublineTerminalView"]
    #[ivars = RefCell<Ivars>]
    pub struct TermView;

    unsafe impl NSObjectProtocol for TermView {}

    impl TermView {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method_id(makeBackingLayer))]
        fn make_backing_layer(&self) -> Retained<CAMetalLayer> {
            let layer = CAMetalLayer::new();
            layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
            layer.setOpaque(false);
            layer
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            // Safety: NSView's own setFrameSize:.
            let _: () = unsafe { msg_send![super(self), setFrameSize: size] };
            let logical = (size.width.round().max(1.0) as u32, size.height.round().max(1.0) as u32);
            self.on_window(move |app| {
                app.layer_size();
                app.view.set_size(logical);
            });
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn backing_changed(&self) {
            let scale = self.window().map_or(1.0, |w| w.backingScaleFactor());
            self.on_window(move |app| {
                app.view.set_scale(scale);
                app.layer_size();
            });
        }

        #[unsafe(method(updateTrackingAreas))]
        fn update_tracking_areas(&self) {
            for area in self.trackingAreas().iter() {
                self.removeTrackingArea(&area);
            }
            let options = NSTrackingAreaOptions::MouseMoved | NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::ActiveInKeyWindow | NSTrackingAreaOptions::InVisibleRect;
            // Safety: a tracking area of this view, owned by it.
            let area = unsafe { NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), self.bounds(), options, Some(self), None) };
            self.addTrackingArea(&area);
            // Safety: NSView's own updateTrackingAreas.
            let _: () = unsafe { msg_send![super(self), updateTrackingAreas] };
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            // A Cmd key that is not the terminal's (performKeyEquivalent: left it): AppKit's.
            if event.modifierFlags().contains(NSEventModifierFlags::Command) {
                // Safety: NSView's own keyDown:, which hands it up the responder chain.
                let _: () = unsafe { msg_send![super(self), keyDown: event] };
                return;
            }
            self.key(event);
        }

        /// The key the input method was not awake for, given to it again; then the keys since,
        /// unless it is still asleep.
        #[unsafe(method(keyAgain:))]
        fn key_again(&self, event: &NSEvent) {
            let tries = self.ivars().borrow().again.unwrap_or(0) + 1;
            self.ivars().borrow_mut().again = Some(tries);
            let later = self.key_now(event);
            if later {
                return;
            }
            self.ivars().borrow_mut().again = None;
            let since = self.ivars().borrow_mut().waiting.take().unwrap_or_default();
            for event in since {
                self.key(&event);
            }
        }

        #[unsafe(method(keyUp:))]
        fn key_up(&self, event: &NSEvent) {
            let key = Self::raw_key(event, &modifiers(event.modifierFlags()));
            self.on_window(move |app| app.view.key_release(&key));
        }

        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, event: &NSEvent) {
            let m = modifiers(event.modifierFlags());
            self.on_window(move |app| app.view.set_modifiers(m));
        }

        /// Cmd's keys that are not the menu's but the terminal's go to it.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            self.key_equivalent(event)
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.pointer(event, Pointer::Press(Some(mouse::Button::Left)));
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            self.pointer(event, Pointer::Release(Some(mouse::Button::Left)));
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            self.pointer(event, Pointer::Press(Some(mouse::Button::Right)));
        }

        #[unsafe(method(rightMouseUp:))]
        fn right_mouse_up(&self, event: &NSEvent) {
            self.pointer(event, Pointer::Release(Some(mouse::Button::Right)));
        }

        #[unsafe(method(otherMouseDown:))]
        fn other_mouse_down(&self, event: &NSEvent) {
            self.pointer(event, Pointer::Press((event.buttonNumber() == 2).then_some(mouse::Button::Middle)));
        }

        #[unsafe(method(otherMouseUp:))]
        fn other_mouse_up(&self, event: &NSEvent) {
            self.pointer(event, Pointer::Release((event.buttonNumber() == 2).then_some(mouse::Button::Middle)));
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            self.pointer(event, Pointer::Motion);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, event: &NSEvent) {
            self.pointer(event, Pointer::Leave);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.pointer(event, Pointer::Motion);
        }

        #[unsafe(method(rightMouseDragged:))]
        fn right_mouse_dragged(&self, event: &NSEvent) {
            self.pointer(event, Pointer::Motion);
        }

        #[unsafe(method(otherMouseDragged:))]
        fn other_mouse_dragged(&self, event: &NSEvent) {
            self.pointer(event, Pointer::Motion);
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            if self.trackpad(event) {
                return;
            }
            let (dx, dy) = (event.scrollingDeltaX(), event.scrollingDeltaY());
            // Down the history is a positive turn, as Wayland counts it; macOS counts the other way.
            let kind = if event.hasPreciseScrollingDeltas() {
                Pointer::Axis { horizontal: -dx, vertical: -dy, discrete: 0 }
            } else {
                let notches = |d: f64| if d == 0.0 { 0 } else { -(d.abs().round().max(1.0).copysign(d)) as i32 };
                Pointer::Axis { horizontal: -dx * 10.0, vertical: -dy * 10.0, discrete: notches(dy) }
            };
            self.pointer(event, kind);
        }

        #[unsafe(method(magnifyWithEvent:))]
        fn magnify_with_event(&self, event: &NSEvent) {
            let at = self.at(event);
            let (phase, by) = (event.phase(), event.magnification());
            let moved = self.pinch_moved(event, phase);
            self.on_window(move |app| {
                if phase.contains(NSEventPhase::Began) {
                    app.view.magnify_begin(at);
                }
                app.view.magnify(by, moved);
                if phase.intersects(NSEventPhase::Ended | NSEventPhase::Cancelled) {
                    app.view.magnify_end();
                }
            });
        }

        #[unsafe(method(smartMagnifyWithEvent:))]
        fn smart_magnify(&self, _event: &NSEvent) {
            self.on_window(|app| app.view.smart_magnify());
        }
    }

    unsafe impl NSTextInputClient for TermView {
        #[unsafe(method(insertText:replacementRange:))]
        fn insert_text(&self, string: &AnyObject, _replacement: NSRange) {
            let text = text_of(string);
            ime_log(format!("insertText {text:?}"));
            let mut ivars = self.ivars().borrow_mut();
            ivars.marked.clear();
            if let Some(taken) = &mut ivars.taken {
                taken.inserted.push_str(&text);
                taken.marked = Some(String::new());
                return;
            }
            drop(ivars);
            // Not with a key: the candidates clicked, the emoji picker.
            self.on_window(move |app| app.view.input_method(String::new(), Some(text)));
        }

        #[unsafe(method(doCommandBySelector:))]
        fn do_command(&self, selector: Sel) {
            ime_log(format!("doCommandBySelector {}", selector.name().to_string_lossy()));
            if let Some(taken) = &mut self.ivars().borrow_mut().taken {
                taken.commands += 1;
            }
        }

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn set_marked_text(&self, string: &AnyObject, _selected: NSRange, _replacement: NSRange) {
            let text = text_of(string);
            ime_log(format!("setMarkedText {text:?}"));
            let mut ivars = self.ivars().borrow_mut();
            ivars.marked.clone_from(&text);
            if let Some(taken) = &mut ivars.taken {
                taken.composed = true;
                taken.marked = Some(text);
                return;
            }
            drop(ivars);
            self.on_window(move |app| app.view.input_method(text, None));
        }

        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {
            ime_log("unmarkText");
            let marked = std::mem::take(&mut self.ivars().borrow_mut().marked);
            if !marked.is_empty() {
                self.on_window(move |app| app.view.input_method(String::new(), Some(marked)));
            }
        }

        #[unsafe(method(selectedRange))]
        fn selected_range(&self) -> NSRange {
            NSRange::new(utf16_len(&self.ivars().borrow().marked), 0)
        }

        #[unsafe(method(markedRange))]
        fn marked_range(&self) -> NSRange {
            let ivars = self.ivars().borrow();
            if ivars.marked.is_empty() { NSRange::new(NSNotFound as usize, 0) } else { NSRange::new(0, utf16_len(&ivars.marked)) }
        }

        #[unsafe(method(hasMarkedText))]
        fn has_marked_text(&self) -> bool {
            !self.ivars().borrow().marked.is_empty()
        }

        #[unsafe(method_id(attributedSubstringForProposedRange:actualRange:))]
        fn attributed_substring(&self, _range: NSRange, _actual: NSRangePointer) -> Option<Retained<NSAttributedString>> {
            None
        }

        #[unsafe(method_id(validAttributesForMarkedText))]
        fn valid_attributes(&self) -> Retained<NSArray<NSAttributedStringKey>> {
            NSArray::new()
        }

        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        fn first_rect(&self, _range: NSRange, _actual: NSRangePointer) -> NSRect {
            let (x, y, w, h) = self.ivars().borrow().cursor;
            let rect = NSRect::new(NSPoint::new(x as f64, y as f64), NSSize::new(w as f64, h as f64));
            let in_window = self.convertRect_toView(rect, None);
            self.window().map_or(in_window, |w| w.convertRectToScreen(in_window))
        }

        #[unsafe(method(characterIndexForPoint:))]
        fn character_index(&self, _point: NSPoint) -> NSUInteger {
            NSNotFound as NSUInteger
        }
    }
);

impl TermView {
    pub fn new(mtm: MainThreadMarker, frame: NSRect, id: u64) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(RefCell::new(Ivars { id, ..Ivars::default() }));
        // Safety: NSView's designated initialiser.
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        view.setWantsLayer(true);
        // A pinch's touches, to move the page with its fingers.
        view.setAllowedTouchTypes(NSTouchTypeMask::Indirect);
        view
    }

    /// `f` on this view's window, then what its view asked done.
    fn on_window(&self, f: impl FnOnce(&mut super::Window) + Send + 'static) {
        // Not borrowed through the call: what the view asks done borrows it again (the input
        // method's cursor).
        let id = self.ivars().borrow().id;
        super::window(id, f);
    }

    pub fn metal_layer(&self) -> Option<Retained<CAMetalLayer>> {
        self.layer().and_then(|l| l.downcast::<CAMetalLayer>().ok())
    }

    /// Where the cursor is, for the input method's candidates.
    pub fn set_cursor(&self, rect: (i32, i32, i32, i32)) {
        self.ivars().borrow_mut().cursor = rect;
    }

    /// An event's point in the view, logical pixels from the top left.
    fn at(&self, event: &NSEvent) -> (f64, f64) {
        let p = self.convertPoint_fromView(event.locationInWindow(), None);
        (p.x, p.y)
    }

    /// Two fingers on a trackpad move the page as a finger on a screen would, and the terminal
    /// slides it on by its own physics: macOS's own sliding after (its momentum) is left out.
    /// False for a wheel's notches, which have no phases.
    fn trackpad(&self, event: &NSEvent) -> bool {
        let (phase, momentum) = (event.phase(), event.momentumPhase());
        if !momentum.is_empty() {
            return true;
        }
        if phase.is_empty() {
            return false;
        }
        let time = (event.timestamp() * 1000.0) as u64 as u32;
        let (dx, dy) = (event.scrollingDeltaX(), event.scrollingDeltaY());
        let at = self.at(event);
        let began = phase.intersects(NSEventPhase::Began | NSEventPhase::MayBegin);
        let ended = phase.intersects(NSEventPhase::Ended | NSEventPhase::Cancelled);
        let mut ivars = self.ivars().borrow_mut();
        if began {
            ivars.drag = Some(at);
        }
        let Some(mut finger) = ivars.drag else { return true };
        finger = (finger.0 + dx, finger.1 + dy);
        ivars.drag = (!ended).then_some(finger);
        drop(ivars);
        self.on_window(move |app| {
            if began && !app.view.drag_begin(at) {
                return;
            }
            if dx != 0.0 || dy != 0.0 {
                app.view.touch_motion(core::DRAG, time, finger);
            }
            if ended {
                app.view.touch_up(core::DRAG, time);
            }
        });
        true
    }

    /// How far a pinch's fingers moved on the trackpad since it was last told, points across and
    /// down: the page goes with them as with two fingers on a screen. Nothing when a finger came
    /// or went, which moves their middle without them moving.
    fn pinch_moved(&self, event: &NSEvent, phase: NSEventPhase) -> (f64, f64) {
        let touches = event.touchesMatchingPhase_inView(NSTouchPhase::Touching, Some(self));
        let (mut sum, mut size, mut n) = ((0.0, 0.0), (0.0, 0.0), 0);
        for touch in touches.iter() {
            let (p, d) = (touch.normalizedPosition(), touch.deviceSize());
            sum = (sum.0 + p.x, sum.1 + p.y);
            size = (d.width, d.height);
            n += 1;
        }
        let mut ivars = self.ivars().borrow_mut();
        let last = if phase.contains(NSEventPhase::Began) { None } else { ivars.pinch };
        let middle = (sum.0 / n.max(1) as f64, sum.1 / n.max(1) as f64);
        ivars.pinch = (n > 0 && !phase.intersects(NSEventPhase::Ended | NSEventPhase::Cancelled)).then_some((middle, n));
        match last {
            // The trackpad's y goes up.
            Some((was, count)) if count == n => ((middle.0 - was.0) * size.0, (was.1 - middle.1) * size.1),
            _ => (0.0, 0.0),
        }
    }

    fn pointer(&self, event: &NSEvent, kind: Pointer) {
        let at = self.at(event);
        let m = modifiers(event.modifierFlags());
        self.on_window(move |app| {
            app.view.set_modifiers(m);
            app.view.pointer(at, kind);
        });
    }

    /// A key as itself, not through the input method: its key code's key, or what it is on the
    /// ASCII-capable layout, typing what Ctrl or Option make of that.
    fn raw_key(event: &NSEvent, m: &Modifiers) -> Key {
        if let Some(keysym) = keyboard::special(event.keyCode()) {
            let utf8 = event.characters().map(|s| s.to_string()).filter(|s| !s.chars().any(|c| ('\u{f700}'..='\u{f8ff}').contains(&c)));
            return Key { keysym, utf8 };
        }
        let ascii = keyboard::ascii(event.keyCode(), m.shift).or_else(|| event.charactersIgnoringModifiers().map(|s| s.to_string())).unwrap_or_default();
        let keysym = ascii.chars().next().map_or(Keysym::NoSymbol, Keysym::from_char);
        let utf8 = if m.ctrl { keyboard::control(&ascii) } else { ascii };
        Key { keysym, utf8: Some(utf8) }
    }

    fn key_equivalent(&self, event: &NSEvent) -> bool {
        if self.window().is_none_or(|w| !w.isKeyWindow()) {
            return false;
        }
        let flags = event.modifierFlags();
        let m = modifiers(flags);
        if !flags.contains(NSEventModifierFlags::Command) {
            // AppKit may keep Ctrl+Tab from keyDown:, to move between controls with it.
            if m.ctrl && keyboard::special(event.keyCode()) == Some(Keysym::Tab) {
                self.past_input_method(event, m);
                return true;
            }
            return false;
        }
        if let Some(menu) = objc2_app_kit::NSApplication::sharedApplication(self.mtm()).mainMenu()
            && menu.performKeyEquivalent(event)
        {
            return true;
        }
        if !super::takes_key(self.ivars().borrow().id, Self::raw_key(event, &m).keysym, &m) {
            return false;
        }
        self.past_input_method(event, m);
        true
    }

    /// A key past the input method: what it was composing goes first, then the key.
    fn past_input_method(&self, event: &NSEvent, m: Modifiers) {
        let marked = std::mem::take(&mut self.ivars().borrow_mut().marked);
        if !marked.is_empty()
            && let Some(input) = self.inputContext()
        {
            input.discardMarkedText();
        }
        let key = Self::raw_key(event, &m);
        let repeat = event.isARepeat();
        self.on_window(move |app| {
            app.view.set_modifiers(m);
            if !marked.is_empty() {
                app.view.input_method(String::new(), Some(marked));
            }
            if repeat { app.view.key_repeat(&key) } else { app.view.key(&key) }
        });
    }

    fn key(&self, event: &NSEvent) {
        if let Some(since) = &mut self.ivars().borrow_mut().waiting {
            ime_log(format!("keyDown {} waits", event.keyCode()));
            since.push(event.retain());
            return;
        }
        self.key_now(event);
    }

    /// A key now; true when it is to be given to the input method again later.
    fn key_now(&self, event: &NSEvent) -> bool {
        ime_log(format!(
            "keyDown {} {:?} again {:?} korean {}",
            event.keyCode(),
            event.characters().map(|c| c.to_string()).unwrap_or_default(),
            self.ivars().borrow().again,
            keyboard::korean()
        ));
        let flags = event.modifierFlags();
        let m = modifiers(flags);
        let repeat = event.isARepeat();
        let marked_before = !self.ivars().borrow().marked.is_empty();
        if m.ctrl || m.alt {
            self.past_input_method(event, m);
            return false;
        }
        self.ivars().borrow_mut().taken = Some(Taken::default());
        let handled = self.inputContext().is_some_and(|input| input.handleEvent(event));
        let taken = self.ivars().borrow_mut().taken.take().unwrap_or_default();
        // macOS's Korean input method, asleep for the first keys after launch or a switch,
        // commits their jamo by themselves instead of composing them (안녕 came as ㅇㅏㄴ녕): the
        // jamo is dropped and the key given to it again until it woke (winit's PR 4693 does so).
        let jamo = |c: char| ('\u{3131}'..='\u{318e}').contains(&c);
        if self.ivars().borrow().again.unwrap_or(0) < AWAKE_TRIES
            && !marked_before
            && !taken.composed
            && !taken.inserted.is_empty()
            && taken.inserted.chars().all(jamo)
            && keyboard::korean()
        {
            ime_log(format!("{:?} uncomposed: again in 20 ms", taken.inserted));
            self.ivars().borrow_mut().waiting.get_or_insert_with(Vec::new);
            // Safety: keyAgain: is this view's, taking the event, which the run loop retains.
            let _: () = unsafe { msg_send![self, performSelector: sel!(keyAgain:), withObject: event, afterDelay: 0.02f64] };
            return true;
        }
        let key = Self::raw_key(event, &m);
        let one_key = !marked_before && taken.marked.as_ref().is_none_or(String::is_empty) && taken.inserted.chars().count() == 1;
        self.on_window(move |app| {
            app.view.set_modifiers(m);
            if one_key && taken.commands == 0 {
                // A key that types its character, as the terminal's keys and the kitty protocol want.
                let c = taken.inserted.chars().next().unwrap_or_default();
                let key = Key { keysym: Keysym::from_char(c), utf8: Some(taken.inserted) };
                if repeat {
                    app.view.key_repeat(&key)
                } else {
                    app.view.key(&key)
                }
                return;
            }
            if !taken.inserted.is_empty() || taken.marked.is_some() {
                let commit = (!taken.inserted.is_empty()).then_some(taken.inserted);
                app.view.input_method(taken.marked.unwrap_or_default(), commit);
            }
            // The keys the input method passed on as commands, or did not take at all.
            if taken.commands > 0 || (!handled && !marked_before) {
                if repeat { app.view.key_repeat(&key) } else { app.view.key(&key) }
            }
        });
        false
    }
}

/// How many times a key goes to the Korean input method again while it is asleep: 20 ms apart.
const AWAKE_TRIES: u32 = 15;

/// The input method's calls, to the file `$SUBLINE_TERMINAL_IME_LOG` names, to see what it did.
fn ime_log(line: impl AsRef<str>) {
    use std::io::Write;
    static LOG: std::sync::OnceLock<Option<std::sync::Mutex<(std::fs::File, std::time::Instant)>>> = std::sync::OnceLock::new();
    let log = LOG.get_or_init(|| {
        let path = std::env::var_os("SUBLINE_TERMINAL_IME_LOG")?;
        Some(std::sync::Mutex::new((std::fs::File::create(path).ok()?, std::time::Instant::now())))
    });
    if let Some(Ok(mut log)) = log.as_ref().map(|l| l.lock()) {
        let elapsed = log.1.elapsed().as_secs_f64();
        let _ = writeln!(log.0, "{elapsed:8.3} {}", line.as_ref());
    }
}

/// The modifiers as the terminal counts them: Cmd is Super, the left Option is Alt (Meta), the
/// right one types what macOS makes of it.
pub fn modifiers(f: NSEventModifierFlags) -> Modifiers {
    // NX_DEVICELALTKEYMASK: the left Option, of the device-dependent bits.
    const LEFT_OPTION: usize = 0x20;
    Modifiers {
        ctrl: f.contains(NSEventModifierFlags::Control),
        alt: f.contains(NSEventModifierFlags::Option) && f.0 & LEFT_OPTION != 0,
        shift: f.contains(NSEventModifierFlags::Shift),
        caps_lock: f.contains(NSEventModifierFlags::CapsLock),
        logo: f.contains(NSEventModifierFlags::Command),
        num_lock: false,
    }
}

/// The text of an NSString or NSAttributedString the input method hands over.
fn text_of(object: &AnyObject) -> String {
    if let Some(s) = object.downcast_ref::<NSAttributedString>() {
        s.string().to_string()
    } else if let Some(s) = object.downcast_ref::<NSString>() {
        s.to_string()
    } else {
        String::new()
    }
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}
