//! Print one image to the terminal or offer a local thumbnail when stdout is
//! captured. Neither a path nor an escape sequence goes into a captured log.

use std::{
    io::{self, IsTerminal, Read, Write},
    time::{Duration, Instant},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use subline_terminal_core::{DecodedImage, MAX_IMAGE_BYTES, decode_image};
use subline_terminal_proto::{self as proto, Size};

use super::Result;

pub fn run(path: &str) -> Result<()> {
    let stdout = io::stdout();
    let local = if stdout.is_terminal() {
        None
    } else {
        Some(proto::env::own_session().filter(|_| proto::remote::host().is_none()).ok_or("image needs terminal output or a local session")?)
    };
    let mut bytes = Vec::new();
    if path == "-" {
        io::stdin().lock().take(MAX_IMAGE_BYTES + 1).read_to_end(&mut bytes)?;
    } else {
        std::fs::File::open(path)?.take(MAX_IMAGE_BYTES + 1).read_to_end(&mut bytes)?;
    }
    if let Some(id) = local { offer(id, &bytes) } else { draw(&bytes, size(), &mut stdout.lock()) }
}

/// The file is readable as an offer only while the sender holds a shared
/// lock. The window removes it to acknowledge delivery. Each invocation has
/// its own name so simultaneous offers cannot claim one another's receipt.
fn offer(id: proto::SessionId, bytes: &[u8]) -> Result<()> {
    let pixels = decode_image(bytes)?.pixels;
    let (w, h) = pixels.dimensions();
    let dir = proto::paths::picture_dir(id, true)?;
    let mut file = tempfile::Builder::new().prefix("preview-").tempfile_in(dir)?;
    file.write_all(&w.to_le_bytes())?;
    file.write_all(&h.to_le_bytes())?;
    file.write_all(&pixels)?;
    file.as_file().try_lock_shared()?;
    let ready = file.path().with_extension("rgba");
    let _guard = file.persist_noclobber(&ready)?;
    let ready = tempfile::TempPath::try_from_path(ready)?;
    let start = Instant::now();
    while ready.try_exists()? {
        if start.elapsed() >= Duration::from_secs(3) {
            return Err("no local window accepted the picture; focus this session and try again".into());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    println!("Picture preview in subline-terminal ({w} × {h})");
    Ok(())
}

fn size() -> Size {
    #[cfg(unix)]
    {
        // Safety: TIOCGWINSZ writes the supplied winsize on success.
        let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
        // Safety: stdout is a terminal and ws is writable.
        if unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut ws) } == 0 && ws.ws_col > 0 && ws.ws_row > 0 {
            return Size { cols: ws.ws_col, rows: ws.ws_row, cell_width: ws.ws_xpixel / ws.ws_col, cell_height: ws.ws_ypixel / ws.ws_row };
        }
    }
    Size { cols: 80, rows: 24, cell_width: 8, cell_height: 16 }
}

/// Leave the right margin and a line for the next prompt. Give kitty just
/// the limiting dimension so the daemon can use its own cell aspect ratio.
fn fit(w: u32, h: u32, size: Size) -> String {
    let (cw, ch) = match (size.cell_width, size.cell_height) {
        (0, _) | (_, 0) => (8, 16),
        (x, y) => (u64::from(x), u64::from(y)),
    };
    let cols = u64::from(size.cols.saturating_sub(1).clamp(1, 297));
    let rows = u64::from(size.rows.saturating_sub(2).clamp(1, 297));
    let (w, h) = (u64::from(w), u64::from(h));
    if w <= cols * cw && h <= rows * ch {
        String::new()
    } else if w * rows * ch >= h * cols * cw {
        format!(",c={cols}")
    } else {
        format!(",r={rows}")
    }
}

fn draw(bytes: &[u8], size: Size, out: &mut impl Write) -> Result<()> {
    let DecodedImage { pixels, original_png } = decode_image(bytes)?;
    let (w, h) = pixels.dimensions();
    let (format, payload) = if original_png { ("100".to_owned(), bytes) } else { (format!("32,s={w},v={h}"), pixels.as_raw().as_slice()) };
    write!(out, "\r\x1b_Ga=T,f={format},t=d,q=2{}", fit(w, h, size))?;
    let mut chunks = payload.chunks(3072).peekable();
    while let Some(chunk) = chunks.next() {
        let more = chunks.peek().is_some();
        write!(out, ",m={};{}\x1b\\", u8::from(more), STANDARD.encode(chunk))?;
        if more {
            write!(out, "\x1b_Gq=2")?;
        }
    }
    writeln!(out)?;
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captured_previews_keep_the_original_pixels_and_alpha() {
        for (colour, samples, expected) in [
            (png::ColorType::Grayscale, vec![123], [123, 123, 123, 255]),
            (png::ColorType::GrayscaleAlpha, vec![30, 42], [30, 30, 30, 42]),
            (png::ColorType::Rgb, vec![1, 2, 3], [1, 2, 3, 255]),
            (png::ColorType::Rgba, vec![4, 5, 6, 7], [4, 5, 6, 7]),
        ] {
            let mut bytes = vec![];
            let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
            encoder.set_color(colour);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&samples).unwrap();
            writer.finish().unwrap();
            assert_eq!(decode_image(&bytes).unwrap().pixels.into_raw(), expected);
        }
    }

    #[test]
    fn image_formats_use_the_same_rgba_transfer_without_a_filename() {
        use image::{DynamicImage, ImageFormat::*};
        for format in [Jpeg, WebP, Gif, Bmp, Tiff, Ico, Pnm, Qoi, Hdr, Farbfeld] {
            let source = match format {
                Hdr => DynamicImage::new_rgb32f(12, 3),
                Farbfeld => DynamicImage::new_rgba16(12, 3),
                Jpeg | Pnm => DynamicImage::new_rgb8(12, 3),
                _ => DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(12, 3, image::Rgba([9, 60, 200, 127]))),
            };
            let mut encoded = io::Cursor::new(Vec::new());
            source.write_to(&mut encoded, format).unwrap();
            let mut out = vec![];
            draw(encoded.get_ref(), size(), &mut out).unwrap_or_else(|e| panic!("{format:?}: {e}"));
            let text = std::str::from_utf8(&out).unwrap();
            let payload = text.strip_prefix("\r\x1b_Ga=T,f=32,s=12,v=3,t=d,q=2,m=0;").unwrap().strip_suffix("\x1b\\\n").unwrap();
            let pixels = STANDARD.decode(payload).unwrap();
            assert_eq!(pixels.len(), 12 * 3 * 4);
            if matches!(format, WebP | Tiff | Ico | Qoi) {
                assert_eq!(pixels, source.into_rgba8().into_raw(), "{format:?}");
            }
        }
    }

    #[test]
    fn animated_png_and_gif_draw_just_the_first_frame() {
        let mut apng = Vec::new();
        let mut encoder = png::Encoder::new(&mut apng, 1, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_animated(2, 0).unwrap();
        let mut writer = encoder.write_header().unwrap();
        let mut gif = Vec::new();
        let mut animation = image::codecs::gif::GifEncoder::new(&mut gif);
        for pixel in [[255, 0, 0, 255], [0, 255, 0, 255]] {
            writer.write_image_data(&pixel).unwrap();
            animation.encode_frame(image::Frame::new(image::RgbaImage::from_pixel(1, 1, image::Rgba(pixel)))).unwrap();
        }
        writer.finish().unwrap();
        drop(animation);
        for bytes in [gif, apng] {
            let decoded = decode_image(&bytes).unwrap();
            assert_eq!(decoded.pixels.into_raw(), [255, 0, 0, 255]);
            assert!(!decoded.original_png);
        }
    }

    #[test]
    fn invalid_images_do_not_start_a_transfer() {
        for bytes in [b"P6\n5000 5000\n255\n".as_slice(), b"GIF89a", b"not an image"] {
            let mut out = vec![];
            assert!(draw(bytes, size(), &mut out).is_err());
            assert!(out.is_empty());
        }
    }

    #[test]
    fn wide_and_tall_images_fit_without_enlarging_small_ones() {
        let size = Size { cols: 41, rows: 12, cell_width: 10, cell_height: 20 };
        assert_eq!(fit(500, 100, size), ",c=40");
        assert_eq!(fit(320, 400, size), ",r=10");
        assert_eq!(fit(200, 150, size), "");
    }

    #[test]
    fn only_complete_pngs_reach_the_terminal() {
        let mut bytes = vec![];
        let mut encoder = png::Encoder::new(&mut bytes, 128, 128);
        encoder.set_compression(png::Compression::NoCompression);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[0; 128 * 128]).unwrap();
        writer.finish().unwrap();
        let mut out = vec![];
        assert!(draw(&bytes[..bytes.len() / 2], size(), &mut out).is_err());
        assert!(out.is_empty());
        draw(&bytes, size(), &mut out).unwrap();
        let stream = std::str::from_utf8(&out).unwrap();
        assert!(stream.starts_with("\r\x1b_Ga=T,f=100,t=d,q=2"));
        let mut decoded = Vec::new();
        for part in stream.trim().split_terminator("\x1b\\") {
            let (head, payload) = part.split_once(';').unwrap();
            assert!(payload.len() <= 4096);
            decoded.extend(STANDARD.decode(payload).unwrap());
            assert!(head.ends_with(if decoded.len() == bytes.len() { "m=0" } else { "m=1" }));
        }
        assert_eq!(decoded, bytes);
    }
}
