//! Pictures sent with kitty graphics, iTerm2 or Sixel. Commands are picked out of the
//! output where the terminal stands just before them, the pixels they send kept by the session
//! as RGBA, and a picture put on the screen as cells ([`IMAGE_CELL`]) that say which picture and
//! which part of it they show, so it scrolls, is dumped and is cut like text.

mod cells;
mod file;
mod inline;
mod keys;
mod load;
mod sixel;
mod split;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use alacritty_terminal::{
    Term,
    event::EventListener,
    grid::Dimensions,
    index::{Column, Line},
    term::{
        TermMode,
        cell::{Cell, Flags},
    },
};
use subline_terminal_proto::{self as proto, IMAGE_CELL, ImageRef, image};

pub use self::split::{Format, Piece, Split};
use self::{
    cells::{id_of, place, referenced},
    keys::Keys,
    load::{load, smaller},
};

/// A command, and a picture sent in pieces, is read this far.
const LONGEST: usize = 90 << 20;
/// A picture of more pixels is refused; one of more than `KEPT` is kept smaller.
const MOST: usize = 16 << 20;
/// Leave room for the notice fields in a 64 MiB protocol frame.
const KEPT: usize = ((64 << 20) - 64) / 4;
/// The pixels a session keeps, in bytes.
const CAP: usize = 64 << 20;

/// kitty's error code and what went wrong.
type Error = (&'static str, &'static str);

type Pixels = (u32, u32, Vec<u8>);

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

    pub fn receive<T: EventListener>(&mut self, term: &mut Term<T>, format: Format, body: &[u8]) -> Option<String> {
        let (keys, pixels) = match format {
            Format::Kitty => return self.command(term, body),
            Format::Iterm => inline::file(body, self.cell, (term.columns(), term.screen_lines()))?,
            Format::Sixel => (Keys { action: b'T', ..Keys::default() }, sixel::decode(body)?),
        };
        let mut id = 0;
        let _ = self.store(term, &keys, &mut id, pixels);
        None
    }

    fn store<T: EventListener>(&mut self, term: &mut Term<T>, keys: &Keys, id: &mut u32, (width, height, rgba): Pixels) -> Result<(), Error> {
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
                self.store(term, keys, id, (width, height, rgba))?;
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
