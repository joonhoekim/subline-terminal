//! What the terminal's parser leaves alone, picked out of the output as it is read:
//! notifications (OSC 9 of iTerm2, 777 of urxvt's `notify`, 99 of kitty), the shell's folder
//! (OSC 7), and its prompts (OSC 133), which are written on into the stream as a hyperlink of
//! our own so the terminal keeps them on the prompt's cells, through scrolling and reflow.

/// An OSC longer than this is not one of ours and is let through.
const LONGEST: usize = 4096;

/// The hyperlink a prompt's cells carry.
pub const PROMPT: &str = "subline-terminal:prompt";
/// A prompt whose shell draws it again on [`subline_terminal_proto::REDRAW`].
pub const PROMPT_REDO: &str = "subline-terminal:prompt?redo";
const PROMPT_START: &[u8] = b"\x1b]8;id=prompt;subline-terminal:prompt\x1b\\";
const PROMPT_REDO_START: &[u8] = b"\x1b]8;id=prompt;subline-terminal:prompt?redo\x1b\\";
const PROMPT_END: &[u8] = b"\x1b]8;;\x1b\\";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    Notify(String, String),
    Cwd(std::path::PathBuf),
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum State {
    #[default]
    Ground,
    Esc,
    Osc,
    OscEsc,
}

#[derive(Default)]
pub struct Scan {
    state: State,
    /// The escape being read, held back until it is known whether it passes as it is.
    held: Vec<u8>,
    /// kitty's title waiting for its body.
    title: Option<String>,
    /// A prompt's mark is open: the shell's next mark or line ends it.
    prompt: bool,
}

impl Scan {
    /// Reads output on into `out`, the stream the terminal is to see, telling what was found.
    pub fn feed(&mut self, bytes: &[u8], out: &mut Vec<u8>, found: &mut impl FnMut(Found)) {
        for &b in bytes {
            match (self.state, b) {
                (State::Ground, 0x1b) => {
                    self.held.push(b);
                    self.state = State::Esc;
                }
                (State::Ground, b'\r' | b'\n') if self.prompt => {
                    self.prompt = false;
                    out.extend_from_slice(PROMPT_END);
                    out.push(b);
                }
                (State::Ground, _) => out.push(b),
                (State::Esc, b']') => {
                    self.held.push(b);
                    self.state = State::Osc;
                }
                // Another escape begins: the first goes on alone.
                (State::Esc, 0x1b) => out.append(&mut std::mem::replace(&mut self.held, vec![b])),
                (State::Esc, _) => {
                    self.held.push(b);
                    out.append(&mut self.held);
                    self.state = State::Ground;
                }
                (State::Osc, 0x07) => {
                    self.held.push(b);
                    self.end(self.held.len() - 1, out, found);
                }
                (State::Osc, 0x1b) => {
                    self.held.push(b);
                    self.state = State::OscEsc;
                }
                (State::Osc, _) if self.held.len() < LONGEST => self.held.push(b),
                (State::Osc, _) => {
                    self.held.push(b);
                    out.append(&mut self.held);
                    self.state = State::Ground;
                }
                (State::OscEsc, b'\\') => {
                    self.held.push(b);
                    self.end(self.held.len() - 2, out, found);
                }
                (State::OscEsc, _) => {
                    // Not a string terminator: the OSC was cut short by another escape.
                    self.held.push(b);
                    out.append(&mut self.held);
                    self.state = State::Ground;
                }
            }
        }
    }

    /// An OSC ended: the body is `held[2..body_end]`.
    fn end(&mut self, body_end: usize, out: &mut Vec<u8>, found: &mut impl FnMut(Found)) {
        self.state = State::Ground;
        let text = String::from_utf8_lossy(&self.held[2..body_end]).into_owned();
        let mut held = std::mem::take(&mut self.held);
        match text.split_once(';').map_or((text.as_str(), ""), |(c, r)| (c, r)) {
            ("133", rest) => {
                let open = rest.starts_with('A');
                if self.prompt {
                    out.extend_from_slice(PROMPT_END);
                }
                if open {
                    out.extend_from_slice(if rest.split(';').any(|p| p == "redo") { PROMPT_REDO_START } else { PROMPT_START });
                }
                self.prompt = open;
            }
            ("7", rest) => {
                if let Some(path) = cwd(rest) {
                    found(Found::Cwd(path));
                }
                out.append(&mut held);
            }
            _ => {
                if let Some((title, body)) = self.notification(&text) {
                    found(Found::Notify(title, body));
                }
                out.append(&mut held);
            }
        }
    }

    fn notification(&mut self, osc: &str) -> Option<(String, String)> {
        let (code, rest) = osc.split_once(';')?;
        match code {
            // ConEmu's OSC 9 has numbered commands (9;4 is progress); iTerm2's is the text.
            "9" if !rest.split(';').next().is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) => Some((String::new(), rest.to_owned())),
            "777" => {
                let mut parts = rest.splitn(3, ';');
                (parts.next()? == "notify").then(|| (parts.next().unwrap_or("").to_owned(), parts.next().unwrap_or("").to_owned()))
            }
            "99" => {
                let (meta, payload) = rest.split_once(';')?;
                let field = |key: &str| meta.split(':').find_map(|kv| kv.strip_prefix(key)?.strip_prefix('='));
                let more = field("d") == Some("0");
                match field("p").unwrap_or("title") {
                    "title" if more => {
                        self.title = Some(payload.to_owned());
                        None
                    }
                    "title" => Some((payload.to_owned(), String::new())),
                    "body" => Some((self.title.take().unwrap_or_default(), payload.to_owned())),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

/// OSC 7's `file://host/path`, its %-escapes undone.
fn cwd(url: &str) -> Option<std::path::PathBuf> {
    let rest = url.strip_prefix("file://")?;
    let path = &rest[rest.find('/')?..];
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match (bytes[i], bytes.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok())) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    Some(<std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(out).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(chunks: &[&[u8]]) -> (Vec<u8>, Vec<Found>) {
        let mut scan = Scan::default();
        let (mut out, mut found) = (Vec::new(), Vec::new());
        for c in chunks {
            scan.feed(c, &mut out, &mut |f| found.push(f));
        }
        (out, found)
    }

    fn notes(chunks: &[&[u8]]) -> Vec<(String, String)> {
        scan(chunks)
            .1
            .into_iter()
            .filter_map(|f| match f {
                Found::Notify(t, b) => Some((t, b)),
                Found::Cwd(_) => None,
            })
            .collect()
    }

    #[test]
    fn each_kind_of_notification_even_split_across_reads() {
        let n = |t: &str, b: &str| (t.to_owned(), b.to_owned());
        assert_eq!(notes(&[b"x\x1b]9;done\x07y"]), [n("", "done")]);
        assert_eq!(notes(&[b"\x1b]777;notify;Claude;wa", b"iting\x1b\\"]), [n("Claude", "waiting")]);
        assert_eq!(notes(&[b"\x1b]99;i=1:d=0;Title\x1b\\\x1b]99;i=1:p=body;Body\x1b\\"]), [n("Title", "Body")]);
        assert_eq!(notes(&[b"\x1b]99;;Hello\x07"]), [n("Hello", "")]);
    }

    #[test]
    fn other_oscs_and_progress_are_not_notifications() {
        assert!(notes(&[b"\x1b]9;4;1;50\x07\x1b]2;title\x07\x1b]777;other;x\x07\x1b[9;1H"]).is_empty());
    }

    #[test]
    fn everything_else_passes_as_it_was() {
        let input: &[u8] = b"plain \x1b[1mbold\x1b[0m \x1b]2;title\x07 \x1b]8;;http://x\x1b\\x\x1b]8;;\x1b\\ \x1bc\x1b\x1b[A";
        for split in 0..input.len() {
            assert_eq!(scan(&[&input[..split], &input[split..]]).0, input, "split at {split}");
        }
    }

    #[test]
    fn prompts_become_a_mark_of_their_own_and_the_folder_is_told() {
        let (out, found) = scan(&[b"\x1b]7;file://host/home/me/a%20b\x07\x1b]133;A\x07$ \x1b]133;B\x07ls\r\n"]);
        let text = String::from_utf8_lossy(&out);
        assert_eq!(text, "\x1b]7;file://host/home/me/a%20b\x07\x1b]8;id=prompt;subline-terminal:prompt\x1b\\$ \x1b]8;;\x1b\\ls\r\n");
        assert_eq!(found, [Found::Cwd("/home/me/a b".into())]);
        let (out, _) = scan(&[b"\x1b]133;A\x1b\\> \r\nnext"]);
        assert_eq!(String::from_utf8_lossy(&out), "\x1b]8;id=prompt;subline-terminal:prompt\x1b\\> \x1b]8;;\x1b\\\r\nnext", "a line ends the mark");
    }
}
