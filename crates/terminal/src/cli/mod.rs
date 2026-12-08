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
