//! A key as the bytes a program in a terminal expects: xterm's encoding, or the kitty keyboard
//! protocol's when the program turned it on (its flags 1, 2 and 8; alternate keys and associated
//! text are not sent).

use subline_terminal_proto::{Modes, kitty};
pub use xkeysym::Keysym;

/// A key as the window got it: its symbol and the text it types, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    pub keysym: Keysym,
    pub utf8: Option<String>,
}

/// What a key with Ctrl types, as xkb gives it: the control character for a letter and
/// @[\]^_, the key itself otherwise.
pub fn control(key: &str) -> String {
    match key.chars().next().map(|c| c.to_ascii_uppercase()) {
        Some(c @ ('@'..='_')) if key.chars().count() == 1 => ((c as u8) & 0x1f) as char,
        _ => return key.to_owned(),
    }
    .to_string()
}

/// Pasted text as a program expects it: lines end in CR, and control characters but the tab
/// and the line's end are dropped. An escape would end the brackets early or be a key the text
/// never meant.
pub fn pasted(text: &str) -> String {
    text.replace("\r\n", "\r").replace('\n', "\r").chars().filter(|c| !c.is_control() || matches!(c, '\t' | '\r')).collect()
}

/// [`pasted`] text inside the brackets a program asked for (bracketed paste).
pub fn bracketed(text: &str) -> Vec<u8> {
    format!("\x1b[200~{text}\x1b[201~").into_bytes()
}

/// What a key types into a line the terminal draws, a name or a value: its text, unless Ctrl is
/// held or it is a control character. Alt types (macOS's Option makes letters).
pub fn line_text<'a>(event: &'a Key, m: &Modifiers) -> Option<&'a str> {
    event.utf8.as_deref().filter(|t| !m.ctrl && !t.is_empty() && !t.chars().any(char::is_control))
}

/// What a key types into a search line: as [`line_text`], but with Alt it is a shortcut's.
pub fn search_text<'a>(event: &'a Key, m: &Modifiers) -> Option<&'a str> {
    line_text(event, m).filter(|_| !m.alt)
}

/// The modifiers held.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub caps_lock: bool,
    pub logo: bool,
    pub num_lock: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Press,
    Repeat,
    Release,
}

/// A key pressed, held or let go, as the program wants it; None sends nothing.
pub fn encode_event(sym: Keysym, text: Option<&str>, m: &Modifiers, modes: &Modes, kind: Kind) -> Option<Vec<u8>> {
    if modes.kitty != 0 {
        return encode_kitty(sym, text, m, modes, kind);
    }
    match kind {
        Kind::Release => None,
        _ => encode(sym, text, m, modes),
    }
}

/// How the kitty protocol writes a key: `CSI code u`, `CSI 1 X` or `CSI n ~`.
enum Form {
    U(u32),
    Letter(char),
    Tilde(u32),
}

/// Shift on a US keyboard, undone: the protocol names a key by its unshifted character.
pub const UNSHIFTED: &[(char, char)] = &[
    ('!', '1'),
    ('@', '2'),
    ('#', '3'),
    ('$', '4'),
    ('%', '5'),
    ('^', '6'),
    ('&', '7'),
    ('*', '8'),
    ('(', '9'),
    (')', '0'),
    ('_', '-'),
    ('+', '='),
    ('{', '['),
    ('}', ']'),
    (':', ';'),
    ('"', '\''),
    ('~', '`'),
    ('|', '\\'),
    ('<', ','),
    ('>', '.'),
    ('?', '/'),
];

fn encode_kitty(sym: Keysym, text: Option<&str>, m: &Modifiers, modes: &Modes, kind: Kind) -> Option<Vec<u8>> {
    let all = modes.kitty & kitty::ALL_AS_ESCAPES != 0;
    let events = modes.kitty & kitty::EVENT_TYPES != 0;
    if kind == Kind::Release && !events {
        return None;
    }
    let mut bits = m.shift as u32 | (m.alt as u32) << 1 | (m.ctrl as u32) << 2 | (m.logo as u32) << 3;
    if all {
        bits |= (m.caps_lock as u32) << 6 | (m.num_lock as u32) << 7;
    }
    let form = match sym {
        Keysym::Escape => Form::U(27),
        Keysym::Return | Keysym::KP_Enter => Form::U(13),
        Keysym::Tab | Keysym::ISO_Left_Tab => Form::U(9),
        Keysym::BackSpace => Form::U(127),
        Keysym::Insert | Keysym::KP_Insert => Form::Tilde(2),
        Keysym::Delete | Keysym::KP_Delete => Form::Tilde(3),
        Keysym::Page_Up | Keysym::KP_Page_Up => Form::Tilde(5),
        Keysym::Page_Down | Keysym::KP_Page_Down => Form::Tilde(6),
        Keysym::Up | Keysym::KP_Up => Form::Letter('A'),
        Keysym::Down | Keysym::KP_Down => Form::Letter('B'),
        Keysym::Right | Keysym::KP_Right => Form::Letter('C'),
        Keysym::Left | Keysym::KP_Left => Form::Letter('D'),
        Keysym::Home | Keysym::KP_Home => Form::Letter('H'),
        Keysym::End | Keysym::KP_End => Form::Letter('F'),
        Keysym::F1 => Form::Letter('P'),
        Keysym::F2 => Form::Letter('Q'),
        Keysym::F3 => Form::Tilde(13),
        Keysym::F4 => Form::Letter('S'),
        s if (Keysym::F5.raw()..=Keysym::F12.raw()).contains(&s.raw()) => Form::Tilde([15, 17, 18, 19, 20, 21, 23, 24][(s.raw() - Keysym::F5.raw()) as usize]),
        s => match modifier_code(s) {
            Some(code) if all => Form::U(code),
            Some(_) => return None,
            None => {
                let c = sym.key_char().or_else(|| text.and_then(|t| t.chars().next()))?;
                let c = c.to_lowercase().next().unwrap_or(c);
                Form::U(UNSHIFTED.iter().find(|(s, _)| *s == c).map_or(c, |(_, u)| *u) as u32)
            }
        },
    };
    if !all {
        // Text, and Enter, Tab and Backspace on their own, stay as they were; so does a key
        // without modifiers that had an escape of its own.
        let plain = bits & !1 == 0;
        let legacy = match form {
            Form::U(27) => false,
            Form::U(13 | 9 | 127) => bits == 0,
            Form::U(_) => plain && text.is_some_and(|t| !t.is_empty() && !t.chars().any(char::is_control)),
            Form::Letter(_) | Form::Tilde(_) => bits == 0,
        };
        // Letting go of a key that has an escape of its own is told; of text, Enter, Tab and
        // Backspace, only when every key is.
        let told = events && matches!(form, Form::Letter(_) | Form::Tilde(_));
        match kind {
            Kind::Release if legacy && !told => return None,
            Kind::Press | Kind::Repeat if legacy => return encode(sym, text, m, modes),
            _ => {}
        }
    }
    let param = 1 + bits;
    let event = match kind {
        Kind::Press => String::new(),
        Kind::Repeat if events => ":2".into(),
        Kind::Release => ":3".into(),
        Kind::Repeat => String::new(),
    };
    let mods = if param == 1 && event.is_empty() { String::new() } else { format!(";{param}{event}") };
    Some(
        match form {
            Form::U(code) => format!("\x1b[{code}{mods}u"),
            Form::Letter(c) if mods.is_empty() => format!("\x1b[{c}"),
            Form::Letter(c) => format!("\x1b[1{mods}{c}"),
            Form::Tilde(n) => format!("\x1b[{n}{mods}~"),
        }
        .into_bytes(),
    )
}

/// The kitty protocol's codes for the modifier keys themselves.
fn modifier_code(sym: Keysym) -> Option<u32> {
    Some(match sym {
        Keysym::Caps_Lock => 57358,
        Keysym::Num_Lock => 57360,
        Keysym::Shift_L => 57441,
        Keysym::Control_L => 57442,
        Keysym::Alt_L => 57443,
        Keysym::Super_L => 57444,
        Keysym::Shift_R => 57447,
        Keysym::Control_R => 57448,
        Keysym::Alt_R => 57449,
        Keysym::Super_R => 57450,
        _ => return None,
    })
}

/// xterm's modifier parameter: 1 + shift + 2·alt + 4·ctrl.
fn param(m: &Modifiers) -> u8 {
    1 + m.shift as u8 + 2 * m.alt as u8 + 4 * m.ctrl as u8
}

/// `CSI 1;m X` with modifiers, else `SS3 X` in application mode or `CSI X`.
fn cursor_key(letter: char, m: &Modifiers, modes: &Modes) -> Vec<u8> {
    match param(m) {
        1 if modes.app_cursor => format!("\x1bO{letter}").into_bytes(),
        1 => format!("\x1b[{letter}").into_bytes(),
        p => format!("\x1b[1;{p}{letter}").into_bytes(),
    }
}

/// `CSI n ~`, or `CSI n;m ~` with modifiers.
fn tilde(n: u8, m: &Modifiers) -> Vec<u8> {
    match param(m) {
        1 => format!("\x1b[{n}~").into_bytes(),
        p => format!("\x1b[{n};{p}~").into_bytes(),
    }
}

fn function(n: u32, m: &Modifiers) -> Option<Vec<u8>> {
    let p = param(m);
    let ss3 = |c: char| {
        if p == 1 { format!("\x1bO{c}").into_bytes() } else { format!("\x1b[1;{p}{c}").into_bytes() }
    };
    Some(match n {
        1 => ss3('P'),
        2 => ss3('Q'),
        3 => ss3('R'),
        4 => ss3('S'),
        5 => tilde(15, m),
        6 => tilde(17, m),
        7 => tilde(18, m),
        8 => tilde(19, m),
        9 => tilde(20, m),
        10 => tilde(21, m),
        11 => tilde(23, m),
        12 => tilde(24, m),
        _ => return None,
    })
}

pub(crate) fn encode(sym: Keysym, text: Option<&str>, m: &Modifiers, modes: &Modes) -> Option<Vec<u8>> {
    let alt = |mut bytes: Vec<u8>| {
        if m.alt {
            bytes.insert(0, 0x1b);
        }
        bytes
    };
    let bytes = match sym {
        Keysym::Return | Keysym::KP_Enter => alt(b"\r".to_vec()),
        Keysym::BackSpace => alt(if m.ctrl { vec![0x08] } else { vec![0x7f] }),
        Keysym::Tab if m.shift => b"\x1b[Z".to_vec(),
        Keysym::ISO_Left_Tab => b"\x1b[Z".to_vec(),
        Keysym::Tab => alt(b"\t".to_vec()),
        Keysym::Escape => alt(b"\x1b".to_vec()),
        Keysym::Up | Keysym::KP_Up => cursor_key('A', m, modes),
        Keysym::Down | Keysym::KP_Down => cursor_key('B', m, modes),
        Keysym::Right | Keysym::KP_Right => cursor_key('C', m, modes),
        Keysym::Left | Keysym::KP_Left => cursor_key('D', m, modes),
        Keysym::Home | Keysym::KP_Home => cursor_key('H', m, modes),
        Keysym::End | Keysym::KP_End => cursor_key('F', m, modes),
        Keysym::Insert | Keysym::KP_Insert => tilde(2, m),
        Keysym::Delete | Keysym::KP_Delete => tilde(3, m),
        Keysym::Page_Up | Keysym::KP_Page_Up => tilde(5, m),
        Keysym::Page_Down | Keysym::KP_Page_Down => tilde(6, m),
        s if (Keysym::F1.raw()..=Keysym::F12.raw()).contains(&s.raw()) => function(s.raw() - Keysym::F1.raw() + 1, m)?,
        _ => {
            let text = text.filter(|t| !t.is_empty())?;
            let mut bytes = text.as_bytes().to_vec();
            // xkb leaves Ctrl+Space and Ctrl+@ as themselves; the terminal sends NUL.
            if m.ctrl && (bytes == b" " || bytes == b"@" || bytes == b"2") {
                bytes = vec![0];
            }
            alt(bytes)
        }
    };
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_text_ends_its_lines_in_cr_and_has_no_other_control_characters() {
        assert_eq!(pasted("a\r\nb\nc\td\x1b[201~\x07"), "a\rb\rc\td[201~");
        assert_eq!(bracketed("a\rb"), b"\x1b[200~a\rb\x1b[201~");
    }

    #[test]
    fn a_name_takes_alts_letters_and_a_search_leaves_them_to_shortcuts() {
        let key = |t: &str| Key { keysym: Keysym::a, utf8: Some(t.into()) };
        assert_eq!(line_text(&key("å"), &mods(false, true, false)), Some("å"));
        assert_eq!(search_text(&key("å"), &mods(false, true, false)), None);
        assert_eq!(search_text(&key("a"), &mods(false, false, true)), Some("a"));
        assert_eq!(line_text(&key("a"), &mods(true, false, false)), None, "Ctrl's");
        assert_eq!(line_text(&key("\u{1}"), &mods(false, false, false)), None, "a control character");
    }

    fn mods(ctrl: bool, alt: bool, shift: bool) -> Modifiers {
        Modifiers { ctrl, alt, shift, ..Default::default() }
    }

    #[test]
    fn arrows_follow_the_cursor_mode_and_carry_modifiers() {
        let plain = Modes::default();
        let app = Modes { app_cursor: true, ..Modes::default() };
        assert_eq!(encode(Keysym::Up, None, &mods(false, false, false), &plain).unwrap(), b"\x1b[A");
        assert_eq!(encode(Keysym::Up, None, &mods(false, false, false), &app).unwrap(), b"\x1bOA");
        assert_eq!(encode(Keysym::Left, None, &mods(true, false, false), &app).unwrap(), b"\x1b[1;5D");
        assert_eq!(encode(Keysym::Delete, None, &mods(false, false, true), &plain).unwrap(), b"\x1b[3;2~");
        assert_eq!(encode(Keysym::F5, None, &mods(false, false, false), &plain).unwrap(), b"\x1b[15~");
    }

    #[test]
    fn text_alt_and_control() {
        let m = Modes::default();
        assert_eq!(encode(Keysym::a, Some("a"), &mods(false, true, false), &m).unwrap(), b"\x1ba");
        assert_eq!(encode(Keysym::c, Some("\u{3}"), &mods(true, false, false), &m).unwrap(), b"\x03");
        assert_eq!(encode(Keysym::space, Some(" "), &mods(true, false, false), &m).unwrap(), b"\0");
        assert_eq!(encode(Keysym::BackSpace, None, &mods(false, false, false), &m).unwrap(), b"\x7f");
        assert_eq!(encode(Keysym::Shift_L, None, &mods(false, false, true), &m), None);
    }

    fn k(flags: u8, sym: Keysym, text: Option<&str>, m: Modifiers, kind: Kind) -> String {
        let modes = Modes { kitty: flags, ..Modes::default() };
        encode_event(sym, text, &m, &modes, kind).map(|b| String::from_utf8(b).unwrap()).unwrap_or_default()
    }

    #[test]
    fn kitty_disambiguates_what_xterm_cannot() {
        let none = Modifiers::default();
        let p = Kind::Press;
        assert_eq!(k(1, Keysym::Return, Some("\r"), mods(false, false, true), p), "\x1b[13;2u", "Shift+Enter");
        assert_eq!(k(1, Keysym::Return, Some("\r"), none, p), "\r", "Enter stays");
        assert_eq!(k(1, Keysym::Escape, Some("\x1b"), none, p), "\x1b[27u");
        assert_eq!(k(1, Keysym::c, Some("\x03"), mods(true, false, false), p), "\x1b[99;5u");
        assert_eq!(k(1, Keysym::a, Some("a"), mods(false, true, false), p), "\x1b[97;3u");
        assert_eq!(k(1, Keysym::A, Some("A"), mods(false, false, true), p), "A", "text stays text");
        assert_eq!(k(1, Keysym::exclam, Some("!"), mods(true, false, true), p), "\x1b[49;6u", "named by the unshifted key");
        assert_eq!(k(1, Keysym::Up, None, none, p), "\x1b[A");
        assert_eq!(k(1, Keysym::Up, None, mods(true, false, false), p), "\x1b[1;5A");
        assert_eq!(k(1, Keysym::a, Some("a"), none, Kind::Release), "", "no releases without flag 2");
        assert_eq!(k(1, Keysym::Shift_L, None, none, p), "");
    }

    #[test]
    fn kitty_reports_events_and_every_key_when_asked() {
        let none = Modifiers::default();
        assert_eq!(k(8, Keysym::a, Some("a"), none, Kind::Press), "\x1b[97u");
        assert_eq!(k(8, Keysym::Return, Some("\r"), none, Kind::Press), "\x1b[13u");
        assert_eq!(k(8, Keysym::Shift_L, None, mods(false, false, true), Kind::Press), "\x1b[57441;2u");
        assert_eq!(k(10, Keysym::a, Some("a"), none, Kind::Release), "\x1b[97;1:3u");
        assert_eq!(k(10, Keysym::a, Some("a"), none, Kind::Repeat), "\x1b[97;1:2u");
        assert_eq!(k(3, Keysym::Up, None, none, Kind::Release), "\x1b[1;1:3A");
        assert_eq!(k(3, Keysym::F5, None, mods(false, false, true), Kind::Press), "\x1b[15;2~");
    }
}
