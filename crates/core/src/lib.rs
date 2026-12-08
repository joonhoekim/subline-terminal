//! The part of subline-terminal's window that no window system has a hand in.
//!
//! A [`view::View`] is one window's state: the panes and the sessions they show, scrolling,
//! selection, the session list, the settings' pages. A platform's window hands it what happened
//! (a key, the pointer, a finger, a notice from the daemon), does what it asks in return
//! ([`view::Effect`]: set the title, read the clipboard, open another window), and draws the
//! frame it builds ([`scene::Frame`]: rectangles and glyphs in buffer pixels).
//!
//! The rest is what the view is made of and what the commands without a window share with it:
//! the settings file ([`config`]), the keys ([`keys`], [`bindings`]), the words in each language
//! ([`lang`]), the shell's prompt ([`prompt`]), what a session does ([`activity`]), and the
//! words a window is opened with ([`start`]).

pub mod activity;
pub mod bindings;
pub mod boxes;
pub mod commands;
pub mod config;
pub mod find;
pub mod font;
pub mod help;
pub mod hints;
pub mod keys;
pub mod lang;
pub mod links;
pub mod menu;
pub mod mouse;
pub mod opener;
pub mod palette;
pub mod panes;
pub mod picker;
pub mod picture;
pub mod prompt;
pub mod scene;
pub mod schemes;
pub mod scroll;
pub mod scrollbar;
pub mod selection;
pub mod settings;
pub mod start;
pub mod tui;
pub mod view;
pub mod worktree;
