//! A child window owns one WebView2 controller. Creation is asynchronous on the
//! window's COM apartment. Closing the sheet cancels either completion by
//! dropping the last strong reference to the sheet.

use super::{Opening, client_size, launch, modifiers, wide};
use std::{
    cell::{Cell, OnceCell},
    ptr::null_mut,
    rc::Rc,
};
use subline_terminal::web::Page;
use subline_terminal_core::view::View;
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::Win32::{
    Foundation::{E_FAIL, RECT},
    UI::Shell::SHCreateMemStream,
};
use windows_core::{HSTRING, Interface, PCWSTR, PWSTR, Result};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        Graphics::Gdi::{COLOR_BTNFACE, CreateRectRgn, DEFAULT_GUI_FONT, DeleteObject, GetStockObject, ScreenToClient, SetWindowRgn},
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    w,
};

pub(super) const MESSAGE: u32 = WM_APP + 3;
const CLOSE: usize = 1;
const RELOAD: usize = 2;
const FALLBACK: usize = 3;
const TOGGLE: usize = 4;
const CLASS: *const u16 = w!("SublineWebSheet");
const SNAPSHOT: &str = "https://snapshot.invalid/";

pub(super) struct Sheet {
    host: HWND,
    source: HWND,
    close: HWND,
    reload: HWND,
    expand: HWND,
    expanded: Cell<bool>,
    folded_height: Cell<Option<f64>>,
    page: Page,
    anchor: Option<String>,
    automatic: bool,
    drag: Cell<Option<(i32, i32)>>,
    position: Cell<Option<[i32; 6]>>,
    controller: OnceCell<ICoreWebView2Controller>,
}

impl Drop for Sheet {
    fn drop(&mut self) {
        // Safety: the controller and child window belong to this thread, in this order.
        unsafe {
            if let Some(controller) = self.controller.take() {
                let _ = controller.Close();
            }
            DestroyWindow(self.host);
        }
    }
}

/// A synchronous accelerator callback must return before closing the controller.
fn post(host: HWND, action: usize) {
    // Safety: only the child window's handle is passed, never a pointer to Rust state.
    unsafe { PostMessageW(GetParent(host), MESSAGE, action, host as LPARAM) };
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == WM_COMMAND && matches!(wparam, CLOSE | RELOAD | TOGGLE) {
        post(hwnd, wparam);
        return 0;
    }
    if matches!(message, WM_SETCURSOR | WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP | WM_CAPTURECHANGED)
        && (message != WM_SETCURSOR || wparam == hwnd as usize)
        && let Some(sheet) = current().filter(|s| s.host == hwnd && !s.modal() && s.resizable())
        && sheet.grip_event(message)
    {
        return 1;
    }
    // Safety: the message as the window got it.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

fn fallback(page: &Page, view: &mut View) {
    launch(
        match page {
            Page::Address(url) => Opening::Address(url.clone()),
            Page::Snapshot(path) => Opening::Path(path.clone()),
            Page::Question(_) => return view.failed("Questions require an available WebView2 viewer.".into()),
        },
        true,
    );
}

pub(super) fn show(parent: HWND, page: Page, link: String, view: &mut View, scale: f64, automatic: bool) -> Option<Rc<Sheet>> {
    let anchor = view.web_area(&link).filter(|a| a[2] >= 175. && a[3] >= 65.).map(|_| link);
    if automatic && anchor.is_none() {
        return None;
    }
    // Safety: a child class and controls on the terminal's thread. All strings end in NUL.
    let sheet = unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_BTNFACE + 1) as _,
            lpszClassName: CLASS,
            ..Default::default()
        });
        let host =
            CreateWindowExW(0, CLASS, std::ptr::null(), WS_CHILD | WS_CLIPCHILDREN | WS_BORDER, 0, 0, 0, 0, parent, null_mut(), instance, std::ptr::null());
        if host.is_null() {
            if !automatic {
                fallback(&page, view);
            }
            return None;
        }
        let control = |class, text, style, id: usize| {
            let child = CreateWindowExW(0, class, text, WS_CHILD | WS_VISIBLE | style, 0, 0, 0, 0, host, id as _, instance, std::ptr::null());
            SendMessageW(child, WM_SETFONT, GetStockObject(DEFAULT_GUI_FONT) as usize, 0);
            child
        };
        let source = control(w!("EDIT"), w!("Loading…"), (ES_READONLY | ES_AUTOHSCROLL) as u32, 0);
        let collapse = anchor.as_ref().is_some_and(|link| link.contains("#inline"));
        let close = control(w!("BUTTON"), if collapse { w!("−") } else { w!("Close") }, 0, CLOSE);
        let reload = if matches!(page, Page::Address(_)) { control(w!("BUTTON"), w!("Reload"), 0, RELOAD) } else { null_mut() };
        let expand = if anchor.is_some() { control(w!("BUTTON"), w!("Expand"), 0, TOGGLE) } else { null_mut() };
        Rc::new(Sheet {
            host,
            source,
            close,
            reload,
            expand,
            expanded: Cell::new(false),
            folded_height: Cell::default(),
            page,
            anchor,
            automatic,
            drag: Cell::default(),
            position: Cell::default(),
            controller: OnceCell::new(),
        })
    };
    if sheet.source.is_null()
        || sheet.close.is_null()
        || (sheet.expand.is_null() && sheet.anchor.is_some())
        || (sheet.reload.is_null() && matches!(sheet.page, Page::Address(_)))
        || sheet.start().is_err()
    {
        if !automatic {
            fallback(&sheet.page, view);
        }
        return None;
    }
    view.set_inline_web(sheet.anchor.as_deref());
    if !sheet.resize(view, scale, false) {
        view.set_inline_web(None);
        return None;
    }
    if automatic {
        return Some(sheet);
    }
    // Safety: the terminal captured the press that opened the sheet.
    unsafe {
        ReleaseCapture();
        if sheet.visible() {
            SetFocus(sheet.close);
        }
    }
    Some(sheet)
}

impl Sheet {
    fn resizable(&self) -> bool {
        self.anchor.as_ref().is_some_and(|link| link.contains("#inline"))
    }

    fn grip_event(&self, message: u32) -> bool {
        // Safety: mouse capture and coordinates belong to this child on the UI thread.
        unsafe {
            if matches!(message, WM_LBUTTONUP | WM_CAPTURECHANGED) {
                if self.drag.take().is_some() && message == WM_LBUTTONUP {
                    ReleaseCapture();
                    return true;
                }
                return false;
            }
            let mut point = POINT::default();
            if GetCursorPos(&mut point) == 0 {
                return false;
            }
            if message == WM_MOUSEMOVE {
                if let Some((start, direction)) = self.drag.get() {
                    super::with_app(|app| app.view.resize_inline_web(f64::from(start + direction * point.y) / app.scale));
                    return true;
                }
                return false;
            }
            let screen_y = point.y;
            let bounds = self.bounds();
            if ScreenToClient(self.host, &mut point) == 0 || (bounds.top..bounds.bottom).contains(&point.y) {
                return false;
            }
            SetCursor(LoadCursorW(null_mut(), IDC_SIZENS));
            if message == WM_LBUTTONDOWN
                && let Some(area) = self.position.get()
            {
                let direction = if point.y < bounds.top { -1 } else { 1 };
                self.drag.set(Some((area[3] - direction * screen_y, direction)));
                SetCapture(self.host);
            }
            true
        }
    }

    fn start(self: &Rc<Self>) -> Result<()> {
        let profile = tempfile::Builder::new().prefix("slt-web-").tempdir().map_err(|_| E_FAIL)?;
        let path = HSTRING::from(profile.path().as_os_str());
        let weak = Rc::downgrade(self);
        let done = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |status, environment| {
            if let Some(sheet) = weak.upgrade()
                && status.and_then(|_| sheet.create(environment.ok_or(E_FAIL)?, profile)).is_err()
            {
                post(sheet.host, FALLBACK);
            }
            Ok(())
        }));
        // Safety: the UI thread has an STA. The loader copies the path and retains the callback.
        unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &path, None, &done) }
    }

    fn create(self: &Rc<Self>, environment: ICoreWebView2Environment, profile: tempfile::TempDir) -> Result<()> {
        let environment = environment.cast::<ICoreWebView2Environment10>()?;
        let weak = Rc::downgrade(self);
        let keep = environment.clone();
        let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |status, controller| {
            if controller.is_some() {
                remove_after_exit(keep, profile);
            }
            if let Some(sheet) = weak.upgrade()
                && status.and_then(|_| sheet.load(controller.ok_or(E_FAIL)?)).is_err()
            {
                post(sheet.host, FALLBACK);
            }
            Ok(())
        }));
        // Safety: the live child belongs to this apartment. WebView2 retains the completion handler.
        unsafe {
            let options = environment.CreateCoreWebView2ControllerOptions()?;
            options.SetIsInPrivateModeEnabled(true)?;
            environment.CreateCoreWebView2ControllerWithOptions(windows::Win32::Foundation::HWND(self.host), &options, &done)
        }
    }

    fn load(&self, controller: ICoreWebView2Controller) -> Result<()> {
        let host = self.host;
        let source = self.source;
        let question = matches!(self.page, Page::Question(_));
        let snapshot = matches!(self.page, Page::Snapshot(_));
        // Safety: all callbacks run in the sheet's STA and are released on controller.Close().
        unsafe {
            let web = controller.CoreWebView2()?.cast::<ICoreWebView2_18>()?;
            let settings = web.Settings()?;
            settings.SetIsWebMessageEnabled(question)?;
            settings.SetAreHostObjectsAllowed(false)?;
            settings.SetAreDevToolsEnabled(false)?;
            controller.cast::<ICoreWebView2Controller4>()?.SetAllowExternalDrop(false)?;
            let navigation = |frame| {
                NavigationStartingEventHandler::create(Box::new(move |_, args| {
                    let args = args.ok_or(E_FAIL)?;
                    let mut uri = PWSTR::null();
                    args.Uri(&mut uri)?;
                    let uri = take_pwstr(uri);
                    args.SetCancel(if question { !question_navigation(&uri, frame) } else { !allowed(&uri) })
                }))
            };
            web.add_NavigationStarting(&navigation(false), &mut 0)?;
            web.add_FrameNavigationStarting(&navigation(true), &mut 0)?;
            web.add_LaunchingExternalUriScheme(
                &LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, args| args.ok_or(E_FAIL)?.SetCancel(true))),
                &mut 0,
            )?;
            web.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(|_, args| args.ok_or(E_FAIL)?.SetHandled(true))), &mut 0)?;
            web.add_DownloadStarting(&DownloadStartingEventHandler::create(Box::new(|_, args| args.ok_or(E_FAIL)?.SetCancel(true))), &mut 0)?;
            web.add_PermissionRequested(
                &PermissionRequestedEventHandler::create(Box::new(|_, args| args.ok_or(E_FAIL)?.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY))),
                &mut 0,
            )?;
            let changed = SourceChangedEventHandler::create(Box::new(move |web, _| {
                let mut uri = PWSTR::null();
                web.ok_or(E_FAIL)?.Source(&mut uri)?;
                let uri = take_pwstr(uri);
                let text = if question && uri == SNAPSHOT {
                    "Question"
                } else if snapshot && uri == SNAPSHOT {
                    "HTML snapshot"
                } else {
                    &uri
                };
                SetWindowTextW(source, wide(text).as_ptr());
                Ok(())
            }));
            web.add_SourceChanged(&changed, &mut 0)?;
            let keys = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let args = args.ok_or(E_FAIL)?;
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                args.KeyEventKind(&mut kind)?;
                let mut vk = 0;
                args.VirtualKey(&mut vk)?;
                if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && dismiss(vk as u16) {
                    args.SetHandled(true)?;
                    post(host, CLOSE);
                }
                Ok(())
            }));
            controller.add_AcceleratorKeyPressed(&keys, &mut 0)?;
            match &self.page {
                Page::Address(url) => web.Navigate(&HSTRING::from(url))?,
                Page::Snapshot(path) => {
                    let html = std::fs::read(path).map_err(|_| E_FAIL)?;
                    load_snapshot(&web, html, false)?;
                }
                Page::Question(question) => {
                    let reply = question.clone();
                    let received = WebMessageReceivedEventHandler::create(Box::new(move |web, args| {
                        let args = args.ok_or(E_FAIL)?;
                        let mut source = PWSTR::null();
                        args.Source(&mut source)?;
                        let mut message = PWSTR::null();
                        if take_pwstr(source) == SNAPSHOT && args.TryGetWebMessageAsString(&mut message).is_ok() && reply.submit(&take_pwstr(message)) {
                            web.ok_or(E_FAIL)?.ExecuteScript(windows_core::w!("window.sltComplete(true)"), None)?;
                        }
                        Ok(())
                    }));
                    web.add_WebMessageReceived(&received, &mut 0)?;
                    load_snapshot(&web, question.html().as_bytes().to_vec(), true)?;
                }
            }
            controller.SetBounds(self.bounds())?;
            controller.SetIsVisible(self.visible())?;
            let _ = self.controller.set(controller);
        }
        // Safety: an inline page may have lost focus while it was loading.
        if unsafe { GetFocus() } == self.close {
            self.focus();
        }
        Ok(())
    }

    pub(super) fn visible(&self) -> bool {
        // Safety: plain query of this child window.
        unsafe { IsWindowVisible(self.host) != 0 }
    }

    pub(super) fn close(&self) {
        post(self.host, CLOSE);
    }

    pub(super) fn focus(&self) {
        // Safety: the web view or its placeholder button is live on this thread.
        unsafe {
            if let Some(controller) = self.controller.get() {
                let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            } else {
                SetFocus(self.close);
            }
        }
    }

    pub(super) fn moved(&self) {
        if let Some(controller) = self.controller.get() {
            // Safety: this controller is attached to the moved window.
            unsafe {
                let _ = controller.NotifyParentWindowPositionChanged();
            }
        }
    }

    fn bounds(&self) -> RECT {
        let (w, h) = client_size(self.host);
        // Safety: a plain query of the child window.
        let dpi = unsafe { GetDpiForWindow(self.host) };
        let grip = if !self.modal() && self.resizable() { dpi * 10 / 96 } else { 0 };
        RECT { left: 0, top: (dpi * 44 / 96) as i32, right: w as i32, bottom: h.saturating_sub(grip) as i32 }
    }

    pub(super) fn modal(&self) -> bool {
        self.anchor.is_none() || self.expanded.get()
    }

    pub(super) fn folded(&self) -> bool {
        self.folded_height.get().is_some()
    }

    fn minimise(&self, view: &mut View) -> bool {
        let Some(area) = self.anchor.as_deref().filter(|_| self.resizable()).and_then(|a| view.web_area(a)) else { return false };
        self.folded_height.set(Some(area[3]));
        self.expanded.set(false);
        self.position.set(None);
        self.drag.set(None);
        view.set_inline_web(None);
        // Safety: hide the child without closing its WebView2 controller.
        unsafe {
            if let Some(controller) = self.controller.get() {
                let _ = controller.SetIsVisible(false);
            }
            SetWindowTextW(self.expand, w!("Expand"));
            ShowWindow(self.host, SW_HIDE);
        }
        true
    }

    pub(super) fn resume(&self, page: &Page, link: &str, view: &mut View, scale: f64) -> bool {
        let Some(anchor) = &self.anchor else { return false };
        let restore = self.folded() && link == anchor;
        if !restore && !matches!(page, Page::Question(question) if question.anchored_at(anchor)) {
            return false;
        }
        if let Some(height) = self.folded_height.take() {
            view.set_inline_web(Some(anchor));
            view.resize_inline_web(height);
        }
        if restore {
            self.resize(view, scale, false);
            self.focus();
        } else {
            self.toggle(view, scale);
        }
        true
    }

    /// Both sizes share the same child window, controller and page state.
    fn toggle(&self, view: &View, scale: f64) {
        let Some(anchor) = &self.anchor else { return };
        let expand = !self.expanded.get();
        if !expand && view.web_area(anchor).is_none_or(|a| a[2] < 175. || a[3] < 65. || a[5] <= a[4]) {
            return;
        }
        self.expanded.set(expand);
        self.position.set(None);
        // Safety: only anchored sheets have this button and a clipping region.
        unsafe {
            if expand {
                SetWindowRgn(self.host, null_mut(), 1);
            }
            SetWindowTextW(self.expand, if expand { w!("Inline") } else { w!("Expand") });
        }
        self.resize(view, scale, false);
        self.focus();
    }

    /// Move the whole document with the terminal rows. Its window region
    /// clips the visible part without changing the browser's viewport.
    pub(super) fn resize(&self, view: &View, scale: f64, resizing: bool) -> bool {
        // Safety: all controls belong to this child window. A successful
        // SetWindowRgn transfers ownership of the region to Windows.
        unsafe {
            let parent = GetParent(self.host);
            let dpi = GetDpiForWindow(parent) as i32;
            let px = |v| v * dpi / 96;
            let area = if let Some(link) = self.anchor.as_deref().filter(|_| !self.expanded.get()) {
                let Some(area) = inline_area(view.web_area(link), scale, resizing) else { return false };
                if self.folded() {
                    return true;
                }
                area
            } else {
                let (w, h) = client_size(parent);
                let width = (w as i32 - px(40)).clamp(1, px(1440));
                let height = (h as i32 - px(40)).clamp(1, px(1068));
                [(w as i32 - width) / 2, (h as i32 - height) / 2, width, height, 0, height]
            };
            if self.position.replace(Some(area)) == Some(area) {
                return true;
            }
            let [x, y, width, height, top, bottom] = area;
            if bottom <= top || (!self.modal() && (width < px(175) || height < px(65))) {
                if let Some(controller) = self.controller.get() {
                    let _ = controller.SetIsVisible(false);
                }
                ShowWindow(self.host, SW_HIDE);
                return true;
            }
            if !self.modal() {
                let region = CreateRectRgn(0, top, width, bottom);
                if region.is_null() || SetWindowRgn(self.host, region, 1) == 0 {
                    DeleteObject(region);
                    return false;
                }
            }
            MoveWindow(self.host, x, y, width, height, 1);
            let bounds = self.bounds();
            let mut x = bounds.right;
            let buttons = [self.close, self.expand, self.reload];
            let step = px(72).min(bounds.right / buttons.iter().filter(|b| !b.is_null()).count() as i32);
            for button in buttons {
                if !button.is_null() {
                    x -= step;
                    MoveWindow(button, x, px(7), (step - px(5)).max(1), px(30), 1);
                }
            }
            MoveWindow(self.source, px(8), px(12), (x - px(16)).max(0), px(22), 1);
            if let Some(controller) = self.controller.get() {
                let _ = controller.SetBounds(bounds);
                if !self.visible() {
                    let _ = controller.SetIsVisible(true);
                }
                self.moved();
            }
            if !self.visible() {
                ShowWindow(self.host, SW_SHOWNA);
            }
            true
        }
    }
}

/// The terminal may be between grids during an interactive resize. Hide
/// the child until the rows return or the user finishes dragging.
fn inline_area(area: Option<[f64; 6]>, scale: f64, resizing: bool) -> Option<[i32; 6]> {
    area.map(|area| pixels(area, scale)).or_else(|| resizing.then_some([0; 6]))
}

fn pixels([x, y, w, h, top, bottom]: [f64; 6], scale: f64) -> [i32; 6] {
    let px = |v: f64| (v * scale).round() as i32;
    [px(x), px(y), px(x + w) - px(x), px(h), px(top) - px(y), px(bottom) - px(y)]
}

/// The environment must stay alive until the browser unlocks its files.
/// The exit callback releases the last reference to it and the temp folder.
fn remove_after_exit(environment: ICoreWebView2Environment10, profile: tempfile::TempDir) {
    let mut keep = Some((environment.clone(), profile));
    let exited = BrowserProcessExitedEventHandler::create(Box::new(move |_, _| {
        if let Some((_, dir)) = keep.take() {
            let _ = std::thread::Builder::new().spawn(move || drop(dir));
        }
        Ok(())
    }));
    // Safety: the callback is retained by this controller's environment.
    unsafe {
        let _ = environment.add_BrowserProcessExited(&exited, &mut 0);
    }
}

/// NavigateToString has a 2 MiB limit. Serve just this document from memory,
/// without giving the renderer a file URL or access to the cache directory.
fn load_snapshot(web: &ICoreWebView2_18, html: Vec<u8>, question: bool) -> Result<()> {
    // Safety: WebView2 retains the callback. The stream copies the bytes and
    // the response retains the stream.
    unsafe {
        let environment = web.Environment()?;
        let requested = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            let args = args.ok_or(E_FAIL)?;
            let mut uri = PWSTR::null();
            args.Request()?.Uri(&mut uri)?;
            let uri = take_pwstr(uri);
            let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT;
            if question {
                args.ResourceContext(&mut context)?;
            }
            if uri == SNAPSHOT && context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                let stream = SHCreateMemStream(Some(&html)).ok_or(E_FAIL)?;
                let response = environment.CreateWebResourceResponse(
                    &stream,
                    200,
                    windows_core::w!("OK"),
                    windows_core::w!("Content-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nX-Frame-Options: DENY"),
                )?;
                if question {
                    response.Headers()?.AppendHeader(
                        windows_core::w!("Content-Security-Policy"),
                        windows_core::w!("default-src 'none'; script-src 'unsafe-inline' data: blob:; style-src 'unsafe-inline' data:; img-src data: blob:; font-src data:; media-src data: blob:; frame-src about:; base-uri 'none'; form-action 'none'"),
                    )?;
                }
                args.SetResponse(&response)?;
            } else if question {
                let denied = environment.CreateWebResourceResponse(None, 403, windows_core::w!("Forbidden"), PCWSTR::null())?;
                args.SetResponse(&denied)?;
            }
            Ok(())
        }));
        let url = HSTRING::from(SNAPSHOT);
        if question {
            web.AddWebResourceRequestedFilter(windows_core::w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
        } else {
            web.AddWebResourceRequestedFilter(&url, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT)?;
        }
        web.add_WebResourceRequested(&requested, &mut 0)?;
        web.Navigate(&url)
    }
}

fn question_navigation(uri: &str, frame: bool) -> bool {
    if frame { matches!(uri, "about:blank" | "about:srcdoc") } else { uri == SNAPSHOT }
}

fn allowed(uri: &str) -> bool {
    matches!(uri.split_once(':'), Some(("http" | "https" | "about" | "blob", _)))
}

pub(super) fn dismiss(key: u16) -> bool {
    key == VK_ESCAPE || key == VK_W && modifiers().ctrl
}

pub(super) fn current() -> Option<Rc<Sheet>> {
    super::APP.with(|app| app.try_borrow().ok()?.as_ref()?.sheet.clone())
}

pub(super) fn modal() -> bool {
    current().is_some_and(|sheet| sheet.modal())
}

pub(super) fn command(parent: HWND, action: usize, host: HWND) {
    let closed = super::with_app(|app| {
        let sheet = app.sheet.as_ref().filter(|sheet| sheet.host == host)?;
        if action == TOGGLE {
            sheet.toggle(&app.view, app.scale);
            return None;
        }
        if action == RELOAD {
            if let Some(controller) = sheet.controller.get() {
                // Safety: the controller is live on this thread.
                unsafe {
                    let _ = controller.CoreWebView2().and_then(|web| web.Reload());
                }
                sheet.focus();
            }
            return None;
        }
        if action == FALLBACK && !sheet.automatic {
            fallback(&sheet.page, &mut app.view);
        }
        if action == CLOSE && sheet.minimise(&mut app.view) {
            return Some(sheet.clone());
        }
        app.view.set_inline_web(None);
        app.sheet.take()
    });
    if let Some(Some(sheet)) = closed
        && !(action == FALLBACK && sheet.automatic)
    {
        drop(sheet);
        // Safety: the child is gone and its parent takes focus again.
        unsafe {
            SetFocus(parent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_top_level_question_loads_the_shell() {
        assert!(question_navigation(SNAPSHOT, false));
        assert!(!question_navigation(SNAPSHOT, true));
        assert!(question_navigation("about:srcdoc", true));
        assert!(!question_navigation("about:srcdoc", false));
        for frame in [false, true] {
            assert!(!question_navigation("https://example.com/", frame));
        }
    }

    #[test]
    fn navigation_does_not_leave_the_web_view() {
        for url in ["https://example.com/", "http://localhost:8080", "about:blank", "blob:https://example.com/id"] {
            assert!(allowed(url));
        }
        for url in ["file:///C:/local", "ms-settings:display", "mailto:x@y", "slt-web:key", "javascript:alert(1)", "httpx://example.com", ""] {
            assert!(!allowed(url));
        }
    }

    #[test]
    fn missing_rows_only_hide_the_page_during_a_resize() {
        assert_eq!(inline_area(None, 1., true), Some([0; 6]));
        assert_eq!(inline_area(None, 1., false), None);
        let rows = [10., 5., 200., 160., 5., 165.];
        assert_eq!(inline_area(Some(rows), 1., true), Some(pixels(rows, 1.)));
    }

    #[test]
    fn clipped_rows_keep_the_full_viewport_at_fractional_scale() {
        assert_eq!(pixels([10., -40., 200., 160., 20., 100.], 1.25), [13, -50, 250, 200, 75, 175]);
        assert_eq!(pixels([10., -40., 200., 160., 20., 20.], 1.25), [13, -50, 250, 200, 75, 75]);
    }
}
