//! Pictures in cells (the kitty graphics protocol's Unicode placeholders): which part of which
//! picture a cell shows, and the pictures the window holds of the session it shows.

use std::{collections::HashMap, sync::Arc};

use subline_terminal_proto::Screen;
pub(crate) use subline_terminal_surface::picture::{Place, is_picture, places};

/// Unnamed by the screen, pictures stay while they are no more than this many bytes together:
/// scrolling a picture out and back does not ask for it again.
const SPARE: usize = 32 << 20;

/// A picture as the daemon sent it: RGBA, row by row.
#[derive(Clone)]
pub(crate) struct Picture {
    pub(crate) version: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Arc<Vec<u8>>,
}

/// The pictures of the session shown, by id.
#[derive(Default)]
pub(crate) struct Pictures {
    have: HashMap<u32, Picture>,
    /// The version, columns and rows of cells each is spread over: as the daemon tells, else
    /// the most its cells' marks told so far, since a picture partly scrolled off shows fewer.
    grids: HashMap<u32, (u32, usize, usize)>,
    /// The version last asked for: asked once, whatever the answer.
    asked: HashMap<u32, u32>,
    /// The screen (counted) that last named each.
    named: HashMap<u32, u64>,
    screens: u64,
    /// Answers yet to come, and of those the ones asked of the session shown before: the daemon
    /// answers each asking once, in order.
    waiting: usize,
    stale: usize,
}

impl Pictures {
    /// A screen of the session: the ids to ask the daemon for. Pictures it does not name go once
    /// they are more than the spare ones kept.
    pub(crate) fn screen(&mut self, screen: &Screen) -> Vec<u32> {
        self.screens += 1;
        let now = self.screens;
        let places = places(screen);
        let mut ask = Vec::new();
        for image in &screen.images {
            self.named.insert(image.id, now);
            let grid = self.grids.entry(image.id).or_insert((image.version, 0, 0));
            if grid.0 != image.version {
                *grid = (image.version, 0, 0);
            }
            if image.cols > 0 && image.rows > 0 {
                (grid.1, grid.2) = (image.cols as usize, image.rows as usize);
            } else {
                for (_, place) in places.iter().filter(|(_, p)| p.id == image.id) {
                    (grid.1, grid.2) = (grid.1.max(place.col + 1), grid.2.max(place.row + 1));
                }
            }
            let have = self.have.get(&image.id).is_some_and(|p| p.version == image.version);
            if !have && self.asked.insert(image.id, image.version) != Some(image.version) {
                ask.push(image.id);
                self.waiting += 1;
            }
        }
        self.asked.retain(|id, _| self.named.get(id) == Some(&now));
        let mut spare: Vec<(u64, u32, usize)> =
            self.have.iter().map(|(id, p)| (self.named.get(id).copied().unwrap_or(0), *id, p.rgba.len())).filter(|s| s.0 != now).collect();
        spare.sort_unstable_by(|a, b| b.cmp(a));
        let mut bytes = 0;
        for (_, id, len) in spare {
            if bytes + len > SPARE {
                self.have.remove(&id);
            } else {
                bytes += len;
            }
        }
        self.named.retain(|id, at| *at == now || self.have.contains_key(id));
        self.grids.retain(|id, _| self.named.contains_key(id));
        ask
    }

    /// A picture came from the daemon; false when the session has none of that id, or it is
    /// the session before's.
    pub(crate) fn arrived(&mut self, id: u32, picture: Picture) -> bool {
        if self.stale > 0 {
            self.stale -= 1;
            return false;
        }
        self.waiting = self.waiting.saturating_sub(1);
        let bytes = picture.width as usize * picture.height as usize * 4;
        if bytes == 0 || picture.rgba.len() != bytes {
            return false;
        }
        self.named.entry(id).or_insert(self.screens);
        self.have.insert(id, picture);
        true
    }

    /// Another session is coming on the same connection.
    pub(crate) fn clear(&mut self) {
        *self = Self { stale: self.stale + self.waiting, ..Self::default() };
    }

    /// The picture and the columns and rows of cells it is spread over.
    pub(crate) fn get(&self, id: u32) -> Option<(&Picture, usize, usize)> {
        let picture = self.have.get(&id)?;
        let &(_, cols, rows) = self.grids.get(&id).filter(|g| g.0 == picture.version && g.1 > 0 && g.2 > 0)?;
        Some((picture, cols, rows))
    }

    /// The pictures held, by id.
    pub(crate) fn held(&self) -> Vec<(u32, &Picture)> {
        let mut held: Vec<_> = self.have.iter().map(|(id, p)| (*id, p)).collect();
        held.sort_unstable_by_key(|h| h.0);
        held
    }
}

/// The picture made smaller to fit a texture of at most `max` a side, each pixel the mean of
/// those it covers; None when it fits as it is.
pub(crate) fn fitted(rgba: &[u8], width: u32, height: u32, max: u32) -> Option<(Vec<u8>, u32, u32)> {
    if width <= max && height <= max || max == 0 {
        return None;
    }
    let (w, h) = (width as usize, height as usize);
    let by = (max as f64 / width as f64).min(max as f64 / height as f64);
    let (nw, nh) = (((w as f64 * by) as usize).max(1), ((h as f64 * by) as usize).max(1));
    let mut out = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        let (y0, y1) = (y * h / nh, ((y + 1) * h / nh).max(y * h / nh + 1));
        for x in 0..nw {
            let (x0, x1) = (x * w / nw, ((x + 1) * w / nw).max(x * w / nw + 1));
            let mut sum = [0u32; 4];
            for sy in y0..y1 {
                for px in rgba[(sy * w + x0) * 4..(sy * w + x1) * 4].as_chunks::<4>().0 {
                    for (s, v) in sum.iter_mut().zip(px) {
                        *s += *v as u32;
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            out.extend(sum.map(|s| (s / n) as u8));
        }
    }
    Some((out, nw as u32, nh as u32))
}

pub const MAX_IMAGE_BYTES: u64 = 32 << 20;

pub struct DecodedImage {
    pub pixels: image::RgbaImage,
    /// Kitty can take the original compressed bytes for a validated static PNG.
    pub original_png: bool,
}

/// Links, drops and the image command all identify the format from the bytes.
/// File extensions only narrow the candidates for automatic previews.
pub fn decode_image(bytes: &[u8]) -> Result<DecodedImage, Box<dyn std::error::Error>> {
    use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
    use std::io::Cursor;

    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err("image exceeds 32 MiB".into());
    }
    let format = image::guess_format(bytes)?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(128 << 20);
    let check = |w: u32, h: u32| -> Result<(), &'static str> {
        if !(1..=16 << 20).contains(&(u64::from(w) * u64::from(h))) {
            return Err("expected an image of at most 16 Mi pixels");
        }
        Ok(())
    };
    if format == ImageFormat::Png {
        let mut decoder = png::Decoder::new_with_limits(Cursor::new(bytes), png::Limits { bytes: 128 << 20 });
        decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
        let mut reader = decoder.read_info()?;
        let (w, h) = reader.info().size();
        check(w, h)?;
        if reader.info().animation_control.is_some() {
            drop(reader);
            let animation = image::codecs::png::PngDecoder::with_limits(Cursor::new(bytes), limits)?.apng()?;
            let frame = animation.into_frames().next().ok_or("empty animation")??;
            return Ok(DecodedImage { pixels: frame.into_buffer(), original_png: false });
        }
        let mut pixels = vec![0; reader.output_buffer_size().ok_or("image too large")?];
        let result = reader.next_frame(&mut pixels)?;
        reader.finish()?;
        if result.color_type == png::ColorType::GrayscaleAlpha {
            pixels = pixels.as_chunks::<2>().0.iter().flat_map(|v| [v[0], v[0], v[0], v[1]]).collect();
        }
        return Ok(DecodedImage { pixels: image::RgbaImage::from_raw(w, h, pixels).ok_or("invalid PNG dimensions")?, original_png: true });
    }
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    let (w, h) = decoder.dimensions();
    check(w, h)?;
    if decoder.total_bytes() > 128 << 20 {
        return Err("decoded image too large".into());
    }
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(DecodedImage { pixels: image.into_rgba8(), original_png: false })
}

#[cfg(test)]
pub(crate) mod tests {
    use subline_terminal_proto::{Cell, Color, Cursor, CursorShape, IMAGE_CELL, ImageRef, Modes, image};

    use super::*;

    /// A picture cell of `fg` with the marks for these numbers.
    pub(crate) fn cell(fg: Color, marks: &[usize]) -> Cell {
        let extra: String = marks.iter().map(|n| image::mark(*n).unwrap()).collect();
        Cell { c: IMAGE_CELL, extra: (!extra.is_empty()).then_some(extra), fg, bg: Color::Background, flags: 0, underline: None, link: None }
    }

    pub(crate) fn blank() -> Cell {
        Cell { c: ' ', extra: None, fg: Color::Foreground, bg: Color::Background, flags: 0, underline: None, link: None }
    }

    pub(crate) fn screen(cols: u16, cells: Vec<Cell>, images: Vec<ImageRef>) -> Screen {
        let cursor = Cursor { col: 0, row: 0, shape: CursorShape::Block, visible: false, blinking: false };
        let rows = (cells.len() / cols as usize) as u16;
        Screen { cols, rows, cells, cursor, modes: Modes::default(), offset: 0, history: 0, above: 0, links: vec![], scrolled: 0, images }
    }

    /// Picture `id` over `cols` × `rows` cells from the screen's corner, each cell with its row
    /// and column marks, the screen `width` cells wide.
    pub(crate) fn placed(id: u8, cols: usize, rows: usize, width: u16) -> Vec<Cell> {
        let mut cells = Vec::new();
        for r in 0..rows {
            cells.extend((0..cols).map(|c| cell(Color::Indexed(id), &[r, c])));
            cells.extend((cols..width as usize).map(|_| blank()));
        }
        cells
    }

    pub(crate) fn picture(version: u32, width: u32, height: u32) -> Picture {
        Picture { version, width, height, rgba: Arc::new(vec![255; (width * height * 4) as usize]) }
    }

    fn of(cells: Vec<Cell>) -> Vec<(usize, u32, usize, usize)> {
        places(&screen(cells.len() as u16, cells, vec![])).into_iter().map(|(i, p)| (i, p.id, p.row, p.col)).collect()
    }

    #[test]
    fn a_cell_tells_its_picture_by_its_colour_and_its_part_by_its_marks() {
        let got = of(vec![cell(Color::Indexed(7), &[2, 3]), blank(), cell(Color::Rgb(1, 2, 3), &[0, 0, 4]), cell(Color::Foreground, &[1, 1])]);
        assert_eq!(got, [(0, 7, 2, 3), (2, 0x04010203, 0, 0), (3, 0, 1, 1)]);
    }

    #[test]
    fn a_cell_without_its_marks_goes_on_from_the_one_at_its_left() {
        let a = Color::Rgb(0, 0, 9);
        let got = of(vec![cell(a, &[1, 5, 2]), cell(a, &[]), cell(a, &[1]), cell(a, &[1, 8]), cell(a, &[1, 10])]);
        assert_eq!(
            got,
            [(0, 0x02000009, 1, 5), (1, 0x02000009, 1, 6), (2, 0x02000009, 1, 7), (3, 0x02000009, 1, 8), (4, 9, 1, 10)],
            "the high byte only when the column goes on"
        );
        let got = of(vec![cell(a, &[]), cell(a, &[3]), cell(Color::Indexed(9), &[]), blank(), cell(Color::Indexed(9), &[])]);
        assert_eq!(got, [(0, 9, 0, 0), (1, 9, 3, 0), (2, 9, 0, 0), (4, 9, 0, 0)], "not from another row, another colour, or past a cell of text");
        let mut under = cell(a, &[]);
        under.underline = Some(Color::Indexed(1));
        assert_eq!(of(vec![cell(a, &[4, 4]), under])[1], (1, 9, 0, 0), "another placement");
    }

    #[test]
    fn a_row_does_not_go_on_from_the_row_above() {
        let a = Color::Indexed(1);
        let s = screen(2, vec![cell(a, &[0, 0]), cell(a, &[]), cell(a, &[]), cell(a, &[])], vec![]);
        let got: Vec<_> = places(&s).into_iter().map(|(_, p)| (p.row, p.col)).collect();
        assert_eq!(got, [(0, 0), (0, 1), (0, 0), (0, 1)]);
    }

    fn named(id: u32, version: u32) -> ImageRef {
        ImageRef { id, version, width: 4, height: 2, cols: 0, rows: 0 }
    }

    #[test]
    fn a_picture_is_asked_for_once_a_version_and_its_grid_is_the_most_seen() {
        let mut p = Pictures::default();
        let whole = screen(4, placed(1, 4, 2, 4), vec![named(1, 1)]);
        assert_eq!(p.screen(&whole), [1]);
        assert_eq!(p.screen(&whole), [0u32; 0], "asked already");
        assert!(p.get(1).is_none(), "not here yet");
        assert!(p.arrived(1, picture(1, 4, 2)));
        assert_eq!(p.get(1).map(|(p, cols, rows)| (p.version, cols, rows)), Some((1, 4, 2)));
        let part = screen(4, placed(1, 4, 2, 4)[..4].to_vec(), vec![named(1, 1)]);
        assert_eq!(p.screen(&part), [0u32; 0]);
        assert_eq!(p.get(1).map(|(_, cols, rows)| (cols, rows)), Some((4, 2)), "half scrolled off, the grid it had");
        let again = screen(4, placed(1, 2, 1, 4), vec![named(1, 2)]);
        assert_eq!(p.screen(&again), [1], "other pixels under the id");
        assert!(p.get(1).is_none(), "the old pixels are not shown in the new one's cells");
        assert!(p.arrived(1, picture(2, 4, 2)));
        assert_eq!(p.get(1).map(|(p, cols, rows)| (p.version, cols, rows)), Some((2, 2, 1)));
    }

    #[test]
    fn a_picture_the_session_does_not_have_is_not_asked_for_again() {
        let mut p = Pictures::default();
        let s = screen(4, placed(1, 4, 1, 4), vec![named(1, 1)]);
        assert_eq!(p.screen(&s), [1]);
        assert!(!p.arrived(1, Picture { version: 0, width: 0, height: 0, rgba: Arc::default() }));
        assert!(!p.arrived(1, Picture { version: 1, width: 4, height: 2, rgba: Arc::new(vec![0; 5]) }), "too few pixels");
        assert_eq!(p.screen(&s), [0u32; 0]);
        assert!(p.held().is_empty());
        assert_eq!(p.screen(&screen(4, placed(1, 4, 1, 4), vec![])), [0u32; 0], "nor one the screen does not name");
        assert_eq!(p.screen(&s), [1], "named again after it went");
    }

    #[test]
    fn pictures_off_the_screen_stay_until_they_are_too_many() {
        let mut p = Pictures::default();
        let both = screen(4, placed(1, 4, 1, 4), vec![named(1, 1), named(2, 1)]);
        assert_eq!(p.screen(&both), [1, 2]);
        let side = (SPARE as f64 / 4.0).sqrt() as u32 + 1;
        assert!(p.arrived(1, picture(1, 4, 2)));
        assert!(p.arrived(2, picture(1, side, side)));
        assert_eq!(p.screen(&both), [0u32; 0]);
        assert_eq!(p.held().len(), 2, "on the screen, however big");
        let none = screen(4, vec![blank(); 4], vec![]);
        assert_eq!(p.screen(&none), [0u32; 0]);
        assert_eq!(p.held().iter().map(|h| h.0).collect::<Vec<_>>(), [1], "kept for when it comes back; the other is too much to keep");
        assert_eq!(p.screen(&both), [2], "and only that one asked for again");
        p.clear();
        assert!(p.held().is_empty());
        assert_eq!(p.screen(&both), [1, 2]);
        assert!(!p.arrived(2, picture(1, 4, 2)), "asked of the session before");
        assert!(p.arrived(1, picture(1, 4, 2)) && p.arrived(2, picture(1, 4, 2)));
    }

    #[test]
    fn a_picture_too_big_for_a_texture_is_made_smaller() {
        let rgba: Vec<u8> = (0..4 * 2).flat_map(|i| [if i % 4 < 2 { 0 } else { 200 }, 10, 20, 255]).collect();
        assert!(fitted(&rgba, 4, 2, 4).is_none());
        let (small, w, h) = fitted(&rgba, 4, 2, 2).unwrap();
        assert_eq!((w, h), (2, 1));
        assert_eq!(small, [0, 10, 20, 255, 200, 10, 20, 255]);
        let (one, w, h) = fitted(&rgba, 4, 2, 1).unwrap();
        assert_eq!((w, h, one), (1, 1, vec![100, 10, 20, 255]));
    }
}
