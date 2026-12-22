//! Local image links. Only the window holds the pixels and their hit boxes.
//! Neither screen cells nor the program's mouse coordinates move.
use super::*;
use crate::picture::Picture;
use std::{
    fs,
    io::Read,
    path::{Component, Path},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    thread::JoinHandle,
};

#[derive(Clone, PartialEq)]
struct RequestKey {
    host: SessionId,
    session: SessionId,
    cwd: PathBuf,
    paths: Vec<PathBuf>,
}

type Images = Vec<(PathBuf, Picture)>;

#[derive(Default)]
pub(super) struct Previews {
    loading: Option<JoinHandle<(RequestKey, Images)>>,
    loaded: Option<RequestKey>,
    images: Images,
}

// Do not probe an arbitrary file named by the output. Check the spelling before
// touching disk, then check the resolved file against the same directory.
fn local_file(path: &Path, cwd: &Path) -> Option<fs::File> {
    let home = std::env::home_dir()?;
    let pictures = home.join("Pictures/Subline");
    let base = if path.starts_with(&pictures) { pictures.as_path() } else { cwd };
    if !base.is_absolute()
        || base.parent().is_none()
        || base == home
        || base == Path::new("/tmp")
        || !path.strip_prefix(base).ok()?.components().all(|part| matches!(part, Component::Normal(_)))
    {
        return None;
    }
    let base = base.canonicalize().ok()?;
    if base.parent().is_none() || base == home || base == Path::new("/tmp") || ["/dev", "/proc", "/sys"].iter().any(|dir| base.starts_with(dir)) {
        return None;
    }
    let path = path.canonicalize().ok()?;
    if !path.starts_with(&base) || !proto::is_image_path(&path) {
        return None;
    }
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > crate::MAX_IMAGE_BYTES {
        return None;
    }
    let file = fs::File::open(&path).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let opened = file.metadata().ok()?;
        if (meta.dev(), meta.ino()) != (opened.dev(), opened.ino()) {
            return None;
        }
    }
    Some(file)
}

fn load(key: RequestKey) -> (RequestKey, Images) {
    static VERSION: AtomicU32 = AtomicU32::new(1);
    let mut budget = 64 << 20;
    let mut images = vec![];
    for path in &key.paths {
        let Some(file) = local_file(path, &key.cwd) else { continue };
        let mut bytes = vec![];
        if file.take(crate::MAX_IMAGE_BYTES + 1).read_to_end(&mut bytes).is_err() {
            continue;
        }
        let Ok(image) = crate::decode_image(&bytes) else { continue };
        let (width, height) = image.pixels.dimensions();
        let rgba = image.pixels.into_raw();
        if rgba.len() > budget {
            continue;
        }
        budget -= rgba.len();
        let picture = Picture { width, height, rgba: Arc::new(rgba), version: VERSION.fetch_add(1, Ordering::Relaxed) };
        images.push((path.clone(), picture));
    }
    (key, images)
}

impl View {
    fn preview_request(&self, session: SessionId) -> Option<RequestKey> {
        if !self.shared.config.link_previews {
            return None;
        }
        let host = self.shown_info()?.id;
        let info = self.sidebar.list.sessions.iter().find(|s| s.id == session)?;
        if matches!(info.program.as_deref(), Some("ssh" | "mosh" | "mosh-client")) {
            return None;
        }
        let cwd = PathBuf::from(info.cwd.as_ref()?);
        let paths: Vec<_> = links::image_links(self.pane().screen.as_ref()?).into_iter().map(|(path, ..)| path).collect();
        (!paths.is_empty()).then_some(RequestKey { host, session, cwd, paths })
    }

    pub(super) fn update_link_previews(&mut self, session: Option<SessionId>) {
        let wanted = session.and_then(|id| self.preview_request(id));
        let state = &mut self.link_previews;
        let mut redraw = false;
        if state.loaded != wanted {
            redraw = !state.images.is_empty();
            state.loaded = None;
            state.images.clear();
        }
        // At most one decoder per window, even when scrolling through many links.
        if state.loading.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(job) = state.loading.take()
            && let Ok((key, images)) = job.join()
            && wanted.as_ref() == Some(&key)
        {
            redraw |= !images.is_empty();
            state.loaded = Some(key);
            state.images = images;
        }
        if state.loading.is_none()
            && state.loaded.is_none()
            && let Some(key) = wanted
        {
            state.loading = std::thread::Builder::new().name("image-preview".into()).spawn(move || load(key)).ok();
        }
        if redraw {
            self.changed();
        }
    }

    pub(super) fn link_boxes(&self) -> Vec<(usize, Rect)> {
        let state = &self.link_previews;
        if state.images.is_empty()
            || !self.shared.config.link_previews
            || self.machine.is_some()
            || self.keys_to() != input::KeysTo::Session
            || self.pointer.menu.is_some()
            || self.pane().gone
            || self.pane().magnified != 1.
            || self.active_gap().is_some()
            || self.shown_info().map(|s| s.id) != state.loaded.as_ref().map(|k| k.host)
        {
            return vec![];
        }
        let Some(screen) = self.pane().screen.as_ref() else { return vec![] };
        let a = self.arrangement();
        let grid = self.pane_cell_grid_in(&a, self.panes.focus);
        let bounds = a.tile(self.panes.focus).text;
        let mut boxes: Vec<(usize, Rect)> = vec![];
        let pasted = self.previews();
        for (path, row, col) in links::image_links(screen) {
            let Some(i) = state.images.iter().position(|(p, _)| *p == path) else { continue };
            let picture = &state.images[i].1;
            // Try the next row for paths that run up to a pane's edge.
            if let Some(rect) = [(row, col + 2), (row + 1, col.saturating_sub(24))]
                .into_iter()
                .filter_map(|(r, c)| free_space(screen, grid, bounds, r, c, picture))
                .find(|rect| !boxes.iter().chain(&pasted).any(|(_, r)| r.meets(rect)))
            {
                boxes.push((i, rect));
            }
        }
        boxes
    }

    pub(super) fn draw_link_previews(&self, frame: &mut scene::Frame) {
        for (i, rect) in self.link_boxes() {
            let outline = if self.pointer.hover == Some(Target::LinkPreview(i)) { self.shared.palette.foreground } else { self.ui().accent };
            frame.preview(4 + i as u32, &self.link_previews.images[i].1, rect, outline);
        }
    }

    pub(super) fn link_preview_press(&mut self, b: mouse::Button, at: (f64, f64)) -> bool {
        let Some((i, _)) = self.link_boxes().into_iter().find(|(_, rect)| self.inside(at, *rect)) else { return false };
        match b {
            mouse::Button::Left => self.open_picture(self.link_previews.images[i].1.clone()),
            mouse::Button::Right => {
                self.link_previews.images.remove(i);
                self.changed();
            }
            _ => return false,
        }
        true
    }
}

// Fit against the link in unused cells, without painting over other links,
// text, a cursor, or the border of an embedded terminal.
fn free_space(screen: &Screen, grid: CellGrid, bounds: Rect, row: usize, first: usize, image: &Picture) -> Option<Rect> {
    let (cw, ch) = grid.cell;
    let cols = usize::from(screen.cols);
    if first >= cols {
        return None;
    }
    let x = grid.origin.0 + first as f32 * cw;
    let y = grid.origin.1 + grid.shift + (row - usize::from(screen.above)) as f32 * ch;
    if x < bounds.x || y < bounds.y {
        return None;
    }
    let mut width = (bounds.right() - x).min(cw * 30.);
    let (w, h) = (image.width as f32, image.height as f32);
    let mut best = None;
    let mut scale = 0.;
    for r in row..(row + 7).min(usize::from(screen.rows)) {
        let cells = screen.cells.get(r * cols + first..(r + 1) * cols)?;
        let empty = cells.iter().take_while(|c| matches!(c.c, ' ' | '\0') && c.link.is_none() && c.flags == 0).count();
        width = width.min(empty as f32 * cw);
        if screen.cursor.visible && usize::from(screen.cursor.row) == r && usize::from(screen.cursor.col) >= first {
            width = width.min((usize::from(screen.cursor.col) - first) as f32 * cw);
        }
        let height = ((r + 1 - row) as f32 * ch).min(bounds.bottom() - y);
        let fit = ((width - 8.) / w).min((height - 8.) / h);
        if fit > scale && (fit * w).max(fit * h) >= 2. * ch {
            scale = fit;
            best = Some(Rect::new(x + 4., y + 4., w * fit, h * fit));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_previews_decode_the_file_contents_and_preserve_alpha() {
        let dir = subline_terminal_testkit::Scratch::new("image-previews");
        let webp = dir.join("icon.WEBP");
        let photo = dir.join("photo.jpeg");
        let source = image::RgbaImage::from_pixel(27, 13, image::Rgba([6, 3, 8, 128]));
        source.save(&webp).unwrap();
        image::RgbImage::new(8, 4).save(&photo).unwrap();
        let key = RequestKey { host: SessionId(1), session: SessionId(2), cwd: dir.to_path_buf(), paths: vec![webp, photo] };
        let (_, images) = load(key);
        assert_eq!(images.len(), 2);
        assert_eq!(*images[0].1.rgba, source.into_raw());
        assert_eq!((images[1].1.width, images[1].1.height), (8, 4));
    }

    #[test]
    fn automatic_reads_stay_under_the_local_root() {
        let base = subline_terminal_testkit::Scratch::new("local-png");
        let root = base.join("project");
        fs::create_dir(&root).unwrap();
        let file = root.join("ok.png");
        fs::write(&file, b"not a PNG").unwrap();
        assert!(local_file(&file, &root).is_some());
        let outside = base.join("outside.png");
        fs::write(&outside, b"").unwrap();
        assert!(local_file(&outside, &root).is_none());
        assert!(local_file(&root.join("../outside.png"), &root).is_none());
        assert!(local_file(&file, root.ancestors().last().unwrap()).is_none());
        #[cfg(unix)]
        {
            let link = root.join("shortcut.png");
            std::os::unix::fs::symlink(outside, &link).unwrap();
            assert!(local_file(&link, &root).is_none());
        }
        let key = RequestKey { host: SessionId(1), session: SessionId(2), cwd: root, paths: vec![file] };
        assert!(load(key).1.is_empty());
    }
}
