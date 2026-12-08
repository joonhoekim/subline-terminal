//! What the daemon and its clients say to each other: messages, each a little-endian u32
//! length and then postcard, over a Unix socket that outlives the login session.

pub mod compat;
mod daemon;
mod frame;
pub mod image;
mod integration;
pub mod layout;
mod msg;
mod process;

#[cfg(unix)]
pub use std::os::unix::net::{UnixListener as Listener, UnixStream as Stream};
#[cfg(windows)]
pub use uds_windows::{UnixListener as Listener, UnixStream as Stream};

pub use daemon::*;
pub use frame::*;
pub use integration::*;
pub use layout::Layout;
pub use msg::*;
pub use process::*;

/// Bumped whenever a message changes; a client and a daemon of other versions do not talk.
pub const VERSION: u32 = 31;
