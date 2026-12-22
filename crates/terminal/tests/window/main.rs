//! The window run as it is, in a headless subline, driven by real input.
//!
//! A file for each thing the tests are about; what they share is in `helpers`, and the subline
//! they run in and the windows opened in it are `rig`.

#![cfg(unix)]

mod helpers;
mod rig;

mod bars;
mod drawing;
mod find;
mod hot_restart;
mod magnify;
mod notifications;
mod panes;
mod programs;
mod prompts;
mod remote;
mod scroll;
mod selection;
mod session;
mod settings;
mod sidebar;
mod web;
