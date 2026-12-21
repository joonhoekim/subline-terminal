//! Recognise only the graphics strings in a PTY stream. A read can end inside
//! the introducer, the payload or the two bytes of ST.

use super::LONGEST;

const KITTY: &[u8] = b"\x1b_G";
const ITERM: &[u8] = b"\x1b]1337;File=";
const DCS: &[u8] = b"\x1bP";
const INLINE_LIMIT: usize = 8 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Kitty,
    Iterm,
    Sixel,
}

pub enum Piece<'a> {
    Text(&'a [u8]),
    Command(Format, Vec<u8>),
}

#[derive(Default, Clone, Copy)]
enum At {
    #[default]
    Text,
    Start,
    Body(Format),
    BodyEsc(Format),
}

#[derive(Default)]
pub struct Split {
    at: At,
    prefix: Vec<u8>,
    body: Vec<u8>,
    over: bool,
}

impl Split {
    pub fn quiet(&self) -> bool {
        matches!(self.at, At::Text)
    }

    fn start(&mut self) {
        self.prefix.clear();
        self.prefix.push(0x1b);
        self.at = At::Start;
    }

    fn finish(&mut self, format: Format) -> Option<Piece<'static>> {
        self.at = At::Text;
        let body = std::mem::take(&mut self.body);
        (!std::mem::take(&mut self.over)).then_some(Piece::Command(format, body))
    }

    /// Unrelated escape sequences go unchanged to the terminal parser.
    pub fn next<'a, 'b: 'a>(&'a mut self, bytes: &mut &'b [u8]) -> Option<Piece<'a>> {
        loop {
            match self.at {
                At::Text => {
                    if bytes.is_empty() {
                        return None;
                    }
                    let n = bytes.iter().position(|&b| b == 0x1b).unwrap_or(bytes.len());
                    let text = &bytes[..n];
                    *bytes = &bytes[n..];
                    if !bytes.is_empty() {
                        *bytes = &bytes[1..];
                        self.start();
                    }
                    if !text.is_empty() {
                        return Some(Piece::Text(text));
                    }
                }
                At::Start => {
                    let &b = bytes.first()?;
                    let dcs = self.prefix.starts_with(DCS);
                    if dcs && b == b'q' {
                        self.body.extend_from_slice(&self.prefix[DCS.len()..]);
                        self.body.push(b);
                        self.at = At::Body(Format::Sixel);
                    } else if (dcs && self.prefix.len() < 48 && (b.is_ascii_digit() || b == b';'))
                        || [KITTY, ITERM, DCS].iter().any(|s| s.starts_with(&self.prefix) && s.get(self.prefix.len()) == Some(&b))
                    {
                        self.prefix.push(b);
                        if self.prefix == KITTY {
                            self.at = At::Body(Format::Kitty);
                        }
                        if self.prefix == ITERM {
                            self.at = At::Body(Format::Iterm);
                        }
                    } else {
                        self.at = At::Text;
                        return Some(Piece::Text(&self.prefix));
                    }
                    *bytes = &bytes[1..];
                }
                At::Body(format) => {
                    if bytes.is_empty() {
                        return None;
                    }
                    let n = bytes.iter().position(|&b| matches!(b, 0x1b | 0x18 | 0x1a) || (b == 7 && format == Format::Iterm)).unwrap_or(bytes.len());
                    let limit = if format == Format::Kitty { LONGEST } else { INLINE_LIMIT };
                    if self.body.len() + n > limit {
                        self.over = true;
                    }
                    if !self.over {
                        self.body.extend_from_slice(&bytes[..n]);
                    }
                    *bytes = &bytes[n..];
                    let (&end, rest) = bytes.split_first()?;
                    *bytes = rest;
                    if end == 0x1b {
                        self.at = At::BodyEsc(format);
                    } else {
                        if end != 7 {
                            self.over = true;
                        }
                        if let Some(piece) = self.finish(format) {
                            return Some(piece);
                        }
                    }
                }
                At::BodyEsc(format) => {
                    let &b = bytes.first()?;
                    if b == b'\\' {
                        *bytes = &bytes[1..];
                        if let Some(piece) = self.finish(format) {
                            return Some(piece);
                        }
                    } else {
                        self.over = true;
                        self.finish(format);
                        self.start();
                    }
                }
            }
        }
    }
}
