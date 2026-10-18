//! The window: a view that is the input method's client and stands in for a terminal. What is
//! committed is "sent" (kept as the text shown), the text being composed is shown underlined,
//! keys with Ctrl go past the input method as their ASCII key, and every call is logged.

use std::{
    cell::RefCell,
    fs::File,
    io::Write,
    sync::{Mutex, OnceLock},
    time::Instant,
};

use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Sel},
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSEvent, NSEventModifierFlags, NSFont, NSFontAttributeName,
    NSForegroundColorAttributeName, NSResponder, NSStringDrawing, NSTextInputClient, NSUnderlineStyleAttributeName, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSAttributedStringKey, NSDictionary, NSNotFound, NSNumber, NSObjectProtocol, NSPoint, NSRange, NSRangePointer, NSRect, NSSize,
    NSString, NSUInteger, NSUserDefaults,
};

use crate::keyboard;

const HELP: &str = "S2: type each, then look at the log.
1 안녕하세요 Space 반갑습니다 Enter
2 right after launch: the first syllable (quit with Cmd+Q, start again, type 한)
3 composing 하, then Space / Enter / Backspace / Left / Esc each
4 Hangul on: Ctrl+C, Ctrl+R (should send ^C, ^R)
5 Option+E then E (dead key), Option+3
6 hold a letter key down (repeats, no accent popup)
7 switch the input source while composing (Ctrl+Space or Caps Lock)";

static LOG: OnceLock<(Instant, Mutex<Option<File>>)> = OnceLock::new();

fn log(line: impl AsRef<str>) {
    let (start, file) = LOG.get_or_init(|| (Instant::now(), Mutex::new(None)));
    let line = format!("{:8.3} {}", start.elapsed().as_secs_f64(), line.as_ref());
    eprintln!("{line}");
    if let Ok(mut file) = file.lock()
        && let Some(file) = file.as_mut()
    {
        let _ = writeln!(file, "{line}");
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

#[derive(Default)]
struct State {
    /// Sent to the "terminal".
    sent: String,
    /// Being composed.
    marked: String,
}

define_class!(
    // SAFETY: NSView has no subclassing requirements; the view does not implement Drop.
    #[unsafe(super(NSView, NSResponder))]
    #[thread_kind = MainThreadOnly]
    #[name = "SpikeView"]
    #[ivars = RefCell<State>]
    struct View;

    unsafe impl NSObjectProtocol for View {}

    impl View {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            self.key(event);
        }

        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, event: &NSEvent) {
            log(format!("flags {}", flags(event.modifierFlags())));
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _rect: NSRect) {
            self.draw();
        }
    }

    unsafe impl NSTextInputClient for View {
        #[unsafe(method(insertText:replacementRange:))]
        fn insert_text(&self, string: &AnyObject, replacement: NSRange) {
            let text = text_of(string);
            log(format!("insertText {text:?} replacement {}", range(replacement)));
            let mut state = self.ivars().borrow_mut();
            state.marked.clear();
            state.sent.push_str(&text);
            drop(state);
            self.setNeedsDisplay(true);
        }

        #[unsafe(method(doCommandBySelector:))]
        fn do_command(&self, selector: Sel) {
            let name = selector.name().to_string_lossy().into_owned();
            log(format!("doCommandBySelector {name}"));
            let mut state = self.ivars().borrow_mut();
            match name.as_str() {
                "insertNewline:" => state.sent.push('\n'),
                "insertTab:" => state.sent.push('\t'),
                "deleteBackward:" => {
                    state.sent.pop();
                }
                "cancelOperation:" => state.sent.push_str("⟨Esc⟩"),
                "moveLeft:" => state.sent.push_str("⟨←⟩"),
                "moveRight:" => state.sent.push_str("⟨→⟩"),
                "moveUp:" => state.sent.push_str("⟨↑⟩"),
                "moveDown:" => state.sent.push_str("⟨↓⟩"),
                other => state.sent.push_str(&format!("⟨{other}⟩")),
            }
            drop(state);
            self.setNeedsDisplay(true);
        }

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn set_marked_text(&self, string: &AnyObject, selected: NSRange, replacement: NSRange) {
            let text = text_of(string);
            log(format!("setMarkedText {text:?} selected {} replacement {}", range(selected), range(replacement)));
            self.ivars().borrow_mut().marked = text;
            self.setNeedsDisplay(true);
        }

        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {
            log("unmarkText");
            let mut state = self.ivars().borrow_mut();
            let marked = std::mem::take(&mut state.marked);
            state.sent.push_str(&marked);
            drop(state);
            self.setNeedsDisplay(true);
        }

        #[unsafe(method(selectedRange))]
        fn selected_range(&self) -> NSRange {
            let state = self.ivars().borrow();
            NSRange::new(utf16_len(&state.sent) + utf16_len(&state.marked), 0)
        }

        #[unsafe(method(markedRange))]
        fn marked_range(&self) -> NSRange {
            let state = self.ivars().borrow();
            if state.marked.is_empty() { NSRange::new(NSNotFound as usize, 0) } else { NSRange::new(utf16_len(&state.sent), utf16_len(&state.marked)) }
        }

        #[unsafe(method(hasMarkedText))]
        fn has_marked_text(&self) -> bool {
            !self.ivars().borrow().marked.is_empty()
        }

        #[unsafe(method_id(attributedSubstringForProposedRange:actualRange:))]
        fn attributed_substring(&self, range_: NSRange, _actual: NSRangePointer) -> Option<Retained<NSAttributedString>> {
            log(format!("attributedSubstringForProposedRange {}", range(range_)));
            None
        }

        #[unsafe(method_id(validAttributesForMarkedText))]
        fn valid_attributes(&self) -> Retained<NSArray<NSAttributedStringKey>> {
            NSArray::new()
        }

        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        fn first_rect(&self, range_: NSRange, _actual: NSRangePointer) -> NSRect {
            let (x, y) = self.cursor();
            let in_window = self.convertRect_toView(NSRect::new(NSPoint::new(x, y), NSSize::new(LINE / 2.0, LINE)), None);
            let rect = self.window().map(|w| w.convertRectToScreen(in_window)).unwrap_or(in_window);
            log(format!("firstRectForCharacterRange {} -> ({:.0}, {:.0})", range(range_), rect.origin.x, rect.origin.y));
            rect
        }

        #[unsafe(method(characterIndexForPoint:))]
        fn character_index(&self, _point: NSPoint) -> NSUInteger {
            NSNotFound as NSUInteger
        }
    }
);

const LINE: f64 = 22.0;
const LEFT: f64 = 16.0;
const TOP: f64 = 200.0;

fn range(r: NSRange) -> String {
    if r.location == NSNotFound as usize { format!("(none, {})", r.length) } else { format!("({}, {})", r.location, r.length) }
}

fn flags(f: NSEventModifierFlags) -> String {
    let mut out = String::new();
    for (flag, name) in [
        (NSEventModifierFlags::Control, "Ctrl+"),
        (NSEventModifierFlags::Option, "Option+"),
        (NSEventModifierFlags::Shift, "Shift+"),
        (NSEventModifierFlags::Command, "Cmd+"),
        (NSEventModifierFlags::CapsLock, "CapsLock+"),
    ] {
        if f.contains(flag) {
            out.push_str(name);
        }
    }
    out
}

impl View {
    fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(RefCell::new(State::default()));
        // Safety: NSView's designated initialiser.
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }

    fn key(&self, event: &NSEvent) {
        let m = event.modifierFlags();
        let chars = event.characters().map(|s| s.to_string()).unwrap_or_default();
        let bare = event.charactersIgnoringModifiers().map(|s| s.to_string()).unwrap_or_default();
        log(format!(
            "keyDown code {} chars {chars:?} ignoring {bare:?} {}{} source {}",
            event.keyCode(),
            flags(m),
            if event.isARepeat() { " repeat" } else { "" },
            keyboard::source()
        ));
        if m.contains(NSEventModifierFlags::Command) {
            if bare == "q" {
                NSApplication::sharedApplication(self.mtm()).terminate(None);
            }
            return;
        }
        if m.contains(NSEventModifierFlags::Control) {
            let marked = std::mem::take(&mut self.ivars().borrow_mut().marked);
            if !marked.is_empty() {
                log(format!("ctrl commits {marked:?} first"));
                self.ivars().borrow_mut().sent.push_str(&marked);
                if let Some(input) = self.inputContext() {
                    input.discardMarkedText();
                }
            }
            let key = keyboard::ascii(event.keyCode(), m.contains(NSEventModifierFlags::Shift));
            log(format!("ctrl sends Ctrl+{}", key.as_deref().unwrap_or("?")));
            self.ivars().borrow_mut().sent.push_str(&format!("^{}", key.unwrap_or_default().to_uppercase()));
            self.setNeedsDisplay(true);
            return;
        }
        let handled = self.inputContext().is_some_and(|input| input.handleEvent(event));
        log(format!("handled {handled}"));
    }

    /// Where the next character goes, in the view.
    fn cursor(&self) -> (f64, f64) {
        let state = self.ivars().borrow();
        let text = format!("{}{}", state.sent, state.marked);
        let lines = text.split('\n').count() as f64 - 1.0;
        let last = text.rsplit('\n').next().unwrap_or("");
        let width = unicode_columns(last) as f64 * 9.0;
        (LEFT + width, TOP + lines * LINE)
    }

    fn draw(&self) {
        NSColor::textBackgroundColor().set();
        objc2_app_kit::NSRectFill(self.bounds());
        let font = NSFont::monospacedSystemFontOfSize_weight(15.0, 0.0);
        let plain = attributes(&font, &NSColor::textColor(), false);
        let dim = attributes(&font, &NSColor::secondaryLabelColor(), false);
        let marked = attributes(&font, &NSColor::systemBlueColor(), true);
        for (i, line) in HELP.lines().enumerate() {
            // Safety: drawing in drawRect:, with attributes of the right types.
            unsafe { NSString::from_str(line).drawAtPoint_withAttributes(NSPoint::new(LEFT, 12.0 + i as f64 * LINE), Some(&dim)) };
        }
        let state = self.ivars().borrow();
        let mut y = TOP;
        let lines: Vec<&str> = state.sent.split('\n').collect();
        for (i, line) in lines.iter().enumerate() {
            // Safety: as above.
            unsafe { NSString::from_str(line).drawAtPoint_withAttributes(NSPoint::new(LEFT, y), Some(&plain)) };
            if i + 1 == lines.len() && !state.marked.is_empty() {
                let x = LEFT + unicode_columns(line) as f64 * 9.0;
                // Safety: as above.
                unsafe { NSString::from_str(&state.marked).drawAtPoint_withAttributes(NSPoint::new(x, y), Some(&marked)) };
            }
            y += LINE;
        }
    }
}

/// Columns as a terminal counts them, near enough for the spike: wide for Hangul and CJK.
fn unicode_columns(s: &str) -> usize {
    s.chars()
        .map(|c| {
            if ('\u{1100}'..='\u{115f}').contains(&c)
                || ('\u{2e80}'..='\u{a4cf}').contains(&c)
                || ('\u{ac00}'..='\u{d7a3}').contains(&c)
                || ('\u{f900}'..='\u{faff}').contains(&c)
                || ('\u{ff00}'..='\u{ff60}').contains(&c)
            {
                2
            } else {
                1
            }
        })
        .sum()
}

fn attributes(font: &NSFont, color: &NSColor, underline: bool) -> Retained<NSDictionary<NSAttributedStringKey, AnyObject>> {
    // Safety: the keys are AppKit's constants.
    let (font_key, color_key, underline_key) = unsafe { (NSFontAttributeName, NSForegroundColorAttributeName, NSUnderlineStyleAttributeName) };
    let mut keys: Vec<&NSAttributedStringKey> = vec![font_key, color_key];
    let one = NSNumber::new_i32(1);
    let mut values: Vec<&AnyObject> = vec![font.as_ref(), color.as_ref()];
    if underline {
        keys.push(underline_key);
        values.push(one.as_ref());
    }
    NSDictionary::from_slices(&keys, &values)
}

pub fn main() {
    let path = std::env::args().nth(1).unwrap_or_else(|| "macos-spike-ime.log".into());
    LOG.get_or_init(|| (Instant::now(), Mutex::new(File::create(&path).ok())));
    log(format!("log in {path}"));
    let mtm = MainThreadMarker::new().expect("on the main thread");

    let defaults = NSUserDefaults::standardUserDefaults();
    let off = NSNumber::new_bool(false);
    let key = NSString::from_str("ApplePressAndHoldEnabled");
    // Safety: a dictionary of a string key to a number, as registerDefaults: takes.
    unsafe { defaults.registerDefaults(&NSDictionary::from_slices(&[&*key], &[off.as_ref() as &AnyObject])) };
    log(format!("ApplePressAndHoldEnabled {}", defaults.boolForKey(&key)));

    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let frame = NSRect::new(NSPoint::new(200.0, 200.0), NSSize::new(760.0, 520.0));
    // Safety: a new window, released by us (not on close) since we hold it.
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            frame,
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Resizable | NSWindowStyleMask::Miniaturizable,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    // Safety: we keep the window alive ourselves.
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&NSString::from_str("macos-spike: input method"));
    let view = View::new(mtm, frame);
    window.setContentView(Some(&view));
    window.makeFirstResponder(Some(&view));
    // Behind the other windows and without taking the keyboard: to see it start, not to type.
    if std::env::var_os("SPIKE_BEHIND").is_some() {
        window.orderBack(None);
    } else {
        window.makeKeyAndOrderFront(None);
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
    }
    app.run();
}
