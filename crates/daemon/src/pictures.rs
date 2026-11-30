//! Pictures (the kitty graphics protocol): its commands (`ESC _ G … ESC \`) picked out of the
//! output where the terminal stands just before them, the pixels they send kept by the session
//! as RGBA, and a picture put on the screen as cells ([`IMAGE_CELL`]) that say which picture and
//! which part of it they show, so it scrolls, is dumped and is cut like text.

use std::{
    collections::{HashMap, HashSet},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

use alacritty_terminal::{
    Term,
    event::EventListener,
    grid::Dimensions,
    index::{Column, Line},
    term::{
        TermMode,
        cell::{Cell, Flags},
    },
    vte::ansi::{Color, Handler, Rgb},
};
use base64::Engine;
use subline_terminal_proto::{self as proto, IMAGE_CELL, ImageRef, image};

const START: &[u8] = b"\x1b_G";
/// A command, and a picture sent in pieces, is read this far.
const LONGEST: usize = 90 << 20;
/// A picture of more pixels is refused; one of more than `KEPT` is kept smaller.
const MOST: usize = 16 << 20;
const KEPT: usize = 4 << 20;
/// The pixels a session keeps, in bytes.
const CAP: usize = 64 << 20;

pub enum Piece<'a> {
    Text(&'a [u8]),
    /// A graphics command's body.
    Command(Vec<u8>),
}

#[derive(Default, Clone, Copy)]
enum At {
    #[default]
    Text,
    /// This much of [`START`] came.
    Start(usize),
    Body,
    BodyEsc,
}

/// Cuts the output into text and graphics commands, bytes cut anywhere.
#[derive(Default)]
pub struct Split {
    at: At,
    body: Vec<u8>,
    over: bool,
}

impl Split {
    /// Not inside a command or the start of one.
    pub fn quiet(&self) -> bool {
        matches!(self.at, At::Text)
    }

    /// The next piece of `bytes`, which it takes off their front; none when more must come.
    pub fn next<'a>(&mut self, bytes: &mut &'a [u8]) -> Option<Piece<'a>> {
        loop {
            match self.at {
                At::Text => {
                    if bytes.is_empty() {
                        return None;
                    }
                    let mut from = 0;
                    let found = loop {
                        let Some(i) = bytes[from..].iter().position(|&b| b == 0x1b) else { break None };
                        let rest = &bytes[from + i..];
                        let n = rest.len().min(START.len());
                        if rest[..n] == START[..n] {
                            break Some((from + i, n));
                        }
                        from += i + 1;
                    };
                    let (text, n) = found.unwrap_or((bytes.len(), 0));
                    let piece = &bytes[..text];
                    *bytes = &bytes[text + n..];
                    if found.is_some() {
                        self.at = if n == START.len() { At::Body } else { At::Start(n) };
                    }
                    if !piece.is_empty() {
                        return Some(Piece::Text(piece));
                    }
                }
                At::Start(n) => {
                    let &b = bytes.first()?;
                    if b == START[n] {
                        *bytes = &bytes[1..];
                        self.at = if n + 1 == START.len() { At::Body } else { At::Start(n + 1) };
                    } else {
                        self.at = At::Text;
                        return Some(Piece::Text(&START[..n]));
                    }
                }
                At::Body => {
                    if bytes.is_empty() {
                        return None;
                    }
                    let end = bytes.iter().position(|&b| b == 0x1b);
                    let part = &bytes[..end.unwrap_or(bytes.len())];
                    if self.body.len() + part.len() <= LONGEST {
                        self.body.extend_from_slice(part);
                    } else {
                        self.over = true;
                    }
                    *bytes = &bytes[part.len()..];
                    if end.is_some() {
                        *bytes = &bytes[1..];
                        self.at = At::BodyEsc;
                    }
                }
                At::BodyEsc => {
                    let &b = bytes.first()?;
                    let body = std::mem::take(&mut self.body);
                    let over = std::mem::take(&mut self.over);
                    if b == b'\\' {
                        *bytes = &bytes[1..];
                        self.at = At::Text;
                        if !over {
                            return Some(Piece::Command(body));
                        }
                    } else {
                        // Another escape cut the command short.
                        self.at = At::Start(1);
                    }
                }
            }
        }
    }
}

/// A command's keys, 0 where it has none.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Keys {
    action: u8,
    quiet: u32,
    format: u32,
    medium: u8,
    width: u32,
    height: u32,
    size: u32,
    offset: u32,
    id: u32,
    number: u32,
    placement: u32,
    packed: u8,
    more: bool,
    cols: u32,
    rows: u32,
    stay: bool,
    r#virtual: bool,
    delete: u8,
}

impl Keys {
    fn parse(control: &[u8]) -> Self {
        let mut keys = Self::default();
        for pair in control.split(|&b| b == b',') {
            let [key, b'=', value @ ..] = pair else { continue };
            let letter = value.first().copied().unwrap_or(0);
            let n = std::str::from_utf8(value).ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
            match key {
                b'a' => keys.action = letter,
                b'q' => keys.quiet = n,
                b'f' => keys.format = n,
                b't' => keys.medium = letter,
                b's' => keys.width = n,
                b'v' => keys.height = n,
                b'S' => keys.size = n,
                b'O' => keys.offset = n,
                b'i' => keys.id = n,
                b'I' => keys.number = n,
                b'p' => keys.placement = n,
                b'o' => keys.packed = letter,
                b'm' => keys.more = n == 1,
                b'c' => keys.cols = n,
                b'r' => keys.rows = n,
                b'C' => keys.stay = n == 1,
                b'U' => keys.r#virtual = n == 1,
                b'd' => keys.delete = letter,
                _ => {}
            }
        }
        keys
    }
}

/// kitty's error code and what went wrong.
type Error = (&'static str, &'static str);

pub struct Picture {
    pub version: u32,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// The pixels it was sent with, which say how many cells it takes.
    pub natural: (u32, u32),
    /// The cells it was last put on (0 before), which its cells' rows and columns count in.
    pub grid: (u16, u16),
    /// The number its program gave it (`I`), 0 for none.
    pub number: u32,
    /// Later for the one sent or put later.
    stamp: u64,
}

impl Picture {
    pub fn new(version: u32, width: u32, height: u32, rgba: Vec<u8>, natural: (u32, u32), grid: (u16, u16), number: u32) -> Self {
        Self { version, width, height, rgba, natural, grid, number, stamp: 0 }
    }
}

/// A picture coming in pieces (`m=1`).
struct Loading {
    keys: Keys,
    data: Vec<u8>,
    over: bool,
}

/// A session's pictures by id.
pub struct Pictures {
    map: HashMap<u32, Picture>,
    /// A cell in pixels, 0 when the session's window did not say.
    pub cell: (u16, u16),
    /// The version and the stamp given last, and the id to try first for a picture sent without.
    pub version: u32,
    stamp: u64,
    pub next: u32,
    loading: Option<Loading>,
    cap: usize,
}

impl Default for Pictures {
    fn default() -> Self {
        Self { map: HashMap::new(), cell: (0, 0), version: 0, stamp: 0, next: FIRST, loading: None, cap: CAP }
    }
}

/// Ids are given downwards from here: no higher fits a cell's colour without a third mark.
const FIRST: u32 = 0xff_ffff;

impl Pictures {
    /// None yet, for a session whose cells are `cell` pixels.
    pub fn of_cells(cell: (u16, u16)) -> Self {
        Self { cell, ..Self::default() }
    }

    pub fn get(&self, id: u32) -> Option<&Picture> {
        self.map.get(&id)
    }

    #[cfg(unix)]
    pub fn iter(&self) -> impl Iterator<Item = (u32, &Picture)> {
        self.map.iter().map(|(id, p)| (*id, p))
    }

    /// A picture as an older self left it.
    #[cfg(unix)]
    pub fn restore(&mut self, id: u32, mut picture: Picture) {
        self.stamp += 1;
        picture.stamp = self.stamp;
        self.map.insert(id, picture);
    }

    /// The pictures `cells` show, in the order they come.
    pub fn shown(&self, cells: &[proto::Cell]) -> Vec<ImageRef> {
        let mut ids: Vec<u32> = Vec::new();
        for cell in cells.iter().filter(|c| c.c == IMAGE_CELL) {
            let low = match cell.fg {
                proto::Color::Indexed(n) => n as u32,
                proto::Color::Rgb(r, g, b) => (r as u32) << 16 | (g as u32) << 8 | b as u32,
                _ => continue,
            };
            let high = cell.extra.as_deref().and_then(|e| e.chars().nth(2)).and_then(image::number).unwrap_or(0) as u32;
            let id = high << 24 | low;
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids.into_iter()
            .filter_map(|id| self.get(id).map(|p| ImageRef { id, version: p.version, width: p.width, height: p.height, cols: p.grid.0, rows: p.grid.1 }))
            .collect()
    }

    fn bytes(&self) -> usize {
        self.map.values().map(|p| p.rgba.len()).sum()
    }

    /// A graphics command's body, done to the pictures and the terminal; the answer to write to
    /// the program, when it wants one.
    pub fn command<T: EventListener>(&mut self, term: &mut Term<T>, body: &[u8]) -> Option<String> {
        let at = body.iter().position(|&b| b == b';');
        let (control, payload) = at.map_or((body, &[][..]), |at| (&body[..at], &body[at + 1..]));
        let keys = Keys::parse(control);
        let (keys, data, over) = match self.loading.take() {
            Some(mut loading) => {
                if loading.data.len() + payload.len() <= LONGEST {
                    loading.data.extend_from_slice(payload);
                } else {
                    loading.over = true;
                }
                if keys.more {
                    self.loading = Some(loading);
                    return None;
                }
                (loading.keys, loading.data, loading.over)
            }
            None if keys.more && matches!(keys.action, 0 | b't' | b'T' | b'q') => {
                self.loading = Some(Loading { keys, data: payload.to_vec(), over: false });
                return None;
            }
            None => (keys, payload.to_vec(), false),
        };
        let mut id = keys.id;
        let done = if over { Err(("EFBIG", "the picture is too large")) } else { self.run(term, &keys, &data, &mut id) };
        // kitty answers only a command that names its picture, and never a deletion.
        if (keys.id == 0 && keys.number == 0) || keys.action == b'd' || keys.quiet >= 2 || (done.is_ok() && keys.quiet == 1) {
            return None;
        }
        let mut answer = String::from("\x1b_G");
        let mut names = Vec::new();
        if id != 0 {
            names.push(format!("i={id}"));
        }
        if keys.number != 0 {
            names.push(format!("I={}", keys.number));
        }
        if keys.placement != 0 {
            names.push(format!("p={}", keys.placement));
        }
        answer.push_str(&names.join(","));
        match done {
            Ok(()) => answer.push_str(";OK"),
            Err((code, what)) => answer.push_str(&format!(";{code}:{what}")),
        }
        answer.push_str("\x1b\\");
        Some(answer)
    }

    fn run<T: EventListener>(&mut self, term: &mut Term<T>, keys: &Keys, data: &[u8], id: &mut u32) -> Result<(), Error> {
        match keys.action {
            0 | b't' | b'T' | b'q' => {
                if keys.id != 0 && keys.number != 0 {
                    return Err(("EINVAL", "both an id and a number"));
                }
                let (width, height, rgba) = load(keys, data)?;
                if keys.action == b'q' {
                    return Ok(());
                }
                if *id == 0 {
                    *id = self.fresh();
                }
                let (natural, (width, height, rgba)) = ((width, height), smaller(width, height, rgba));
                (self.version, self.stamp) = (self.version + 1, self.stamp + 1);
                // Its cells stay where they are and show the new pixels: over the same grid.
                let grid = self.map.get(id).map_or((0, 0), |p| p.grid);
                self.map.insert(*id, Picture { stamp: self.stamp, ..Picture::new(self.version, width, height, rgba, natural, grid, keys.number) });
                self.trim(term, *id);
                if keys.action == b'T' {
                    self.put(term, *id, keys)?;
                }
                Ok(())
            }
            b'p' => {
                *id = self.named(keys).ok_or(("ENOENT", "no such picture"))?;
                self.put(term, *id, keys)
            }
            b'd' => {
                let all = matches!(keys.delete, 0 | b'a' | b'A');
                let one = matches!(keys.delete, b'i' | b'I').then(|| self.named(keys)).flatten();
                if !all && one.is_none() {
                    return Ok(());
                }
                // Every picture off the screen; one picture out of the history too.
                let first = if all { 0 } else { -(term.grid().history_size() as i32) };
                let mut gone = HashSet::new();
                for line in first..term.grid().screen_lines() as i32 {
                    for col in 0..term.grid().columns() {
                        let cell = &mut term.grid_mut()[Line(line)][Column(col)];
                        if let Some(id) = id_of(cell).filter(|id| all || Some(*id) == one) {
                            gone.insert(id);
                            let mut blank = Cell::default();
                            (blank.bg, blank.flags) = (cell.bg, cell.flags & Flags::WRAPLINE);
                            *cell = blank;
                        }
                    }
                }
                gone.extend(one);
                if keys.delete.is_ascii_uppercase() {
                    let live = referenced(term);
                    self.map.retain(|id, _| !gone.contains(id) || live.contains(id));
                }
                Ok(())
            }
            _ => Err(("EINVAL", "not supported")),
        }
    }

    /// The picture a command means: by its id, else the newest with its number.
    fn named(&self, keys: &Keys) -> Option<u32> {
        match (keys.id, keys.number) {
            (0, 0) => None,
            (0, n) => self.map.iter().filter(|(_, p)| p.number == n).max_by_key(|(_, p)| p.stamp).map(|(id, _)| *id),
            (id, _) => self.map.contains_key(&id).then_some(id),
        }
    }

    fn fresh(&mut self) -> u32 {
        loop {
            let id = self.next;
            self.next = if id <= 0x100 { FIRST } else { id - 1 };
            if !self.map.contains_key(&id) {
                return id;
            }
        }
    }

    /// Puts picture `id` at the cursor, as cells unless the program writes them itself (`U=1`).
    fn put<T: EventListener>(&mut self, term: &mut Term<T>, id: u32, keys: &Keys) -> Result<(), Error> {
        self.stamp += 1;
        let (cw, ch) = match self.cell {
            (0, _) | (_, 0) => (8, 16),
            (w, h) => (w as u64, h as u64),
        };
        let picture = self.map.get_mut(&id).ok_or(("ENOENT", "no such picture"))?;
        let (w, h) = (picture.natural.0 as u64, picture.natural.1 as u64);
        let (cols, rows) = match (keys.cols as u64, keys.rows as u64) {
            (0, 0) => (w.div_ceil(cw), h.div_ceil(ch)),
            (c, 0) => (c, (c * cw * h).div_ceil(w * ch)),
            (0, r) => ((r * ch * w).div_ceil(h * cw), r),
            (c, r) => (c, r),
        };
        let most = image::MARKS.len() as u64;
        let (cols, rows) = (cols.clamp(1, most) as usize, rows.clamp(1, most) as usize);
        (picture.grid, picture.stamp) = ((cols as u16, rows as u16), self.stamp);
        if !keys.r#virtual {
            place(term, id, cols, rows, keys.stay);
        }
        Ok(())
    }

    /// Over a quarter of what a session keeps, pictures no cell shows go, the oldest first; over
    /// all of it, the oldest whatever shows them. `kept` stays.
    fn trim<T>(&mut self, term: &Term<T>, kept: u32) {
        let mut oldest: Vec<(u64, u32)> = self.map.iter().filter(|(id, _)| **id != kept).map(|(id, p)| (p.stamp, *id)).collect();
        oldest.sort_unstable();
        // The screen under a full-screen program cannot be looked at: its pictures stay.
        if self.bytes() > self.cap / 4 && !term.mode().contains(TermMode::ALT_SCREEN) {
            let live = referenced(term);
            for (_, id) in oldest.iter().filter(|(_, id)| !live.contains(id)) {
                if self.bytes() <= self.cap / 4 {
                    break;
                }
                self.map.remove(id);
            }
        }
        for (_, id) in oldest {
            if self.bytes() <= self.cap {
                break;
            }
            self.map.remove(&id);
        }
    }
}

/// The picture a terminal's cell shows.
fn id_of(cell: &Cell) -> Option<u32> {
    if cell.c != IMAGE_CELL {
        return None;
    }
    let low = match cell.fg {
        Color::Indexed(n) => n as u32,
        Color::Named(n) if (n as usize) < 16 => n as u32,
        Color::Spec(rgb) => (rgb.r as u32) << 16 | (rgb.g as u32) << 8 | rgb.b as u32,
        Color::Named(_) => return None,
    };
    let high = cell.zerowidth().and_then(|z| z.get(2)).and_then(|&m| image::number(m)).unwrap_or(0) as u32;
    Some(high << 24 | low)
}

/// The pictures the terminal's cells show, the history's too.
fn referenced<T>(term: &Term<T>) -> HashSet<u32> {
    let grid = term.grid();
    let mut ids = HashSet::new();
    for line in -(grid.history_size() as i32)..grid.screen_lines() as i32 {
        let row = &grid[Line(line)];
        ids.extend((0..grid.columns()).filter_map(|col| id_of(&row[Column(col)])));
    }
    ids
}

/// Writes picture `id`'s cells, `cols` by `rows`, from the cursor: cut at the right edge, the
/// screen moving up at the bottom; the cursor ends after the last row's last cell as kitty
/// leaves it, or where it was.
fn place<T: EventListener>(term: &mut Term<T>, id: u32, cols: usize, rows: usize, stay: bool) {
    let start = term.grid().cursor.point;
    let width = term.grid().columns();
    let fg = match id {
        0..=0xff => Color::Indexed(id as u8),
        _ => Color::Spec(Rgb { r: (id >> 16) as u8, g: (id >> 8) as u8, b: id as u8 }),
    };
    let high = Some(id >> 24).filter(|&h| h != 0).and_then(|h| image::mark(h as usize));
    let end = (start.column.0 + cols).min(width);
    for k in 0..rows {
        let line = term.grid().cursor.point.line;
        let row = &mut term.grid_mut()[line];
        // Half a wide character is not left behind.
        if row[start.column].flags.contains(Flags::WIDE_CHAR_SPACER) && start.column.0 > 0 {
            row[start.column - 1] = Cell::default();
        }
        if end < width && row[Column(end)].flags.contains(Flags::WIDE_CHAR_SPACER) {
            row[Column(end)] = Cell::default();
        }
        for col in start.column.0..end {
            let mut cell = Cell { c: IMAGE_CELL, fg, ..Cell::default() };
            cell.flags = row[Column(col)].flags & Flags::WRAPLINE;
            for mark in [image::mark(k), image::mark(col - start.column.0), high].into_iter().flatten() {
                cell.push_zerowidth(mark);
            }
            row[Column(col)] = cell;
        }
        if k + 1 < rows {
            term.linefeed();
        }
    }
    let cursor = &mut term.grid_mut().cursor;
    cursor.input_needs_wrap = false;
    if stay {
        cursor.point = start;
    } else if start.column.0 + cols < width {
        cursor.point.column = Column(start.column.0 + cols);
    } else {
        cursor.point.column = Column(0);
        term.linefeed();
    }
}

/// The picture a command sends: its width, height and RGBA.
fn load(keys: &Keys, payload: &[u8]) -> Result<(u32, u32, Vec<u8>), Error> {
    let config = base64::engine::GeneralPurposeConfig::new()
        .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true);
    let text: Vec<u8> = payload.iter().copied().filter(|&b| b != b'=').collect();
    let sent = base64::engine::GeneralPurpose::new(&base64::alphabet::STANDARD, config).decode(text).map_err(|_| ("EINVAL", "not base64"))?;
    let data = match keys.medium {
        0 | b'd' => sent,
        b'f' | b't' => file(&sent, keys)?,
        b's' => return Err(("ENOTSUP", "shared memory is not read")),
        _ => return Err(("EINVAL", "an unknown medium")),
    };
    let data = match keys.packed {
        0 => data,
        b'z' => {
            let mut out = Vec::new();
            let read = flate2::read::ZlibDecoder::new(&data[..]).take(LONGEST as u64 + 1).read_to_end(&mut out);
            match read {
                Ok(n) if n <= LONGEST => out,
                Ok(_) => return Err(("EFBIG", "the picture is too large")),
                Err(_) => return Err(("EINVAL", "not zlib")),
            }
        }
        _ => return Err(("EINVAL", "an unknown compression")),
    };
    match keys.format {
        100 => png(&data),
        0 | 24 | 32 => {
            let (w, h) = (keys.width as usize, keys.height as usize);
            let each = if keys.format == 24 { 3 } else { 4 };
            if w == 0 || h == 0 {
                return Err(("EINVAL", "no size"));
            }
            if w.checked_mul(h).is_none_or(|n| n > MOST) {
                return Err(("EFBIG", "the picture is too large"));
            }
            if data.len() < w * h * each {
                return Err(("ENODATA", "fewer pixels than its size"));
            }
            let rgba = match each {
                4 => data[..w * h * 4].to_vec(),
                _ => data[..w * h * 3].as_chunks::<3>().0.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
            };
            Ok((keys.width, keys.height, rgba))
        }
        _ => Err(("EINVAL", "an unknown format")),
    }
}

fn png(data: &[u8]) -> Result<(u32, u32, Vec<u8>), Error> {
    const BAD: Error = ("EBADPNG", "not a PNG that can be read");
    let mut decoder = png::Decoder::new_with_limits(std::io::Cursor::new(data), png::Limits { bytes: MOST * 8 });
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|_| BAD)?;
    let (w, h) = (reader.info().width, reader.info().height);
    if w == 0 || h == 0 {
        return Err(BAD);
    }
    if (w as usize).checked_mul(h as usize).is_none_or(|n| n > MOST) {
        return Err(("EFBIG", "the picture is too large"));
    }
    let mut pixels = vec![0; reader.output_buffer_size().ok_or(BAD)?];
    let frame = reader.next_frame(&mut pixels).map_err(|_| BAD)?;
    pixels.truncate(frame.buffer_size());
    let rgba: Vec<u8> = match frame.color_type {
        png::ColorType::Rgba => pixels,
        png::ColorType::Rgb => pixels.as_chunks::<3>().0.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => pixels.as_chunks::<2>().0.iter().flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Grayscale => pixels.iter().flat_map(|&p| [p, p, p, 255]).collect(),
        png::ColorType::Indexed => return Err(BAD),
    };
    if rgba.len() != w as usize * h as usize * 4 {
        return Err(BAD);
    }
    Ok((w, h, rgba))
}

/// The picture no larger than is kept: each pixel the mean of a square of the one sent.
fn smaller(width: u32, height: u32, rgba: Vec<u8>) -> (u32, u32, Vec<u8>) {
    let (w, h) = (width as usize, height as usize);
    let Some(by) = (2..).take_while(|_| w * h > KEPT).find(|by| w.div_ceil(*by) * h.div_ceil(*by) <= KEPT) else {
        return (width, height, rgba);
    };
    let (sw, sh) = (w.div_ceil(by), h.div_ceil(by));
    let mut out = Vec::with_capacity(sw * sh * 4);
    for y in 0..sh {
        for x in 0..sw {
            let (mut sum, mut n) = ([0u32; 4], 0);
            for yy in y * by..((y + 1) * by).min(h) {
                for xx in x * by..((x + 1) * by).min(w) {
                    let p = &rgba[(yy * w + xx) * 4..][..4];
                    for (s, v) in sum.iter_mut().zip(p) {
                        *s += *v as u32;
                    }
                    n += 1;
                }
            }
            out.extend(sum.map(|s| (s / n) as u8));
        }
    }
    (sw as u32, sh as u32, out)
}

/// Where a temporary file (`t=t`) may be.
fn temporary() -> Vec<PathBuf> {
    let dirs = [std::env::temp_dir(), "/tmp".into(), "/var/tmp".into(), "/dev/shm".into()];
    dirs.iter().filter_map(|d| std::fs::canonicalize(d).ok()).collect()
}

/// Whether a file's pixels may be read, as kitty has it: nothing the kernel makes up, and of
/// temporary files, which are deleted, only those named as this protocol's in a temporary folder.
fn allowed(path: &Path, temporary_file: bool) -> bool {
    if temporary_file {
        return path.to_string_lossy().contains("tty-graphics-protocol") && temporary().iter().any(|d| path.starts_with(d));
    }
    !["/proc", "/sys", "/dev"].iter().any(|d| path.starts_with(d))
}

/// The file a command names (`t=f`, `t=t`): `size` bytes from `offset`, all of it without.
fn file(name: &[u8], keys: &Keys) -> Result<Vec<u8>, Error> {
    const BAD: Error = ("EBADF", "the file cannot be read");
    let name = std::str::from_utf8(name).map_err(|_| ("EINVAL", "not a path"))?;
    if !Path::new(name).is_absolute() {
        return Err(("EINVAL", "not a whole path"));
    }
    let path = std::fs::canonicalize(name).map_err(|_| BAD)?;
    let temporary_file = keys.medium == b't';
    if !allowed(&path, temporary_file) {
        return Err(("EPERM", "not a file pictures are read from"));
    }
    let read = || {
        let mut file = std::fs::File::open(&path).ok().filter(|f| f.metadata().is_ok_and(|m| m.is_file())).ok_or(BAD)?;
        file.seek(SeekFrom::Start(keys.offset as u64)).map_err(|_| BAD)?;
        let most = if keys.size == 0 { LONGEST + 1 } else { (keys.size as usize).min(LONGEST + 1) };
        let mut data = Vec::new();
        file.take(most as u64).read_to_end(&mut data).map_err(|_| BAD)?;
        if data.len() > LONGEST { Err(("EFBIG", "the picture is too large")) } else { Ok(data) }
    };
    let data = read();
    if temporary_file {
        let _ = std::fs::remove_file(&path);
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::{
        event::VoidListener,
        term::{Config, test::TermSize},
        vte::ansi::{Processor, StdSyncHandler},
    };

    fn term(cols: usize, rows: usize) -> Term<VoidListener> {
        Term::new(Config { scrolling_history: 100, ..Config::default() }, &TermSize::new(cols, rows), VoidListener)
    }

    fn write(t: &mut Term<VoidListener>, text: &str) {
        Processor::<StdSyncHandler>::new().advance(t, text.as_bytes());
    }

    fn pictures() -> Pictures {
        Pictures { cell: (10, 20), ..Pictures::default() }
    }

    fn base64(data: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(data)
    }

    fn run(p: &mut Pictures, t: &mut Term<VoidListener>, control: &str, data: &[u8]) -> Option<String> {
        p.command(t, format!("{control};{}", base64(data)).as_bytes())
    }

    fn answer(text: &str) -> Option<String> {
        Some(format!("\x1b_G{text}\x1b\\"))
    }

    /// `w` by `h` pixels, each its own number.
    fn pixels(w: usize, h: usize) -> Vec<u8> {
        (0..w * h).flat_map(|i| [i as u8, (i >> 8) as u8, 7, 255]).collect()
    }

    fn png_of(w: u32, h: u32, color: png::ColorType, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, w, h);
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().unwrap().write_image_data(data).unwrap();
        out
    }

    /// The pictures' cells that have marks, as (line, column, id, row, column in the picture).
    fn cells(t: &Term<VoidListener>) -> Vec<(i32, usize, u32, usize, usize)> {
        let grid = t.grid();
        let mut out = Vec::new();
        for line in -(grid.history_size() as i32)..grid.screen_lines() as i32 {
            for col in 0..grid.columns() {
                let cell = &grid[Line(line)][Column(col)];
                if let (Some(id), Some(marks)) = (id_of(cell), cell.zerowidth()) {
                    out.push((line, col, id, image::number(marks[0]).unwrap(), image::number(marks[1]).unwrap()));
                }
            }
        }
        out
    }

    fn cursor(t: &Term<VoidListener>) -> (i32, usize) {
        (t.grid().cursor.point.line.0, t.grid().cursor.point.column.0)
    }

    fn pieces(chunks: &[&[u8]]) -> (Vec<u8>, Vec<Vec<u8>>) {
        let mut split = Split::default();
        let (mut text, mut commands) = (Vec::new(), Vec::new());
        for mut chunk in chunks.iter().copied() {
            while let Some(piece) = split.next(&mut chunk) {
                match piece {
                    Piece::Text(t) => text.extend_from_slice(t),
                    Piece::Command(c) => commands.push(c),
                }
            }
        }
        (text, commands)
    }

    #[test]
    fn graphics_commands_are_cut_out_of_the_text_wherever_the_bytes_are_cut() {
        let all = b"a\x1b[1mb\x1b_Ga=q,i=1;AAAA\x1b\\c\x1b_Xnot ours\x1b\\\x1b_Gi=2\x1b\\\x1b";
        let want = (b"a\x1b[1mbc\x1b_Xnot ours\x1b\\\x1b".to_vec(), vec![b"a=q,i=1;AAAA".to_vec(), b"i=2".to_vec()]);
        for at in 0..=all.len() {
            let (mut text, commands) = pieces(&[&all[..at], &all[at..]]);
            // An escape at the very end is held until what follows it comes.
            if !text.ends_with(b"\x1b") {
                text.push(0x1b);
            }
            assert_eq!((text, commands), want, "cut at {at}");
        }
        assert_eq!(
            pieces(&[b"\x1b_Gcut\x1b_Gi=3\x1b\\\x1b_Gshort\x1b[m"]),
            (b"\x1b[m".to_vec(), vec![b"i=3".to_vec()]),
            "a command another escape cuts short goes"
        );
    }

    #[test]
    fn pixels_come_whole_in_pieces_packed_and_as_png() {
        let (mut p, mut t) = (pictures(), term(10, 5));
        let rgba = pixels(3, 2);
        assert_eq!(run(&mut p, &mut t, "a=t,f=32,s=3,v=2,i=1", &rgba), answer("i=1;OK"));
        let first = p.get(1).unwrap();
        assert_eq!((first.version, first.width, first.height, &first.rgba), (1, 3, 2, &rgba));

        let rgb: Vec<u8> = rgba.chunks(4).flat_map(|c| c[..3].to_vec()).collect();
        assert_eq!(run(&mut p, &mut t, "f=24,s=3,v=2,i=1", &rgb), answer("i=1;OK"), "the action is to send it when none is said");
        assert_eq!((p.get(1).unwrap().version, &p.get(1).unwrap().rgba), (2, &rgba), "the same id again is another version");

        let text = base64(&rgba);
        let (a, b) = text.split_at(8);
        assert_eq!(p.command(&mut t, format!("a=t,f=32,s=3,v=2,i=2,m=1;{a}").as_bytes()), None);
        assert!(p.get(2).is_none());
        assert_eq!(p.command(&mut t, format!("m=1;{}", &b[..4]).as_bytes()), None);
        assert_eq!(p.command(&mut t, format!("m=0;{}", &b[4..]).as_bytes()), answer("i=2;OK"));
        assert_eq!(p.get(2).unwrap().rgba, rgba);

        let mut packed = Vec::new();
        flate2::read::ZlibEncoder::new(&rgba[..], flate2::Compression::default()).read_to_end(&mut packed).unwrap();
        assert_eq!(run(&mut p, &mut t, "a=t,f=32,s=3,v=2,o=z,i=3", &packed), answer("i=3;OK"));
        assert_eq!(p.get(3).unwrap().rgba, rgba);

        assert_eq!(run(&mut p, &mut t, "a=t,f=100,i=4", &png_of(3, 2, png::ColorType::Rgba, &rgba)), answer("i=4;OK"));
        assert_eq!(run(&mut p, &mut t, "a=t,f=100,i=5", &png_of(3, 2, png::ColorType::Rgb, &rgb)), answer("i=5;OK"));
        assert_eq!(run(&mut p, &mut t, "a=t,f=100,i=6", &png_of(2, 1, png::ColorType::Grayscale, &[9, 200])), answer("i=6;OK"));
        assert_eq!((&p.get(4).unwrap().rgba, &p.get(5).unwrap().rgba), (&rgba, &rgba));
        assert_eq!(p.get(6).unwrap().rgba, [9, 9, 9, 255, 200, 200, 200, 255]);
        assert!(cells(&t).is_empty(), "sent, not put");
    }

    #[test]
    fn what_cannot_be_read_is_answered_with_what_is_wrong() {
        let (mut p, mut t) = (pictures(), term(10, 5));
        assert_eq!(p.command(&mut t, b"a=t,f=32,s=1,v=1,i=1;!!!!"), answer("i=1;EINVAL:not base64"));
        assert_eq!(run(&mut p, &mut t, "a=t,f=32,s=2,v=2,i=1", &[0; 15]), answer("i=1;ENODATA:fewer pixels than its size"));
        assert_eq!(run(&mut p, &mut t, "a=t,f=32,i=1", &[0; 16]), answer("i=1;EINVAL:no size"));
        assert_eq!(run(&mut p, &mut t, "a=t,f=32,s=100000,v=100000,i=1", &[0; 16]), answer("i=1;EFBIG:the picture is too large"));
        assert_eq!(run(&mut p, &mut t, "a=t,f=100,i=1", b"not a png"), answer("i=1;EBADPNG:not a PNG that can be read"));
        assert_eq!(run(&mut p, &mut t, "a=t,f=32,s=1,v=1,o=z,i=1", b"not zlib"), answer("i=1;EINVAL:not zlib"));
        assert_eq!(run(&mut p, &mut t, "a=t,f=7,s=1,v=1,i=1", &[0; 4]), answer("i=1;EINVAL:an unknown format"));
        assert_eq!(run(&mut p, &mut t, "a=t,t=s,f=32,s=1,v=1,i=1", b"/name"), answer("i=1;ENOTSUP:shared memory is not read"));
        assert_eq!(run(&mut p, &mut t, "a=t,f=32,s=1,v=1,i=1,I=2", &[0; 4]), answer("i=1,I=2;EINVAL:both an id and a number"));
        assert_eq!(run(&mut p, &mut t, "a=p,i=9", b""), answer("i=9;ENOENT:no such picture"));
        assert_eq!(run(&mut p, &mut t, "a=f,i=9", b""), answer("i=9;EINVAL:not supported"));
        assert!(p.get(1).is_none() && cells(&t).is_empty());
        assert_eq!(p.command(&mut t, b"\xff\xfe"), None, "nothing to answer where no picture is named");
    }

    #[test]
    fn a_picture_is_put_at_the_cursor_as_cells_and_the_cursor_goes_after_it() {
        let (mut p, mut t) = (pictures(), term(10, 5));
        write(&mut t, "ab");
        // 25 by 30 pixels in cells of 10 by 20: 3 columns, 2 rows.
        assert_eq!(run(&mut p, &mut t, "a=T,f=32,s=25,v=30,i=7", &pixels(25, 30)), answer("i=7;OK"));
        assert_eq!(cells(&t), [(0, 2, 7, 0, 0), (0, 3, 7, 0, 1), (0, 4, 7, 0, 2), (1, 2, 7, 1, 0), (1, 3, 7, 1, 1), (1, 4, 7, 1, 2)]);
        assert_eq!(cursor(&t), (1, 5));
        assert_eq!(t.grid()[Line(0)][Column(2)].fg, Color::Indexed(7));
        assert_eq!(p.get(7).unwrap().grid, (3, 2));

        // Put again with its columns told: the rows keep its shape (40 pixels wide, 48 high).
        write(&mut t, "\x1b[3;1H");
        assert_eq!(run(&mut p, &mut t, "a=p,i=7,c=4,C=1,p=3", b""), answer("i=7,p=3;OK"));
        assert_eq!(cells(&t).iter().filter(|c| c.0 >= 2).count(), 12);
        assert_eq!((cursor(&t), p.get(7).unwrap().grid), ((2, 0), (4, 3)), "the cursor stays when asked");

        // Its cells are the program's to write: only how many they are is kept.
        let before = cells(&t);
        assert_eq!(run(&mut p, &mut t, "a=p,i=7,c=2,r=1,U=1,q=1", b""), None);
        assert_eq!((cells(&t), cursor(&t), p.get(7).unwrap().grid), (before, (2, 0), (2, 1)));
    }

    #[test]
    fn a_picture_is_cut_at_the_right_edge_and_moves_the_screen_up_at_the_bottom() {
        let (mut p, mut t) = (pictures(), term(10, 5));
        write(&mut t, "top\x1b[5;9H");
        assert_eq!(run(&mut p, &mut t, "a=T,f=32,s=1,v=1,c=4,r=3", &[0; 4]), None, "no answer without an id");
        let id = FIRST;
        assert_eq!(cells(&t), [(1, 8, id, 0, 0), (1, 9, id, 0, 1), (2, 8, id, 1, 0), (2, 9, id, 1, 1), (3, 8, id, 2, 0), (3, 9, id, 2, 1)]);
        assert_eq!(t.grid().history_size(), 3, "two rows for the picture and one for the cursor");
        assert_eq!(cursor(&t), (4, 0));
        assert_eq!(t.grid()[Line(1)][Column(8)].fg, Color::Spec(Rgb { r: 0xff, g: 0xff, b: 0xff }));
        assert_eq!(p.get(id).unwrap().grid, (4, 3));

        // An id of more than three bytes has its highest in a third mark.
        let (mut p, mut t) = (pictures(), term(10, 5));
        run(&mut p, &mut t, "a=T,f=32,s=1,v=1,i=33554437", &[0; 4]);
        let cell = &t.grid()[Line(0)][Column(0)];
        assert_eq!((cell.fg, cell.zerowidth().unwrap()[2]), (Color::Spec(Rgb { r: 0, g: 0, b: 5 }), image::mark(2).unwrap()));
        assert_eq!(cells(&t), [(0, 0, 33554437, 0, 0)]);
    }

    #[test]
    fn a_picture_with_a_number_gets_an_id_and_is_put_by_the_number() {
        let (mut p, mut t) = (pictures(), term(10, 5));
        assert_eq!(run(&mut p, &mut t, "a=t,f=32,s=1,v=1,I=4", &[0; 4]), answer(&format!("i={FIRST},I=4;OK")));
        assert_eq!(run(&mut p, &mut t, "a=t,f=32,s=1,v=1,I=4", &[0; 4]), answer(&format!("i={},I=4;OK", FIRST - 1)));
        assert_eq!(run(&mut p, &mut t, "a=p,I=4", b""), answer(&format!("i={},I=4;OK", FIRST - 1)), "the newest of that number");
        assert_eq!(cells(&t), [(0, 0, FIRST - 1, 0, 0)]);
    }

    #[test]
    fn cells_a_program_writes_itself_are_kept_as_it_wrote_them() {
        let (mut p, mut t) = (pictures(), term(10, 5));
        run(&mut p, &mut t, "a=t,f=32,s=1,v=1,i=300,q=2", &[0; 4]);
        run(&mut p, &mut t, "a=t,f=32,s=2,v=1,i=6,q=2", &[0; 8]);
        write(&mut t, "\x1b[38;2;0;1;44m\u{10EEEE}\u{305}\u{30D}\u{10EEEE}\x1b[38;5;6m\u{10EEEE}\u{30D}\u{305}\x1b[39mx");
        assert_eq!(cells(&t)[0], (0, 0, 300, 0, 1));
        assert_eq!(cells(&t)[1], (0, 2, 6, 1, 0));
        let second = &t.grid()[Line(0)][Column(1)];
        assert_eq!((id_of(second), second.zerowidth()), (Some(300), None), "one without marks goes on from the cell before");
        let screen = crate::screen::snapshot(&t, 0, 0, &p);
        assert_eq!(
            screen.images,
            [ImageRef { id: 300, version: 1, width: 1, height: 1, cols: 0, rows: 0 }, ImageRef { id: 6, version: 2, width: 2, height: 1, cols: 0, rows: 0 }]
        );
        assert_eq!(
            (screen.cells[0].c, screen.cells[0].extra.as_deref(), screen.cells[0].fg),
            (IMAGE_CELL, Some("\u{305}\u{30D}"), proto::Color::Rgb(0, 1, 44))
        );
        assert_eq!(screen.cells[2].fg, proto::Color::Indexed(6));
    }

    #[test]
    fn deleting_blanks_the_cells_and_in_capitals_forgets_the_picture() {
        let (mut p, mut t) = (pictures(), term(10, 3));
        for id in 1..=3 {
            run(&mut p, &mut t, &format!("a=T,f=32,s=1,v=1,i={id},q=2"), &[0; 4]);
            write(&mut t, "\r\n\r\n");
        }
        // 1 is in the history, 2 on the screen's first row.
        assert_eq!(cells(&t).iter().map(|c| (c.0, c.2)).collect::<Vec<_>>(), [(-4, 1), (-2, 2), (0, 3)]);
        assert_eq!(run(&mut p, &mut t, "a=d,d=i,i=1", b""), None);
        assert_eq!(cells(&t).iter().map(|c| c.2).collect::<Vec<_>>(), [2, 3]);
        assert!(p.get(1).is_some());
        run(&mut p, &mut t, "a=d,d=I,i=2", b"");
        assert!(p.get(2).is_none() && cells(&t).len() == 1);

        run(&mut p, &mut t, "a=T,f=32,s=1,v=1,i=1,q=2", &[0; 4]);
        write(&mut t, "\r\n\r\n\r\n");
        run(&mut p, &mut t, "a=T,f=32,s=1,v=1,i=1,q=2", &[0; 4]);
        run(&mut p, &mut t, "a=T,f=32,s=1,v=1,i=4,q=2", &[0; 4]);
        run(&mut p, &mut t, "a=d", b"");
        assert!(cells(&t).iter().all(|c| c.0 < 0), "all on the screen, none of the history");
        assert!(p.get(4).is_some());
        run(&mut p, &mut t, "a=T,f=32,s=1,v=1,i=4,q=2", &[0; 4]);
        run(&mut p, &mut t, "a=T,f=32,s=1,v=1,i=1,q=2", &[0; 4]);
        run(&mut p, &mut t, "a=d,d=A", b"");
        assert!(p.get(4).is_none(), "shown nowhere any more");
        assert!(p.get(1).is_some() && p.get(3).is_some(), "the history shows them still");
        assert_eq!(t.grid()[Line(2)][Column(0)].c, ' ');
    }

    #[test]
    fn a_query_is_answered_without_keeping_the_picture_and_quiet_commands_are_not() {
        let (mut p, mut t) = (pictures(), term(10, 5));
        assert_eq!(run(&mut p, &mut t, "a=q,f=24,s=1,v=1,i=31", &[0; 3]), answer("i=31;OK"));
        assert_eq!(run(&mut p, &mut t, "a=q,f=24,s=1,v=1,i=31", &[0; 2]), answer("i=31;ENODATA:fewer pixels than its size"));
        assert!(p.get(31).is_none());
        assert_eq!(run(&mut p, &mut t, "a=q,f=24,s=1,v=1", &[0; 3]), None);
        assert_eq!(run(&mut p, &mut t, "a=t,f=24,s=1,v=1,i=1,q=1", &[0; 3]), None);
        assert_eq!(run(&mut p, &mut t, "a=t,f=24,s=1,v=1,i=1,q=1", &[0; 2]), answer("i=1;ENODATA:fewer pixels than its size"));
        assert_eq!(run(&mut p, &mut t, "a=t,f=24,s=1,v=1,i=1,q=2", &[0; 2]), None);
    }

    #[test]
    fn files_are_read_but_not_the_kernels_and_temporary_ones_only_where_they_belong() {
        let (mut p, mut t) = (pictures(), term(10, 5));
        let dir = std::env::temp_dir().join(format!("subline-terminal-pictures-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (plain, temporary, other) = (dir.join("picture.rgba"), dir.join("tty-graphics-protocol-1.rgba"), dir.join("other.rgba"));
        for file in [&plain, &temporary, &other] {
            std::fs::write(file, pixels(2, 2)).unwrap();
        }
        let name = |path: &Path| path.to_string_lossy().into_owned().into_bytes();

        assert_eq!(run(&mut p, &mut t, "a=t,t=f,f=32,s=2,v=2,i=1", &name(&plain)), answer("i=1;OK"));
        assert_eq!(p.get(1).unwrap().rgba, pixels(2, 2));
        assert_eq!(run(&mut p, &mut t, "a=t,t=f,f=32,s=1,v=1,i=2,S=4,O=4", &name(&plain)), answer("i=2;OK"));
        assert_eq!(p.get(2).unwrap().rgba, pixels(2, 2)[4..8]);
        assert!(plain.exists());

        assert_eq!(run(&mut p, &mut t, "a=t,t=t,f=32,s=2,v=2,i=3", &name(&temporary)), answer("i=3;OK"));
        assert!(!temporary.exists(), "a temporary file is deleted");
        assert_eq!(run(&mut p, &mut t, "a=t,t=t,f=32,s=2,v=2,i=4", &name(&other)), answer("i=4;EPERM:not a file pictures are read from"));
        assert!(other.exists());

        assert_eq!(run(&mut p, &mut t, "a=t,t=f,f=32,s=2,v=2,i=4", &name(&dir.join("none"))), answer("i=4;EBADF:the file cannot be read"));
        assert_eq!(run(&mut p, &mut t, "a=t,t=f,f=32,s=2,v=2,i=4", &name(&dir)), answer("i=4;EBADF:the file cannot be read"));
        assert_eq!(run(&mut p, &mut t, "a=t,t=f,f=32,s=2,v=2,i=4", b"picture.rgba"), answer("i=4;EINVAL:not a whole path"));
        #[cfg(target_os = "linux")]
        for kernel in ["/proc/self/cmdline", "/dev/zero", "/sys/kernel/notes"] {
            assert_eq!(run(&mut p, &mut t, "a=t,t=f,f=32,s=1,v=1,i=4", kernel.as_bytes()), answer("i=4;EPERM:not a file pictures are read from"), "{kernel}");
        }
        // A link is followed before it is looked at.
        #[cfg(target_os = "linux")]
        {
            std::os::unix::fs::symlink("/dev/zero", dir.join("zero")).unwrap();
            assert_eq!(run(&mut p, &mut t, "a=t,t=f,f=32,s=1,v=1,i=4", &name(&dir.join("zero"))), answer("i=4;EPERM:not a file pictures are read from"));
        }
        assert!(p.get(4).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn pictures_no_cell_shows_go_first_and_then_the_oldest() {
        let (mut p, mut t) = (pictures(), term(10, 5));
        p.cap = 4000;
        // 25 by 10 pixels: 1000 bytes, 3 cells.
        let send = |p: &mut Pictures, t: &mut Term<VoidListener>, action: char, id: u32| {
            run(p, t, &format!("a={action},f=32,s=25,v=10,i={id},q=2"), &pixels(25, 10));
            let mut ids: Vec<u32> = p.map.keys().copied().collect();
            ids.sort_unstable();
            ids
        };
        assert_eq!(send(&mut p, &mut t, 'T', 1), [1]);
        assert_eq!(send(&mut p, &mut t, 't', 2), [1, 2], "the one just sent stays: its cells may come yet");
        assert_eq!(send(&mut p, &mut t, 't', 3), [1, 3], "over a quarter the one no cell shows goes");
        assert_eq!(send(&mut p, &mut t, 'T', 4), [1, 4]);
        assert_eq!(send(&mut p, &mut t, 'T', 5), [1, 4, 5]);
        assert_eq!(send(&mut p, &mut t, 'T', 6), [1, 4, 5, 6]);
        assert_eq!(send(&mut p, &mut t, 'T', 7), [4, 5, 6, 7], "over the cap the oldest goes though cells show it");
        assert_eq!(cells(&t).iter().filter(|c| c.2 == 1).count(), 3);

        // Under a full-screen program the screen it covers is not seen: nothing goes for having no cell.
        write(&mut t, "\x1b[?1049h");
        assert_eq!(send(&mut p, &mut t, 't', 8), [5, 6, 7, 8]);
    }

    #[test]
    fn a_picture_too_large_to_keep_is_kept_smaller() {
        let (w, h) = (4096, 2048);
        let rgba: Vec<u8> = (0..w * h).flat_map(|i| if (i % w) < w / 2 { [0, 0, 0, 255] } else { [200, 100, 50, 255] }).collect();
        let (sw, sh, small) = smaller(w as u32, h as u32, rgba);
        assert_eq!((sw, sh, small.len()), (2048, 1024, 2048 * 1024 * 4));
        assert_eq!((&small[..4], &small[small.len() - 4..]), (&[0, 0, 0, 255][..], &[200, 100, 50, 255][..]));
        assert_eq!(smaller(3, 1, vec![1; 12]), (3, 1, vec![1; 12]));

        let (mut p, mut t) = (pictures(), term(10, 5));
        let big = png_of(4096, 2048, png::ColorType::Grayscale, &vec![80; 4096 * 2048]);
        assert_eq!(run(&mut p, &mut t, "a=T,f=100,i=1,U=1", &big), answer("i=1;OK"));
        let kept = p.get(1).unwrap();
        assert_eq!((kept.width, kept.height, kept.natural), (2048, 1024, (4096, 2048)));
        assert_eq!(kept.grid, (297, 103), "the cells count the pixels sent, as far as the marks go");
    }
}
