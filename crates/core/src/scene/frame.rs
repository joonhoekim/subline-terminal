//! A frame built: each pane's vertices and pictures, the draw calls a renderer makes of them in
//! order, and the textures it keeps for the pictures.

use super::*;

/// A frame: each pane drawn through its view and clipped to its rectangle, then the labels over
/// them as they are. A renderer clears to `clear`, keeps a texture for each of its pictures
/// (`PictureCache::sync`) and draws its `passes` in order.
pub struct Frame {
    /// Premultiplied by its alpha, as Wayland and Core Animation take it.
    pub clear: [f32; 4],
    pub(crate) panes: Vec<PaneFrame>,
    /// The headers, borders, sidebar and labels, unclipped.
    pub(crate) labels: Vec<f32>,
}

/// A pane in a frame.
pub(crate) struct PaneFrame {
    pub(crate) id: u32,
    pub(crate) vertices: Vec<f32>,
    pub(crate) view: (f32, f32, f32),
    /// Top-left x, y, width and height, buffer pixels.
    pub(crate) clip: (i32, i32, i32, i32),
    /// Glyphs stretched by the view are smoothed; drawn at their size, sharp.
    pub(crate) smooth: bool,
    /// Every picture the pane holds, by id: a texture each (told apart by the pane's id and
    /// theirs), those no longer here to be dropped. Their quads are drawn as `vertices` are,
    /// after its first `under` floats (the cells' backgrounds) and before the rest.
    pub(crate) pictures: Vec<Drawn>,
    pub(crate) under: usize,
}

/// A picture in a frame: its pixels (RGBA, row by row, not premultiplied), told apart by id and
/// version, and the quads that show parts of it, their atlas positions in the picture.
pub(crate) struct Drawn {
    pub(crate) id: u32,
    pub(crate) version: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Arc<Vec<u8>>,
    pub(crate) vertices: Vec<f32>,
}

/// The texture a pass's quads take their pixels from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tex {
    /// The glyphs' atlas.
    Atlas,
    /// A picture's own, by its pane's id and its own (`PictureCache::get`); a pass whose
    /// picture has no texture is not drawn.
    Picture((u32, u32)),
}

/// One draw call of a frame: triangles of `FLOATS` floats a vertex.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pass<'a> {
    pub vertices: &'a [f32],
    pub texture: Tex,
    /// The scale and shift the positions go through, to buffer pixels.
    pub view: (f32, f32, f32),
    /// The texture is sampled smoothed, not at its nearest pixel.
    pub smooth: bool,
    /// What is drawn outside it is cut: top-left x, y, width and height, buffer pixels, which
    /// may reach past the target. None: the whole target.
    pub clip: Option<(i32, i32, i32, i32)>,
}

impl Frame {
    /// The frame's draw calls, in the order they are drawn: for each pane, clipped to it, the
    /// cells' backgrounds, its pictures each from its own texture (stretched to their cells, so
    /// always smoothed), then the rest; and last the labels over the whole target. A pass with
    /// nothing to draw is left out.
    pub fn passes(&self) -> impl Iterator<Item = Pass<'_>> {
        let panes = self.panes.iter().flat_map(|pane| {
            let clip = Some(pane.clip);
            let (under, over) = pane.vertices.split_at(pane.under.min(pane.vertices.len()));
            let glyphs = move |vertices| Pass { vertices, texture: Tex::Atlas, view: pane.view, smooth: pane.smooth, clip };
            let pictures =
                pane.pictures.iter().map(move |p| Pass { vertices: &p.vertices, texture: Tex::Picture((pane.id, p.id)), view: pane.view, smooth: true, clip });
            std::iter::once(glyphs(under)).chain(pictures).chain([glyphs(over)])
        });
        let labels = Pass { vertices: &self.labels, texture: Tex::Atlas, view: (1.0, 0.0, 0.0), smooth: false, clip: None };
        panes.chain([labels]).filter(|pass| !pass.vertices.is_empty())
    }
}

/// A renderer's texture for each picture of the frames it draws, of the version it was made
/// from.
pub struct PictureCache<T> {
    held: HashMap<(u32, u32), (u32, T)>,
}

impl<T> Default for PictureCache<T> {
    fn default() -> Self {
        Self { held: HashMap::new() }
    }
}

impl<T> PictureCache<T> {
    /// A texture for each of `frame`'s pictures: `make` makes one from RGBA rows of a width and
    /// height for a picture that is new or of a new version, made smaller first when a side is
    /// longer than `max`. A picture `make` gives nothing for keeps the texture it had. The
    /// textures no longer wanted are given back, for a renderer that has to free them: those of
    /// pictures gone from the frame, and those a new version took the place of.
    pub fn sync(&mut self, frame: &Frame, max: u32, mut make: impl FnMut(&[u8], u32, u32) -> Option<T>) -> Vec<T> {
        let pictures = || frame.panes.iter().flat_map(|pane| pane.pictures.iter().map(move |p| ((pane.id, p.id), p)));
        let gone: Vec<(u32, u32)> = self.held.keys().filter(|key| !pictures().any(|(k, _)| k == **key)).copied().collect();
        let mut unwanted: Vec<T> = gone.iter().filter_map(|key| self.held.remove(key)).map(|(_, texture)| texture).collect();
        for (key, p) in pictures() {
            if self.held.get(&key).is_some_and(|(version, _)| *version == p.version) {
                continue;
            }
            let small = picture::fitted(&p.rgba, p.width, p.height, max);
            let (pixels, w, h) = small.as_ref().map_or((p.rgba.as_slice(), p.width, p.height), |(pixels, w, h)| (pixels.as_slice(), *w, *h));
            if w == 0 || h == 0 || pixels.len() < w as usize * h as usize * 4 {
                continue;
            }
            if let Some(texture) = make(pixels, w, h) {
                unwanted.extend(self.held.insert(key, (p.version, texture)).map(|(_, old)| old));
            }
        }
        unwanted
    }

    /// The texture of a picture, by its pane's id and its own.
    pub fn get(&self, key: (u32, u32)) -> Option<&T> {
        self.held.get(&key).map(|(_, texture)| texture)
    }

    /// The pictures there are textures of, id and version, in order: what the probe tells.
    pub fn held(&self) -> Vec<(u32, u32)> {
        let mut held: Vec<_> = self.held.iter().map(|((_, id), (version, _))| (*id, *version)).collect();
        held.sort_unstable();
        held
    }
}

impl Frame {
    /// Local previews have their own texture namespace above the terminal cells.
    pub(crate) fn preview(&mut self, id: u32, pic: &crate::picture::Picture, rect: Rect, outline: Rgb) {
        let mut vertices = vec![];
        builder::quad(&mut vertices, rect.inset(-2.).tuple(), [0.; 4], [outline[0], outline[1], outline[2], 1.], 0.);
        builder::quad(&mut vertices, rect.tuple(), [0.; 4], [1.; 4], 0.);
        let mut pixels = vec![];
        builder::quad(&mut pixels, rect.tuple(), [0., 0., 1., 1.], [1.; 4], 2.);
        self.panes.push(PaneFrame {
            id: u32::MAX,
            under: vertices.len(),
            vertices,
            view: (1., 0., 0.),
            smooth: true,
            clip: (rect.x as i32 - 2, rect.y as i32 - 2, rect.w.ceil() as i32 + 5, rect.h.ceil() as i32 + 5),
            pictures: vec![Drawn { id, version: pic.version, width: pic.width, height: pic.height, rgba: pic.rgba.clone(), vertices: pixels }],
        });
    }
}

impl Frame {
    /// The viewer sits above the window labels. Clip the quad and its matching
    /// texture coordinates so a pan never paints over the toolbar.
    pub(crate) fn viewer(&mut self, pic: &crate::picture::Picture, image: Rect, body: Rect, size: (i32, i32)) {
        let (x, y) = (body.x.max(image.x), body.y.max(image.y));
        let (r, b) = (body.right().min(image.right()), body.bottom().min(image.bottom()));
        if x >= r || y >= b {
            return;
        }
        let uv = [(x - image.x) / image.w, (y - image.y) / image.h, (r - image.x) / image.w, (b - image.y) / image.h];
        let mut pixels = vec![];
        builder::quad(&mut pixels, (x, y, r - x, b - y), uv, [1.; 4], 2.);
        self.panes.push(PaneFrame {
            id: u32::MAX - 1,
            under: self.labels.len(),
            vertices: std::mem::take(&mut self.labels),
            view: (1., 0., 0.),
            smooth: false,
            clip: (0, 0, size.0, size.1),
            pictures: vec![Drawn { id: 0, version: pic.version, width: pic.width, height: pic.height, rgba: pic.rgba.clone(), vertices: pixels }],
        });
    }
}
