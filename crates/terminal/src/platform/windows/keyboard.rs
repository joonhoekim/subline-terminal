//! Keys as Windows gives them, as the terminal's keys. The keys that type no text go by their
//! virtual key; text comes as WM_CHAR, but with Ctrl or the left Alt held a key is what it is on
//! the layout with Shift alone (or on the US layout, when that is not ASCII: Ctrl+C under Hangul
//! or Cyrillic), as xkb gives it. The right Alt is no modifier of the terminal's: on a layout
//! with AltGr Windows reports it as Ctrl+Alt, and the text it makes is typed.

use subline_terminal_core::keys::{Key, Keysym, Modifiers};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

/// The keys that type no text, by their virtual key; `extended` tells the keypad's Enter.
pub fn special(vk: u16, extended: bool) -> Option<Keysym> {
    Some(match vk {
        VK_RETURN if extended => Keysym::KP_Enter,
        VK_RETURN => Keysym::Return,
        VK_TAB => Keysym::Tab,
        VK_BACK => Keysym::BackSpace,
        VK_ESCAPE => Keysym::Escape,
        VK_DELETE => Keysym::Delete,
        VK_INSERT => Keysym::Insert,
        VK_HOME => Keysym::Home,
        VK_END => Keysym::End,
        VK_PRIOR => Keysym::Page_Up,
        VK_NEXT => Keysym::Page_Down,
        VK_LEFT => Keysym::Left,
        VK_RIGHT => Keysym::Right,
        VK_UP => Keysym::Up,
        VK_DOWN => Keysym::Down,
        vk if (VK_F1..=VK_F24).contains(&vk) => Keysym::new(Keysym::F1.raw() + (vk - VK_F1) as u32),
        _ => return None,
    })
}

/// A modifier key itself, left or right: by the extended bit for Ctrl and Alt, by the scan code
/// for Shift.
pub fn modifier(vk: u16, extended: bool, scan: u32) -> Option<Keysym> {
    Some(match vk {
        VK_SHIFT if scan == 0x36 => Keysym::Shift_R,
        VK_SHIFT | VK_LSHIFT => Keysym::Shift_L,
        VK_RSHIFT => Keysym::Shift_R,
        VK_CONTROL if extended => Keysym::Control_R,
        VK_CONTROL | VK_LCONTROL => Keysym::Control_L,
        VK_RCONTROL => Keysym::Control_R,
        VK_MENU if extended => Keysym::Alt_R,
        VK_MENU | VK_LMENU => Keysym::Alt_L,
        VK_RMENU => Keysym::Alt_R,
        VK_LWIN => Keysym::Super_L,
        VK_RWIN => Keysym::Super_R,
        VK_CAPITAL => Keysym::Caps_Lock,
        VK_NUMLOCK => Keysym::Num_Lock,
        _ => return None,
    })
}

/// What a special key types, as xkb has it.
fn special_text(sym: Keysym) -> Option<String> {
    let text = match sym {
        Keysym::Return | Keysym::KP_Enter => "\r",
        Keysym::Tab => "\t",
        Keysym::BackSpace => "\u{8}",
        Keysym::Escape => "\u{1b}",
        Keysym::Delete => "\u{7f}",
        _ => return None,
    };
    Some(text.to_owned())
}

/// The modifiers held, by the keys' states (`down`, `toggled`, as GetKeyState tells them).
pub fn modifiers(down: impl Fn(u16) -> bool, toggled: impl Fn(u16) -> bool) -> Modifiers {
    // AltGr comes as the right Alt with a left Ctrl Windows makes up.
    let altgr = down(VK_RMENU);
    Modifiers {
        ctrl: down(VK_RCONTROL) || (down(VK_LCONTROL) && !altgr),
        alt: down(VK_LMENU),
        shift: down(VK_SHIFT),
        caps_lock: toggled(VK_CAPITAL),
        logo: down(VK_LWIN) || down(VK_RWIN),
        num_lock: toggled(VK_NUMLOCK),
    }
}

/// What a key is on the US layout.
pub fn ascii(vk: u16, shift: bool) -> Option<char> {
    const OEM: &[(u16, char, char)] = &[
        (VK_OEM_1, ';', ':'),
        (VK_OEM_PLUS, '=', '+'),
        (VK_OEM_COMMA, ',', '<'),
        (VK_OEM_MINUS, '-', '_'),
        (VK_OEM_PERIOD, '.', '>'),
        (VK_OEM_2, '/', '?'),
        (VK_OEM_3, '`', '~'),
        (VK_OEM_4, '[', '{'),
        (VK_OEM_5, '\\', '|'),
        (VK_OEM_6, ']', '}'),
        (VK_OEM_7, '\'', '"'),
        (VK_MULTIPLY, '*', '*'),
        (VK_ADD, '+', '+'),
        (VK_SUBTRACT, '-', '-'),
        (VK_DECIMAL, '.', '.'),
        (VK_DIVIDE, '/', '/'),
        (VK_SPACE, ' ', ' '),
    ];
    Some(match vk {
        0x41..=0x5a if shift => vk as u8 as char,
        0x41..=0x5a => (vk as u8 as char).to_ascii_lowercase(),
        0x30..=0x39 if shift => b")!@#$%^&*("[(vk - 0x30) as usize] as char,
        0x30..=0x39 => vk as u8 as char,
        VK_NUMPAD0..=VK_NUMPAD9 => (b'0' + (vk - VK_NUMPAD0) as u8) as char,
        _ => return OEM.iter().find(|(k, _, _)| *k == vk).map(|&(_, plain, shifted)| if shift { shifted } else { plain }),
    })
}

/// What a key with Ctrl types, as xkb gives it: the control character for a letter and
/// @[\]^_, the key itself otherwise.
pub fn control(c: char) -> char {
    match c.to_ascii_uppercase() {
        c @ '@'..='_' => ((c as u8) & 0x1f) as char,
        _ => c,
    }
}

/// A key as itself, not as the text Windows made of it: a special key, or a key as it is on the
/// layout with Shift alone (`layout`, when ToUnicode gave one), typing what Ctrl makes of it.
pub fn key(vk: u16, extended: bool, scan: u32, layout: Option<char>, m: &Modifiers) -> Option<Key> {
    if let Some(sym) = special(vk, extended).or_else(|| modifier(vk, extended, scan)) {
        return Some(Key { keysym: sym, utf8: special_text(sym) });
    }
    let c = layout.filter(|c| c.is_ascii() && !c.is_ascii_control()).or_else(|| ascii(vk, m.shift))?;
    let typed = if m.ctrl { control(c) } else { c };
    Some(Key { keysym: Keysym::from_char(c), utf8: Some(typed.to_string()) })
}

/// The text a WM_CHAR types, as a key.
pub fn typed(c: char) -> Option<Key> {
    (!c.is_control()).then(|| Key { keysym: Keysym::from_char(c), utf8: Some(c.to_string()) })
}

/// Where a key pressed goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// To the input method (TranslateMessage), which composes with it.
    InputMethod,
    /// What is being composed is committed first, then the key goes to the terminal.
    CommitThen,
    /// To the terminal as itself.
    Terminal,
    /// TranslateMessage makes the text it types (WM_CHAR).
    Text,
    /// Windows' own: the Win key's combinations, Alt+F4.
    Windows,
}

/// Where a key goes: `vk` as the message has it (VK_PROCESSKEY when the input method took the
/// key), `real` the key itself. A Korean input method commits what it composes before a key of
/// the terminal's (an arrow, Enter, Esc, Ctrl's keys), as on macOS; other input methods keep
/// those for their candidates while they compose.
pub fn route(vk: u16, real: u16, extended: bool, m: &Modifiers, composing: bool, korean: bool) -> Route {
    let own = |vk: u16| m.ctrl || m.alt || special(vk, extended).is_some();
    if vk == VK_PROCESSKEY {
        return if composing && korean && real != VK_BACK && own(real) { Route::CommitThen } else { Route::InputMethod };
    }
    if m.logo || (m.alt && vk == VK_F4) {
        return Route::Windows;
    }
    if modifier(vk, extended, 0).is_some() {
        return Route::Terminal;
    }
    match (own(vk), composing) {
        (true, true) => Route::CommitThen,
        (true, false) => Route::Terminal,
        (false, _) => Route::Text,
    }
}

/// Whether a keyboard layout (HKL) is Korean's.
pub fn korean(layout: usize) -> bool {
    const LANG_KOREAN: usize = 0x12;
    layout & 0x3ff == LANG_KOREAN
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(keys: &[u16]) -> Modifiers {
        modifiers(|vk| keys.contains(&vk) || (vk == VK_SHIFT && keys.contains(&VK_LSHIFT)), |_| false)
    }

    #[test]
    fn altgr_is_neither_ctrl_nor_alt() {
        let altgr = held(&[VK_LCONTROL, VK_RMENU]);
        assert!(!altgr.ctrl && !altgr.alt);
        let both = held(&[VK_LCONTROL, VK_LMENU]);
        assert!(both.ctrl && both.alt);
        assert!(held(&[VK_RCONTROL, VK_RMENU]).ctrl);
        assert!(held(&[VK_LWIN]).logo);
    }

    #[test]
    fn ctrl_keys_are_what_they_are_on_the_layout_or_the_us_one() {
        let ctrl = held(&[VK_LCONTROL]);
        let c = key(0x43, false, 0x2e, Some('c'), &ctrl).unwrap();
        assert_eq!((c.keysym, c.utf8.as_deref()), (Keysym::c, Some("\u{3}")));
        // Cyrillic's С on the C key: Ctrl+C all the same.
        let c = key(0x43, false, 0x2e, Some('с'), &ctrl).unwrap();
        assert_eq!((c.keysym, c.utf8.as_deref()), (Keysym::c, Some("\u{3}")));
        let ctrl_shift = held(&[VK_LCONTROL, VK_LSHIFT]);
        let comma = key(VK_OEM_COMMA, false, 0x33, Some('<'), &ctrl_shift).unwrap();
        assert_eq!(comma.keysym, Keysym::less);
        let alt = held(&[VK_LMENU]);
        let b = key(0x42, false, 0x30, Some('b'), &alt).unwrap();
        assert_eq!((b.keysym, b.utf8.as_deref()), (Keysym::b, Some("b")));
        assert_eq!(key(0x31, false, 2, None, &ctrl_shift).unwrap().keysym, Keysym::exclam);
    }

    #[test]
    fn special_keys_are_their_own() {
        let none = Modifiers::default();
        assert_eq!(key(VK_RETURN, true, 0x1c, None, &none).unwrap().keysym, Keysym::KP_Enter);
        assert_eq!(key(VK_F5, false, 0x3f, None, &none).unwrap().keysym, Keysym::F5);
        assert_eq!(key(VK_F24, false, 0, None, &none).unwrap().keysym, Keysym::F24);
        assert_eq!(key(VK_SHIFT, false, 0x36, None, &none).unwrap().keysym, Keysym::Shift_R);
        assert_eq!(key(VK_MENU, true, 0x38, None, &none).unwrap().keysym, Keysym::Alt_R);
        assert_eq!(key(VK_ESCAPE, false, 1, None, &none).unwrap().utf8.as_deref(), Some("\u{1b}"));
        assert_eq!(typed('\r'), None);
        assert_eq!(typed('한').unwrap().utf8.as_deref(), Some("한"));
    }

    #[test]
    fn keys_go_to_the_input_method_the_terminal_or_windows() {
        let none = Modifiers::default();
        let ctrl = held(&[VK_LCONTROL]);
        let altgr = held(&[VK_LCONTROL, VK_RMENU]);
        assert_eq!(route(0x41, 0x41, false, &none, false, false), Route::Text);
        assert_eq!(route(0x51, 0x51, false, &altgr, false, false), Route::Text);
        assert_eq!(route(0x43, 0x43, false, &ctrl, false, false), Route::Terminal);
        assert_eq!(route(VK_LEFT, VK_LEFT, true, &none, false, false), Route::Terminal);
        assert_eq!(route(VK_LCONTROL, VK_LCONTROL, false, &none, false, false), Route::Terminal);
        assert_eq!(route(0x45, 0x45, false, &held(&[VK_LWIN]), false, false), Route::Windows);
        assert_eq!(route(VK_F4, VK_F4, false, &held(&[VK_LMENU]), false, false), Route::Windows);
        // The input method took the key.
        assert_eq!(route(VK_PROCESSKEY, 0x47, false, &none, true, true), Route::InputMethod);
        assert_eq!(route(VK_PROCESSKEY, VK_BACK, false, &none, true, true), Route::InputMethod);
        assert_eq!(route(VK_PROCESSKEY, VK_SPACE, false, &none, true, true), Route::InputMethod);
        // Composing Hangul: an arrow, Enter, Esc or Ctrl's key commits it first.
        for vk in [VK_LEFT, VK_RETURN, VK_ESCAPE, VK_TAB] {
            assert_eq!(route(VK_PROCESSKEY, vk, false, &none, true, true), Route::CommitThen);
            assert_eq!(route(vk, vk, false, &none, true, true), Route::CommitThen);
        }
        assert_eq!(route(VK_PROCESSKEY, 0x43, false, &ctrl, true, true), Route::CommitThen);
        // Japanese keeps the arrows and Enter for its candidates.
        assert_eq!(route(VK_PROCESSKEY, VK_RETURN, false, &none, true, false), Route::InputMethod);
        assert_eq!(route(VK_PROCESSKEY, VK_RETURN, false, &none, false, true), Route::InputMethod);
    }

    #[test]
    fn korean_layouts() {
        assert!(korean(0x0412_0412));
        assert!(korean(0xe012_0412));
        assert!(!korean(0x0409_0409));
        assert!(!korean(0x0411_0411));
    }

    #[test]
    fn control_characters_as_xkb_types_them() {
        assert_eq!(control('c'), '\u{3}');
        assert_eq!(control('['), '\u{1b}');
        assert_eq!(control('1'), '1');
        assert_eq!(ascii(VK_OEM_7, true), Some('"'));
        assert_eq!(ascii(VK_NUMPAD7, false), Some('7'));
    }
}
