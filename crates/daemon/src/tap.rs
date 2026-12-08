//! A session's output as bytes, for the clients that draw it in a terminal of their own
//! (`attach --here`): what its terminal parsed, handed on while it is locked, without the
//! prompts' marks of our own.

use std::sync::mpsc;

use subline_terminal_proto::Notice;

use crate::ids::ClientId;

/// The start of the hyperlink [`crate::scan`] puts on a prompt.
const MARK: &[u8] = b"\x1b]8;id=prompt;subline-terminal:prompt";

/// Takes the prompts' marks out of a stream, bytes cut anywhere.
#[derive(Default)]
pub struct Strip {
    /// What may be the start of a mark, held until it is known.
    held: Vec<u8>,
}

impl Strip {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut text = std::mem::take(&mut self.held);
        text.extend_from_slice(bytes);
        let mut out = Vec::with_capacity(text.len());
        let mut i = 0;
        while i < text.len() {
            let rest = &text[i..];
            if rest.starts_with(MARK) {
                match rest.windows(2).position(|w| w == b"\x1b\\") {
                    Some(end) => {
                        i += end + 2;
                        continue;
                    }
                    // A mark longer than this is not ours: it goes as it is.
                    None if rest.len() < 4096 => {
                        self.held = rest.to_vec();
                        return out;
                    }
                    None => {}
                }
            } else if rest[0] == 0x1b && MARK.starts_with(rest) {
                self.held = rest.to_vec();
                return out;
            }
            out.push(text[i]);
            i += 1;
        }
        out
    }
}

/// The clients of a tap, on their way to another.
pub struct Clients(Vec<(ClientId, mpsc::Sender<Notice>)>);

#[derive(Default)]
pub struct Tap {
    clients: Vec<(ClientId, mpsc::Sender<Notice>)>,
    strip: Strip,
    /// The bytes the parser holds back in a synchronized update, which a dump does not have.
    unapplied: Vec<u8>,
}

impl Tap {
    pub fn parsed(&mut self, bytes: &[u8], unapplied: usize) {
        if unapplied == 0 {
            self.unapplied.clear();
        } else {
            self.unapplied.extend_from_slice(bytes);
            let over = self.unapplied.len().saturating_sub(unapplied);
            self.unapplied.drain(..over);
        }
        if self.clients.is_empty() {
            return;
        }
        let out = self.strip.feed(bytes);
        if !out.is_empty() {
            self.clients.retain(|(_, c)| c.send(Notice::Bytes(out.clone())).is_ok());
        }
    }

    /// `client` takes the stream on from `dump` (made with the terminal locked since the last
    /// bytes parsed).
    pub fn join(&mut self, client: ClientId, out: mpsc::Sender<Notice>, dump: &[u8]) {
        self.leave(client);
        let _ = out.send(Notice::Bytes(Self::start(dump, &self.unapplied)));
        self.clients.push((client, out));
    }

    /// Every client starts again from `dump` (the terminal changed size).
    pub fn again(&mut self, dump: &[u8]) {
        let bytes = Self::start(dump, &self.unapplied);
        self.clients.retain(|(_, c)| c.send(Notice::Bytes(bytes.clone())).is_ok());
    }

    /// Its clients, for another program's tap: what this one's program still writes goes to
    /// none of them.
    pub fn give_up(&mut self) -> Clients {
        Clients(std::mem::take(&mut self.clients))
    }

    /// The clients another program's tap gave up take this stream from `dump` on (made with the
    /// terminal locked since the last bytes parsed).
    pub fn take_over(&mut self, clients: Clients, dump: &[u8]) {
        self.clients.extend(clients.0);
        self.again(dump);
    }

    fn start(dump: &[u8], unapplied: &[u8]) -> Vec<u8> {
        let mut bytes = subline_terminal_proto::RESET.as_bytes().to_vec();
        bytes.extend_from_slice(b"\x1b[H\x1b[2J\x1b[3J");
        let mut strip = Strip::default();
        bytes.extend(strip.feed(dump));
        bytes.extend(strip.feed(unapplied));
        bytes
    }

    pub fn leave(&mut self, client: ClientId) {
        self.clients.retain(|(k, _)| *k != client);
    }

    pub fn any(&self) -> bool {
        !self.clients.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip(chunks: &[&[u8]]) -> String {
        let mut s = Strip::default();
        let out: Vec<u8> = chunks.iter().flat_map(|c| s.feed(c)).collect();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn the_prompts_marks_go_and_other_links_stay_wherever_the_bytes_are_cut() {
        let text =
            "\x1b]133;A\x07\x1b]8;id=prompt;subline-terminal:prompt?status=1&ms=5\x1b\\$ \x1b]8;;\x1b\\ls \x1b]8;id=x;https://x.org/\x1b\\x\x1b]8;;\x1b\\";
        let want = "\x1b]133;A\x07$ \x1b]8;;\x1b\\ls \x1b]8;id=x;https://x.org/\x1b\\x\x1b]8;;\x1b\\";
        assert_eq!(strip(&[text.as_bytes()]), want);
        for at in 0..text.len() {
            assert_eq!(strip(&[&text.as_bytes()[..at], &text.as_bytes()[at..]]), want, "cut at {at}");
        }
        assert_eq!(strip(&[b"a\x1b", b"[1mb"]), "a\x1b[1mb");
    }

    #[test]
    fn a_client_joining_gets_what_a_synchronized_update_holds_back() {
        let mut tap = Tap::default();
        tap.parsed(b"\x1b[?2026hab", 2);
        tap.parsed(b"c", 3);
        let (tx, rx) = mpsc::channel();
        tap.join(ClientId(1), tx, b"dump");
        tap.parsed(b"\x1b[?2026l", 0);
        let got: Vec<Vec<u8>> = rx.try_iter().map(|n| if let Notice::Bytes(b) = n { b } else { panic!() }).collect();
        assert!(got[0].ends_with(b"\x1b[3Jdumpabc"));
        assert_eq!(got[1], b"\x1b[?2026l");
    }
}
