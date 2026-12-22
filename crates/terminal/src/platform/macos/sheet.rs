//! A single WebKit document, presented as a sheet or clipped to terminal
//! rows. Enlarging an inline document moves the same live view.

use super::picking::Overlay;
use crate::web::{Page, Question};
use objc2::{
    DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject, ProtocolObject},
    sel,
};
use objc2_app_kit::{NSBackingStoreType, NSButton, NSEvent, NSEventModifierFlags, NSTextField, NSWindow, NSWindowStyleMask};
use objc2_app_kit::{NSCursor, NSView, NSVisualEffectMaterial, NSVisualEffectView};
use objc2_foundation::{NSError, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL, NSURLRequest};
use objc2_web_kit::{
    WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate, WKScriptMessage, WKScriptMessageHandler, WKUserContentController,
    WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
};
use std::cell::{Cell, RefCell};
use subline_terminal_core::{lang, view::PageOrigin};

define_class!(
    // Safety: WebKit calls the handler on the main thread.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SublineQuestionHandler"]
    #[ivars = Question]
    struct QuestionHandler;

    // Safety: NSObject implements the protocol.
    unsafe impl NSObjectProtocol for QuestionHandler {}

    // Safety: the selector and arguments match WKScriptMessageHandler.
    unsafe impl WKScriptMessageHandler for QuestionHandler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn respond(&self, _: &WKUserContentController, message: &WKScriptMessage) {
            // Safety: WebKit supplies a live message on the main thread.
            unsafe {
                if message.frameInfo().isMainFrame()
                    && let Some(web) = message.webView()
                    && let Some(body) = message.body().downcast_ref::<NSString>()
                    && self.ivars().submit(&body.to_string())
                {
                    web.evaluateJavaScript_completionHandler(&NSString::from_str("window.sltComplete(true)"), None);
                }
            }
        }
    }
);

struct Controls {
    /// The window and the session a page to pick on was opened from.
    origin: Option<(u64, PageOrigin)>,
    pick: Option<Retained<NSButton>>,
    picking: RefCell<Option<Retained<Overlay>>>,
    question: bool,
    source: Retained<NSTextField>,
    web: Retained<WKWebView>,
    close: Retained<NSButton>,
    reload: Option<Retained<NSButton>>,
    expand: Option<Retained<NSButton>>,
    expanded: Cell<bool>,
    inline: Option<u64>,
    resizable: bool,
    drag: Cell<Option<(f64, f64)>>,
}

define_class!(
    // Safety: all sheet methods run on AppKit's main thread.
    #[unsafe(super(NSVisualEffectView))]
    #[thread_kind = MainThreadOnly]
    #[name = "SublineWebSheet"]
    #[ivars = Controls]
    struct Sheet;

    // Safety: NSVisualEffectView implements the protocol.
    unsafe impl NSObjectProtocol for Sheet {}

    // Safety: WebKit supplies the arguments on the main thread. Every
    // navigation gets exactly one answer before the callback returns.
    unsafe impl WKNavigationDelegate for Sheet {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(&self, _: &WKWebView, action: &WKNavigationAction, reply: &block2::DynBlock<dyn Fn(WKNavigationActionPolicy)>) {
            // Safety: the navigation action is valid during this delegate call.
            let url = unsafe { action.request() }.URL();
            let scheme = url.and_then(|u| u.scheme()).map(|s| s.to_string());
            let allow = match scheme.as_deref() {
                Some("about") => true,
                Some("http" | "https" | "blob") => !self.ivars().question,
                _ => false,
            };
            reply.call((if allow { WKNavigationActionPolicy::Allow } else { WKNavigationActionPolicy::Cancel },));
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn committed(&self, view: &WKWebView, _: Option<&WKNavigation>) {
            // Safety: WebKit supplies a live view on the main thread.
            if let Some(url) = unsafe { view.URL() }.and_then(|u| u.absoluteString()) && url.to_string() != "about:blank" {
                self.ivars().source.setStringValue(&url);
            }
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn failed(&self, _: &WKWebView, _: Option<&WKNavigation>, error: &NSError) {
            self.ivars().source.setStringValue(&error.localizedDescription());
        }
    }

    impl Sheet {
        #[unsafe(method(resetCursorRects))]
        fn cursors(&self) {
            if self.grip() > 0. {
                #[allow(deprecated)]
                let cursor = NSCursor::resizeUpDownCursor();
                let size = self.bounds().size;
                self.addCursorRect_cursor(rect(0., 0., size.width, self.grip()), &cursor);
                self.addCursorRect_cursor(rect(0., size.height - 7., size.width, 7.), &cursor);
            }
        }

        #[unsafe(method(mouseDown:))]
        fn start_drag(&self, event: &NSEvent) {
            let p = self.convertPoint_fromView(event.locationInWindow(), None);
            let height = self.bounds().size.height;
            if self.grip() > 0. && (p.y < self.grip() || p.y >= height - 7.) {
                let direction = if p.y < self.grip() { -1. } else { 1. };
                self.ivars().drag.set(Some((height - direction * event.locationInWindow().y, direction)));
            }
        }

        #[unsafe(method(mouseDragged:))]
        fn drag(&self, event: &NSEvent) {
            if let Some((start, direction)) = self.ivars().drag.get()
                && let Some(id) = self.ivars().inline
            {
                let height = start + direction * event.locationInWindow().y;
                super::window(id, move |w| w.view.resize_inline_web(height));
            }
        }

        #[unsafe(method(mouseUp:))]
        fn end_drag(&self, _: &NSEvent) {
            self.ivars().drag.set(None);
        }

        /// The menu bar binds these keys to terminal actions, so dispatch them
        /// to the sheet's first responder while this document has the keys.
        #[unsafe(method(performKeyEquivalent:))]
        fn key(&self, event: &NSEvent) -> bool {
            self.shortcut(event)
        }

        #[unsafe(method(toggleSize:))]
        fn toggle_size(&self, _: Option<&AnyObject>) {
            self.toggle();
        }

        #[unsafe(method(togglePicking:))]
        fn toggle_picking(&self, _: Option<&AnyObject>) {
            self.pick();
        }

        #[unsafe(method(cancelOperation:))]
        fn dismiss(&self, _: Option<&AnyObject>) {
            self.end();
        }
    }
);

impl Sheet {
    fn grip(&self) -> f64 {
        if self.ivars().resizable && !self.ivars().expanded.get() { 10. } else { 0. }
    }

    fn shortcut(&self, event: &NSEvent) -> bool {
        if event.keyCode() == 53 {
            if self.ivars().picking.borrow().is_some() {
                self.stop_pick();
            } else {
                self.end();
            }
            return true;
        }
        let flags = event.modifierFlags();
        if flags.contains(NSEventModifierFlags::Command)
            && !flags.intersects(NSEventModifierFlags::Control | NSEventModifierFlags::Option)
            && let Some(key) = event.charactersIgnoringModifiers()
        {
            let edit = match key.to_string().as_str() {
                "w" => {
                    self.end();
                    return true;
                }
                // Caps Lock makes a capital too, and that is still Copy.
                "C" if self.ivars().pick.is_some() && flags.contains(NSEventModifierFlags::Shift) => {
                    self.pick();
                    return true;
                }
                "c" | "C" => Some(sel!(copy:)),
                "v" => Some(sel!(paste:)),
                "x" => Some(sel!(cut:)),
                "a" => Some(sel!(selectAll:)),
                op @ ("+" | "=" | "-" | "0") => {
                    let view = &self.ivars().web;
                    // Safety: the sheet owns the live web view on the main thread.
                    unsafe {
                        let scale = match op {
                            "0" => 1.,
                            "-" => view.pageZoom() / 1.2,
                            _ => view.pageZoom() * 1.2,
                        };
                        view.setPageZoom(scale.clamp(0.25, 5.));
                    }
                    return true;
                }
                _ => None,
            };
            if let Some(action) = edit
                && let Some(responder) = self.window().and_then(|window| window.firstResponder())
            {
                // Safety: standard AppKit editing selectors accept a nil sender.
                unsafe { responder.tryToPerform_with(action, None) };
                return true;
            }
        }
        // Safety: forward the original key event to NSVisualEffectView.
        unsafe { msg_send![super(self), performKeyEquivalent: event] }
    }

    /// Turns picking on, or off when it is on.
    fn pick(&self) {
        let c = self.ivars();
        if c.picking.borrow().is_some() {
            return self.stop_pick();
        }
        let Some((window, origin)) = &c.origin else { return };
        let overlay = Overlay::over(&c.web, &c.source, *window, origin.clone());
        self.addSubview(&overlay);
        if let Some(window) = self.window() {
            window.makeFirstResponder(Some(&overlay));
        }
        c.picking.replace(Some(overlay));
        self.name_pick();
    }

    fn stop_pick(&self) {
        let c = self.ivars();
        let Some(overlay) = c.picking.take() else { return };
        overlay.end();
        if let Some(window) = self.window() {
            window.makeFirstResponder(Some(&c.web));
        }
        self.name_pick();
    }

    fn name_pick(&self) {
        let c = self.ivars();
        if let Some(button) = &c.pick {
            let t = lang::t();
            button.setTitle(&NSString::from_str(if c.picking.borrow().is_some() { t.pick_cancel } else { t.pick_button }));
        }
    }

    fn toggle(&self) {
        let controls = self.ivars();
        if let Some(id) = controls.inline {
            controls.expanded.set(!controls.expanded.get());
            super::window(id, |w| w.sync_web());
        }
    }

    fn end(&self) {
        self.stop_pick();
        if let Some(id) = self.ivars().inline {
            // AppKit is still delivering the event to a control we own.
            super::after(std::time::Duration::ZERO, move |app| {
                if let Some(w) = app.windows.get_mut(&id) {
                    if let Some(inline) = &mut w.inline
                        && inline.document.ivars().resizable
                        && let Some(area) = w.view.web_area(&inline.link)
                    {
                        inline.folded = Some(area[3]);
                        inline.document.ivars().expanded.set(false);
                        inline.document.ivars().drag.set(None);
                        inline.clip.setHidden(true);
                    } else {
                        w.inline = None;
                    }
                    w.view.set_inline_web(None);
                    w.ns.makeFirstResponder(Some(&w.content));
                }
            });
        } else if let Some(window) = self.window()
            && let Some(parent) = window.sheetParent()
        {
            parent.endSheet(&window);
        }
    }

    fn arrange(&self, frame: NSRect) {
        self.setFrame(frame);
        let c = self.ivars();
        let width = frame.size.width;
        let height = (frame.size.height - 38.).max(1.);
        let grip = self.grip();
        let page = rect(0., grip, width, (height - grip).max(1.));
        c.web.setFrame(page);
        if let Some(overlay) = &*c.picking.borrow() {
            overlay.setFrame(page);
        }
        let mut right = width - 6.;
        let mut place = |button: &NSButton, w: f64| {
            right -= w;
            button.setFrame(rect(right, height + 3., w, if grip > 0. { 28. } else { 32. }));
        };
        place(&c.close, 72.);
        if let Some(expand) = &c.expand {
            expand.setTitle(&NSString::from_str(if c.expanded.get() { "Inline" } else { "Expand" }));
            place(expand, 80.);
        }
        // Its key turns picking on where its button has no room.
        if let Some(pick) = &c.pick {
            pick.setHidden(width < 250.);
            if width >= 250. {
                place(pick, 76.);
            }
        }
        if let Some(reload) = &c.reload {
            reload.setHidden(width < 410.);
            if width >= 410. {
                place(reload, 76.);
            }
        }
        c.source.setFrame(rect(10., height + 7., (right - 16.).max(0.), 22.));
    }
}

/// Ends the mode `overlay` is of, from the overlay's own answer.
pub(super) fn stop_picking(overlay: &Overlay) {
    // Safety: the superview is read on the main thread, and only this module puts an overlay
    // in a view.
    if let Some(sheet) = unsafe { overlay.superview() }.and_then(|view| view.downcast::<Sheet>().ok()) {
        sheet.stop_pick();
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

fn document(parent: &NSWindow, page: Page, origin: (u64, PageOrigin), inline: Option<u64>, resizable: bool) -> Result<Retained<Sheet>, String> {
    let mtm = parent.mtm();
    let source = NSTextField::labelWithString(&NSString::from_str("HTML snapshot"), mtm);
    source.setSelectable(true);
    let question = matches!(page, Page::Question(_));
    // Safety: each main-thread view has its own configuration and retains its handler through the controller.
    let web = unsafe {
        let config = WKWebViewConfiguration::new(mtm);
        config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        if let Page::Question(q) = &page {
            let allocated = QuestionHandler::alloc(mtm).set_ivars(q.clone());
            let handler: Retained<QuestionHandler> = msg_send![super(allocated), init];
            config.userContentController().addScriptMessageHandler_name(ProtocolObject::from_ref(&*handler), &NSString::from_str("sltRespond"));
        }
        WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), rect(0., 0., 1., 1.), &config)
    };
    // Safety: each action below accepts the button as sender. The owning
    // view keeps the targets alive for the lifetime of its controls.
    let button = |title: &str, action| unsafe { NSButton::buttonWithTitle_target_action(&NSString::from_str(title), None, Some(action), mtm) };
    let close = button(if resizable { "−" } else { "Close" }, sel!(cancelOperation:));
    if resizable {
        close.setToolTip(Some(&NSString::from_str("Collapse")));
    }
    let expand = inline.map(|_| button("Expand", sel!(toggleSize:)));
    let reload = matches!(page, Page::Address(_)).then(|| button("Reload", sel!(reload:)));
    let pick = (!question).then(|| button(lang::t().pick_button, sel!(togglePicking:)));
    let allocated = Sheet::alloc(mtm).set_ivars(Controls {
        origin: (!question).then_some(origin),
        pick,
        picking: RefCell::new(None),
        question,
        web,
        source,
        close,
        reload,
        expand,
        expanded: Cell::new(false),
        inline,
        resizable,
        drag: Cell::new(None),
    });
    // Safety: NSVisualEffectView's designated initialiser with all ivars set.
    let doc: Retained<Sheet> = unsafe { msg_send![super(allocated),initWithFrame:rect(0.,0.,1.,1.)] };
    doc.setMaterial(NSVisualEffectMaterial::WindowBackground);
    let c = doc.ivars();
    // Safety: the view owns its controls and is the web view's weak delegate.
    unsafe {
        c.web.setNavigationDelegate(Some(ProtocolObject::from_ref(&*doc)));
        c.close.setTarget(Some(&doc));
        if let Some(b) = &c.expand {
            b.setTarget(Some(&doc));
        }
        if let Some(b) = &c.pick {
            b.setTarget(Some(&doc));
        }
        if let Some(b) = &c.reload {
            b.setTarget(Some(&c.web));
        }
    }
    doc.addSubview(&c.source);
    doc.addSubview(&c.close);
    doc.addSubview(&c.web);
    if let Some(b) = &c.expand {
        doc.addSubview(b);
    }
    if let Some(b) = &c.pick {
        doc.addSubview(b);
    }
    if let Some(b) = &c.reload {
        b.setKeyEquivalent(&NSString::from_str("r"));
        b.setKeyEquivalentModifierMask(NSEventModifierFlags::Command);
        doc.addSubview(b);
    }
    match page {
        Page::Address(text) => {
            let address = NSString::from_str(&text);
            c.source.setStringValue(&address);
            let url = NSURL::URLWithString(&address).ok_or("Invalid web address")?;
            // Safety: a valid HTTP(S) request on the main thread.
            unsafe { c.web.loadRequest(&NSURLRequest::requestWithURL(&url)) };
        }
        Page::Question(q) => {
            c.source.setStringValue(&NSString::from_str("Question"));
            // Safety: the trusted shell loads in memory without a base URL.
            unsafe { c.web.loadHTMLString_baseURL(&NSString::from_str(q.html()), None) }.ok_or("WebKit cannot display this question")?;
        }
        Page::Snapshot(path) => {
            let html = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            // Safety: a self-contained document without a file base URL.
            unsafe { c.web.loadHTMLString_baseURL(&NSString::from_str(&html), None) };
        }
    }
    Ok(doc)
}

pub(super) fn show(parent: &NSWindow, page: Page, origin: (u64, PageOrigin)) -> Result<(), String> {
    if parent.attachedSheet().is_some() {
        return Ok(());
    }
    let size = parent.frame().size;
    let frame = rect(0., 0., (size.width - 40.).clamp(300., 1440.), (size.height - 80.).clamp(160., 1024.) + 44.);
    let doc = document(parent, page, origin, None, false)?;
    // Safety: a new sheet retained by AppKit until dismissal.
    let window = unsafe {
        let window = NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(parent.mtm()),
            frame,
            NSWindowStyleMask::Titled,
            NSBackingStoreType::Buffered,
            false,
        );
        window.setReleasedWhenClosed(false);
        window
    };
    window.setContentView(Some(&doc));
    doc.arrange(frame);
    window.setInitialFirstResponder(Some(&doc.ivars().web));
    let finish = block2::RcBlock::new(move |_| {
        // Safety: AppKit completes the sheet on the main thread.
        unsafe { doc.ivars().web.stopLoading() };
        doc.ivars().web.removeFromSuperview();
    });
    parent.beginSheet_completionHandler(&window, Some(&finish));
    Ok(())
}

pub(super) struct Inline {
    link: String,
    pub(super) folded: Option<f64>,
    clip: Retained<NSView>,
    document: Retained<Sheet>,
}

impl Drop for Inline {
    fn drop(&mut self) {
        // Safety: inline views are owned by the main-thread window.
        unsafe { self.document.ivars().web.stopLoading() };
        self.clip.removeFromSuperview();
    }
}

impl super::Window {
    pub(super) fn web(&mut self, id: u64, link: String, automatic: bool) -> Result<(), String> {
        let page = crate::web::resolve(&link)?;
        if let Some(inline) = &mut self.inline {
            let restore = inline.folded.is_some() && inline.link == link;
            if restore || matches!(&page, Page::Question(question) if question.anchored_at(&inline.link)) {
                if let Some(height) = inline.folded.take() {
                    self.view.set_inline_web(Some(&inline.link));
                    self.view.resize_inline_web(height);
                }
                inline.document.ivars().expanded.set(!restore);
                self.sync_web();
                if !automatic
                    && let Some(inline) = &self.inline
                    && !inline.clip.isHidden()
                {
                    self.ns.makeFirstResponder(Some(&inline.document.ivars().web));
                }
                return Ok(());
            }
        }
        if !link.contains('#') || self.view.web_area(&link).is_none_or(|a| a[2] < 175. || a[3] < 65.) {
            return if automatic { Ok(()) } else { show(&self.ns, page, (id, self.view.page_origin())) };
        }
        let document = document(&self.ns, page, (id, self.view.page_origin()), Some(id), link.contains("#inline"))?;
        let clip = NSView::new(self.ns.mtm());
        clip.setClipsToBounds(true);
        clip.addSubview(&document);
        self.content.addSubview(&clip);
        self.view.set_inline_web(Some(&link));
        self.inline = Some(Inline { link, clip, document, folded: None });
        self.sync_web();
        if !automatic
            && let Some(inline) = &self.inline
            && !inline.clip.isHidden()
        {
            self.ns.makeFirstResponder(Some(&inline.document.ivars().web));
        }
        Ok(())
    }

    pub(super) fn sync_web(&mut self) {
        let Some(inline) = &self.inline else { return };
        let Some([x, y, width, height, top, bottom]) = self.view.web_area(&inline.link) else {
            if self.content.inLiveResize() {
                inline.clip.setHidden(true);
                return;
            }
            self.inline = None;
            self.view.set_inline_web(None);
            self.ns.makeFirstResponder(Some(&self.content));
            return;
        };
        if inline.folded.is_some() {
            return;
        }
        let hidden = !inline.document.ivars().expanded.get() && (bottom <= top || width < 175.);
        inline.clip.setHidden(hidden);
        if hidden {
            if !self.content.is_responder() {
                self.ns.makeFirstResponder(Some(&self.content));
            }
            return;
        }
        let (outer, inner) = if inline.document.ivars().expanded.get() {
            let b = self.content.bounds().size;
            let frame = rect(8., 32., (b.width - 16.).max(1.), (b.height - 40.).max(1.));
            (frame, rect(0., 0., frame.size.width, frame.size.height))
        } else {
            // TermView's origin is top left. The clipping view's is bottom left.
            (rect(x, top, width, bottom - top), rect(0., bottom - y - height, width, height))
        };
        if inline.clip.frame() != outer {
            inline.clip.setFrame(outer);
        }
        if inline.document.frame() != inner {
            inline.document.arrange(inner);
        }
    }
}
