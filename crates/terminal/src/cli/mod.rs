//! The commands that open no window: they ask the daemon, print, and end.

pub mod beside;
pub mod config;
pub mod here;
pub mod hook;
pub mod prompt;
pub mod sessions;
pub mod status;
#[cfg(unix)]
pub mod tmux;

use subline_terminal_proto::{self as proto, env::SessionEnv};

/// A connection for a command that starts no session: it tells the daemon no settings of its
/// own.
fn connect() -> std::io::Result<proto::Stream> {
    proto::client::connect(&SessionEnv::default())
}

/// What the sessions a command starts take from the settings.
fn session_env() -> SessionEnv {
    subline_terminal_core::config::Config::load().0.session_env()
}
