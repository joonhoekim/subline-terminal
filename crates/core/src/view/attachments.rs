//! Local pictures come only from an explicit paste or drop. The session gets a
//! path through its normal paste channel and never receives an automatic Enter.

use super::*;
use crate::picture::Picture;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Recent {
    target: Option<(PaneId, String)>,
    pub(super) images: Vec<Picture>,
    enlarged: Option<usize>,
}

fn quoted(path: &str) -> String {
    if path.bytes().all(|b| b.is_ascii_alphanumeric() || b"/_-.+:".contains(&b)) {
        return path.to_owned();
    }
    format!("'{}'", path.replace('\'', if cfg!(windows) { "''" } else { "'\\''" }))
}

impl View {
    /// A clipboard picture goes to the requesting pane. Dropping one targets
    /// the terminal under the pointer. A remote program cannot read local files.
    pub fn paste_picture(&mut self, path: &str, size: (u32, u32), rgba: Vec<u8>, drop_at: Option<(f64, f64)>) -> bool {
        let (width, height) = size;
        if self.machine.is_some()
            || path.is_empty()
            || path.chars().any(char::is_control)
            || width == 0
            || height == 0
            || width > 2048
            || height > 2048
            || rgba.len() != width as usize * height as usize * 4
        {
            return false;
        }
        if let Some(at) = drop_at {
            let Some(id) = self.screen_under(at) else { return false };
            self.focus_pane(id);
        } else if self.paste_to.is_some_and(|(id, _)| id != self.panes.focus) {
            return false;
        }
        self.paste_to = None;
        if self.keys_to() != input::KeysTo::Session || self.pane().gone || self.pane().name.is_empty() {
            return false;
        }
        let target = (self.panes.focus, self.pane().name.clone());
        if self.attachments.target.as_ref() != Some(&target) {
            self.attachments = Recent { target: Some(target), ..Default::default() };
        }
        static VERSION: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        let version = VERSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.attachments.images.insert(0, Picture { version, width, height, rgba: Arc::new(rgba) });
        self.attachments.images.truncate(4);
        self.attachments.enlarged = None;
        self.paste_now(self.panes.focus, quoted(path));
        self.changed();
        true
    }

    fn previews(&self) -> Vec<(usize, Rect)> {
        let a = &self.attachments;
        if !a.target.as_ref().is_some_and(|(id, name)| self.panes.focus == *id && self.pane().name == *name)
            || self.keys_to() != input::KeysTo::Session
            || self.pointer.menu.is_some()
        {
            return vec![];
        }
        let body = self.arrangement().tile(self.panes.focus).body;
        let margin = 8. * self.shared.scale as f32;
        let space = body.inset(margin);
        if space.w < 24. || space.h < 24. {
            return vec![];
        }
        let mut right = space.right();
        let mut boxes = vec![];
        for (i, image) in a.images.iter().enumerate() {
            if a.enlarged.is_some_and(|index| index != i) {
                continue;
            }
            let large = a.enlarged.is_some();
            let max_w = if large { space.w } else { (space.w / 4. - margin).min(margin * 12.) };
            let max_h = if large { space.h } else { (space.h * 0.2).min(margin * 9.) };
            let (w, h) = (image.width as f32, image.height as f32);
            let scale = (max_w / w).min(max_h / h);
            if scale <= 0. {
                continue;
            }
            let (w, h) = ((w * scale).max(1.), (h * scale).max(1.));
            let r = if large { Rect::new(space.x + (space.w - w) / 2., space.y + (space.h - h) / 2., w, h) } else { Rect::new(right - w, space.y, w, h) };
            boxes.push((i, r));
            right -= w + margin;
        }
        boxes
    }

    pub(super) fn draw_attachments(&self, frame: &mut scene::Frame) {
        for (i, rect) in self.previews() {
            frame.preview(i as u32, &self.attachments.images[i], rect, self.ui().accent);
        }
    }

    pub(super) fn attachment_press(&mut self, b: mouse::Button, at: (f64, f64)) -> bool {
        let Some((i, _)) = self.previews().into_iter().find(|(_, rect)| self.inside(at, *rect)) else { return false };
        if b == mouse::Button::Right {
            self.attachments.images.remove(i);
            self.attachments.enlarged = None;
        } else {
            self.attachments.enlarged = self.attachments.enlarged.is_none().then_some(i);
        }
        self.changed();
        true
    }
}
