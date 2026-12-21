//! A terminal in a host's AppKit view. The host owns its window and runs the main loop.

use super::*;
use objc2::Message;
use objc2_app_kit::{NSAppearanceCustomization, NSView};
use std::{ffi::c_void, ptr::NonNull};

pub(super) struct State {
    pub(super) closed: bool,
    focused: bool,
    expected: Option<u64>,
    responder: bool,
    session: Option<(proto::SessionId, String)>,
    published: bool,
    picture: Option<(u32, u32, Vec<u8>)>,
    wake: Box<dyn Fn()>,
}

impl State {
    pub(super) fn preview(&mut self, pixels: (u32, u32, Vec<u8>)) {
        self.picture = Some(pixels);
        (self.wake)();
    }

    pub(super) fn publish(&mut self, view: &View, responder: bool) {
        let session = view.embedded_session();
        if let (Some(expected), Some((id, name))) = (self.expected, &session) {
            self.expected = None;
            if id.0 != expected || local::resolve(*id).as_ref().ok() != Some(name) {
                self.closed = true;
            }
        }
        if session != self.session || self.closed != self.published || self.responder != responder {
            self.responder = responder;
            self.session = session;
            self.published = self.closed;
            (self.wake)();
        }
    }
}

/// A main-thread handle to one terminal. Dropping it removes only its child view.
pub struct Embedded {
    id: u64,
    content: Retained<TermView>,
    parent: Retained<NSView>,
}

fn rect([x, y, width, height]: [f64; 4], parent: &NSView) -> NSRect {
    let top = if parent.isFlipped() { y } else { parent.bounds().size.height - y - height };
    NSRect::new(NSPoint::new(x, top), NSSize::new(width, height))
}

impl Embedded {
    /// Attach after an explicit user gesture. Coordinates are in points from the top left.
    /// `reserved` chooses host Cmd shortcuts by layout text, key code and Shift.
    /// `wake` schedules a host update, never re-entering AppKit synchronously.
    ///
    /// # Safety
    /// `parent` must be a live NSView in the host window on the main thread.
    pub unsafe fn attach(
        parent: NonNull<c_void>,
        area: [f64; 4],
        session: u64,
        reserved: fn(&str, u16, bool) -> bool,
        wake: impl Fn() + 'static,
    ) -> Result<Self, String> {
        let mtm = MainThreadMarker::new().ok_or("not on main thread")?;
        // Safety: the host supplies a live NSView; the handle keeps it alive.
        let parent = unsafe { parent.cast::<NSView>().as_ref() }.retain();
        let ns = parent.window().ok_or("missing parent window")?;
        let name = local::resolve(proto::SessionId(session)).map_err(|e| e.to_string())?;
        let frame = rect(area, &parent);
        let config = config::Config::for_window(view::mode_of(&parent.effectiveAppearance()));
        let (id, primary) = APP.with(|cell| {
            let mut slot = cell.borrow_mut();
            let app = slot.get_or_insert_with(|| {
                after(TICK, tick);
                after(BLINK, blink);
                App { windows: BTreeMap::new(), next: 0, primary: Kept::default(), pending: None, mtm }
            });
            app.next += 1;
            (app.next, app.primary.clone())
        });
        let content = TermView::new(mtm, frame, id);
        content.embed(reserved);
        let renderer = Renderer::new()?;
        let size = (area[2].round().max(1.) as u32, area[3].round().max(1.) as u32);
        let mut view =
            View::new(Start::Attach(name), config, Box::new(local::Local), Abilities { primary: Primary::Kept(primary) }, size).map_err(|e| e.to_string())?;
        view.embed();
        content.setHidden(true);
        parent.addSubview(&content);
        let Some(layer) = content.metal_layer() else {
            content.removeFromSuperview();
            return Err("missing terminal layer".into());
        };
        layer.setDevice(Some(&renderer.device));
        view.set_scale(ns.backingScaleFactor());
        view.set_size(size);
        let host = Host::Child(State {
            expected: Some(session),
            responder: false,
            focused: false,
            closed: false,
            published: false,
            picture: None,
            session: None,
            wake: Box::new(wake),
        });
        let mut window = Window { view, ns, content: content.clone(), renderer, inline: None, drawn: None, frame_due: false, topbar: false, host };
        window.layer_size();
        APP.with(|cell| {
            let mut slot = cell.borrow_mut();
            let app = slot.as_mut().expect("initialised");
            app.windows.insert(id, window);
            app.apply(id);
        });
        Ok(Self { id, parent, content })
    }

    /// Keep a hidden terminal alive without covering host overlays or taking keys.
    pub fn layout(&self, area: Option<[f64; 4]>, focus: bool) {
        let hidden = area.is_none()
            || APP.with(|cell| {
                cell.borrow()
                    .as_ref()
                    .and_then(|app| app.windows.get(&self.id))
                    .is_none_or(|w| matches!(&w.host, Host::Child(c) if c.closed || c.expected.is_some()))
            });
        if let Some(bounds) = area {
            let frame = rect(bounds, &self.parent);
            if self.content.frame() != frame {
                self.content.setFrame(frame);
            }
        }
        if !hidden && self.content.isHidden() {
            self.content.setHidden(false);
        }
        if let Some(ns) = self.parent.window() {
            if focus && !hidden && !self.content.is_responder() {
                ns.makeFirstResponder(Some(&self.content));
            } else if (!focus || hidden) && self.content.is_responder() {
                ns.makeFirstResponder(Some(&self.parent));
            }
            let on = !hidden && self.content.is_responder() && ns.isKeyWindow();
            window(self.id, move |w| {
                if let Host::Child(child) = &mut w.host
                    && child.focused != on
                {
                    child.focused = on;
                    w.view.focus(on);
                }
            });
        }
        if hidden && !self.content.isHidden() {
            self.content.setHidden(true);
        }
    }

    /// The session with the keys, not necessarily the one first attached.
    pub fn session(&self) -> Option<(u64, String)> {
        APP.with(|cell| {
            let slot = cell.try_borrow().ok()?;
            let Host::Child(child) = &slot.as_ref()?.windows.get(&self.id)?.host else { return None };
            child.session.as_ref().map(|(id, name)| (id.0, name.clone()))
        })
    }

    /// The most recent picture the user explicitly selected, consumed once.
    pub fn take_picture(&self) -> Option<(u32, u32, Vec<u8>)> {
        APP.with(|cell| {
            let mut slot = cell.try_borrow_mut().ok()?;
            let Host::Child(child) = &mut slot.as_mut()?.windows.get_mut(&self.id)?.host else { return None };
            child.picture.take()
        })
    }

    /// A close request belongs to the component, never to its host window.
    pub fn closed(&self) -> bool {
        APP.with(|cell| cell.borrow().as_ref().and_then(|app| app.windows.get(&self.id)).is_none_or(|w| matches!(&w.host, Host::Child(state) if state.closed)))
    }

    /// Transient state which a host restart cannot reconstruct from a session ID.
    pub fn busy(&self) -> bool {
        self.content.composing()
            || APP.with(|cell| {
                cell.try_borrow().ok().is_none_or(|slot| slot.as_ref().and_then(|app| app.windows.get(&self.id)).is_none_or(|w| w.view.embedded_busy()))
            })
    }

    /// A copy of the terminal alone, in RGBA backing pixels, without the surrounding application.
    pub fn snapshot(&self) -> Option<(u32, u32, Vec<u8>)> {
        APP.with(|cell| {
            let mut slot = cell.try_borrow_mut().ok()?;
            let w = slot.as_mut()?.windows.get_mut(&self.id)?;
            let size = w.view.buffer_size();
            let pixels = w.renderer.snapshot(size, |atlas, texture| w.view.frame(atlas, texture))?;
            Some((size.0 as u32, size.1 as u32, pixels))
        })
    }

    /// Whether this terminal currently owns the host's key events.
    pub fn responding(&self) -> bool {
        self.content.is_responder()
    }
}

impl Drop for Embedded {
    fn drop(&mut self) {
        let id = self.id;
        app(move |app| {
            if let Some(mut w) = app.windows.remove(&id) {
                w.view.close();
            }
        });
        if self.content.is_responder()
            && let Some(ns) = self.parent.window()
        {
            ns.makeFirstResponder(Some(&self.parent));
        }
        self.content.removeFromSuperview();
    }
}
