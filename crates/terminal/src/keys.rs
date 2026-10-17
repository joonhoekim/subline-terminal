//! A key as the bytes a program in a terminal expects (xterm's encoding).

use smithay_client_toolkit::seat::keyboard::{Keysym, Modifiers};
use subline_terminal_proto::Modes;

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

pub fn encode(sym: Keysym, text: Option<&str>, m: &Modifiers, modes: &Modes) -> Option<Vec<u8>> {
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
}
