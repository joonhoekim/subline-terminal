//! One document-modal web view. The sheet owns its controls and is the
//! navigation delegate. AppKit retains it until dismissal.

use crate::web::Page;
use objc2::{
    DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
    sel,
};
use objc2_app_kit::{NSBackingStoreType, NSButton, NSEvent, NSEventModifierFlags, NSTextField, NSWindow, NSWindowStyleMask};
use objc2_foundation::{NSError, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL, NSURLRequest};
use objc2_web_kit::{WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore};

struct Controls {
    source: Retained<NSTextField>,
    web: Retained<WKWebView>,
}

define_class!(
    // Safety: all sheet methods run on AppKit's main thread.
    #[unsafe(super(NSWindow))]
    #[thread_kind = MainThreadOnly]
    #[name = "SublineWebSheet"]
    #[ivars = Controls]
    struct Sheet;

    // Safety: NSWindow implements the protocol.
    unsafe impl NSObjectProtocol for Sheet {}

    // Safety: WebKit supplies the arguments on the main thread. Every
    // navigation gets exactly one answer before the callback returns.
    unsafe impl WKNavigationDelegate for Sheet {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(&self, _: &WKWebView, action: &WKNavigationAction, reply: &block2::DynBlock<dyn Fn(WKNavigationActionPolicy)>) {
            // Safety: the navigation action is valid during this delegate call.
            let url = unsafe { action.request() }.URL();
            let scheme = url.and_then(|u| u.scheme()).map(|s| s.to_string());
            let allow = matches!(scheme.as_deref(), Some("http" | "https" | "about" | "blob"));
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
        /// The menu bar binds these keys to terminal actions, so dispatch them
        /// to the sheet's first responder while this document has the keys.
        #[unsafe(method(performKeyEquivalent:))]
        fn key(&self, event: &NSEvent) -> bool {
            self.shortcut(event)
        }

        #[unsafe(method(cancelOperation:))]
        fn dismiss(&self, _: Option<&AnyObject>) {
            self.end();
        }
    }
);

impl Sheet {
    fn shortcut(&self, event: &NSEvent) -> bool {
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
                "c" => Some(sel!(copy:)),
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
                && let Some(responder) = self.firstResponder()
            {
                // Safety: standard AppKit editing selectors accept a nil sender.
                unsafe { responder.tryToPerform_with(action, None) };
                return true;
            }
        }
        // Safety: forward the original key event to NSWindow.
        unsafe { msg_send![super(self), performKeyEquivalent: event] }
    }

    fn end(&self) {
        if let Some(parent) = self.sheetParent() {
            parent.endSheet(self);
        }
    }
}

pub(super) fn show(parent: &NSWindow, page: Page) -> Result<(), String> {
    if parent.attachedSheet().is_some() {
        return Ok(());
    }
    let mtm = parent.mtm();
    let size = parent.frame().size;
    let width = (size.width - 40.).clamp(300., 1440.);
    let height = (size.height - 80.).clamp(160., 1024.);
    let rect = |x, y, w, h| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
    let label = NSTextField::labelWithString(&NSString::from_str("HTML snapshot"), mtm);
    label.setFrame(rect(16., height + 11., width - 128., 22.));
    label.setSelectable(true);
    // Safety: the view and configuration are created on the main thread. Its
    // document has no script message handler.
    let view = unsafe {
        let config = WKWebViewConfiguration::new(mtm);
        config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), rect(0., 0., width, height), &config)
    };
    let allocated = Sheet::alloc(mtm).set_ivars(Controls { source: label, web: view.clone() });
    // Safety: NSWindow's designated initialiser, on a new Sheet with its ivars set.
    let sheet: Retained<Sheet> = unsafe {
        msg_send![super(allocated), initWithContentRect: rect(0.,0.,width,height + 44.), styleMask: NSWindowStyleMask::Titled, backing: NSBackingStoreType::Buffered, defer: false]
    };
    // Safety: AppKit retains the sheet while presented. The button targets its
    // owning window and the selector takes the sender.
    let close = unsafe {
        sheet.setReleasedWhenClosed(false);
        NSButton::buttonWithTitle_target_action(&NSString::from_str("Close"), Some(&sheet), Some(sel!(cancelOperation:)), mtm)
    };
    close.setFrame(rect(width - 94., height + 6., 82., 32.));
    close.setKeyEquivalent(&NSString::from_str("\u{1b}"));
    close.setKeyEquivalentModifierMask(NSEventModifierFlags::empty());
    // Safety: the weak delegate is the sheet that owns the view.
    unsafe { view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*sheet))) };
    let content = sheet.contentView().ok_or("Missing web content view")?;
    content.addSubview(&sheet.ivars().source);
    content.addSubview(&close);
    content.addSubview(&view);
    match page {
        Page::Address(text) => {
            let address = NSString::from_str(&text);
            let source = &sheet.ivars().source;
            source.setStringValue(&address);
            source.setFrame(rect(16., height + 11., width - 204., 22.));
            // Safety: the target is a sibling web view and accepts reload:.
            let reload = unsafe { NSButton::buttonWithTitle_target_action(&NSString::from_str("Reload"), Some(&view), Some(sel!(reload:)), mtm) };
            reload.setFrame(rect(width - 178., height + 6., 82., 32.));
            reload.setKeyEquivalent(&NSString::from_str("r"));
            reload.setKeyEquivalentModifierMask(NSEventModifierFlags::Command);
            content.addSubview(&reload);
            let url = NSURL::URLWithString(&address).ok_or("Invalid web address")?;
            // Safety: a valid HTTP(S) request on the main thread.
            unsafe { view.loadRequest(&NSURLRequest::requestWithURL(&url)) };
        }
        Page::Snapshot(path) => {
            let html = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            // Safety: a self-contained document without a local file base URL.
            unsafe { view.loadHTMLString_baseURL(&NSString::from_str(&html), None) };
        }
    }
    sheet.setInitialFirstResponder(Some(&view));
    let finish = block2::RcBlock::new(move |_| {
        // Safety: the completion runs on the main thread before releasing this view.
        unsafe { view.stopLoading() };
        view.removeFromSuperview();
    });
    parent.beginSheet_completionHandler(&sheet, Some(&finish));
    Ok(())
}
