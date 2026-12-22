//! The window run as it is, in a headless subline, driven by real input.
//!
//! A file for each thing the tests are about; what they share is in `helpers`, the subline
//! they run in and the windows opened in it are `rig`, and a session bus is `bus`.

#![cfg(unix)]

mod bus;
mod helpers;
mod rig;

mod appearance;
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
