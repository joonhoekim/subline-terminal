//! The protocol: the messages a client and the daemon send each other, each a little-endian u32
//! length and then postcard, over a Unix socket.
//!
//! A client sends [`Request`]s and the daemon [`Notice`]s. What changes a message changes
//! [`VERSION`]; what two versions still share is in [`compat`].

mod colors;
pub mod compat;
mod frame;
pub mod image;
pub mod layout;
mod lock;
mod notice;
mod permission;
mod request;
mod screen;
mod session;

#[cfg(unix)]
pub use std::os::unix::net::{UnixListener as Listener, UnixStream as Stream};
#[cfg(windows)]
pub use uds_windows::{UnixListener as Listener, UnixStream as Stream};

pub use colors::{Colors, Rgb};
pub use frame::{read, write};
pub use layout::SavedLayout;
pub use lock::{LockInfo, Locker, SessionLock};
pub use notice::{Command, Found, Match, MessageKind, Notice, Pushed, RESET, Redrawn, Unfound, WindowInfo};
pub use permission::{Choice, Decision, Over, PERMISSION_MS, Pending, Permission, Question};
pub use request::{Act, FindBy, Presence, Request, Target};
pub use screen::{Cell, Color, Cursor, CursorShape, IMAGE_CELL, ImageRef, Modes, Rows, Screen, Size, flags, kitty};
pub use session::{AGENTS, Activity, Agent, Exit, Progress, ProgressKind, SessionId, SessionInfo, Status, TAIL_LINES, Teller, Telling, Ticket, Told};

/// Bumped whenever a message changes: a client and a daemon of other versions say no more to
/// each other than [`compat`] has.
pub const VERSION: u32 = 47;
