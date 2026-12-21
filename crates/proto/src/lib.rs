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
mod wire;

/// The program that puts the text in its input box aside at Ctrl+S and brings it back once
/// the next text is sent: Claude Code, by its program's name.
pub const PARKS_DRAFTS: &str = "claude";

pub use wire::{
    AGENTS, Act, Activity, Agent, Cell, Color, Colors, Command, Cursor, CursorShape, Exit, IMAGE_CELL, ImageRef, Listener, LockInfo, Locker, Match,
    MessageKind, Modes, Notice, Progress, ProgressKind, RESET, Redrawn, Request, Rgb, Rows, SavedLayout, Screen, SessionId, SessionInfo, SessionLock, Size,
    Status, Stream, TAIL_LINES, Target, Teller, Telling, Ticket, Told, VERSION, compat, flags, image, kitty, layout, read, write,
};

/// The local cache key in an OSC 8 web button. A relay can pass just these links
/// through without copying arbitrary escape sequences from a session.
pub fn web_key(link: &str) -> Option<&str> {
    let key = link.strip_prefix("slt-web:")?;
    let (id, kind) = key.split_once('.')?;
    (id.len() == 24 && id.bytes().all(|c| c.is_ascii_alphanumeric()) && matches!(kind, "html" | "url")).then_some(key)
}
