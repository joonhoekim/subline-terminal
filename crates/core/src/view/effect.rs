//! What the view asks of the window it is in, what the window's system can do for it, and the
//! pointer's input as the window tells it.

use std::{path::PathBuf, time::Duration};

use subline_terminal_proto as proto;

use super::ConnId;
use crate::{mouse, palette::Rgb};

/// Where pasted text comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteSource {
    Clipboard,
    /// What was last selected anywhere (X11's and Wayland's primary selection).
    Primary,
}

/// What the window's system does for the view, which the view does itself where it does not.
#[derive(Default)]
pub struct Abilities {
    pub primary: Primary,
}

/// Where what was last selected is kept for a middle click to paste.
#[derive(Default)]
pub enum Primary {
    /// The system has a primary selection: the window sets it (`Effect::Primary`) and reads it
    /// (`Effect::Paste`).
    #[default]
    System,
    /// The system has none: the view keeps the text and pastes it, and the window hears of
    /// neither.
    Kept(Kept),
}

/// The text last selected, which the windows given the same one share.
#[derive(Clone, Default)]
pub struct Kept(pub(super) std::rc::Rc<std::cell::RefCell<Option<String>>>);

/// What the view asks of the window it is in.
#[derive(Debug)]
pub enum Effect {
    /// Something shown changed: a frame when the next one may be drawn.
    Redraw,
    Title(String),
    Clipboard(String),
    Primary(String),
    /// Read it, then hand the text to `View::paste`.
    Paste(PasteSource),
    /// A link or a file, in what the desktop opens it with.
    Open(String),
    /// A web button activated by the user. The window resolves its local cache key.
    Web(String),
    /// A link or a file, in the program setting `setting` names for it: `words` are the program
    /// and its arguments, run by `window::open_with`; what kept it from starting goes to
    /// `View::failed`.
    Run {
        setting: &'static str,
        words: Vec<String>,
    },
    /// A notification, of session `session` (its name too) when it is one's: a click on it goes
    /// to `View::notification_clicked`.
    Notify {
        title: String,
        body: String,
        session: Option<(proto::SessionId, String)>,
    },
    /// This window comes to the front, with the token the desktop gave for it when there is one.
    Activate(Option<String>),
    /// Where the cursor is (logical x, y, width, height), for the input method's candidates.
    ImeCursor((i32, i32, i32, i32)),
    /// The input method drops what it composes: the view took it as typed, into the pane that
    /// had the keys.
    DiscardComposing,
    /// The title bar was pressed: the window moves with the pointer.
    MoveWindow,
    /// The view is done: the window closes.
    Close,
    /// The colours a frame the system draws around the window takes: at first, and when they
    /// change.
    Colors {
        background: Rgb,
        foreground: Rgb,
    },
    /// Whether the view draws a topbar, which a window may make its title bar
    /// (`View::set_title_lead`): at first, and when it changes.
    Topbar(bool),
    /// Another window: `subline-terminal ARGS`, in `cwd`, with the desktop's token to come to
    /// the front (`Effect::Activate`).
    NewWindow {
        args: Vec<String>,
        cwd: Option<PathBuf>,
        token: Option<String>,
    },
    /// A window on another machine's daemon, reached already (`subline-terminal remote HOST`),
    /// or with none, on this machine's (`window::machine_window`).
    OpenMachine(Option<String>),
    /// This program was installed anew: its new file takes the window's place with these
    /// arguments. When that fails, `View::reconnect`.
    Become(PathBuf, Vec<String>),
    /// The daemon's notices to come from this connection: read (`window::listen`) and handed to
    /// `View::heard` with its id, its end too.
    Listen(ConnId, proto::Stream),
    /// Another font: the glyphs drawn are no longer right.
    ForgetGlyphs,
    /// The buffer's size changed: the size or the scale.
    Resized,
    /// The keys or the language changed: a menu bar the platform keeps says them anew.
    Menu,
    /// The pointer's shape over the window from now on.
    Pointer(PointerShape),
    /// Session `name`, which the view goes to, is shown in another window: that window, when this
    /// process has it (`View::reveal`), is brought to the front; else `View::open_in_this_window`.
    Raise(String),
    /// `View::hold_elapsed(id, hold)` after this long: a finger resting, the pointer on a topbar
    /// button, the keys sizing the panes resting, or the next activity frame.
    Hold {
        id: i32,
        hold: u64,
        after: Duration,
    },
}

/// What the pointer looks like: the platform's usual one, or one that says a press here drags
/// a line across (between columns) or up and down (between rows).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PointerShape {
    #[default]
    Usual,
    Columns,
    Rows,
}

/// The pointer's input at a point.
#[derive(Debug, Clone, Copy)]
pub enum Pointer {
    /// A button the terminal knows of, or another (`None`).
    Press(Option<mouse::Button>),
    Motion,
    Release(Option<mouse::Button>),
    /// It came onto the window.
    Over,
    Leave,
    /// Turned: logical pixels across and down, and whole notches of a wheel.
    Axis {
        horizontal: f64,
        vertical: f64,
        discrete: i32,
    },
}
