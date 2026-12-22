//! What the user has typed into a program and not sent, guessed from the keys: the daemon sees
//! what goes in, not what the program made of it.

#[cfg(unix)]
use crate::hot_restart::SavedDraft;

/// How many characters are in the program's input line, as near as the keys tell.
#[derive(Debug, Default)]
pub(crate) struct Draft {
    chars: usize,
    /// Those put aside by Ctrl+S in a program that brings them back after the next Enter.
    aside: usize,
    at: At,
    /// Between the brackets of a paste, where Enter is a newline of the text.
    paste: bool,
    /// The last byte was a backslash, which makes the Enter after it a newline.
    backslash: bool,
}

/// How bytes for a program came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Typed {
    /// The user typed them, or a program put them in the input for the user to send.
    Text,
    /// A program sent them as keys: text it types in pieces is its own to send. What it puts in
    /// the brackets of a paste is text all the same.
    Keys,
    /// Keys that answer a question or drive a full-screen program.
    Answer,
}

/// Where in an escape sequence the bytes are.
#[derive(Debug, Default)]
enum At {
    #[default]
    Text,
    Escape,
    /// `ESC O`: a byte more.
    Single,
    /// `ESC [`, and what came after it.
    Control(Vec<u8>),
    /// The bytes left of a mouse report that has no end of its own.
    Mouse(u8),
    /// A string up to BEL or ST.
    Told,
    StringEscape,
}

/// The longest control sequence kept to be read.
const LONGEST: usize = 64;

impl Draft {
    /// What a new daemon is handed of it, unless there is nothing to know: that of a program
    /// whose process group in front is `group`. A sequence of keys cut in two is not in it.
    #[cfg(unix)]
    pub(crate) fn saved(&self, group: i32) -> Option<SavedDraft> {
        let &Self { chars, aside, paste, backslash, at: _ } = self;
        (chars > 0 || aside > 0 || paste || backslash).then_some(SavedDraft { chars: chars as u64, aside: aside as u64, paste, backslash, group })
    }

    /// The one an older daemon handed over.
    #[cfg(unix)]
    pub(crate) fn taken_over(saved: &SavedDraft) -> Self {
        let &SavedDraft { chars, aside, paste, backslash, group: _ } = saved;
        Self { chars: chars as usize, aside: aside as usize, at: At::Text, paste, backslash }
    }

    /// There is one, as far as is known.
    pub(crate) fn any(&self) -> bool {
        self.chars > 0
    }

    /// `bytes` went to the program. What of them is text [`Typed`] says; keys that send or clear
    /// it count however they came. `parks`: the program puts its text aside at Ctrl+S, and
    /// takes a newline by Ctrl+J or a backslash before Enter.
    pub(crate) fn typed(&mut self, bytes: &[u8], how: Typed, parks: bool) {
        for &b in bytes {
            let counts = how == Typed::Text || (how == Typed::Keys && self.paste);
            let escaped = std::mem::take(&mut self.backslash);
            match &mut self.at {
                At::Text => match b {
                    0x1b => self.at = At::Escape,
                    b'\r' | b'\n' if self.paste => self.chars += counts as usize,
                    b'\r' if parks && escaped => {}
                    b'\n' if parks => {}
                    b'\r' | b'\n' => self.sent(),
                    _ if self.paste => self.text(b, counts),
                    0x7f | 0x08 => self.chars = self.chars.saturating_sub(1),
                    0x03 | 0x15 => self.chars = 0,
                    0x13 if parks => std::mem::swap(&mut self.chars, &mut self.aside),
                    _ => {
                        self.backslash = b == b'\\';
                        self.text(b, counts);
                    }
                },
                At::Escape => {
                    self.at = match b {
                        b'[' => At::Control(Vec::new()),
                        b'O' => At::Single,
                        b']' | b'P' | b'_' | b'^' | b'X' => At::Told,
                        _ => At::Text,
                    }
                }
                At::Single => self.at = At::Text,
                At::Control(read) if (0x40..=0x7e).contains(&b) => {
                    let read = std::mem::take(read);
                    self.at = if b == b'M' && read.is_empty() { At::Mouse(3) } else { At::Text };
                    self.control(&read, b, counts, parks);
                }
                At::Control(read) if read.len() < LONGEST => read.push(b),
                At::Control(_) => self.at = At::Text,
                At::Mouse(left) if *left > 1 => *left -= 1,
                At::Mouse(_) => self.at = At::Text,
                // No string has an Enter: what began it was a key with Alt.
                At::Told if b == b'\r' => {
                    self.at = At::Text;
                    self.sent();
                }
                At::Told => match b {
                    0x07 => self.at = At::Text,
                    0x1b => self.at = At::StringEscape,
                    _ => {}
                },
                At::StringEscape => self.at = At::Text,
            }
        }
        // A key comes whole: an escape with nothing after it is the Esc key, but for a paste's.
        if matches!(self.at, At::Escape) && !self.paste {
            self.at = At::Text;
        }
    }

    /// The Enter that sends it; what was put aside is back after it.
    fn sent(&mut self) {
        self.chars = std::mem::take(&mut self.aside);
    }

    /// A byte of text; of a character's several the first counts.
    fn text(&mut self, b: u8, counts: bool) {
        if counts && b >= 0x20 && b & 0xc0 != 0x80 {
            self.chars += 1;
        }
    }

    /// A control sequence: a paste's brackets, or a key as the kitty protocol writes it.
    fn control(&mut self, read: &[u8], last: u8, counts: bool, parks: bool) {
        match (read, last) {
            (b"200", b'~') => self.paste = true,
            (b"201", b'~') => self.paste = false,
            (_, b'u') => self.key(read, counts, parks),
            _ => {}
        }
    }

    /// `CODE;MODIFIERS:EVENT u`: the key let go of is nothing, and the locks are no modifiers.
    fn key(&mut self, read: &[u8], counts: bool, parks: bool) {
        let mut fields = read.split(|&b| b == b';').map(|f| {
            let mut parts = f.split(|&b| b == b':').map(|p| std::str::from_utf8(p).ok().and_then(|p| p.parse::<u32>().ok()));
            (parts.next().flatten(), parts.next().flatten())
        });
        let Some((Some(code), _)) = fields.next() else { return };
        let (mods, event) = fields.next().unwrap_or_default();
        if event == Some(3) {
            return;
        }
        const SHIFT: u32 = 1;
        const CTRL: u32 = 4;
        match (code, mods.unwrap_or(1).saturating_sub(1) & !(64 | 128)) {
            (13, 0) => self.sent(),
            (127, 0 | SHIFT) => self.chars = self.chars.saturating_sub(1),
            (99 | 117, CTRL) => self.chars = 0,
            (115, CTRL) if parks => std::mem::swap(&mut self.chars, &mut self.aside),
            // The private use area has the keys that type nothing.
            (code, 0 | SHIFT) if code >= 32 && !(57344..=63743).contains(&code) => self.chars += counts as usize,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many characters `keys` leave, typed by the user into a program that parks its text.
    fn left(keys: &str) -> usize {
        let mut draft = Draft::default();
        draft.typed(keys.as_bytes(), Typed::Text, true);
        draft.chars
    }

    #[test]
    fn text_is_a_draft_until_it_is_sent_or_taken_out() {
        assert_eq!(left("abc"), 3);
        assert_eq!(left("안녕"), 2, "characters, not bytes");
        assert_eq!(left("abc\r"), 0);
        assert_eq!(left("ab\x7f\x7f\x7f"), 0);
        assert_eq!((left("abc\x15"), left("abc\x03")), (0, 0));
        assert_eq!(left("abc\\\r"), 4, "a newline of the text");
        assert_eq!(left("abc\x1b\r"), 3, "Alt+Enter is one too");
        assert_eq!(left("\x1b[200~a\rb\x1b[201~"), 3, "and so is one pasted");
        assert_eq!(left("\x1b[200~a\rb\x1b[201~\r"), 0);
    }

    #[test]
    fn keys_that_type_nothing_are_no_draft() {
        assert_eq!(left("\x1b[A\x1bOB\x1b[<0;12;3M\x1b[M !!\x1b[I\x1b[O\x1b[1;5C\t"), 0);
        assert_eq!(left("\x1b]11;rgb:0000/0000/0000\x1b\\\x1bP>|x\x1b\\"), 0, "a terminal's answers");
        assert_eq!(left("\x1b[57441;2u"), 0, "Shift alone");
    }

    #[test]
    fn keys_of_the_kitty_protocol_are_read() {
        assert_eq!(left("\x1b[97u\x1b[98;2u\x1b[97;1:3u"), 2, "one let go of types nothing");
        assert_eq!(left("ab\x1b[13;2u"), 2, "Shift+Enter");
        assert_eq!(left("ab\x1b[13u"), 0);
        assert_eq!(left("ab\x1b[13;65u"), 0, "Caps Lock on");
        assert_eq!((left("ab\x1b[99;5u"), left("ab\x1b[117;5u")), (0, 0));
        assert_eq!(left("ab\x1b[115;5ucde\x1b[13u"), 2, "put aside, and back");
    }

    #[test]
    fn what_is_put_aside_is_back_after_the_next_enter() {
        let mut draft = Draft::default();
        draft.typed("mine".as_bytes(), Typed::Text, true);
        draft.typed(b"\x13", Typed::Keys, true);
        assert!(!draft.any());
        draft.typed(b"theirs", Typed::Keys, true);
        assert!(!draft.any(), "only the user's text counts");
        draft.typed(b"\r", Typed::Keys, true);
        assert_eq!(draft.chars, 4);
        draft.typed(b"\x13\r", Typed::Text, false);
        assert!(!draft.any(), "a program that puts nothing aside");
    }

    #[test]
    fn what_a_program_pastes_is_a_draft_and_what_it_types_is_none() {
        let left = |keys: &str, how| {
            let mut draft = Draft::default();
            draft.typed(keys.as_bytes(), how, false);
            draft.chars
        };
        assert_eq!(left("ab\x1b[200~cd\re\x1b[201~fg", Typed::Keys), 4);
        assert_eq!(left("\x1b[200~cd\x1b[201~\r", Typed::Keys), 0, "sent by itself");
        assert_eq!(left("\x1b[200~cd\x1b[201~", Typed::Answer), 0);
        assert_eq!(left("cd", Typed::Text), 2);
    }

    #[test]
    fn the_esc_key_takes_nothing_of_what_comes_after_it() {
        for keys in [["a", "\x1b", "\r"], ["a", "\x1b", "^\r"], ["a", "\x1b]", "b\r"]] {
            let mut draft = Draft::default();
            keys.into_iter().for_each(|key| draft.typed(key.as_bytes(), Typed::Text, false));
            assert!(!draft.any(), "{keys:?}");
        }
    }

    #[test]
    fn a_sequence_may_come_in_pieces() {
        let mut draft = Draft::default();
        for piece in ["\x1b[20", "0~a\r", "\x1b", "[201", "~"] {
            draft.typed(piece.as_bytes(), Typed::Text, false);
        }
        assert_eq!(draft.chars, 2);
    }
}
