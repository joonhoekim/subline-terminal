//! The macOS terminal can own its window or share a host's window and event loop.

pub mod web;

#[cfg(target_os = "macos")]
mod attachment;

#[cfg(target_os = "macos")]
#[path = "platform/macos/mod.rs"]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{Embedded, run};
