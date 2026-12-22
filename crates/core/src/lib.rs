//! The part of subline-terminal's window that no window system has a hand in.
//!
//! A [`view::View`] is one window's state: the panes and the sessions they show, scrolling,
//! selection, the session list, the settings' pages. A platform's window hands it what happened
//! (a key, the pointer, a finger, a notice from the daemon), does what it asks in return
//! ([`view::Effect`]: set the title, read the clipboard, open another window), and draws the
//! frame it builds ([`scene::Frame`]: rectangles and glyphs in buffer pixels). What every
//! platform's window does the same way around its view is in [`window`].
//!
//! The rest is what the view is made of and what the commands without a window share with it:
//! the settings file ([`config`]), the keys ([`keys`], [`bindings`]), the words in each language
//! ([`lang`]), the shell's prompt ([`prompt`]), what a session does ([`activity`]), the words
//! a window is opened with ([`start`]), the options of a command line ([`options`]), and the
//! sessions as a tree ([`tree`]).

pub mod activity;
pub mod bindings;
pub mod config;
use subline_terminal_surface::hidden;
pub use subline_terminal_surface::{keys, mouse};
pub mod lang;
pub mod opener;
pub mod options;
pub mod palette;
pub mod prompt;
pub mod scene;
pub mod start;
pub mod tree;
pub mod view;
pub mod window;
pub mod worktree;

mod boxes;
mod choice;
mod color_themes;
mod command_palette;
mod context_menu;
mod edition;
mod find;
mod font;
mod help;
mod hints;
pub mod machines;
mod panes;
mod picker;
mod picture;
pub use picture::{DecodedImage, MAX_IMAGE_BYTES, decode_image};
mod rect;
use subline_terminal_proto::links;
use subline_terminal_surface::scroll;
mod scrollbar;
use subline_terminal_surface::selection;
mod settings;
mod style;
mod tui;
