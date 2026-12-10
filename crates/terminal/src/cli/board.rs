//! `board FILE`: a file's text drawn from the top of the terminal, drawn again when the file or
//! the terminal's size changes. An orchestrator writes its progress to the file and shows the
//! board in a pane beside it.

use std::io::Write;
use std::path::Path;
use std::time::{Duration, SystemTime};

use unicode_width::UnicodeWidthChar;

/// How often the file and the terminal's size are looked at.
const EVERY: Duration = Duration::from_millis(250);

/// What the board was last drawn from: it is drawn again only when this changes.
#[derive(PartialEq)]
struct Seen {
    file: Option<(u64, Option<SystemTime>)>,
    size: (u16, u16),
}

pub fn run(file: &str) -> Result<(), Box<dyn std::error::Error>> {
    let path = Path::new(file);
    let mut last: Option<Seen> = None;
    loop {
        let seen = Seen { file: std::fs::metadata(path).ok().map(|m| (m.len(), m.modified().ok())), size: size() };
        if last.as_ref() != Some(&seen) {
            let text = match std::fs::read(path) {
                Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => format!("(not written yet: {file})"),
                Err(e) => format!("({e}: {file})"),
            };
            let (cols, rows) = seen.size;
            let mut out = std::io::stdout().lock();
            out.write_all(frame(&text, cols, rows).as_bytes())?;
            out.flush()?;
            last = Some(seen);
        }
        std::thread::sleep(EVERY);
    }
}

/// The bytes that draw `text` on a terminal of `cols` × `rows`, in one synchronized update:
/// from the top left, each line cut at the width, the rest of each row and the rows under it
/// cleared. When the text has more lines than the rows, the last row says how many are left out.
/// Control characters are dropped, and a tab is spaces to the next multiple of 4.
fn frame(text: &str, cols: u16, rows: u16) -> String {
    let (cols, rows) = (usize::from(cols.max(1)), usize::from(rows.max(1)));
    let lines: Vec<&str> = text.lines().collect();
    let shown = if lines.len() > rows { rows - 1 } else { lines.len() };
    let mut out = String::from("\x1b[?2026h\x1b[H");
    for line in &lines[..shown] {
        out += &cut(line, cols);
        out += "\x1b[K\r\n";
    }
    if shown < lines.len() {
        out += &cut(&format!("… {} more lines", lines.len() - shown), cols);
        out += "\x1b[K";
    }
    out += "\x1b[J\x1b[?2026l";
    out
}

/// `line` as at most `cols` cells.
fn cut(line: &str, cols: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    for c in line.chars() {
        if c == '\t' {
            let to = (used / 4 + 1) * 4;
            if to > cols {
                break;
            }
            out.extend(std::iter::repeat_n(' ', to - used));
            used = to;
            continue;
        }
        if c.is_control() {
            continue;
        }
        let w = c.width().unwrap_or(0);
        if used + w > cols {
            break;
        }
        out.push(c);
        used += w;
    }
    out
}

/// The terminal's columns and rows; 80 × 24 when it cannot be told.
#[cfg(unix)]
fn size() -> (u16, u16) {
    // Safety: a zeroed winsize is valid, and TIOCGWINSZ writes the struct given.
    let (ok, ws) = unsafe {
        let mut ws: libc::winsize = std::mem::zeroed();
        (libc::ioctl(1, libc::TIOCGWINSZ, &mut ws) == 0, ws)
    };
    if ok && ws.ws_col > 0 && ws.ws_row > 0 { (ws.ws_col, ws.ws_row) } else { (80, 24) }
}

/// The terminal's columns and rows; 80 × 24 when it cannot be told.
#[cfg(windows)]
fn size() -> (u16, u16) {
    use windows_sys::Win32::System::Console::{CONSOLE_SCREEN_BUFFER_INFO, GetConsoleScreenBufferInfo, GetStdHandle, STD_OUTPUT_HANDLE};
    // Safety: a zeroed struct is valid, and GetConsoleScreenBufferInfo writes it for the process's own handle.
    let (ok, info) = unsafe {
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();
        (GetConsoleScreenBufferInfo(GetStdHandle(STD_OUTPUT_HANDLE), &mut info) != 0, info)
    };
    let (cols, rows) = (info.srWindow.Right - info.srWindow.Left + 1, info.srWindow.Bottom - info.srWindow.Top + 1);
    if ok && cols > 0 && rows > 0 { (cols as u16, rows as u16) } else { (80, 24) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_draws_from_the_top_and_clears_what_was_there() {
        assert_eq!(frame("a\nb", 10, 5), "\x1b[?2026h\x1b[Ha\x1b[K\r\nb\x1b[K\r\n\x1b[J\x1b[?2026l");
    }

    #[test]
    fn lines_past_the_rows_are_counted_on_the_last_row() {
        let f = frame("1\n2\n3\n4\n5", 20, 3);
        assert_eq!(f, "\x1b[?2026h\x1b[H1\x1b[K\r\n2\x1b[K\r\n… 3 more lines\x1b[K\x1b[J\x1b[?2026l");
    }

    #[test]
    fn lines_are_cut_at_the_width_by_cells() {
        assert_eq!(cut("abcdef", 4), "abcd");
        assert_eq!(cut("한글자", 5), "한글", "a wide character that does not fit is left out");
        assert_eq!(cut("a\tb", 10), "a   b");
        assert_eq!(cut("a\x1b[31mb", 10), "a[31mb", "an escape is not passed to the terminal");
    }
}
