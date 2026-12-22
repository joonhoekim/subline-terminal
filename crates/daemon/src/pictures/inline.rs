//! iTerm2's single inline file. A file transfer without inline=1 is ignored.
//! The name is metadata and never looked up on the host.

use std::io::Cursor;

use base64::Engine;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};

use super::{Keys, MOST, Pixels};

fn dimension(value: &str, cell: u64, span: usize) -> Option<u64> {
    match value {
        "auto" => Some(0),
        _ if let Some(px) = value.strip_suffix("px") => Some(px.parse::<u32>().ok()? as u64),
        _ if let Some(percent) = value.strip_suffix('%') => Some((percent.parse::<u32>().ok()? as u64).min(100) * span as u64 * cell / 100),
        _ => Some(value.parse::<u16>().ok()? as u64 * cell),
    }
}

pub(super) fn file(body: &[u8], cell: (u16, u16), screen: (usize, usize)) -> Option<(Keys, Pixels)> {
    let colon = body.iter().position(|&b| b == b':')?;
    if colon > 8192 {
        return None;
    }
    let header = std::str::from_utf8(&body[..colon]).ok()?;
    let (cw, ch) = match cell {
        (0, _) | (_, 0) => (8, 16),
        (w, h) => (w as u64, h as u64),
    };
    let (mut inline, mut aspect, mut width, mut height) = (false, true, 0, 0);
    for field in header.split(';') {
        let Some((name, value)) = field.split_once('=') else { continue };
        match name {
            "inline" => inline = value == "1",
            "preserveAspectRatio" => aspect = value != "0",
            "width" => width = dimension(value, cw, screen.0)?,
            "height" => height = dimension(value, ch, screen.1)?,
            _ => {}
        }
    }
    if !inline {
        return None;
    }
    let data = base64::engine::general_purpose::STANDARD.decode(&body[colon + 1..]).ok()?;
    let mut reader = ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_alloc = Some((MOST * 8) as u64);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    let pixels = (w as usize).checked_mul(h as usize)?;
    if pixels == 0 || pixels > MOST || decoder.total_bytes() > (MOST * 8) as u64 {
        return None;
    }
    let orientation = decoder.orientation().ok()?;
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    let (w, h) = (image.width(), image.height());
    let rgba = image.into_rgba8().into_raw();
    let (x, y) = (w as u64, h as u64);
    if width == 0 && height == 0 {
        width = x.min(screen.0 as u64 * cw);
    }
    if width == 0 || (aspect && height > 0 && width * y > height * x) {
        width = (height * x).div_ceil(y);
    } else if height == 0 || aspect {
        height = (width * y).div_ceil(x);
    }
    let cells = |n: u64, unit: u64| n.div_ceil(unit).clamp(1, u16::MAX as u64) as u32;
    let keys = Keys { action: b'T', cols: cells(width, cw), rows: cells(height, ch), ..Keys::default() };
    Some((keys, (w, h, rgba)))
}
