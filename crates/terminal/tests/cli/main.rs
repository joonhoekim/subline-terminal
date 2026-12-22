//! The command line without a window: sessions made, listed and ended from a shell.
//!
//! A file for each command or group of commands; what the tests share is in `helpers`.

mod helpers;

mod beside;
#[cfg(unix)]
mod capture;
mod config;
mod daemon;
#[cfg(unix)]
mod drafts;
#[cfg(unix)]
mod events;
#[cfg(unix)]
mod examples;
mod exec;
#[cfg(unix)]
mod here;
#[cfg(unix)]
mod hook;
mod image;
#[cfg(unix)]
mod locks;
mod logs;
#[cfg(unix)]
mod messages;
mod msg;
#[cfg(unix)]
mod permissions;
#[cfg(unix)]
mod push;
#[cfg(unix)]
mod remote;
#[cfg(unix)]
mod screen_json;
#[cfg(unix)]
mod send;
#[cfg(unix)]
mod serve;
mod sessions;
mod skill;
#[cfg(unix)]
mod ssh;
#[cfg(unix)]
mod status;
mod targets;
#[cfg(unix)]
mod tmux;
mod usage;
#[cfg(unix)]
mod wait;
mod web;
mod windows;
