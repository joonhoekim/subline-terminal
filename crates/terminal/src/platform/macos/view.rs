//! The window's view: a CAMetalLayer to draw on, and the input method's client. Keys go
//! through the input method (Hangul is composed there) unless Ctrl or the left Option is held;
//! what it commits and what it composes go to the view (`subline_terminal_core::view`), as do the keys it does
//! not take.

use std::{cell::RefCell, collections::BTreeSet};

use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject, Sel},
    sel,
};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSCursor, NSDragOperation, NSDraggingInfo, NSEvent,
    NSEventModifierFlags, NSEventPhase, NSPasteboard, NSPasteboardTypeFileURL, NSPasteboardTypePNG, NSPasteboardTypeTIFF, NSResponder, NSTextInputClient,
    NSTrackingArea, NSTrackingAreaOptions, NSView,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSAttributedStringKey, NSNotFound, NSObjectProtocol, NSPoint, NSRange, NSRangePointer, NSRect, NSSize, NSString, NSUInteger,
};
use objc2_metal::MTLPixelFormat;
use objc2_quartz_core::CAMetalLayer;
use subline_terminal_core::{
    config::Appearance,
    keys::{Key, Keysym, Modifiers},
    mouse,
    view::{Pointer, PointerShape},
};

use super::keyboard;

/// The OS's mode `appearance` stands for: the nearer of Aqua and Dark Aqua, so that the high
/// contrast and vibrant appearances count as one of the two.
pub fn mode_of(appearance: &NSAppearance) -> Appearance {
    // Safety: AppKit's constant names, there from macOS 10.14 on.
    let (aqua, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    match appearance.bestMatchFromAppearancesWithNames(&NSArray::from_slice(&[aqua, dark])) {
        Some(name) if &*name == dark => Appearance::Dark,
        Some(_) => Appearance::Light,
        None => Appearance::Unknown,
    }
}

/// What the input method did while it had a key.
#[derive(Default)]
struct Taken {
    inserted: String,
    marked: Option<String>,
    /// setMarkedText came: it composes.
    composed: bool,
    commands: usize,
}

#[derive(Clone, Copy)]
enum KeyRoute {
    InputMethod,
    Equivalent,
    Release,
    Modifiers,
}

struct Retry {
    event: Retained<NSEvent>,
    tries: u32,
    since: Vec<(Retained<NSEvent>, KeyRoute)>,
}

#[derive(Default)]
pub struct Ivars {
    /// The window's, in the app's list.
    id: u64,
    host: Option<fn(&str, u16, bool) -> bool>,
    /// The host owns the release even if Cmd is let go before the key.
    host_keys: BTreeSet<u16>,
    /// Being composed, as the input method last said.
    marked: String,
    /// While a key is with the input method.
    taken: Option<Taken>,
    /// Where the cursor is, logical pixels in the view, for the candidates.
    cursor: (i32, i32, i32, i32),
    /// A key given to the input method again, and the keys come since, kept in order.
    waiting: Option<Retry>,
    /// The pointer's shape over the view.
    pointer: PointerShape,
}

/// The files or the picture on a pasteboard; files of any name for a window on another machine
/// (`away`).
pub(super) fn attached(board: &NSPasteboard, away: bool) -> Vec<crate::attachment::Source> {
    // Safety: the pasteboard type is AppKit's constant.
    let file = unsafe { NSPasteboardTypeFileURL };
    let urls: Vec<String> = board.pasteboardItems().iter().flatten().filter_map(|item| Some(item.stringForType(file)?.to_string())).collect();
    if !urls.is_empty() {
        return crate::attachment::local_files(urls.iter().map(String::as_str), away);
    }
    picture(board).into_iter().collect()
}

fn picture(board: &NSPasteboard) -> Option<crate::attachment::Source> {
    // Safety: the pasteboard types are AppKit constants.
    let (png, tiff) = unsafe { (NSPasteboardTypePNG, NSPasteboardTypeTIFF) };
    let data = board.dataForType(png).or_else(|| board.dataForType(tiff))?;
    (data.length() <= crate::attachment::LIMIT).then(|| crate::attachment::Source::Bytes(data.to_vec()))
}

define_class!(
    // Safety: NSView has no subclassing requirements; the view does not implement Drop.
    #[unsafe(super(NSView, NSResponder))]
    #[thread_kind = MainThreadOnly]
    #[name = "SublineTerminalView"]
    #[ivars = RefCell<Ivars>]
    pub struct TermView;

    // Safety: NSObject, the superclass, implements the protocol.
    unsafe impl NSObjectProtocol for TermView {}

    // Safety: each method overrides NSView's or NSResponder's with the selector, the arguments and the
    // return type AppKit declares; `keyAgain:` is the view's own and is sent the event it takes.
    impl TermView {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        // Under the see-through title bar a press is the view's, which moves the window itself.
        #[unsafe(method(mouseDownCanMoveWindow))]
        fn mouse_down_can_move_window(&self) -> bool {
            false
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
            self.invalidate_candidate_rect();
        }

        #[unsafe(method(setFrameOrigin:))]
        fn set_frame_origin(&self, origin: NSPoint) {
            // Safety: NSView's own setFrameOrigin:.
            let _: () = unsafe { msg_send![super(self), setFrameOrigin: origin] };
            self.invalidate_candidate_rect();
        }

        #[unsafe(method(viewDidMoveToWindow))]
        fn moved_to_window(&self) {
            // Safety: NSView's own viewDidMoveToWindow.
            let _: () = unsafe { msg_send![super(self), viewDidMoveToWindow] };
            if self.ivars().borrow().host.is_some() && self.window().is_none() {
                let mut ivars = self.ivars().borrow_mut();
                ivars.waiting = None;
                ivars.host_keys.clear();
            }
        }

        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn appearance_changed(&self) {
            let mode = mode_of(&self.effectiveAppearance());
            self.on_window(move |app| app.view.set_appearance(mode));
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn backing_changed(&self) {
            let scale = self.window().map_or(1.0, |w| w.backingScaleFactor());
            self.on_window(move |app| {
                app.view.set_scale(scale);
                app.layer_size();
            });
        }

        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            // The cursors that replace these two are macOS 15's; the app runs on 13.
            #[allow(deprecated)]
            let cursor = match self.ivars().borrow().pointer {
                PointerShape::Usual => NSCursor::arrowCursor(),
                PointerShape::Columns => NSCursor::resizeLeftRightCursor(),
                PointerShape::Rows => NSCursor::resizeUpDownCursor(),
            };
            self.addCursorRect_cursor(self.bounds(), &cursor);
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
            self.ivars().borrow_mut().host_keys.remove(&event.keyCode());
            self.deliver(event, KeyRoute::InputMethod);
        }

        /// The key the input method was not awake for, given to it again; then the keys since,
        /// unless it is still asleep.
        #[unsafe(method(keyAgain:))]
        fn key_again(&self, event: &NSEvent) {
            if self.ivars().borrow().host.is_some() && self.window().is_none() {
                self.ivars().borrow_mut().waiting = None;
                return;
            }
            {
                let mut ivars = self.ivars().borrow_mut();
                let Some(retry) = &mut ivars.waiting else { return };
                if !std::ptr::eq(&*retry.event, event) {
                    return;
                }
                retry.tries += 1;
            }
            if !self.key_now(event) {
                let waiting = self.ivars().borrow_mut().waiting.take();
                if let Some(retry) = waiting {
                    for (event, route) in retry.since {
                        self.deliver(&event, route);
                    }
                }
            }
        }

        #[unsafe(method(keyUp:))]
        fn key_up(&self, event: &NSEvent) {
            if self.ivars().borrow_mut().host_keys.remove(&event.keyCode()) {
                // Safety: NSView forwards the host's release along the responder chain.
                let _: () = unsafe { msg_send![super(self), keyUp: event] };
                return;
            }
            self.deliver(event, KeyRoute::Release);
        }

        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, event: &NSEvent) {
            self.deliver(event, KeyRoute::Modifiers);
        }

        /// Cmd's keys that are not the menu's but the terminal's go to it.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            self.key_equivalent(event)
        }

        #[unsafe(method(draggingEntered:))]
        fn dragging_entered(&self, _sender: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            NSDragOperation::Copy
        }

        #[unsafe(method(performDragOperation:))]
        fn drop_picture(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            // The window may be on another machine, which decides which names are left out.
            let sources = attached(&sender.draggingPasteboard(), true);
            if !sources.is_empty() {
                let p = self.convertPoint_fromView(sender.draggingLocation(), None);
                let at = (p.x, p.y);
                self.on_window(move |w| {
                    crate::attachment::paste_all(sources, &mut w.view, Some(at));
                });
                true
            } else {
                false
            }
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
            self.on_window(move |app| {
                if phase.contains(NSEventPhase::Began) {
                    app.view.magnify_begin(at);
                }
                app.view.magnify(by);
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

    // Safety: each method has the selector, the arguments and the return type the protocol declares.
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
        // Safety: the pasteboard types are AppKit constants.
        let types = unsafe { [NSPasteboardTypeFileURL, NSPasteboardTypePNG, NSPasteboardTypeTIFF] };
        view.registerForDraggedTypes(&NSArray::from_slice(&types));
        view
    }

    /// Shares the window and its key equivalents with a host view.
    pub fn embed(&self, reserved: fn(&str, u16, bool) -> bool) {
        self.ivars().borrow_mut().host = Some(reserved);
    }

    pub fn is_responder(&self) -> bool {
        let responder: &NSResponder = self;
        self.window().and_then(|w| w.firstResponder()).is_some_and(|r| std::ptr::eq(&*r, responder))
    }

    /// A delayed first jamo is pending input even before the input method marks text.
    pub fn composing(&self) -> bool {
        let ivars = self.ivars().borrow();
        !ivars.marked.is_empty() || ivars.waiting.is_some()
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
        self.invalidate_candidate_rect();
    }

    /// Moving the child changes the candidate rectangle on screen even if the caret stays in the same cell.
    fn invalidate_candidate_rect(&self) {
        let composing = {
            let ivars = self.ivars().borrow();
            ivars.host.is_some() && !ivars.marked.is_empty()
        };
        if composing && let Some(context) = self.inputContext() {
            context.invalidateCharacterCoordinates();
        }
    }

    /// The pointer's shape over the view from now on.
    pub fn set_pointer(&self, shape: PointerShape) {
        self.ivars().borrow_mut().pointer = shape;
        if let Some(window) = self.window() {
            window.invalidateCursorRectsForView(self);
        }
    }

    /// The input method drops what it composes, the view having taken it as typed.
    pub fn discard_composing(&self) {
        let marked = std::mem::take(&mut self.ivars().borrow_mut().marked);
        if !marked.is_empty()
            && let Some(input) = self.inputContext()
        {
            input.discardMarkedText();
        }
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
        self.on_window(move |app| {
            if began {
                app.view.pan_begin(at);
            }
            app.view.pan_by((dx, dy), time);
            if ended {
                app.view.pan_end(time);
            }
        });
        true
    }

    fn pointer(&self, event: &NSEvent, kind: Pointer) {
        if matches!(kind, Pointer::Press(_))
            && !self.is_responder()
            && let Some(window) = self.window()
        {
            window.makeFirstResponder(Some(self));
        }
        let at = self.at(event);
        let m = modifiers(event.modifierFlags());
        self.on_window(move |app| {
            if matches!(kind, Pointer::Press(Some(mouse::Button::Left)))
                && !m.shift
                && !m.ctrl
                && !m.logo
                && !m.alt
                && let super::Host::Child(child) = &mut app.host
                && let Some(pixels) = app.view.embedded_picture(at)
            {
                return child.preview(pixels);
            }
            app.view.pointer(at, kind, m);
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
        if !self.is_responder()
            && self.window().and_then(|w| w.firstResponder()).and_then(|r| r.downcast::<NSView>().ok()).is_some_and(|r| r.isDescendantOf(self))
        {
            // Safety: let the NSView hierarchy handle shortcuts in a web document.
            return unsafe { msg_send![super(self), performKeyEquivalent: event] };
        }
        let embedded = self.ivars().borrow().host.is_some();
        if self.window().is_none_or(|w| !w.isKeyWindow()) || (embedded && !self.is_responder()) {
            return false;
        }
        let flags = event.modifierFlags();
        let m = modifiers(flags);
        if !flags.contains(NSEventModifierFlags::Command) {
            // AppKit may keep Ctrl+Tab from keyDown:, to move between controls with it.
            if m.ctrl && keyboard::special(event.keyCode()) == Some(Keysym::Tab) {
                self.ivars().borrow_mut().host_keys.remove(&event.keyCode());
                self.deliver(event, KeyRoute::Equivalent);
                return true;
            }
            return false;
        }
        if !embedded && super::menu_bar::did_key(self.mtm(), event) {
            return true;
        }
        let host = self.ivars().borrow().host;
        let reserved = !flags.intersects(NSEventModifierFlags::Control | NSEventModifierFlags::Option)
            && host.is_some_and(|takes| takes(&event.charactersIgnoringModifiers().map(|s| s.to_string()).unwrap_or_default(), event.keyCode(), m.shift));
        if reserved || !super::takes_key(self.ivars().borrow().id, Self::raw_key(event, &m).keysym, &m) {
            if embedded {
                self.ivars().borrow_mut().host_keys.insert(event.keyCode());
            }
            return false;
        }
        self.ivars().borrow_mut().host_keys.remove(&event.keyCode());
        self.deliver(event, KeyRoute::Equivalent);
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
            if !marked.is_empty() {
                app.view.input_method(String::new(), Some(marked));
            }
            if repeat { app.view.key_repeat(&key, m) } else { app.view.key(&key, m) }
        });
    }

    fn deliver(&self, event: &NSEvent, route: KeyRoute) {
        let embedded = self.ivars().borrow().host.is_some();
        if embedded && self.window().is_none() {
            return;
        }
        if (embedded || matches!(route, KeyRoute::InputMethod))
            && let Some(retry) = &mut self.ivars().borrow_mut().waiting
        {
            ime_log(format!("key {} waits", event.keyCode()));
            retry.since.push((event.retain(), route));
            return;
        }
        let m = modifiers(event.modifierFlags());
        match route {
            KeyRoute::InputMethod => {
                self.key_now(event);
            }
            KeyRoute::Equivalent => self.past_input_method(event, m),
            KeyRoute::Release => {
                let key = Self::raw_key(event, &m);
                self.on_window(move |app| app.view.key_release(&key, m));
            }
            KeyRoute::Modifiers => self.on_window(move |app| app.view.modifiers_changed(m)),
        }
    }

    /// A key now; true when it is to be given to the input method again later.
    fn key_now(&self, event: &NSEvent) -> bool {
        ime_log(format!(
            "keyDown {} {:?} again {:?} korean {}",
            event.keyCode(),
            event.characters().map(|c| c.to_string()).unwrap_or_default(),
            self.ivars().borrow().waiting.as_ref().map(|r| r.tries),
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
        if self.ivars().borrow().waiting.as_ref().map_or(0, |r| r.tries) < AWAKE_TRIES
            && !marked_before
            && !taken.composed
            && !taken.inserted.is_empty()
            && taken.inserted.chars().all(jamo)
            && keyboard::korean()
        {
            ime_log(format!("{:?} uncomposed: again in 20 ms", taken.inserted));
            self.ivars().borrow_mut().waiting.get_or_insert_with(|| Retry { event: event.retain(), tries: 0, since: Vec::new() });
            // Safety: keyAgain: is this view's, taking the event, which the run loop retains.
            let _: () = unsafe { msg_send![self, performSelector: sel!(keyAgain:), withObject: event, afterDelay: 0.02f64] };
            return true;
        }
        let key = Self::raw_key(event, &m);
        let one_key = !marked_before && taken.marked.as_ref().is_none_or(String::is_empty) && taken.inserted.chars().count() == 1;
        self.on_window(move |app| {
            if one_key && taken.commands == 0 {
                // A key that types its character, as the terminal's keys and the kitty protocol want.
                let c = taken.inserted.chars().next().unwrap_or_default();
                let key = Key { keysym: Keysym::from_char(c), utf8: Some(taken.inserted) };
                if repeat {
                    app.view.key_repeat(&key, m)
                } else {
                    app.view.key(&key, m)
                }
                return;
            }
            if !taken.inserted.is_empty() || taken.marked.is_some() {
                let commit = (!taken.inserted.is_empty()).then_some(taken.inserted);
                app.view.input_method(taken.marked.unwrap_or_default(), commit);
            }
            // The keys the input method passed on as commands, or did not take at all.
            if taken.commands > 0 || (!handled && !marked_before) {
                if repeat { app.view.key_repeat(&key, m) } else { app.view.key(&key, m) }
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
