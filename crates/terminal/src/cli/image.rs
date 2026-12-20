//! Print one PNG to the caller's terminal. Send bytes, not a path: the daemon
//! may be on a different machine. Never write graphics to a captured tool log.

use std::io::{self, IsTerminal, Read, Write};

use base64::{Engine, engine::general_purpose::STANDARD};
use subline_terminal_proto::Size;

use super::Result;

const MAX_BYTES: u64 = 32 * 1024 * 1024;

pub fn run(path: &str) -> Result<()> {
    let stdout = io::stdout();
    if !stdout.is_terminal() {
        return Err("image needs terminal output".into());
    }
    let mut bytes = Vec::new();
    if path == "-" {
        io::stdin().lock().take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    } else {
        std::fs::File::open(path)?.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    }
    draw(&bytes, size(), &mut stdout.lock())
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
    if bytes.len() as u64 > MAX_BYTES {
        return Err("PNG exceeds 32 MiB".into());
    }
    let mut decoder = png::Decoder::new(io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let (w, h) = reader.info().size();
    if u64::from(w) * u64::from(h) > 16 * 1024 * 1024 || reader.info().animation_control.is_some() {
        return Err("expected a static PNG of at most 16 Mi pixels".into());
    }
    reader.next_frame(&mut vec![0; reader.output_buffer_size().ok_or("image too large")?])?;
    reader.finish()?;
    write!(out, "\r\x1b_Ga=T,f=100,t=d,q=2{}", fit(w, h, size))?;
    let mut chunks = bytes.chunks(3072).peekable();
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
