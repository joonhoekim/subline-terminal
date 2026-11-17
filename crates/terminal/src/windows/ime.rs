//! The input method through IMM32: what it composes is drawn at the cursor by the terminal (its
//! own composition window is kept hidden), what it commits goes to the session as typed, and
//! its candidates are placed at the cursor.

use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    UI::Input::Ime::*,
};

#[derive(Default)]
pub struct Ime {
    /// Being composed, as the input method last said.
    pub preedit: String,
    /// Where the cursor is, client pixels.
    cursor: Option<(i32, i32, i32, i32)>,
}

impl Ime {
    pub fn composing(&self) -> bool {
        !self.preedit.is_empty()
    }

    pub fn set_cursor(&mut self, hwnd: HWND, rect: (i32, i32, i32, i32)) {
        if self.cursor != Some(rect) {
            self.cursor = Some(rect);
            self.place(hwnd);
        }
    }

    /// The candidates under the cursor, the composition window (were it shown) on it.
    pub fn place(&self, hwnd: HWND) {
        let Some((x, y, w, h)) = self.cursor else { return };
        with_context(hwnd, |himc| {
            let composition = COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: POINT { x, y }, rcArea: RECT::default() };
            let candidates = CANDIDATEFORM {
                dwIndex: 0,
                dwStyle: CFS_EXCLUDE,
                ptCurrentPos: POINT { x, y: y + h },
                rcArea: RECT { left: x, top: y, right: x + w, bottom: y + h },
            };
            // Safety: the window's own context and forms that outlive the calls.
            unsafe {
                ImmSetCompositionWindow(himc, &composition);
                ImmSetCandidateWindow(himc, &candidates);
            }
        });
    }
}

fn with_context<R>(hwnd: HWND, f: impl FnOnce(HIMC) -> R) -> Option<R> {
    // Safety: the context is the window's and is released after use.
    unsafe {
        let himc = ImmGetContext(hwnd);
        if himc.is_null() {
            return None;
        }
        let r = f(himc);
        ImmReleaseContext(hwnd, himc);
        Some(r)
    }
}

/// A WM_IME_COMPOSITION's text: what is being composed now, and what was committed.
pub fn composition(hwnd: HWND, flags: u32) -> (String, Option<String>) {
    with_context(hwnd, |himc| {
        let commit = (flags & GCS_RESULTSTR != 0).then(|| string(himc, GCS_RESULTSTR));
        let preedit = if flags & GCS_COMPSTR != 0 { string(himc, GCS_COMPSTR) } else { String::new() };
        (preedit, commit.filter(|c| !c.is_empty()))
    })
    .unwrap_or_default()
}

fn string(himc: HIMC, which: IME_COMPOSITION_STRING) -> String {
    // Safety: asked for its length first, then read into a buffer of that many bytes.
    unsafe {
        let bytes = ImmGetCompositionStringW(himc, which, std::ptr::null_mut(), 0);
        if bytes <= 0 {
            return String::new();
        }
        let mut units = vec![0u16; bytes as usize / 2];
        let got = ImmGetCompositionStringW(himc, which, units.as_mut_ptr().cast(), bytes as u32);
        units.truncate(got.max(0) as usize / 2);
        String::from_utf16_lossy(&units)
    }
}

/// The input method commits what it composes. It says so through WM_IME_COMPOSITION while this
/// runs, so no borrow of the window may be held.
pub fn complete(hwnd: HWND) {
    // Safety: the window's own context.
    with_context(hwnd, |himc| unsafe { ImmNotifyIME(himc, NI_COMPOSITIONSTR, CPS_COMPLETE, 0) });
}

/// The input method drops what it composes; as `complete`, no borrow may be held.
pub fn cancel(hwnd: HWND) {
    // Safety: the window's own context.
    with_context(hwnd, |himc| unsafe { ImmNotifyIME(himc, NI_COMPOSITIONSTR, CPS_CANCEL, 0) });
}

/// The input method's own composition window stays hidden: the terminal draws the text.
pub fn context_flags(lparam: isize) -> isize {
    lparam & !(ISC_SHOWUICOMPOSITIONWINDOW as isize)
}

/// Whether the keyboard layout now is Korean's.
pub fn korean() -> bool {
    // Safety: the thread's own layout.
    let layout = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout(0) };
    super::keyboard::korean(layout as usize)
}

/// The virtual key the input method took (behind VK_PROCESSKEY).
pub fn virtual_key(hwnd: HWND) -> u16 {
    // Safety: a plain query of the window's input method.
    unsafe { ImmGetVirtualKey(hwnd) as u16 }
}
