//! The daemon run as it is: sessions made, shown, left and taken up again. The shell is sh, on
//! Windows cmd (PowerShell where its integration is what is tried), each with the prompt `$ `.
//!
//! A file for each thing the tests are about; what they share is in `helpers`.

mod helpers;

#[cfg(unix)]
mod answers;
mod attach;
#[cfg(unix)]
mod awake;
mod beside;
mod bytes;
mod commands;
#[cfg(unix)]
mod hot_restart;
mod layouts;
mod lifecycle;
mod list;
mod locks;
mod messages;
mod permissions;
mod pictures;
#[cfg(unix)]
mod prompts;
#[cfg(unix)]
mod push;
#[cfg(unix)]
mod respawn;
#[cfg(unix)]
mod returning;
mod screen;
mod shell;
mod states;
mod tree;
mod windows;
