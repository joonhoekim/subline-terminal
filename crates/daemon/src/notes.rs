//! Desktop notifications programs ask for, which the terminal's parser leaves alone: OSC 9
//! (iTerm2), 777 (urxvt's `notify`) and 99 (kitty), picked out of the output as it is read.

/// An OSC longer than this is not a notification and is let go.
const LONGEST: usize = 4096;

#[derive(Default)]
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
    osc: Vec<u8>,
    /// kitty's title waiting for its body.
    title: Option<String>,
}

impl Scan {
    /// Reads output on, telling each notification found as (title, body).
    pub fn feed(&mut self, bytes: &[u8], found: &mut impl FnMut(String, String)) {
        for &b in bytes {
            self.state = match (std::mem::take(&mut self.state), b) {
                (State::Ground, 0x1b) => State::Esc,
                (State::Ground, _) => State::Ground,
                (State::Esc, b']') => {
                    self.osc.clear();
                    State::Osc
                }
                (State::Esc, 0x1b) => State::Esc,
                (State::Esc, _) => State::Ground,
                (State::Osc, 0x07) => {
                    self.end(found);
                    State::Ground
                }
                (State::Osc, 0x1b) => State::OscEsc,
                (State::Osc, 0x18 | 0x1a) => State::Ground,
                (State::Osc, b) => {
                    if self.osc.len() < LONGEST {
                        self.osc.push(b);
                        State::Osc
                    } else {
                        State::Ground
                    }
                }
                (State::OscEsc, b'\\') => {
                    self.end(found);
                    State::Ground
                }
                (State::OscEsc, b']') => {
                    self.osc.clear();
                    State::Osc
                }
                (State::OscEsc, _) => State::Ground,
            };
        }
    }

    fn end(&mut self, found: &mut impl FnMut(String, String)) {
        let text = String::from_utf8_lossy(&self.osc).into_owned();
        if let Some(note) = self.parse(&text) {
            found(note.0, note.1);
        }
    }

    fn parse(&mut self, osc: &str) -> Option<(String, String)> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn notes(chunks: &[&[u8]]) -> Vec<(String, String)> {
        let mut scan = Scan::default();
        let mut out = Vec::new();
        for c in chunks {
            scan.feed(c, &mut |t, b| out.push((t, b)));
        }
        out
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
}
