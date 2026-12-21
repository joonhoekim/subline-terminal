//! The clipboard's text (CF_UNICODETEXT). Windows' lines end in CR LF; the terminal's in LF.

use windows_sys::Win32::{
    Foundation::{GlobalFree, HANDLE, HWND},
    System::{
        DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData},
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
        Ole::CF_UNICODETEXT,
    },
};

/// Another program may hold the clipboard a moment.
fn open(hwnd: HWND) -> bool {
    for _ in 0..10 {
        // Safety: the clipboard is opened for this window and closed by the caller.
        if unsafe { OpenClipboard(hwnd) } != 0 {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    false
}

pub fn set(hwnd: HWND, text: &str) {
    let units: Vec<u16> = windows_text(text).encode_utf16().chain([0]).collect();
    if !open(hwnd) {
        return;
    }
    // Safety: the memory is filled within its size and handed to the clipboard, which owns it
    // once SetClipboardData took it.
    unsafe {
        EmptyClipboard();
        let memory = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2);
        if !memory.is_null() {
            let to = GlobalLock(memory) as *mut u16;
            if !to.is_null() {
                std::ptr::copy_nonoverlapping(units.as_ptr(), to, units.len());
                GlobalUnlock(memory);
                if SetClipboardData(CF_UNICODETEXT as u32, memory as HANDLE).is_null() {
                    GlobalFree(memory);
                }
            }
        }
        CloseClipboard();
    }
}

pub fn get(hwnd: HWND) -> Option<String> {
    if !open(hwnd) {
        return None;
    }
    // Safety: the clipboard's memory is read up to its NUL while locked, and left to it.
    let text = unsafe {
        let memory = GetClipboardData(CF_UNICODETEXT as u32);
        let from = if memory.is_null() { std::ptr::null() } else { GlobalLock(memory) as *const u16 };
        let text = (!from.is_null()).then(|| {
            let len = (0..).take_while(|&i| *from.add(i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(from, len))
        });
        if !from.is_null() {
            GlobalUnlock(memory);
        }
        CloseClipboard();
        text
    };
    text.map(|t| t.replace("\r\n", "\n"))
}

/// Text as Windows' programs take it: lines ending in CR LF.
fn windows_text(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\n', "\r\n")
}

pub fn picture(hwnd: HWND) -> Option<crate::attachment::Source> {
    use crate::attachment::{LIMIT, Source};
    use windows_sys::Win32::System::{DataExchange::RegisterClipboardFormatW, Memory::GlobalSize, Ole::CF_DIB};
    if !open(hwnd) {
        return None;
    }
    let mut result = None;
    // Safety: the clipboard owns the memory. Copy only a bounded slice under the global lock.
    unsafe {
        let png = RegisterClipboardFormatW(windows_sys::w!("PNG"));
        for format in [png, CF_DIB as u32] {
            let mem = GetClipboardData(format);
            if mem.is_null() {
                continue;
            }
            let size = GlobalSize(mem);
            if size == 0 || size > LIMIT {
                continue;
            }
            let ptr = GlobalLock(mem) as *const u8;
            if !ptr.is_null() {
                let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
                GlobalUnlock(mem);
                result = Some(if format == png { Source::Bytes(bytes) } else { Source::Dib(bytes) });
                break;
            }
        }
        CloseClipboard();
    }
    result
}

#[cfg(test)]
mod tests {
    #[test]
    fn lines_end_in_cr_lf_on_the_clipboard() {
        assert_eq!(super::windows_text("a\nb\r\nc"), "a\r\nb\r\nc");
    }
}
