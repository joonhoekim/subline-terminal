//! What a key is on the ASCII-capable layout, whatever input source is on (Hangul gives ㅊ
//! for the C key), and which input source that is.

use std::ffi::c_void;

use objc2_foundation::NSString;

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

/// The input source on now, as `com.apple.inputmethod.Korean.2SetKorean`.
pub fn source() -> String {
    // Safety: as in `ascii`; the ID is a CFString, toll-free bridged to NSString.
    unsafe {
        let source = TISCopyCurrentKeyboardInputSource();
        if source.is_null() {
            return String::new();
        }
        let id = TISGetInputSourceProperty(source, kTISPropertyInputSourceID);
        let text = if id.is_null() { String::new() } else { (*(id as *const NSString)).to_string() };
        CFRelease(source);
        text
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_c_key_is_c_on_the_ascii_layout() {
        // kVK_ANSI_C and kVK_ANSI_R: the same on every ASCII-capable layout Apple ships but Dvorak.
        assert_eq!(super::ascii(8, false).as_deref(), Some("c"));
        assert_eq!(super::ascii(8, true).as_deref(), Some("C"));
        assert_eq!(super::ascii(15, false).as_deref(), Some("r"));
        assert!(!super::source().is_empty());
    }
}
