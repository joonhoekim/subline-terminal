//! A paste or drop sends a path through the normal paste channel. A picture
//! offered by a captured command shares the viewer without sending input.

use super::*;
use crate::picture::Picture;
use std::{fs, io::Read, path::Path, sync::Arc};

#[derive(Default)]
pub(super) struct Recent {
    target: Option<(PaneId, String)>,
    child: Option<SessionId>,
    pub(super) images: Vec<Picture>,
}

/// `path` as one word of the shell it is typed into: PowerShell's when it is a path of Windows,
/// which may be another machine's.
pub(super) fn quoted(path: &str) -> String {
    if path.bytes().all(|b| b.is_ascii_alphanumeric() || b"/_-.+:".contains(&b)) {
        return path.to_owned();
    }
    format!("'{}'", path.replace('\'', if path.starts_with('/') { "'\\''" } else { "''" }))
}

/// The sender locks the complete frame before offering it. A regular file
/// alone cannot request a preview, even if the command was interrupted.
fn receive(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() {
        return None;
    }
    let mut file = fs::File::options().read(true).write(true).open(path).ok()?;
    match file.try_lock() {
        Err(fs::TryLockError::WouldBlock) => {}
        Ok(()) if meta.modified().ok()?.elapsed().ok()? > Duration::from_secs(60) => {
            let _ = fs::remove_file(path);
            return None;
        }
        _ => return None,
    }
    let mut dimension = || {
        let mut bytes = [0; 4];
        file.read_exact(&mut bytes).ok()?;
        Some(u32::from_le_bytes(bytes))
    };
    let (width, height) = (dimension()?, dimension()?);
    let count = u64::from(width) * u64::from(height);
    if count == 0 || count > 16 << 20 || meta.len() != 8 + count * 4 {
        return None;
    }
    let mut pixels = vec![0; count as usize * 4];
    file.read_exact(&mut pixels).ok()?;
    fs::remove_file(path).ok()?;
    Some((width, height, pixels))
}

impl View {
    pub(super) fn offered_picture(&mut self) {
        let active = self.machine.is_none() && self.keys_to() == input::KeysTo::Session && !self.pane().gone;
        let host = self.shown_info().filter(|_| active).map(|s| s.id);
        let dir = host.and_then(|id| proto::paths::picture_dir(id, false).ok());
        let child = dir.as_deref().and_then(proto::paths::picture_child).filter(|id| Some(*id) != host);
        self.update_link_previews(child.or(host));
        let Some(dir) = dir else {
            return;
        };
        if self.attachments.child.is_some()
            && child != self.attachments.child
            && self.attachments.target.as_ref().is_some_and(|(id, name)| self.panes.focus == *id && self.pane().name == *name)
        {
            self.attachments = Recent::default();
            self.changed();
        }
        if let Some(id) = child
            && let Ok(folder) = proto::paths::picture_dir(id, false)
            && self.receive_picture(&folder)
        {
            self.attachments.child = child;
            return;
        }
        self.receive_picture(&dir);
    }

    fn receive_picture(&mut self, dir: &Path) -> bool {
        let Ok(entries) = fs::read_dir(dir) else { return false };
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with("preview-")
                && entry.path().extension().is_some_and(|ext| ext == "rgba")
                && let Some((width, height, rgba)) = receive(&entry.path())
            {
                self.preview_picture(width, height, rgba);
                return true;
            }
        }
        false
    }

    /// A clipboard picture goes to the requesting pane. Dropping one targets
    /// the terminal under the pointer. A remote program cannot read local files.
    pub fn paste_picture(&mut self, path: &str, size: (u32, u32), rgba: Vec<u8>, drop_at: Option<(f64, f64)>) -> bool {
        let (width, height) = size;
        if self.viewer.is_some()
            || self.machine.is_some()
            || path.is_empty()
            || path.chars().any(char::is_control)
            || width == 0
            || height == 0
            || u64::from(width) * u64::from(height) > 16 << 20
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
        self.preview_picture(width, height, rgba);
        self.paste_now(self.panes.focus, quoted(path));
        true
    }

    pub(super) fn preview_picture(&mut self, width: u32, height: u32, rgba: Vec<u8>) {
        let target = (self.panes.focus, self.pane().name.clone());
        if self.attachments.target.as_ref() != Some(&target) {
            self.attachments = Recent { target: Some(target), ..Default::default() };
        }
        static VERSION: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        let version = VERSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.attachments.images.insert(0, Picture { version, width, height, rgba: Arc::new(rgba) });
        // Bound the original pixels retained for inspection, newest first.
        let mut bytes = 0;
        let count = self
            .attachments
            .images
            .iter()
            .take(4)
            .take_while(|p| {
                bytes += p.rgba.len();
                bytes <= 64 << 20
            })
            .count();
        self.attachments.images.truncate(count);
        self.changed();
    }

    pub(super) fn previews(&self) -> Vec<(usize, Rect)> {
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
            let max_w = (space.w / 4. - margin).min(margin * 12.);
            let max_h = (space.h * 0.2).min(margin * 9.);
            let (w, h) = (image.width as f32, image.height as f32);
            let scale = (max_w / w).min(max_h / h);
            if scale <= 0. {
                continue;
            }
            let (w, h) = ((w * scale).max(1.), (h * scale).max(1.));
            let r = Rect::new(right - w, space.y, w, h);
            boxes.push((i, r));
            right -= w + margin;
        }
        boxes
    }

    pub(super) fn draw_attachments(&self, frame: &mut scene::Frame) {
        self.draw_link_previews(frame);
        for (i, rect) in self.previews() {
            frame.preview(i as u32, &self.attachments.images[i], rect, self.ui().accent);
        }
    }

    pub(super) fn attachment_press(&mut self, b: mouse::Button, at: (f64, f64)) -> bool {
        let Some((i, _)) = self.previews().into_iter().find(|(_, rect)| self.inside(at, *rect)) else { return self.link_preview_press(b, at) };
        if b == mouse::Button::Right {
            self.attachments.images.remove(i);
        } else if b == mouse::Button::Left {
            self.open_picture(self.attachments.images[i].clone());
        }
        self.changed();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_complete_locked_picture_is_received_once() {
        let root = subline_terminal_testkit::Scratch::new("picture-receipt");
        let path = root.join("preview.rgba");
        let bytes = [1, 0, 0, 0, 1, 0, 0, 0, 10, 20, 30, 40];
        fs::write(&path, &bytes[..10]).unwrap();
        let sender = fs::File::open(&path).unwrap();
        sender.try_lock_shared().unwrap();
        assert!(receive(&path).is_none());
        drop(sender);
        fs::write(&path, bytes).unwrap();
        assert!(receive(&path).is_none());
        let sender = fs::File::open(&path).unwrap();
        sender.try_lock_shared().unwrap();
        assert_eq!(receive(&path), Some((1, 1, vec![10, 20, 30, 40])));
        assert!(receive(&path).is_none());
    }
}
