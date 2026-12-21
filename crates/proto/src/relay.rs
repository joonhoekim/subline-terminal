//! A client that draws a session in another terminal can draw its pictures too.
//! Only the daemon's decoded pixels and grid coordinates cross this boundary.

use crate::{Color, IMAGE_CELL, ImageRef, Notice, Request, Screen, image};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    collections::HashMap,
    io::{self, Write},
    sync::atomic::{AtomicU32, Ordering},
};

/// One per attached session. Only one pixel buffer is requested at a time.
#[derive(Default)]
pub struct Relay {
    pending: Option<ImageRef>,
    sent: HashMap<u32, (ImageRef, Option<u32>)>,
}

/// A fresh colour per placement keeps two sessions with the same picture id apart.
fn fresh() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    0x800000 | (NEXT.fetch_add(1, Ordering::Relaxed) & 0x3fffff)
}

impl Relay {
    /// Ask for a picture when its cells appear or its version or grid changes.
    /// A full request queue can decline the request and try on the next pass.
    pub fn request(&mut self, screen: &Screen, send: impl FnOnce(Request) -> bool) {
        self.sent.retain(|_, (pic, _)| screen.images.contains(pic));
        if self.pending.is_none()
            && let Some(pic) = screen.images.iter().find(|p| !self.sent.contains_key(&p.id))
            && send(Request::Image { id: pic.id })
        {
            self.pending = Some(*pic);
        }
    }

    /// Transfer a virtual placement without moving the cursor. Ignore a late reply
    /// for an image that has scrolled away or been replaced.
    pub fn receive(&mut self, screen: &Screen, notice: &Notice, mut out: impl Write) -> io::Result<bool> {
        let Notice::Image { id, version, width, height, rgba } = notice else { return Ok(false) };
        let Some(pic) = self.pending.filter(|p| p.id == *id) else { return Ok(false) };
        self.pending = None;
        if !screen.images.contains(&pic) {
            return Ok(false);
        }
        if (*version, *width, *height) != (pic.version, pic.width, pic.height)
            || rgba.is_empty()
            || (u64::from(*width) * u64::from(*height)).checked_mul(4) != Some(rgba.len() as u64)
        {
            self.sent.insert(*id, (pic, None));
            return Ok(false);
        }
        let host = fresh();
        let (mut cols, mut rows) = (pic.cols as usize, pic.rows as usize);
        if cols == 0 || rows == 0 {
            for (_, place) in image::places(screen).into_iter().filter(|(_, p)| p.id == *id) {
                cols = cols.max(place.col + 1);
                rows = rows.max(place.row + 1);
            }
        }
        write!(out, "\x1b_Ga=T,U=1,i={host},f=32,s={width},v={height},c={cols},r={rows},")?;
        let mut chunks = rgba.chunks(3072).peekable();
        let mut encoded = [0; 4096];
        while let Some(bytes) = chunks.next() {
            let len = STANDARD.encode_slice(bytes, &mut encoded).expect("4096 bytes hold a chunk");
            let more = chunks.peek().is_some();
            write!(out, "q=2,m={};", u8::from(more))?;
            out.write_all(&encoded[..len])?;
            out.write_all(b"\x1b\\")?;
            if more {
                out.write_all(b"\x1b_G")?;
            }
        }
        out.flush()?;
        self.sent.insert(*id, (pic, Some(host)));
        Ok(true)
    }

    /// The symbol and foreground for a cell of a transferred placement.
    pub fn cell(&self, place: image::Place) -> Option<(String, Color)> {
        let host = self.sent.get(&place.id)?.1?;
        let [_, r, g, b] = host.to_be_bytes();
        Some((format!("{IMAGE_CELL}{}{}", image::mark(place.row)?, image::mark(place.col)?), Color::Rgb(r, g, b)))
    }
}
