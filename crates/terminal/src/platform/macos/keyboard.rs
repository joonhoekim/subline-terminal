//! Keys as macOS gives them, as the terminal's keys: the keys without text by their virtual
//! key code, the others by what they are on the ASCII-capable layout whatever input source is
//! on (Hangul gives ㅊ for the C key, which Ctrl+C must not see).

use std::ffi::c_void;

use subline_terminal_core::keys::Keysym;

/// The keys that type no text, by their virtual key code (Carbon's kVK_*).
pub fn special(code: u16) -> Option<Keysym> {
    Some(match code {
        36 => Keysym::Return,
        76 => Keysym::KP_Enter,
        48 => Keysym::Tab,
        51 => Keysym::BackSpace,
        53 => Keysym::Escape,
        117 => Keysym::Delete,
        114 => Keysym::Insert,
        115 => Keysym::Home,
        119 => Keysym::End,
        116 => Keysym::Page_Up,
        121 => Keysym::Page_Down,
        123 => Keysym::Left,
        124 => Keysym::Right,
        125 => Keysym::Down,
        126 => Keysym::Up,
        122 => Keysym::F1,
        120 => Keysym::F2,
        99 => Keysym::F3,
        118 => Keysym::F4,
        96 => Keysym::F5,
        97 => Keysym::F6,
        98 => Keysym::F7,
        100 => Keysym::F8,
        101 => Keysym::F9,
        109 => Keysym::F10,
        103 => Keysym::F11,
        111 => Keysym::F12,
        _ => return None,
    })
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

type CFTypeRef = *const c_void;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> CFTypeRef;
    fn TISCopyCurrentKeyboardInputSource() -> CFTypeRef;
    fn TISGetInputSourceProperty(source: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
    fn UCKeyTranslate(
        layout: *const u8,
        key: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead: *mut u32,
        max: usize,
        length: *mut usize,
        chars: *mut u16,
    ) -> i32;
    fn LMGetKbdType() -> u8;
    static kTISPropertyUnicodeKeyLayoutData: CFTypeRef;
    static kTISPropertyInputSourceID: CFTypeRef;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDataGetBytePtr(data: CFTypeRef) -> *const u8;
    fn CFRelease(object: CFTypeRef);
}

const KEY_DOWN: u16 = 0;
const NO_DEAD_KEYS: u32 = 1;
const SHIFT: u32 = 0x0200;

/// The text of `key` (a virtual key code) on the ASCII-capable layout, with shift or not.
pub fn ascii(key: u16, shift: bool) -> Option<String> {
    // Safety: the input source is copied here and released below; the layout data it holds is
    // read only while it lives.
    unsafe {
        let source = TISCopyCurrentASCIICapableKeyboardLayoutInputSource();
        if source.is_null() {
            return None;
        }
        let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
        let mut out = None;
        if !data.is_null() {
            let (mut dead, mut length, mut chars) = (0u32, 0usize, [0u16; 8]);
            let modifiers = if shift { SHIFT } else { 0 } >> 8;
            let status = UCKeyTranslate(
                CFDataGetBytePtr(data),
                key,
                KEY_DOWN,
                modifiers,
                LMGetKbdType() as u32,
                NO_DEAD_KEYS,
                &mut dead,
                chars.len(),
                &mut length,
                chars.as_mut_ptr(),
            );
            if status == 0 && length > 0 {
                out = Some(String::from_utf16_lossy(&chars[..length]));
            }
        }
        CFRelease(source);
        out
    }
}

/// Whether the input source on now is a Korean one (`com.apple.inputmethod.Korean.2SetKorean`
/// and the like).
pub fn korean() -> bool {
    // Safety: the input source is copied here and released below; its ID is a CFString, toll-free
    // bridged to NSString, read while the source lives.
    unsafe {
        let source = TISCopyCurrentKeyboardInputSource();
        if source.is_null() {
            return false;
        }
        let id = TISGetInputSourceProperty(source, kTISPropertyInputSourceID);
        let korean = !id.is_null() && (*(id as *const objc2_foundation::NSString)).to_string().contains("Korean");
        CFRelease(source);
        korean
    }
}

#[cfg(test)]
mod tests {
    use subline_terminal_core::keys::Keysym;

    #[test]
    fn control_characters_as_xkb_types_them() {
        assert_eq!(super::control("c"), "\u{3}");
        assert_eq!(super::control("C"), "\u{3}");
        assert_eq!(super::control("["), "\u{1b}");
        assert_eq!(super::control("1"), "1");
        assert_eq!(super::special(36), Some(Keysym::Return));
        assert_eq!(super::special(0), None);
    }

    #[test]
    fn the_c_key_is_c_on_the_ascii_layout() {
        // kVK_ANSI_C and kVK_ANSI_R: the same on every ASCII-capable layout Apple ships but Dvorak.
        assert_eq!(super::ascii(8, false).as_deref(), Some("c"));
        assert_eq!(super::ascii(8, true).as_deref(), Some("C"));
        assert_eq!(super::ascii(15, false).as_deref(), Some("r"));
    }
}
