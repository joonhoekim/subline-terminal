//! Picking an element of the page in the web view. A view of the window's own lies over the
//! page while the mode is on: it takes the pointer and the keys and passes on only the scroll
//! wheel, so the page can neither take a click nor make one. The script runs in a content world
//! of its own. The page's own world is not read, so a source comes only from attributes.

use block2::RcBlock;
use dispatch2::MainThreadBound;
use objc2::{
    AnyThread, DefinedClass, MainThreadOnly, Message, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObjectProtocol},
};
use objc2_app_kit::{
    NSAlert, NSBezierPath, NSBitmapImageFileType, NSBitmapImageRep, NSColor, NSEvent, NSImage, NSTextField, NSTextView, NSTrackingArea, NSTrackingAreaOptions,
    NSView,
};
use objc2_foundation::{NSDictionary, NSError, NSPoint, NSRect, NSSize, NSString};
use objc2_web_kit::{WKContentWorld, WKSnapshotConfiguration, WKWebView};
use std::{
    cell::{Cell, RefCell},
    time::Duration,
};
use subline_terminal_core::{lang, view::PageOrigin};

use crate::web::grab::{Aim, Ask, Picked};

/// How long the bar says what became of a pick.
const SAID_FOR: Duration = Duration::from_secs(6);

pub(super) struct Held {
    window: u64,
    origin: PageOrigin,
    web: Retained<WKWebView>,
    /// The viewer's line for the page's address, which says what became of a pick.
    says: Retained<NSTextField>,
    aim: RefCell<Option<Aim>>,
    /// The pointer's latest place, CSS pixels, and whether an answer for an earlier one is due.
    at: Cell<Option<(f64, f64)>>,
    asked: Cell<bool>,
    reading: Cell<bool>,
}

define_class!(
    // Safety: NSView has no subclassing requirements that this breaks, and Overlay has no Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "SublinePickOverlay"]
    #[ivars = Held]
    pub(super) struct Overlay;

    // Safety: NSView implements the protocol.
    unsafe impl NSObjectProtocol for Overlay {}

    impl Overlay {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn takes_keys(&self) -> bool {
            true
        }

        #[unsafe(method(updateTrackingAreas))]
        fn track(&self) {
            for area in self.trackingAreas() {
                self.removeTrackingArea(&area);
            }
            let options = NSTrackingAreaOptions::MouseMoved | NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::ActiveInKeyWindow | NSTrackingAreaOptions::InVisibleRect;
            // Safety: the owner is this view, which removes the area with itself.
            let area = unsafe { NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), self.bounds(), options, Some(self), None) };
            self.addTrackingArea(&area);
            // Safety: NSView's own implementation takes no arguments.
            unsafe { msg_send![super(self), updateTrackingAreas] }
        }

        #[unsafe(method(mouseMoved:))]
        fn moved(&self, event: &NSEvent) {
            self.ivars().at.set(Some(self.point(event)));
            self.aim();
        }

        #[unsafe(method(mouseExited:))]
        fn left(&self, _: &NSEvent) {
            self.ivars().at.set(None);
            self.show(None);
        }

        #[unsafe(method(mouseDown:))]
        fn pressed(&self, event: &NSEvent) {
            self.pick(self.point(event));
        }

        #[unsafe(method(scrollWheel:))]
        fn scrolled(&self, event: &NSEvent) {
            self.ivars().web.scrollWheel(event);
            self.aim();
        }

        #[unsafe(method(keyDown:))]
        fn key(&self, _: &NSEvent) {}

        #[unsafe(method(drawRect:))]
        fn draw(&self, _: NSRect) {
            let aim = self.ivars().aim.borrow();
            let Some(aim) = aim.as_ref() else { return };
            let rect = self.on_view(aim);
            let accent = NSColor::controlAccentColor();
            accent.colorWithAlphaComponent(0.16).setFill();
            NSBezierPath::fillRect(rect);
            accent.setStroke();
            let line = NSRect::new(NSPoint::new(rect.origin.x + 1., rect.origin.y + 1.), NSSize::new((rect.size.width - 2.).max(0.), (rect.size.height - 2.).max(0.)));
            NSBezierPath::strokeRect(line);
        }
    }
);

impl Overlay {
    /// Turns the mode on over `web`: only the viewer's button and the terminal's key come here.
    pub(super) fn over(web: &Retained<WKWebView>, says: &Retained<NSTextField>, window: u64, origin: PageOrigin) -> Retained<Self> {
        let held = Held {
            window,
            origin,
            web: web.clone(),
            says: says.clone(),
            aim: RefCell::new(None),
            at: Cell::new(None),
            asked: Cell::new(false),
            reading: Cell::new(false),
        };
        let allocated = Self::alloc(web.mtm()).set_ivars(held);
        // Safety: NSView's designated initialiser with all ivars set.
        let overlay: Retained<Self> = unsafe { msg_send![super(allocated), initWithFrame: web.frame()] };
        says.setToolTip(Some(&NSString::from_str(lang::t().pick_aim)));
        overlay
    }

    /// The mode ends: an answer still due finds the view gone from its window.
    pub(super) fn end(&self) {
        self.ivars().says.setToolTip(None);
        self.ask(Ask::Off, |_| ());
        self.removeFromSuperview();
    }

    fn point(&self, event: &NSEvent) -> (f64, f64) {
        let p = self.convertPoint_fromView(event.locationInWindow(), None);
        let zoom = self.zoom();
        (p.x / zoom, p.y / zoom)
    }

    /// View points to one of the page's CSS pixels.
    fn zoom(&self) -> f64 {
        // Safety: the live web view is on the main thread.
        unsafe { self.ivars().web.pageZoom() }.max(0.01)
    }

    fn on_view(&self, aim: &Aim) -> NSRect {
        let [x, y, w, h] = aim.seen.map(|v| v * self.zoom());
        NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
    }

    fn show(&self, aim: Option<Aim>) {
        self.ivars().aim.replace(aim);
        self.setNeedsDisplay(true);
    }

    /// Asks the script, and hands `then` its text while the mode is on.
    fn ask(&self, ask: Ask, then: impl Fn(Option<String>) + 'static) {
        let then = RcBlock::new(move |answer: *mut AnyObject, _: *mut NSError| {
            // Safety: WebKit hands a live object or nil.
            let text = unsafe { answer.as_ref() }.and_then(|answer| answer.downcast_ref::<NSString>()).map(|text| text.to_string());
            then(text);
        });
        // Safety: the world and the web view are used on the main thread, where the block runs.
        unsafe {
            let world = WKContentWorld::worldWithName(&NSString::from_str("subline-terminal"), self.mtm());
            self.ivars().web.evaluateJavaScript_inFrame_inContentWorld_completionHandler(&NSString::from_str(&ask.script()), None, &world, Some(&then));
        }
    }

    fn live(&self) -> bool {
        // Safety: the superview is only looked for, on the main thread.
        unsafe { self.superview() }.is_some()
    }

    /// The element under the pointer, asked for once at a time.
    fn aim(&self) {
        let held = self.ivars();
        let Some(at) = held.at.get().filter(|_| !held.asked.get() && !held.reading.get()) else { return };
        held.asked.set(true);
        let this = self.retain();
        self.ask(Ask::Aim(at.0, at.1), move |answer| {
            let held = this.ivars();
            held.asked.set(false);
            if !this.live() || held.reading.get() {
                return;
            }
            this.show(answer.as_deref().and_then(Aim::read).filter(|_| held.at.get().is_some()));
            if held.at.get().is_some_and(|now| now != at) {
                this.aim();
            }
        });
    }

    fn pick(&self, at: (f64, f64)) {
        if self.ivars().reading.replace(true) {
            return;
        }
        let this = self.retain();
        self.ask(Ask::Pick(at.0, at.1), move |answer| {
            if !this.live() {
                return;
            }
            match answer.as_deref().and_then(Picked::read) {
                Some(picked) => {
                    this.show(Some(picked.aim.clone()));
                    this.picture(picked);
                }
                None => {
                    this.ivars().reading.set(false);
                    this.say(lang::t().pick_missed);
                }
            }
        });
    }

    /// What shows of the element, when it did not move while it was taken.
    fn picture(&self, picked: Picked) {
        let mtm = self.mtm();
        let this = self.retain();
        let picked = Cell::new(Some(picked));
        let rect = this.ivars().aim.borrow().as_ref().map(|aim| self.on_view(aim)).unwrap_or_default();
        let taken = RcBlock::new(move |image: *mut NSImage, _: *mut NSError| {
            let Some(picked) = picked.take() else { return };
            // Safety: WebKit hands a live image or nil.
            let png = unsafe { image.as_ref() }.and_then(png);
            let picked = Cell::new(Some(picked));
            let done = this.clone();
            this.ask(Ask::Place, move |answer| {
                let Some(mut picked) = picked.take().filter(|_| done.live()) else { return };
                let still = answer.as_deref().and_then(Aim::read).is_some_and(|now| now.seen == picked.aim.seen);
                if !png.as_ref().filter(|_| still).is_some_and(|png| picked.set_picture(png).is_ok()) {
                    picked.no_picture();
                }
                done.review(picked);
            });
        });
        // Safety: the configuration and the web view are used on the main thread.
        unsafe {
            let configuration = WKSnapshotConfiguration::new(mtm);
            configuration.setRect(rect);
            self.ivars().web.takeSnapshotWithConfiguration_completionHandler(Some(&configuration), &taken);
        }
    }

    /// Shows all that would be pasted, with a line for the user's note.
    fn review(&self, picked: Picked) {
        let mtm = self.mtm();
        let Some(window) = self.window() else { return };
        let t = lang::t();
        let string = NSString::from_str;
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&string(&picked.aim.label));
        alert.addButtonWithTitle(&string(t.pick_paste.trim_end_matches('⏎').trim_end()));
        alert.addButtonWithTitle(&string(t.pick_copy));
        alert.addButtonWithTitle(&string(t.pick_cancel)).setKeyEquivalent(&string("\u{1b}"));
        let width = (window.frame().size.width - 120.).clamp(220., 560.);
        let rect = |y: f64, h: f64| NSRect::new(NSPoint::new(0., y), NSSize::new(width, h));
        let body = NSView::initWithFrame(NSView::alloc(mtm), rect(0., 232.));
        let text = NSTextView::scrollableTextView(mtm);
        text.setFrame(rect(32., 200.));
        if let Some(view) = text.documentView().and_then(|view| view.downcast::<NSTextView>().ok()) {
            view.setString(&string(&picked.lines().join("\n")));
            view.setEditable(false);
        }
        let note = NSTextField::initWithFrame(NSTextField::alloc(mtm), rect(0., 24.));
        note.setPlaceholderString(Some(&string(t.pick_note.trim_end_matches([':', ' ']))));
        body.addSubview(&text);
        body.addSubview(&note);
        alert.setAccessoryView(Some(&body));
        alert.layout();
        alert.window().setInitialFirstResponder(Some(&note));
        let this = self.retain();
        let picked = Cell::new(Some(picked));
        let answered = RcBlock::new(move |button: isize| {
            // NSAlert numbers its buttons from 1000, the first added first.
            if let Some(picked) = picked.take()
                && let 1000 | 1001 = button
            {
                this.paste(picked, note.stringValue().to_string(), button == 1001);
            }
            super::sheet::stop_picking(&this);
        });
        alert.beginSheetModalForWindow_completionHandler(&window, Some(&answered));
    }

    fn paste(&self, picked: Picked, note: String, copy: bool) {
        let origin = self.ivars().origin.clone();
        let says = MainThreadBound::new(self.ivars().says.clone(), self.mtm());
        super::window(self.ivars().window, move |w| {
            let t = lang::t();
            let pasted = if copy { None } else { Some(w.view.paste_picked(&origin, &picked.text(&note, w.view.hands_on(&origin)))) };
            let said = match pasted {
                Some(Ok(())) => t.pick_pasted.to_owned(),
                refused => {
                    w.view.copy_picked(picked.text(&note, false));
                    refused.and_then(Result::err).map_or_else(|| t.pick_copied.to_owned(), t.pick_refused)
                }
            };
            picked.keep();
            say(says.get(w.ns.mtm()), &said);
        });
    }

    fn say(&self, words: &str) {
        say(&self.ivars().says, words);
    }
}

/// `words` in the viewer's line for a while, then what it said before.
fn say(line: &Retained<NSTextField>, words: &str) {
    let before = line.stringValue().to_string();
    line.setStringValue(&NSString::from_str(words));
    let mtm = line.mtm();
    let (line, words) = (MainThreadBound::new(line.clone(), mtm), words.to_owned());
    super::after(SAID_FOR, move |app| {
        let line = line.get(app.mtm);
        if line.stringValue().to_string() == words {
            line.setStringValue(&NSString::from_str(&before));
        }
    });
}

fn png(image: &NSImage) -> Option<Vec<u8>> {
    let bitmap = NSBitmapImageRep::imageRepWithData(&*image.TIFFRepresentation()?)?;
    // Safety: PNG needs no properties, and an empty dictionary has none of a wrong type.
    let data = unsafe { bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }?;
    Some(data.to_vec())
}
