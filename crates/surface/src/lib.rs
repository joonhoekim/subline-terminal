//! Interaction with one terminal screen. Hosts supply events and cell coordinates,
//! send the resulting bytes, draw the selection and own the system clipboard.

pub mod boxes;
pub mod decoration;
pub mod font;
pub mod glyphs;
pub mod hidden;
pub mod keys;
pub mod mouse;
pub mod palette;
pub mod picture;
pub mod scroll;
pub mod selection;
