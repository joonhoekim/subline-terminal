//! The command line without a window: sessions made, listed and ended from a shell.
//!
//! A file for each command or group of commands; what the tests share is in `helpers`.

mod helpers;

mod beside;
mod daemon;
#[cfg(unix)]
mod events;
#[cfg(unix)]
mod examples;
#[cfg(unix)]
mod here;
#[cfg(unix)]
mod locks;
mod sessions;
mod skill;
#[cfg(unix)]
mod status;
#[cfg(unix)]
mod tmux;
