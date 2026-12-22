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
//! - [`program`]: a command line as its words and a program found on PATH, by the one rule both
//!   sides read the settings' and the requests' commands with;
//! - [`shell_integration`]: the scripts the daemon gives the shells it starts, which the command
//!   line also prints.

pub mod activity;
pub mod client;
pub mod env;
pub mod names;
pub mod paths;
pub mod program;
pub mod relay;
pub mod remote;
pub mod shell_integration;
pub mod web_wait;
mod wire;

/// The program that puts the text in its input box aside at Ctrl+S and brings it back once
/// the next text is sent: Claude Code, by its program's name.
pub const PARKS_DRAFTS: &str = "claude";

pub use wire::{
    AGENTS, Act, Activity, Agent, Cell, Color, Colors, Command, Cursor, CursorShape, Exit, IMAGE_CELL, ImageRef, Listener, LockInfo, Locker, Match,
    MessageKind, Modes, Notice, Progress, ProgressKind, RESET, Redrawn, Request, Rgb, Rows, SavedLayout, Screen, SessionId, SessionInfo, SessionLock, Size,
    Status, Stream, TAIL_LINES, Target, Teller, Telling, Ticket, Told, VERSION, compat, flags, image, kitty, layout, read, write,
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

/// The local cache key in an OSC 8 web button. A relay can pass just these links
/// through without copying arbitrary escape sequences from a session.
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
