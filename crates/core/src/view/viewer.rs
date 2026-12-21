//! Inspect the pixels the window already has. The picture stays put even when
//! its session scrolls, replaces the same id or goes away.

use super::*;
use crate::picture::{self, Picture};
use std::sync::atomic::{AtomicU32, Ordering};

type Point = (f32, f32);

pub(super) struct Viewer {
    picture: Picture,
    /// None follows the window as it resizes. One is one physical pixel per source pixel.
    zoom: Option<f32>,
    pan: Point,
    drag: Option<Point>,
    pub(super) pinch: Option<(f64, f64)>,
    pub(super) finger: Option<i32>,
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Fit,
    Actual,
    Out,
    In,
    Close,
}

struct Layout {
    dialog: Rect,
    body: Rect,
    image: Rect,
    zoom: f32,
    buttons: [(Action, Rect); 5],
    percent: Rect,
}

fn centre(r: Rect) -> Point {
    (r.x + r.w / 2., r.y + r.h / 2.)
}

impl Viewer {
    fn layout(&self, size: (i32, i32), scale: f32) -> Layout {
        let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32);
        let margin = (w.min(h) * 0.045).min(32. * scale).round();
        let dialog = Rect::new(0., 0., w, h).inset(margin);
        let u = scale.min(dialog.w / 264.).min(dialog.h / 72.);
        let bar = (44. * u).round();
        let body = Rect::new(dialog.x, dialog.y + bar, dialog.w, dialog.h - bar).inset((8. * u).round());
        let button = |right: f32, width: f32| Rect::new(dialog.right() - (right + width) * u, dialog.y + 6. * u, width * u, 32. * u);
        let buttons = [
            (Action::Fit, button(201., 54.)),
            (Action::Actual, button(153., 44.)),
            (Action::Out, button(116., 31.)),
            (Action::In, button(45., 31.)),
            (Action::Close, button(6., 32.)),
        ];
        let percent = button(76., 40.);
        let (iw, ih) = (self.picture.width as f32, self.picture.height as f32);
        let zoom = self.zoom.unwrap_or_else(|| (body.w / iw).min(body.h / ih).clamp(0.000001, 32.));
        let (iw, ih) = (iw * zoom, ih * zoom);
        let (x, y) = centre(body);
        let axis = |total: f32, visible: f32, offset: f32| {
            let limit = ((total - visible) * 0.5).max(0.);
            offset.clamp(-limit, limit) - total * 0.5
        };
        let image = Rect::new((x + axis(iw, body.w, self.pan.0)).round(), (y + axis(ih, body.h, self.pan.1)).round(), iw, ih);
        Layout { dialog, body, image, zoom, buttons, percent }
    }
}

impl View {
    pub(super) fn open_picture(&mut self, mut pic: Picture) {
        static SERIAL: AtomicU32 = AtomicU32::new(1);
        pic.version = SERIAL.fetch_add(1, Ordering::Relaxed);
        self.touch_cancel();
        self.set_hover(None, None);
        self.viewer = Some(Viewer { picture: pic, zoom: None, pan: (0., 0.), drag: None, pinch: None, finger: None });
        self.changed();
    }

    pub(super) fn open_picture_at(&mut self, at: (f64, f64)) -> bool {
        if self.keys_to() != KeysTo::Session || self.screen_under(at) != Some(self.panes.focus) {
            return false;
        }
        let pane = self.pane();
        let Some(s) = pane.screen.as_ref().filter(|s| !s.images.is_empty()) else { return false };
        let Some((row, col)) = self.cell_at(self.panes.focus, at) else { return false };
        let index = row * s.cols as usize + col;
        if !s.cells.get(index).is_some_and(picture::is_picture) {
            return false;
        }
        let Some((_, p)) = picture::places(s).into_iter().find(|(i, _)| *i == index) else { return false };
        let Some((pic, cols, rows)) = pane.pictures.get(p.id) else { return false };
        if p.col >= cols || p.row >= rows {
            return false;
        }
        self.open_picture(pic.clone());
        true
    }

    fn viewer_layout(&self) -> Layout {
        self.viewer.as_ref().unwrap().layout(self.buffer_size(), self.shared.scale as f32)
    }

    pub(super) fn viewer_labels(&self, labels: &mut Vec<Label>) {
        let Some(v) = &self.viewer else { return };
        let layout = self.viewer_layout();
        let ui = self.ui();
        let palette = &self.shared.palette;
        let (w, h) = self.buffer_size();
        let dialog = layout.dialog;
        let top = layout.buttons[0].1;
        let bar = Rect::new(dialog.x, dialog.y, dialog.w, layout.body.y - dialog.y - ui.px(8.));
        labels.push(Label::patch(Rect::new(0., 0., w as f32, h as f32), [0.; 3], 0.68));
        labels.push(Label::patch(dialog.inset(-1.), ui.rule, 1.));
        labels.push(Label::patch(dialog, palette.background, 1.));
        labels.push(Label::patch(bar, ui.surface, 1.));
        let mut label = |rect: Rect, text: String, fg: Rgb, bg: Rgb, size: f32| {
            labels.push(Label { lettering: ui.text(size, false), text, rect, bg, fg, bold: false, alpha: 1. });
        };
        let available = top.x - dialog.x - ui.px(12.);
        if available >= ui.px(100.) {
            let rect = Rect::new(dialog.x + ui.px(6.), top.y, available.min(ui.px(150.)), top.h);
            label(rect, format!("{} × {}", v.picture.width, v.picture.height), palette.foreground, ui.surface, 14.);
        }
        let percent = layout.zoom * 100.;
        label(layout.percent, if percent < 1. { format!("{percent:.1}%") } else { format!("{percent:.0}%") }, palette.foreground, ui.surface, 12.);
        for (action, rect) in layout.buttons {
            let selected = match action {
                Action::Fit => v.zoom.is_none(),
                Action::Actual => v.zoom == Some(1.),
                _ => false,
            };
            let text = match action {
                Action::Fit => lang::t().picture_fit,
                Action::Actual => "1:1",
                Action::In => "+",
                Action::Out => "−",
                Action::Close => "×",
            };
            let hovered = self.inside(self.pointer.at, rect);
            let bg = if hovered { palette.mix(0.26) } else { palette.mix(0.16) };
            label(
                rect,
                text.into(),
                if selected { ui.accent } else { palette.foreground },
                bg,
                if matches!(action, Action::Fit | Action::Actual) { 14. } else { 19. },
            );
        }
    }

    pub(super) fn draw_viewer(&self, frame: &mut scene::Frame) {
        let l = self.viewer_layout();
        frame.viewer(&self.viewer.as_ref().unwrap().picture, l.image, l.body, self.buffer_size());
    }

    fn viewer_action(&mut self, action: Action) {
        match action {
            Action::Close => self.viewer = None,
            Action::Fit | Action::Actual => {
                let v = self.viewer.as_mut().unwrap();
                v.pan = (0., 0.);
                v.zoom = (action == Action::Actual).then_some(1.);
            }
            Action::Out | Action::In => self.viewer_zoom(if action == Action::In { 1.25 } else { 0.8 }, None),
        }
        self.changed();
    }

    pub(super) fn viewer_key(&mut self, sym: Keysym) {
        let action = match sym {
            Keysym::Escape => {
                self.viewer_escape = true;
                Action::Close
            }
            Keysym::_0 => Action::Fit,
            Keysym::_1 => Action::Actual,
            Keysym::plus | Keysym::equal | Keysym::KP_Add => Action::In,
            Keysym::minus | Keysym::KP_Subtract => Action::Out,
            _ => return,
        };
        self.viewer_action(action);
    }

    pub(super) fn viewer_zoom(&mut self, factor: f32, at: Option<(f64, f64)>) {
        let l = self.viewer_layout();
        let scale = self.shared.scale as f32;
        let (x, y) = centre(l.body);
        let (ax, ay) = at.filter(|&p| self.inside(p, l.body)).map_or((x, y), |(x, y)| (x as f32 * scale, y as f32 * scale));
        let v = self.viewer.as_mut().unwrap();
        let zoom = (l.zoom * factor).clamp(0.01_f32.min(l.zoom), 32.);
        let by = zoom / l.zoom;
        let (cx, cy) = centre(l.image);
        v.pan = (ax - x + (cx - ax) * by, ay - y + (cy - ay) * by);
        v.zoom = Some(zoom);
        self.changed();
    }

    pub(super) fn viewer_pan(&mut self, by: Point) {
        let l = self.viewer_layout();
        let (cx, cy) = centre(l.image);
        let (x, y) = centre(l.body);
        self.viewer.as_mut().unwrap().pan = (cx - x + by.0, cy - y + by.1);
        self.changed();
    }

    pub(super) fn viewer_pointer(&mut self, at: (f64, f64), kind: Pointer) {
        let scale = self.shared.scale as f32;
        let point = (at.0 as f32 * scale, at.1 as f32 * scale);
        match kind {
            Pointer::Press(Some(mouse::Button::Left)) => {
                let l = self.viewer_layout();
                if !self.inside(at, l.dialog) {
                    self.viewer_action(Action::Close);
                } else if let Some((action, _)) = l.buttons.into_iter().find(|(_, r)| self.inside(at, *r)) {
                    self.viewer_action(action);
                } else if self.inside(at, l.body) {
                    self.viewer.as_mut().unwrap().drag = Some(point);
                }
            }
            Pointer::Motion => {
                if let Some(prev) = self.viewer.as_mut().unwrap().drag.as_mut() {
                    let old = std::mem::replace(prev, point);
                    self.viewer_pan((point.0 - old.0, point.1 - old.1));
                } else {
                    self.changed();
                }
            }
            Pointer::Release(_) | Pointer::Leave => self.viewer.as_mut().unwrap().drag = None,
            Pointer::Axis { vertical, discrete, .. } => {
                let clicks = if discrete != 0 { discrete as f32 } else { vertical as f32 / 60. };
                if clicks != 0. {
                    self.viewer_zoom(1.2_f32.powf(-clicks), Some(at));
                }
            }
            _ => {}
        }
    }
}
