//! The output cut into text and graphics commands (`ESC _ G … ESC \`).

use super::LONGEST;

const START: &[u8] = b"\x1b_G";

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
