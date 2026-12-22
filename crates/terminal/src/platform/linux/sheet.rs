//! Input and lifetime of the browser over the Wayland window.

use serde_json::json;
use smithay_client_toolkit::reexports::calloop::RegistrationToken;
use std::time::Instant;
use subline_terminal::web::Page;
use subline_terminal_core::lang;

use super::{
    chromium::{Browser, Update},
    picking::Picking,
    *,
};

pub const BAR: u32 = 36;
pub const GRIP: f64 = 12.;

pub struct Sheet {
    pub browser: Browser,
    pub picking: Picking,
    /// Something shown changed while a frame was on its way.
    pub stale: bool,
    source: RegistrationToken,
    fallback: Option<String>,
    pub started: Instant,
    pub expanded: bool,
    pub loading: bool,
    pub inline: Option<String>,
    pub area: [f64; 6],
    pub keys: bool,
    pub live: bool,
    pub loaded: bool,
    pub frame: Option<image::RgbaImage>,
    pub buttons: u32,
    pub folded: bool,
    drag: Option<(f64, f64, f64)>,
    pub drawn: (f64, f64),
    pub size: (u32, u32),
    before_expand: Option<f64>,
    automatic: bool,
}

fn whole((w, h): (u32, u32)) -> [f64; 6] {
    [0., 0., w as f64, h as f64, 0., h as f64]
}

fn viewport([_, _, w, h, _, _]: [f64; 6]) -> (u32, u32) {
    let (w, h) = (w.max(1.), (h - BAR as f64).max(1.));
    let scale = (2048. / w.max(h)).min(1.);
    ((w * scale).round().max(1.) as u32, (h * scale).round().max(1.) as u32)
}

fn inside([x, _, width, _, top, bottom]: [f64; 6], (u, v): (f64, f64)) -> bool {
    (x..x + width).contains(&u) && (top..bottom).contains(&v)
}

impl App {
    fn web_fallback(&mut self, fallback: Option<String>) {
        if let Some(target) = fallback {
            open::open(target);
        } else {
            self.view.failed("A reply needs a local Chromium or Chrome viewer".into());
        }
    }

    pub fn preview(&mut self, link: String, page: Page, automatic: bool) {
        if self.web.as_ref().is_some_and(|w| w.folded && w.inline.as_deref() == Some(&link)) {
            self.restore_inline(false);
            return;
        }
        if let Page::Question(question) = &page
            && let Some(web) = &mut self.web
            && web.inline.as_deref().is_some_and(|link| question.anchored_at(link))
        {
            self.restore_inline(true);
            return;
        }
        if self.web.is_some() {
            self.end_web(false);
        }
        let (fallback, title, live) = match &page {
            Page::Address(url) => (Some(url.clone()), url.as_str(), true),
            Page::Question(_) => (None, "Review response", false),
            Page::Snapshot(path) => (Some(path.to_string_lossy().into_owned()), "HTML snapshot", false),
        };
        let area = self.view.web_area(&link).filter(|a| a[2] >= 2. * BAR as f64 && a[3] > BAR as f64 && a[5] > a[4]);
        if automatic && area.is_none() {
            return;
        }
        let inline = area.map(|_| link);
        let area = area.unwrap_or_else(|| whole(self.view.logical_size()));
        let (updates, received) = channel::sync_channel(1);
        let origin = (!matches!(&page, Page::Question(_))).then(|| self.view.page_origin());
        let title = format!("Web · {} · Esc", title.chars().take(512).collect::<String>());
        let size = viewport_with_grip(area, is_resizable(inline.as_deref()));
        let Ok(browser) = Browser::start(page, size, updates) else {
            if automatic {
                return self.view.failed("Inline HTML needs a local Chromium or Chrome viewer".into());
            }
            return self.web_fallback(fallback);
        };
        let Ok(source) = self.loop_handle.insert_source(received, |event, _, app: &mut App| {
            let Some(web) = &mut app.web else { return };
            match event {
                channel::Event::Msg(Update::Address(url)) => app.window.set_title(format!("Web · {url} · Esc")),
                channel::Event::Msg(Update::Loading(loading)) => {
                    web.loading = loading;
                    app.draw();
                }
                channel::Event::Msg(Update::Frame(frame)) => {
                    web.loaded = true;
                    web.frame = Some(frame);
                    if !web.folded && !app.frame_pending {
                        app.draw();
                    }
                    app.aim_again();
                }
                channel::Event::Msg(Update::Found(found)) => app.found(found),
                channel::Event::Closed => app.end_web(true),
            }
            app.apply();
        }) else {
            if automatic {
                return self.view.failed("Cannot start inline HTML viewer".into());
            }
            return self.web_fallback(fallback);
        };
        self.view.set_inline_web(inline.as_deref());
        self.web = Some(Sheet {
            browser,
            picking: Picking::new(origin),
            stale: false,
            source,
            fallback,
            inline,
            area,
            keys: !automatic,
            expanded: false,
            loading: live,
            started: Instant::now(),
            live,
            loaded: false,
            frame: None,
            buttons: 0,
            drag: None,
            folded: false,
            drawn: (0., 0.),
            size,
            before_expand: None,
            automatic,
        });
        self.window.set_title(title);
        self.cursor.shape(view::PointerShape::Usual);
        if !automatic {
            self.ime.discard();
            self.view.focus(false);
        }
        self.draw();
    }

    fn restore_inline(&mut self, expanded: bool) {
        let Some(web) = &mut self.web else {
            return;
        };
        if web.folded {
            self.view.set_inline_web(web.inline.as_deref());
            self.view.resize_inline_web(web.area[3]);
        }
        if expanded && !web.expanded {
            web.before_expand = Some(web.area[3]);
        }
        web.folded = false;
        web.expanded = expanded;
        web.keys = true;
        self.ime.discard();
        self.view.focus(false);
        self.draw();
    }

    fn minimise_web(&mut self) {
        self.drop_pick();
        let Some(web) = &mut self.web else {
            return;
        };
        if !is_resizable(web.inline.as_deref()) {
            return self.end_web(false);
        }
        if web.expanded
            && let Some(height) = web.before_expand
        {
            web.area[3] = height;
        }
        web.folded = true;
        web.keys = false;
        web.buttons = 0;
        web.drag = None;
        web.expanded = false;
        self.view.set_inline_web(None);
        self.window.set_title(self.title.clone());
        self.cursor.shape(view::PointerShape::Usual);
        self.ime.discard();
        self.view.focus(self.focused);
        self.draw();
    }

    pub fn finish_web(&mut self) {
        if let Some(web) = self.web.take() {
            self.loop_handle.remove(web.source);
            web.browser.finish();
        }
    }

    pub fn web_timeout(&mut self) {
        let Some(web) = &mut self.web else { return };
        if web.picking.quieted() {
            return self.draw_web_soon();
        }
        if !web.loaded && web.started.elapsed() > Duration::from_secs(10) {
            self.end_web(true);
        } else if (!web.loaded || web.loading) && !self.frame_pending {
            self.draw();
        }
    }

    pub fn end_web(&mut self, failed: bool) {
        self.drop_pick();
        let Some(web) = self.web.take() else { return };
        self.view.set_inline_web(None);
        self.cursor.shape(view::PointerShape::Usual);
        self.loop_handle.remove(web.source);
        if let Some((gpu, renderer)) = &mut self.gpu {
            renderer.close_web(&gpu.gl);
        }
        self.window.set_title(self.title.clone());
        self.ime.discard();
        self.view.focus(self.focused);
        if failed {
            if web.loaded || web.automatic {
                self.view.failed("Web preview closed".into());
            } else {
                self.web_fallback(web.fallback);
            }
        }
    }

    pub fn web_key(&mut self, event: &KeyEvent, down: bool, repeat: bool) -> bool {
        self.view.used();
        if self.web_shortcut == Some(event.keysym) {
            if !down {
                self.web_shortcut = None;
            }
            return true;
        }
        let Some(web) = self.web.as_ref().filter(|web| web.keys) else { return false };
        if down
            && !repeat
            && self.modifiers.ctrl
            && self.modifiers.shift
            && matches!(event.keysym, Keysym::c | Keysym::C)
            && web.picking.offered()
            && !web.picking.reviewing()
        {
            self.web_shortcut = Some(event.keysym);
            self.toggle_pick();
        } else if web.picking.on() {
            if down && self.pick_key(event, repeat) {
                self.web_shortcut = Some(event.keysym);
            }
        } else if down && !repeat && (event.keysym == Keysym::Escape || self.modifiers.ctrl && matches!(event.keysym, Keysym::w | Keysym::W)) {
            self.web_shortcut = Some(event.keysym);
            self.minimise_web();
        } else if down && self.modifiers.ctrl && matches!(event.keysym, Keysym::r | Keysym::R) {
            web.reload();
        } else {
            let (name, code) = match event.keysym {
                Keysym::Return | Keysym::KP_Enter => ("Enter", 13),
                Keysym::BackSpace => ("Backspace", 8),
                Keysym::Delete => ("Delete", 46),
                Keysym::Left => ("ArrowLeft", 37),
                Keysym::Up => ("ArrowUp", 38),
                Keysym::Right => ("ArrowRight", 39),
                Keysym::Down => ("ArrowDown", 40),
                Keysym::Tab | Keysym::ISO_Left_Tab => ("Tab", 9),
                Keysym::Home => ("Home", 36),
                Keysym::End => ("End", 35),
                Keysym::Page_Up => ("PageUp", 33),
                Keysym::Page_Down => ("PageDown", 34),
                _ => {
                    let Some(text) = event.utf8.as_deref() else { return true };
                    let code = text.chars().next().filter(char::is_ascii).map_or(0, |c| c.to_ascii_uppercase() as u32);
                    (text, code)
                }
            };
            let text = if down && !self.modifiers.ctrl && !self.modifiers.alt { event.utf8.as_deref().unwrap_or("") } else { "" };
            web.browser.send(
                "Input.dispatchKeyEvent",
                json!({
                    "type":if down {"keyDown"} else {"keyUp"}, "key":name, "text":text, "autoRepeat":repeat,
                    "windowsVirtualKeyCode":code,"modifiers":mods(self.modifiers)
                }),
            );
        }
        true
    }

    pub fn web_pointer(&mut self, event: &PointerEvent) -> bool {
        if !matches!(event.kind, PointerEventKind::Enter { .. } | PointerEventKind::Leave { .. }) {
            self.view.used();
        }
        if matches!(event.kind, PointerEventKind::Release { button: BTN_LEFT, .. }) && std::mem::take(&mut self.web_close_press) {
            return true;
        }
        let Some(web) = self.web.as_mut().filter(|w| !w.folded) else { return false };
        if let Some((origin, start, sign)) = web.drag {
            match event.kind {
                PointerEventKind::Motion { .. } => {
                    self.view.resize_inline_web(start + sign * (event.position.1 - origin));
                }
                PointerEventKind::Release { button: BTN_LEFT, .. } | PointerEventKind::Leave { .. } => {
                    web.drag = None;
                    self.cursor.shape(view::PointerShape::Usual);
                }
                _ => {}
            }
            return true;
        }
        let over = !web.in_place() || web.buttons != 0 || inside(web.area, event.position);
        if matches!(event.kind, PointerEventKind::Press { .. }) && web.keys != over {
            web.keys = over;
            self.ime.discard();
            self.view.focus(!over && self.focused);
        }
        if !over || matches!(event.kind, PointerEventKind::Leave { .. }) {
            self.cursor.shape(view::PointerShape::Usual);
            self.pick_pointer(None, &event.kind);
            return over;
        }
        let [left, top, width, height, _, _] = web.area;
        let (x, y) = (event.position.0 - left, event.position.1 - top);
        if let PointerEventKind::Enter { serial } = event.kind {
            self.cursor.entered(serial);
        }
        let grip = web.grip();
        let top_grip = y < BAR as f64 && x >= BAR as f64 && x < width - f64::from((2 + u32::from(web.picking.offered())) * BAR) && !web.picking.speaks();
        if grip > 0. && web.buttons == 0 && (top_grip || y >= height - grip) {
            if matches!(event.kind, PointerEventKind::Axis { .. }) {
                return false;
            }
            self.cursor.shape(view::PointerShape::Rows);
            if matches!(event.kind, PointerEventKind::Press { button: BTN_LEFT, .. }) {
                web.drag = Some((event.position.1, height, if top_grip { -1. } else { 1. }));
            }
            return true;
        }
        self.cursor.shape(view::PointerShape::Usual);
        if y < BAR as f64 && web.buttons == 0 {
            let picking = web.picking.on();
            if let PointerEventKind::Press { button: BTN_LEFT, serial, .. } = event.kind {
                let slot = ((width - x) / BAR as f64) as u32;
                self.serial = serial;
                if picking {
                    self.web_close_press = true;
                    let reviewing = web.picking.reviewing();
                    let paste = self.view.page_button_width(lang::t().pick_paste);
                    if reviewing && slot > 0 && x >= width - BAR as f64 - paste {
                        self.paste_pick(false);
                    } else if slot == 0 || slot == 1 && !reviewing {
                        self.leave_pick();
                    }
                } else if web.picking.offered() && slot == web.pick_slot() {
                    self.web_close_press = true;
                    self.toggle_pick();
                } else if x >= width - BAR as f64 {
                    self.web_close_press = true;
                    self.minimise_web();
                } else if web.inline.is_some() && x >= width - 2. * BAR as f64 {
                    self.web_close_press = true;
                    web.toggle_size();
                    self.draw();
                } else if x < BAR as f64 && web.live {
                    web.reload();
                } else if !web.in_place()
                    && let Some(seat) = &self.seat
                {
                    self.window.move_(seat, serial);
                }
            } else if picking {
                self.pick_pointer(None, &event.kind);
            }
            return true;
        }
        let (w, h) = viewport_with_grip(web.area, grip > 0.);
        let x = x * w as f64 / width.max(1.);
        let y = (y - BAR as f64) * h as f64 / (height - BAR as f64 - grip).max(1.);
        if web.picking.on() {
            let wheel = matches!(event.kind, PointerEventKind::Axis { .. });
            let reviewing = web.picking.reviewing();
            self.pick_pointer(Some((x, y)), &event.kind);
            if !wheel || reviewing {
                return true;
            }
        }
        let Some(web) = &mut self.web else { return true };
        let (kind, button, dx, dy) = match event.kind {
            PointerEventKind::Press { button, .. } => ("mousePressed", button, 0., 0.),
            PointerEventKind::Release { button, .. } => ("mouseReleased", button, 0., 0.),
            PointerEventKind::Motion { .. } | PointerEventKind::Enter { .. } => ("mouseMoved", 0, 0., 0.),
            PointerEventKind::Axis { horizontal, vertical, .. } => ("mouseWheel", 0, horizontal.absolute, vertical.absolute),
            _ => return true,
        };
        let (button, mask) = match button {
            BTN_LEFT => ("left", 1),
            BTN_RIGHT => ("right", 2),
            BTN_MIDDLE => ("middle", 4),
            _ => ("none", 0),
        };
        if kind == "mousePressed" {
            web.buttons |= mask;
        }
        if kind == "mouseReleased" {
            if web.buttons & mask == 0 {
                return true;
            }
            web.buttons &= !mask;
        }
        web.browser.send(
            "Input.dispatchMouseEvent",
            json!({
                "type":kind,"x":x,"y":y,"button":button,"buttons":web.buttons,"clickCount":u32::from(mask!=0),
                "deltaX":dx,"deltaY":dy,"modifiers":mods(self.modifiers)
            }),
        );
        true
    }
}

fn mods(m: Modifiers) -> u32 {
    m.alt as u32 | (m.ctrl as u32) << 1 | (m.logo as u32) << 2 | (m.shift as u32) << 3
}

fn is_resizable(link: Option<&str>) -> bool {
    link.is_some_and(|s| s.contains("#inline"))
}

fn viewport_with_grip(mut area: [f64; 6], grip: bool) -> (u32, u32) {
    if grip {
        area[3] -= GRIP;
    }
    viewport(area)
}

impl Sheet {
    pub fn grip(&self) -> f64 {
        if self.in_place() && is_resizable(self.inline.as_deref()) { GRIP } else { 0. }
    }

    pub fn toggle_size(&mut self) {
        if !self.expanded {
            self.before_expand = Some(self.area[3]);
        }
        self.expanded = !self.expanded;
    }

    /// Whether the text to paste can be read here: the page's rows may be few, or scrolled half
    /// out of the pane.
    pub fn readable(&self, view: &View) -> bool {
        let [_, y, _, height, top, bottom] = self.area;
        top <= y && bottom >= y + height && view.page_text_fits(height - BAR as f64 - self.grip())
    }

    /// What the bar keeps at its right for the buttons drawn there while it says something.
    pub fn bar_buttons(&self) -> f64 {
        let count = match (self.picking.on(), self.picking.reviewing()) {
            (true, true) => 1,
            (true, false) => 2,
            _ => self.pick_slot() + 1,
        };
        f64::from(count * BAR)
    }

    /// Which button from the right turns picking on.
    pub fn pick_slot(&self) -> u32 {
        if self.inline.is_some() { 2 } else { 1 }
    }

    pub fn in_place(&self) -> bool {
        self.inline.is_some() && !self.expanded
    }

    pub fn place(&mut self, view: &View) -> bool {
        let area = if let Some(link) = self.inline.as_deref().filter(|_| !self.expanded) {
            let Some(area) = view.web_area(link) else { return false };
            if area[5] <= area[4] || area[3] <= BAR as f64 {
                return false;
            }
            area
        } else {
            whole(view.logical_size())
        };
        if self.folded {
            return true;
        }
        let size = viewport_with_grip(area, self.grip() > 0.);
        if size != self.size {
            self.size = size;
            self.browser.resize(size);
        }
        self.area = area;
        true
    }

    fn reload(&self) {
        if self.live {
            self.browser.send("Page.reload", json!({}));
        }
    }

    pub fn commit(&self, text: String) {
        self.browser.send("Input.insertText", json!({"text":text}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_rows_cannot_receive_clicks() {
        let area = [50., -80., 200., 220., 24., 140.];
        assert!(inside(area, (50., 24.)));
        assert!(!inside(area, (70., 23.)));
        assert!(!inside(area, (70., 140.)));
        assert!(!inside(area, (250., 30.)));
    }

    #[test]
    fn viewport_leaves_room_for_controls_and_limits_the_decoded_frame() {
        assert_eq!(viewport(whole((1000, 800))), (1000, 764));
        assert_eq!(viewport(whole((0, 30))), (1, 1));
        assert_eq!(viewport(whole((3840, 2160))), (2048, 1133));
    }
}
