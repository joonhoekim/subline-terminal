//! The pixels a graphics command sends: read from where it says they are, unpacked, and decoded
//! to RGBA.

use std::io::Read;

use base64::Engine;

use super::{Error, KEPT, LONGEST, MOST, file::file, keys::Keys};

/// The picture a command sends: its width, height and RGBA.
pub(super) fn load(keys: &Keys, payload: &[u8]) -> Result<(u32, u32, Vec<u8>), Error> {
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
pub(super) fn smaller(width: u32, height: u32, rgba: Vec<u8>) -> (u32, u32, Vec<u8>) {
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
