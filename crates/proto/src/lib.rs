//! What subline-terminal's daemon and its clients share.
//!
//! The daemon (`subline-terminald`) owns the sessions; the windows and the command line are its
//! clients. This crate is what the two sides must agree on:
//!
//! - the protocol (`src/wire`, its items at the crate's root: [`Request`], [`Notice`]): the
//!   messages and their framing, and what two versions of them have in common;
//! - [`paths`]: where the daemon's socket is;
//! - [`client`]: a client's connection to the daemon, which starts it when none answers and asks
//!   one of another build to become the client's own;
//! - [`mod@env`]: the environment a client sends for the sessions it starts, and the variables that
//!   mean something to both sides;
//! - [`log`]: the private file each program writes its errors to;
//! - [`program`]: a command line as its words and a program found on PATH, by the one rule both
//!   sides read the settings' and the requests' commands with;
//! - [`links`]: the links, addresses and file paths of a screen, found by the one rule the window
//!   and the workbench share;
//! - [`photo`]: where a picture was taken, removed from a file that comes from a phone;
//! - [`shell_integration`]: the scripts the daemon gives the shells it starts, which the command
//!   line also prints.

pub mod activity;
pub mod client;
pub mod env;
pub mod links;
pub mod log;
pub mod names;
pub mod paths;
pub mod photo;
pub mod program;
pub mod relay;
pub mod remote;
pub mod settings;
pub mod shell_integration;
pub mod web_wait;
mod wire;

/// The program that puts the text in its input box aside at Ctrl+S and brings it back once
/// the next text is sent: Claude Code, by its program's name.
pub const PARKS_DRAFTS: &str = "claude";

pub use wire::{
    AGENTS, Act, Activity, Agent, Cell, Choice, Color, Colors, Command, Cursor, CursorShape, Decision, Exit, FindBy, Found, IMAGE_CELL, ImageRef, Listener,
    LockInfo, Locker, Match, MessageKind, Modes, Notice, Over, PERMISSION_MS, Pending, Permission, Presence, Progress, ProgressKind, Pushed, Question, RESET,
    Redrawn, Request, Rgb, Rows, SavedLayout, Screen, SessionId, SessionInfo, SessionLock, Size, Status, Stream, TAIL_LINES, Target, Teller, Telling, Ticket,
    Told, Unfound, VERSION, WindowInfo, compat, flags, image, kitty, layout, read, write,
};

/// Shift+Enter as a distinct key, including through a workbench.
pub const SHIFT_ENTER: &str = "\x1b[13;2u";

/// Send the key itself to a program that distinguishes it. At a prompt that accepts
/// bracketed paste, paste one newline. On the alternate screen restrict this to
/// recognised chat programs so editors keep their usual key handling.
pub fn shift_enter(modes: &Modes, program: Option<&str>) -> Option<&'static str> {
    if modes.kitty != 0 {
        Some(SHIFT_ENTER)
    } else if modes.bracketed_paste && (!modes.alt_screen || program.is_some_and(activity::agent)) {
        Some("\x1b[200~\r\x1b[201~")
    } else {
        None
    }
}

/// An extension that the window's image decoder can preview. The window
/// separately checks the location and identifies the format from the bytes.
pub fn is_image_path(path: &std::path::Path) -> bool {
    const EXTENSIONS: &[&str] =
        &["png", "apng", "jpg", "jpeg", "jpe", "jfif", "gif", "webp", "bmp", "tif", "tiff", "ico", "pbm", "pgm", "ppm", "pam", "pnm", "qoi", "hdr", "ff"];
    path.extension().is_some_and(|ext| EXTENSIONS.iter().any(|candidate| ext.eq_ignore_ascii_case(candidate)))
}

/// An image link that a terminal relay may pass through. Only a local file URL
/// without controls in either the escape sequence or the decoded path qualifies.
pub fn local_image_url(link: &str) -> Option<std::path::PathBuf> {
    if link.len() > 4096 || link.contains(['?', '#']) {
        return None;
    }
    let raw = link.strip_prefix("file:///").or_else(|| link.strip_prefix("file://localhost/"))?;
    let mut bytes = raw.bytes();
    let mut decoded = Vec::with_capacity(raw.len());
    while let Some(b) = bytes.next() {
        decoded.push(if b == b'%' {
            let hi = (bytes.next()? as char).to_digit(16)?;
            let lo = (bytes.next()? as char).to_digit(16)?;
            (hi * 16 + lo) as u8
        } else {
            b
        });
    }
    let name = String::from_utf8(decoded).ok()?;
    if name.starts_with('/') || name.contains('\\') || name.chars().any(char::is_control) || name.split('/').any(|part| matches!(part, "." | ".." | "")) {
        return None;
    }
    #[cfg(windows)]
    let path = std::path::PathBuf::from(name.replace('/', "\\"));
    #[cfg(not(windows))]
    let path = std::path::Path::new("/").join(name);
    (path.is_absolute() && is_image_path(&path)).then_some(path)
}

#[test]
fn local_image_links_require_a_safe_local_file_url() {
    let base = if cfg!(windows) { "C:/work" } else { "work" };
    for host in ["", "localhost"] {
        let file = local_image_url(&format!("file://{host}/{base}/a%20b+%ED%95%9C.PNG")).unwrap();
        assert_eq!(file.file_name().unwrap(), "a b+한.PNG");
    }
    for ext in ["apng", "JPG", "jpeg", "jpe", "jfif", "gif", "WebP", "bmp", "tif", "tiff", "ico", "pbm", "pgm", "ppm", "pam", "pnm", "qoi", "hdr", "ff"] {
        let file = local_image_url(&format!("file:///{base}/image.{ext}")).unwrap();
        assert_eq!(file.extension().unwrap(), ext);
    }
    for raw in ["a.jpg?name=x.gif", "a.jpg#b.webp", "a.ico.bak", "a.html", "a.svg", "%2e%2e/a.gif"] {
        assert_eq!(local_image_url(&format!("file:///{base}/{raw}")), None);
    }
    for raw in ["../a.png", "a.png/", "a.png#b.png", "a.png?b.png", "a.png.txt", "a%ZZ.png", "a%FF.png", "%1B.png", "%C2%9C.png", "a\x07b.png", "a\\b.png"] {
        assert_eq!(local_image_url(&format!("file:///{base}/{raw}")), None);
    }
    for prefix in ["https://", "file://other/", "file://localhost:1/", "file:////", "file:///%2f", "file:/"] {
        assert_eq!(local_image_url(&format!("{prefix}{base}/a.png")), None);
    }
    assert_eq!(local_image_url(&format!("file:///{base}/{}.png", "a".repeat(4096))), None);
}

/// The local cache key in an OSC 8 web button.
pub fn web_key(link: &str) -> Option<&str> {
    let key = link.strip_prefix("slt-web:")?;
    let key = if let Some((base, fragment)) = key.split_once('#') {
        if inline_height(fragment).is_none() {
            web_row(fragment)?;
        }
        base
    } else {
        key
    };
    let (id, kind) = key.split_once('.')?;
    (id.len() == 24 && id.bytes().all(|c| c.is_ascii_alphanumeric()) && matches!(kind, "html" | "url" | "wait")).then_some(key)
}

/// A single-line web anchor. Zero asks the viewer for half a pane.
pub fn inline_height(fragment: &str) -> Option<usize> {
    if fragment == "inline" {
        return Some(0);
    }
    web_row(&format!("0/{}", fragment.strip_prefix("inline/")?)).map(|(_, rows)| rows)
}

/// The row number (from zero) and height of an inline web document.
/// Only decimal digits can pass through a terminal relay.
pub fn web_row(fragment: &str) -> Option<(usize, usize)> {
    let (row, height) = fragment.split_once('/')?;
    let number = |s: &str| if s.len() <= 2 && s.bytes().all(|c| c.is_ascii_digit()) { s.parse::<usize>().ok() } else { None };
    let (row, height) = (number(row)?, number(height)?);
    ((4..=80).contains(&height) && row < height).then_some((row, height))
}

#[test]
fn a_web_row_is_bounded_and_preserves_its_local_key() {
    let key = "abcdefghijklmnopqrstuvwx.html";
    let link = format!("slt-web:{key}");
    assert_eq!(web_key(&link), Some(key));
    assert_eq!(web_key(&format!("{link}#79/80")), Some(key));
    for fragment in ["inline", "inline/4", "inline/80"] {
        assert_eq!(web_key(&format!("{link}#{fragment}")), Some(key));
    }
    for fragment in ["inline/3", "inline/81", "inline/", "inline/4#", "0/0", "4/4", "1/81", "1/4#", "1/4\x07", "+1/4", "-1/4", "2/1/4", "../4"] {
        assert!(web_key(&format!("{link}#{fragment}")).is_none());
    }
}
