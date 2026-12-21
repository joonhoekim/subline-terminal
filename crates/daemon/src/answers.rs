//! The answers to what programs ask that the terminal's parser does not know, and the modes
//! kept for it ([`crate::scan::MODES`]).

use alacritty_terminal::{Term, vte::ansi::CursorShape};
use subline_terminal_proto::Size;

use crate::dump;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Kept {
    /// The colour scheme's changes are told (2031).
    pub scheme: bool,
    /// The size's changes are told in band (2048).
    pub resize: bool,
    /// The mouse's place is told in pixels (1016).
    pub pixels: bool,
}

impl Kept {
    fn all(&self) -> [(u16, bool); 3] {
        [(2031, self.scheme), (2048, self.resize), (1016, self.pixels)]
    }

    pub fn set(&mut self, mode: u16, on: bool) {
        match mode {
            2031 => self.scheme = on,
            2048 => self.resize = on,
            1016 => self.pixels = on,
            _ => {}
        }
    }

    /// The bytes that set them again, for a dump.
    pub fn sets(&self) -> String {
        self.all().iter().filter(|(_, on)| *on).map(|(mode, _)| format!("\x1b[?{mode}h")).collect()
    }

    /// Those a dump sets (a cell holds no escape, so one found is ours).
    #[cfg(any(unix, test))]
    pub fn in_dump(dump: &[u8]) -> Self {
        let mut kept = Self::default();
        for (mode, _) in kept.all() {
            let set = format!("\x1b[?{mode}h");
            kept.set(mode, dump.windows(set.len()).any(|w| w == set.as_bytes()));
        }
        kept
    }

    /// The parser's report of a mode (DECRQM), which says "not known" of those kept here, with
    /// what they are.
    pub fn report(&self, text: String) -> String {
        if text == "\x1b[?6c" {
            return "\x1b[?6;4c".into();
        }
        for (mode, on) in self.all() {
            if text == format!("\x1b[?{mode};0$y") {
                return format!("\x1b[?{mode};{}$y", if on { 1 } else { 2 });
            }
        }
        text
    }
}

pub fn scheme(dark: bool) -> String {
    format!("\x1b[?997;{}n", if dark { 1 } else { 2 })
}

/// The answer that what programs say they are doing (OSC 7501) is read: the question again.
pub fn status() -> String {
    "\x1b]7501;?\x1b\\".into()
}

pub fn version() -> String {
    format!("\x1bP>|subline-terminal {}\x1b\\", env!("CARGO_PKG_VERSION"))
}

pub fn cell_size(size: Size) -> String {
    format!("\x1b[6;{};{}t", size.cell_height, size.cell_width)
}

/// The size as mode 2048 tells it: rows, columns, then the text area in pixels.
pub fn resized(size: Size) -> String {
    let (h, w) = (size.rows as u32 * size.cell_height as u32, size.cols as u32 * size.cell_width as u32);
    format!("\x1b[48;{};{};{h};{w}t", size.rows, size.cols)
}

/// What terminfo would say of this terminal (`TERM=xterm-256color`) and what it has beyond.
const CAPS: &[(&str, Option<&str>)] = &[
    ("TN", Some("xterm-256color")),
    ("name", Some("xterm-256color")),
    ("Co", Some("256")),
    ("colors", Some("256")),
    ("RGB", None),
    ("Tc", None),
    ("Su", None),
    ("setrgbf", Some("\x1b[38:2:%p1%d:%p2%d:%p3%dm")),
    ("setrgbb", Some("\x1b[48:2:%p1%d:%p2%d:%p3%dm")),
    ("Smulx", Some("\x1b[4:%p1%dm")),
    ("Setulc", Some("\x1b[58:2::%p1%{65536}%/%d:%p1%{256}%/%{255}%&%d:%p1%{255}%&%d%;m")),
    ("Ss", Some("\x1b[%p1%d q")),
    ("Se", Some("\x1b[2 q")),
    ("Ms", Some("\x1b]52;%p1%s;%p2%s\x07")),
    ("Sync", Some("\x1b[?2026%?%p1%{1}%-%tl%eh%;")),
];

fn hex(text: &str) -> String {
    text.bytes().map(|b| format!("{b:02X}")).collect()
}

fn unhex(text: &str) -> Option<String> {
    let bytes = (0..text.len()).step_by(2).map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok()).collect::<Option<Vec<u8>>>()?;
    String::from_utf8(bytes).ok()
}

/// XTGETTCAP: one answer for each name asked, as kitty gives them.
pub fn caps(names: &str) -> String {
    names
        .split(';')
        .map(|name| match unhex(name).and_then(|n| CAPS.iter().find(|(k, _)| *k == n)) {
            Some((_, Some(value))) => format!("\x1bP1+r{name}={}\x1b\\", hex(value)),
            Some((_, None)) => format!("\x1bP1+r{name}\x1b\\"),
            None => format!("\x1bP0+r{name}\x1b\\"),
        })
        .collect()
}

/// DECRQSS: the pen (`m`) and the cursor's shape (` q`); the rest is not told.
pub fn setting<T>(setting: &str, term: &Term<T>) -> String {
    match setting {
        "m" => {
            let pen = dump::sgr(&term.grid().cursor.template);
            format!("\x1bP1$r{}\x1b\\", pen.trim_start_matches("\x1b["))
        }
        " q" => {
            let style = term.cursor_style();
            let shape = match style.shape {
                CursorShape::Underline => 4,
                CursorShape::Beam => 6,
                _ => 2,
            } - style.blinking as i32;
            format!("\x1bP1$r{shape} q\x1b\\")
        }
        _ => "\x1bP0$r\x1b\\".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kept_modes_go_through_a_dump_and_into_the_parsers_report() {
        let mut kept = Kept::default();
        kept.set(2031, true);
        kept.set(1016, true);
        let mut dump = b"text\x1b[0m".to_vec();
        dump.extend(kept.sets().bytes());
        assert_eq!(Kept::in_dump(&dump), kept);
        assert_eq!(Kept::in_dump(b"text"), Kept::default());
        assert_eq!(kept.report("\x1b[?2031;0$y".into()), "\x1b[?2031;1$y");
        assert_eq!(kept.report("\x1b[?2048;0$y".into()), "\x1b[?2048;2$y");
        assert_eq!(kept.report("\x1b[?69;0$y".into()), "\x1b[?69;0$y");
        assert_eq!(kept.report("\x1b[?6c".into()), "\x1b[?6;4c");
    }

    #[test]
    fn capabilities_are_answered_one_by_one() {
        // TN, RGB, and one that is not known.
        assert_eq!(caps("544E;524742;7878"), format!("\x1bP1+r544E={}\x1b\\\x1bP1+r524742\x1b\\\x1bP0+r7878\x1b\\", hex("xterm-256color")));
        assert_eq!(caps("zz"), "\x1bP0+rzz\x1b\\");
    }

    #[test]
    fn the_size_is_told_in_cells_and_pixels() {
        let size = Size { cols: 80, rows: 24, cell_width: 9, cell_height: 18 };
        assert_eq!(resized(size), "\x1b[48;24;80;432;720t");
        assert_eq!(cell_size(size), "\x1b[6;18;9t");
        assert_eq!((scheme(true), scheme(false)), ("\x1b[?997;1n".to_owned(), "\x1b[?997;2n".to_owned()));
    }
}
