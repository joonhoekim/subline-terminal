//! What the terminal does with keys of its own, and the key combinations that do it: the
//! defaults, changed or turned off in `[keys]`.

use std::collections::HashMap;

use crate::keys::{Keysym, Modifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Copy,
    CopyWithoutIndent,
    SendSelection,
    Paste,
    FontBigger,
    FontSmaller,
    FontReset,
    NewWindow,
    CloseWindow,
    RenameSession,
    ScrollPageUp,
    ScrollPageDown,
    ScrollTop,
    ScrollBottom,
    LineStart,
    LineEnd,
    WordBack,
    WordForward,
    DeleteToLineStart,
    DeleteToLineEnd,
    DeleteWordForward,
    ClearHistory,
    SelectAll,
    OpenConfig,
    Find,
    PreviousCommand,
    NextCommand,
    CopyOutput,
    ToggleWrap,
    Sessions,
    Sidebar,
    NextSession,
    PreviousSession,
    NewSession,
    NewSessionIn,
    /// The nth session of the list, from 1.
    GoTo(u8),
    Palette,
    /// The remote dialog: a window on another machine's daemon.
    Remote,
    History,
    EndSession,
    NextWaiting,
    LastSession,
    OpenOutput,
    OpenScrollback,
    Hints,
    SelectMode,
    Split,
    SplitRight,
    SplitDown,
    SplitLeft,
    SplitUp,
    FocusLeft,
    FocusRight,
    FocusUp,
    FocusDown,
    NextPane,
    PreviousPane,
    PromotePane,
    MovePaneLeft,
    MovePaneRight,
    MovePaneUp,
    MovePaneDown,
    ResizePanes,
    EqualizePanes,
    RetilePanes,
    ArrangePanes,
    TransposePanes,
    ZoomPane,
    FoldPane,
    FoldPanes,
    ViewPanes,
    ClosePane,
    PaneToWindow,
    Help,
    MoveSessionUp,
    MoveSessionDown,
    ResetTerminal,
    MuteSession,
    CopySessionName,
    CopySessionId,
    CopyContext,
    NewOutput,
}

impl Action {
    /// Moving between panes, their sizes and places, and one alone: the terminal takes these
    /// keys only in a window of more than one pane, and leaves them to the program otherwise.
    pub(crate) fn of_panes(self) -> bool {
        matches!(
            self,
            Self::FocusLeft
                | Self::FocusRight
                | Self::FocusUp
                | Self::FocusDown
                | Self::NextPane
                | Self::PreviousPane
                | Self::PromotePane
                | Self::MovePaneLeft
                | Self::MovePaneRight
                | Self::MovePaneUp
                | Self::MovePaneDown
                | Self::ResizePanes
                | Self::EqualizePanes
                | Self::RetilePanes
                | Self::ArrangePanes
                | Self::TransposePanes
                | Self::ZoomPane
                | Self::FoldPane
                | Self::FoldPanes
                | Self::ViewPanes
        )
    }
}

/// What a key does on one of the terminal's own screens, while that screen has the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Local {
    ListNew,
    ListRename,
    ListEnd,
    ListEndOthers,
    ListOpenWindow,
    ListOpenBeside,
    SettingsDefault,
    SettingsOff,
    SettingsPreview,
    SettingsAllFonts,
    SettingsSessions,
    SettingsThemeCopy,
    SettingsThemeRename,
    SettingsClashes,
    SettingsColorUp,
    SettingsColorDown,
    SettingsColorLess,
    SettingsColorMore,
    HistoryCopy,
    HistoryCopyCommand,
    HistoryCopyBoth,
    HistoryInsert,
    FindOlder,
    FindNewer,
    FindRegex,
    FindCase,
    ResizeLeft,
    ResizeRight,
    ResizeUp,
    ResizeDown,
    ResizeMoveLeft,
    ResizeMoveRight,
    ResizeMoveUp,
    ResizeMoveDown,
    ResizePromote,
    ResizeEqualize,
}

/// The screen a [`Local`] key is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    List,
    Settings,
    /// While a colour is chosen on the settings page's bars.
    Color,
    History,
    Find,
    /// While the keys size and place the panes (`resize-panes`).
    Resize,
}

impl Local {
    pub(crate) fn place(self) -> Place {
        match self {
            Local::ListNew | Local::ListRename | Local::ListEnd | Local::ListEndOthers | Local::ListOpenWindow | Local::ListOpenBeside => Place::List,
            Local::SettingsDefault
            | Local::SettingsOff
            | Local::SettingsPreview
            | Local::SettingsAllFonts
            | Local::SettingsSessions
            | Local::SettingsThemeCopy
            | Local::SettingsThemeRename
            | Local::SettingsClashes => Place::Settings,
            Local::SettingsColorUp | Local::SettingsColorDown | Local::SettingsColorLess | Local::SettingsColorMore => Place::Color,
            Local::HistoryCopy | Local::HistoryCopyCommand | Local::HistoryCopyBoth | Local::HistoryInsert => Place::History,
            Local::FindOlder | Local::FindNewer | Local::FindRegex | Local::FindCase => Place::Find,
            Local::ResizeLeft
            | Local::ResizeRight
            | Local::ResizeUp
            | Local::ResizeDown
            | Local::ResizeMoveLeft
            | Local::ResizeMoveRight
            | Local::ResizeMoveUp
            | Local::ResizeMoveDown
            | Local::ResizePromote
            | Local::ResizeEqualize => Place::Resize,
        }
    }
}

/// What keys are listed under, on the help page and in the settings' keys, in their order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Category {
    Sessions,
    List,
    Panes,
    Screen,
    Selection,
    History,
    Line,
    Window,
    Settings,
}

impl Category {
    pub(crate) const ALL: [Self; 9] =
        [Self::Sessions, Self::List, Self::Panes, Self::Screen, Self::Selection, Self::History, Self::Line, Self::Window, Self::Settings];

    /// What it is called in the screens' language.
    pub(crate) fn name(self) -> &'static str {
        let t = crate::lang::t();
        match self {
            Self::Sessions => t.keys_sessions,
            Self::List => t.keys_list,
            Self::Panes => t.keys_panes,
            Self::Screen => t.keys_screen,
            Self::Selection => t.keys_selection,
            Self::History => t.keys_history,
            Self::Line => t.keys_line,
            Self::Window => t.keys_window,
            Self::Settings => t.keys_settings,
        }
    }

    /// The category of the key named `name` in `[keys]`.
    pub(crate) fn of(name: &str) -> Option<Self> {
        let action = ACTIONS.iter().find(|b| b.name == name).map(|b| b.action.category());
        action.or_else(|| LOCALS.iter().find(|b| b.name == name).map(|b| b.action.category()))
    }
}

impl Action {
    /// Whether it does nothing without the daemon: what it does is asked of it, or typed.
    pub(crate) fn of_daemon(self) -> bool {
        use Action::*;
        match self {
            NewWindow | NewSessionIn | SelectMode | SendSelection | ToggleWrap | ClearHistory | Find | OpenScrollback | EndSession | RenameSession | MoveSessionUp
            | MoveSessionDown | Split | SplitRight | SplitLeft | SplitDown | SplitUp | ViewPanes | PaneToWindow | ResetTerminal | MuteSession | CopyContext => {
                true
            }
            _ => matches!(self.category(), Category::History | Category::Line),
        }
    }

    pub(crate) fn category(self) -> Category {
        use Action::*;
        match self {
            NewSession | NewSessionIn | Sessions | NextSession | PreviousSession | GoTo(_) | LastSession | NextWaiting | RenameSession | EndSession | MoveSessionUp
            | MoveSessionDown | Sidebar | MuteSession | CopySessionName | CopySessionId => Category::Sessions,
            Split | SplitRight | SplitDown | SplitLeft | SplitUp | FocusLeft | FocusRight | FocusUp | FocusDown | NextPane | PreviousPane | PromotePane
            | MovePaneLeft | MovePaneRight | MovePaneUp | MovePaneDown | ResizePanes | EqualizePanes | RetilePanes | ArrangePanes | TransposePanes
            | ZoomPane | FoldPane | FoldPanes | ViewPanes | ClosePane | PaneToWindow => Category::Panes,
            ScrollPageUp | ScrollPageDown | ScrollTop | ScrollBottom | ToggleWrap | ClearHistory | Find | Hints | OpenScrollback | NewOutput
            | ResetTerminal => Category::Screen,
            Copy | CopyWithoutIndent | CopyContext | SendSelection | Paste | SelectAll | SelectMode => Category::Selection,
            History | PreviousCommand | NextCommand | CopyOutput | OpenOutput => Category::History,
            LineStart | LineEnd | WordBack | WordForward | DeleteToLineStart | DeleteToLineEnd | DeleteWordForward => Category::Line,
            NewWindow | CloseWindow | FontBigger | FontSmaller | FontReset | Palette | Remote | OpenConfig | Help => Category::Window,
        }
    }
}

impl Local {
    /// A screen's keys are in the category of what opens the screen.
    pub(crate) fn category(self) -> Category {
        match self.place() {
            Place::List => Category::List,
            Place::Settings | Place::Color => Category::Settings,
            Place::History => Category::History,
            Place::Find => Category::Screen,
            Place::Resize => Category::Panes,
        }
    }
}

/// A key in `[keys]`: what it does, its name there, what the screens say it does, and its keys
/// unless the file says.
#[derive(Debug, Clone, Copy)]
pub struct Binding<T> {
    pub action: T,
    pub(crate) name: &'static str,
    pub(crate) about: &'static str,
    keys: &'static [&'static str],
    /// The keys with Cmd that macOS has beside `keys`, as its apps have them.
    cmd: &'static [&'static str],
}

impl<T: Copy> Binding<T> {
    const fn new(action: T, name: &'static str, about: &'static str, keys: &'static [&'static str]) -> Self {
        Self { action, name, about, keys, cmd: &[] }
    }

    const fn cmd(self, cmd: &'static [&'static str]) -> Self {
        Self { cmd, ..self }
    }

    /// Its keys unless the file says: on macOS those with Cmd after the others.
    pub(crate) fn keys(&self) -> impl Iterator<Item = &'static str> + use<T> {
        let cmd = if cfg!(target_os = "macos") { self.cmd } else { &[] };
        self.keys.iter().chain(cmd).copied()
    }
}

/// Each screen's key by its name in `[keys]`, what it does, and its keys unless the file says.
/// The keys that move about a list and edit its line (the arrows, Enter, Esc, Backspace, Tab)
/// are not here: they are the same on every screen.
pub(crate) const LOCALS: &[Binding<Local>] = &[
    Binding::new(Local::ListNew, "list-new", "While the sessions have the keys: starts a new session, named as what is searched", &["Ctrl+N"]),
    Binding::new(Local::ListRename, "list-rename", "While the sessions have the keys: renames the session chosen", &["Ctrl+R"]),
    Binding::new(
        Local::ListEnd,
        "list-end",
        "While the sessions have the keys: ends the session chosen, pressed twice; clears one that ended away",
        &["Ctrl+X", "Delete"],
    ),
    Binding::new(Local::ListEndOthers, "list-end-others", "While the sessions have the keys: ends every session but the window's, pressed twice", &["Ctrl+D"]),
    Binding::new(
        Local::ListOpenWindow,
        "list-open-window",
        "While the sessions have the keys: shows the session chosen in a new window, or those marked in one",
        &["Shift+Enter"],
    ),
    Binding::new(
        Local::ListOpenBeside,
        "list-open-beside",
        "While the sessions have the keys: shows the session chosen in a new pane of this window",
        &["Ctrl+Enter"],
    ),
    Binding::new(
        Local::SettingsClashes,
        "settings-conflicts",
        "In the settings: lists only the keys that share a combination with another, or every setting again",
        &["Ctrl+K"],
    ),
    Binding::new(
        Local::SettingsDefault,
        "settings-default",
        "In the settings: puts the default back; in their color themes, removes the theme chosen, one of your own, pressed twice",
        &["Delete"],
    ),
    Binding::new(
        Local::SettingsOff,
        "settings-off",
        "In the settings: turns the key chosen off; in their color themes, removes the theme chosen, one of your own, pressed twice",
        &["Ctrl+X"],
    ),
    Binding::new(
        Local::SettingsPreview,
        "settings-preview",
        "In the settings' color themes: the window following the choice, or not (P does the same while nothing is searched)",
        &["Ctrl+P"],
    ),
    Binding::new(
        Local::SettingsAllFonts,
        "settings-all-fonts",
        "In the settings' fonts: every family, or those of one width (A does the same while nothing is searched)",
        &["Ctrl+A"],
    ),
    Binding::new(Local::SettingsSessions, "settings-sessions", "In the settings: leaves them for the sessions", &["Ctrl+Tab", "Ctrl+PageUp", "Ctrl+PageDown"]),
    Binding::new(
        Local::SettingsThemeCopy,
        "settings-theme-copy",
        "In the settings' color themes: makes a theme of your own from the one chosen, under a name typed",
        &["Ctrl+D"],
    ),
    Binding::new(Local::SettingsThemeRename, "settings-theme-rename", "In the settings' color themes: renames the theme chosen, one of your own", &["Ctrl+R"]),
    Binding::new(Local::SettingsColorUp, "settings-color-up", "While choosing a color in the settings: the bar above (lightness, chroma, hue)", &["Up"]),
    Binding::new(Local::SettingsColorDown, "settings-color-down", "While choosing a color in the settings: the bar below", &["Down"]),
    Binding::new(
        Local::SettingsColorLess,
        "settings-color-less",
        "While choosing a color in the settings: moves the bar chosen a small step to the left; with Shift five steps",
        &["Left"],
    ),
    Binding::new(Local::SettingsColorMore, "settings-color-more", "While choosing a color in the settings: moves it to the right", &["Right"]),
    Binding::new(Local::HistoryCopy, "history-copy", "In the command history: copies the output of the command chosen", &["Ctrl+C"]).cmd(&["Cmd+C"]),
    Binding::new(Local::HistoryCopyCommand, "history-copy-command", "In the command history: copies the command chosen, as it was typed", &["Ctrl+Y"]),
    Binding::new(
        Local::HistoryCopyBoth,
        "history-copy-both",
        "In the command history: copies the command chosen after a $ and its output under it",
        &["Ctrl+B"],
    ),
    Binding::new(
        Local::HistoryInsert,
        "history-insert",
        "In the command history: types the command chosen at the prompt without running it (while the shell is in front)",
        &["Ctrl+Enter"],
    ),
    Binding::new(Local::FindOlder, "find-older", "While finding: goes to the match before, the older", &["Enter"]),
    Binding::new(Local::FindNewer, "find-newer", "While finding: goes to the match after, the newer", &["Shift+Enter"]),
    Binding::new(Local::FindRegex, "find-regex", "While finding: takes what is typed for a regular expression, or for words again", &["Ctrl+R"]),
    Binding::new(
        Local::FindCase,
        "find-case",
        "While finding: matches the case as typed, or either case again where only small letters are typed",
        &["Ctrl+S"],
    ),
    Binding::new(
        Local::ResizeLeft,
        "resize-left",
        "While resizing the panes: moves the focused pane's right border, or its left one when it has none, to the left; with Shift four times as far",
        &["Left"],
    ),
    Binding::new(Local::ResizeRight, "resize-right", "While resizing the panes: moves that border to the right", &["Right"]),
    Binding::new(
        Local::ResizeUp,
        "resize-up",
        "While resizing the panes: moves the focused pane's bottom border, or its top one when it has none, up; with Shift four times as far",
        &["Up"],
    ),
    Binding::new(Local::ResizeDown, "resize-down", "While resizing the panes: moves that border down", &["Down"]),
    Binding::new(
        Local::ResizeMoveLeft,
        "resize-move-left",
        "While resizing the panes: swaps the focused pane with the pane at the left, as move-pane-left",
        &["Ctrl+Left"],
    ),
    Binding::new(Local::ResizeMoveRight, "resize-move-right", "While resizing the panes: swaps it with the pane at the right", &["Ctrl+Right"]),
    Binding::new(Local::ResizeMoveUp, "resize-move-up", "While resizing the panes: swaps it with the pane above", &["Ctrl+Up"]),
    Binding::new(Local::ResizeMoveDown, "resize-move-down", "While resizing the panes: swaps it with the pane below", &["Ctrl+Down"]),
    Binding::new(Local::ResizePromote, "resize-promote", "While resizing the panes: swaps the focused pane and the master, as promote-pane", &["M"]),
    Binding::new(
        Local::ResizeEqualize,
        "resize-equalize",
        "While resizing the panes: makes them even, as equalize-panes (S, the letter of resize-panes's key, evens them and the arrows adjust from there)",
        &["S", "="],
    ),
];

const SPLIT: &str = "Opens a new pane on a new session in the focused pane's folder: arranged by what it shows in auto, at the end of the stack in master-stack, the focused pane halved along its longer side in bsp";
const SPLIT_RIGHT: &str = "Halves the focused pane, a new pane on a new session at its right, whatever the layout";
const SPLIT_DOWN: &str = "Halves the focused pane, a new pane on a new session below it, whatever the layout";
const SPLIT_LEFT: &str = "Halves the focused pane, a new pane on a new session at its left, whatever the layout";
const SPLIT_UP: &str = "Halves the focused pane, a new pane on a new session above it, whatever the layout";
const FOCUS_LEFT: &str = "The keys to the pane at the left, the one that had them last of those there; from the leftmost, to the sessions beside it (in a split window, or with the sessions shown)";
const FOCUS_RIGHT: &str = "The keys to the pane at the right (in a split window); from the sessions, back to the panes";
const FOCUS_UP: &str = "The keys to the pane above (in a split window); in the sessions, the one above chosen";
const FOCUS_DOWN: &str = "The keys to the pane below (in a split window); in the sessions, the one below chosen";
const NEXT_PANE: &str = "The keys to the next pane, left to right and top to bottom (in a split window)";
const PREVIOUS_PANE: &str = "The keys to the pane before (in a split window)";
const PROMOTE_PANE: &str = "Swaps the focused pane and the master, in auto the main pane; the master swaps with the stack's first (in a split window)";
const MOVE_PANE_LEFT: &str = "Swaps the focused pane with the pane at the left, chosen as focus-left chooses it (in a split window)";
const MOVE_PANE_RIGHT: &str = "Swaps the focused pane with the pane at the right (in a split window)";
const MOVE_PANE_UP: &str = "Swaps the focused pane with the pane above (in a split window)";
const MOVE_PANE_DOWN: &str = "Swaps the focused pane with the pane below (in a split window)";
const RESIZE_PANES: &str = "Sizes and places the panes with the keys named resize-…: by default the arrows move the focused pane's border, with Shift four times as far; Ctrl+arrows swap it with the pane there, M with the master, S or = makes the panes even; Esc or Enter ends, and any other key ends without being typed (in a split window)";
const ZOOM_PANE: &str = "Shows the focused pane alone over the terminal area, or every pane again (in a split window)";
const EQUALIZE_PANES: &str = "Makes the panes even (the master takes panes.master)";
const RETILE_PANES: &str = "Lays the panes out in the layout's shape again: in master-stack the first the master, the others the stack, at the side of the master it is at now; in auto as arrange-panes";
const ARRANGE_PANES: &str = "Arranges the panes by what they show, whatever the layout: the main one (the session most of the others are under) at the left, the agents in a grid beside it and the others in a low strip under the grid (in a split window)";
const TRANSPOSE_PANES: &str = "Turns the layout the other way, the sizes kept: panes side by side go one above another, and those one above another side by side. In master-stack the stack at the master's right goes below it, and back (in a split window)";
const FOLD_PANE: &str = "Folds the focused pane to its header once another has the keys, to show again while it has them; or not any more (in a split window)";
const FOLD_PANES: &str = "Folds every pane but the main one (the master, else the focused) to its header, or shows them all again (in a split window)";
const VIEW_PANES: &str = "Folds every pane but the main one, shows their sessions in a new window, and goes on so with the sessions opened and closed beside them; again, shows every pane here (in a split window)";
const CLOSE_PANE: &str = "Closes the focused pane, its session going on; the last pane closes the window";
const MOVE_SESSION_UP: &str = "Moves the session shown, or the one chosen while the sessions have the keys, a place up among the running ones";
const MOVE_SESSION_DOWN: &str = "Moves it a place down";
const HELP: &str = "Shows what the terminal is and its keys over the window";
const PANE_TO_WINDOW: &str = "Shows the focused pane's session in a new window and closes the pane";

const COPY_CONTEXT: &str = "Copies the last 200 rows of the history and the screen as plain text, wrapped lines whole";
const RESET_TERMINAL: &str = "Puts the terminal's modes back after a program ended without doing so: the mouse and the keys are the shell's again, the main screen and the cursor show. The history and what runs stay";
const MUTE_SESSION: &str = "Stops the notifications, bells and states of the session shown and of those under it in the list, or lets them through again. The list goes on showing them";

/// Each action's name in `[keys]`, what it does, and its keys unless the file says. The menu bar
/// tags its items by the place of their row.
#[cfg(target_os = "macos")]
pub const ACTIONS: &[Binding<Action>] = ROWS;
#[cfg(not(target_os = "macos"))]
pub(crate) const ACTIONS: &[Binding<Action>] = ROWS;

const ROWS: &[Binding<Action>] = &[
    Binding::new(Action::Copy, "copy", "Copies the selection", &["Ctrl+Shift+C", "Ctrl+Insert"]).cmd(&["Cmd+C"]),
    Binding::new(Action::CopyWithoutIndent, "copy-without-indent", "Copies the selection without the indentation all its lines share", &[]),
    Binding::new(Action::SendSelection, "send-selection", "Sends the selection to a session chosen in the list: pasted there with the name of the session it is from, without Enter", &[]),
    Binding::new(Action::Paste, "paste", "Pastes the clipboard", &["Ctrl+Shift+V", "Shift+Insert"]).cmd(&["Cmd+V"]),
    Binding::new(Action::FontBigger, "font-bigger", "Makes the text bigger", &["Ctrl+=", "Ctrl++", "Ctrl+Shift+="]).cmd(&["Cmd+=", "Cmd++", "Cmd+Shift+="]),
    Binding::new(Action::FontSmaller, "font-smaller", "Makes the text smaller", &["Ctrl+-", "Ctrl+Shift+-"]).cmd(&["Cmd+-"]),
    Binding::new(Action::FontReset, "font-reset", "Puts the text size back to the settings' size", &["Ctrl+0", "Ctrl+Shift+0"]).cmd(&["Cmd+0"]),
    Binding::new(Action::NewWindow, "new-window", "Opens a window on a new session", &["Ctrl+Shift+N"]).cmd(&["Cmd+N"]),
    Binding::new(Action::Sessions, "sessions", "Gives the sessions beside the terminal the keys, to find and choose one (over the session when they are collapsed); Esc gives them back", &["Ctrl+Shift+L"]).cmd(&["Cmd+L"]),
    Binding::new(Action::CloseWindow, "close-window", "Closes the window; its sessions go on", &[]),
    Binding::new(Action::RenameSession, "rename-session", "Renames the session shown", &["Ctrl+Shift+R"]),
    Binding::new(Action::ScrollPageUp, "scroll-page-up", "Scrolls back a screen (a full-screen program gets the key)", &["Shift+PageUp"]),
    Binding::new(Action::ScrollPageDown, "scroll-page-down", "Scrolls on a screen (a full-screen program gets the key)", &["Shift+PageDown"]),
    Binding::new(Action::ScrollTop, "scroll-top", "Scrolls back to the first line kept (a full-screen program gets the key)", &["Shift+Home"]),
    Binding::new(Action::ScrollBottom, "scroll-bottom", "Scrolls down to the live screen (a full-screen program gets the key)", &["Shift+End"]),
    Binding::new(Action::LineStart, "line-start", "Sends the program Home: the start of the line in a shell", &[]).cmd(&["Cmd+Left"]),
    Binding::new(Action::LineEnd, "line-end", "Sends the program End: the end of the line in a shell", &[]).cmd(&["Cmd+Right"]),
    Binding::new(Action::WordBack, "word-back", "Sends the program Alt+B: a word back in a shell", &[]),
    Binding::new(Action::WordForward, "word-forward", "Sends the program Alt+F: a word on in a shell", &[]),
    Binding::new(Action::DeleteToLineStart, "delete-to-line-start", "Sends the program Ctrl+U: deletes back to the start of the line in a shell", &[]).cmd(&["Cmd+Backspace"]),
    Binding::new(Action::DeleteToLineEnd, "delete-to-line-end", "Sends the program Ctrl+K: deletes on to the end of the line in a shell", &[]).cmd(&["Cmd+Delete"]),
    Binding::new(Action::DeleteWordForward, "delete-word-forward", "Sends the program Alt+D: deletes the word after the cursor in a shell", &[]),
    Binding::new(Action::ClearHistory, "clear-history", "Clears the history and the screen above the prompt (a full-screen program's screen stays)", &["Ctrl+Shift+K"]).cmd(&["Cmd+K"]),
    Binding::new(Action::SelectAll, "select-all", "Selects the whole screen", &["Ctrl+Shift+A"]).cmd(&["Cmd+A"]),
    Binding::new(Action::OpenConfig, "open-config", "Shows the settings over the window, changed in place", &["Ctrl+Shift+,"]).cmd(&["Cmd+,"]),
    Binding::new(Action::Help, "help", HELP, &["Ctrl+Shift+/"]).cmd(&["Cmd+Shift+/"]),
    Binding::new(Action::Find, "find", "Finds text in the history; Esc stops (find-older and find-newer go between what is found)", &["Ctrl+Shift+F"]).cmd(&["Cmd+F"]),
    Binding::new(Action::PreviousCommand, "previous-command", "Scrolls back to the prompt above (the shell marks prompts with OSC 133)", &["Ctrl+Shift+Z"]),
    Binding::new(Action::NextCommand, "next-command", "Scrolls on to the prompt below", &["Ctrl+Shift+X"]),
    Binding::new(Action::ToggleWrap, "toggle-wrap", "Shows long lines whole, to move along sideways, or wrapped again (the program sees no change)", &["Ctrl+Shift+G"]),
    Binding::new(Action::CopyOutput, "copy-output", "Copies the output of the last command shown (the shell marks prompts with OSC 133)", &["Ctrl+Shift+Y"]),
    Binding::new(Action::Sidebar, "sidebar", "Collapses the sessions beside the terminal, the session shown alone, or brings them back", &["Ctrl+Shift+B"]),
    Binding::new(Action::NextSession, "next-session", "Shows the next session of the list here", &["Ctrl+Tab"]),
    Binding::new(Action::PreviousSession, "previous-session", "Shows the session before in the list here", &["Ctrl+Shift+Tab"]),
    Binding::new(Action::NewSession, "new-session", "Starts a new session here, in the session's folder", &["Ctrl+Shift+T", "Ctrl+Shift+`"]),
    Binding::new(Action::NewSessionIn, "new-session-in", "Starts a new session in a folder chosen from a list, on the window's machine", &[]),
    Binding::new(Action::Palette, "palette", "Finds what the terminal does, a session, a setting or a color theme by typing, and does it", &["Ctrl+Shift+P"]).cmd(&["Cmd+Shift+P"]),
    Binding::new(Action::Remote, "remote", "Opens a window on another machine's sessions through ssh, the host chosen or typed", &[]),
    Binding::new(Action::History, "history", "Shows the commands typed in the session over its right side, how each ended and how long it ran (the shell marks them with OSC 133)", &["Ctrl+Shift+H"]).cmd(&["Cmd+Shift+H"]),
    Binding::new(Action::EndSession, "end-session", "Ends the session shown, pressed twice (the sessions ask); the window stays, and one that ended is cleared away", &["Ctrl+Shift+Q"]),
    Binding::new(Action::NextWaiting, "next-waiting", "Shows the next session that waits for you here: one waiting first, else finished or failed, else one that rang, else one with output not seen", &["Ctrl+Shift+J"]).cmd(&["Cmd+J"]),
    Binding::new(Action::LastSession, "last-session", "Shows the session this window showed before here; again, back", &[]),
    Binding::new(Action::OpenOutput, "open-output", "Opens the output of the last command shown in open.file's program, written to a file (in the command history, the output of the command chosen)", &["Ctrl+Shift+O"]),
    Binding::new(Action::OpenScrollback, "open-scrollback", "Opens the whole history and the screen in open.file's program, written to a file", &[]),
    Binding::new(Action::NewOutput, "new-output", "Scrolls to where the output that came while you were away begins, until you type", &[]),
    Binding::new(Action::CopyContext, "copy-context", COPY_CONTEXT, &[]),
    Binding::new(Action::ResetTerminal, "reset-terminal", RESET_TERMINAL, &[]),
    Binding::new(Action::MuteSession, "mute-session", MUTE_SESSION, &[]),
    Binding::new(Action::CopySessionName, "copy-session-name", "Copies the name of the session shown", &[]),
    Binding::new(Action::CopySessionId, "copy-session-id", "Copies the number of the session shown as the commands take it (#12), which stays when it is renamed", &[]),
    Binding::new(Action::Hints, "hints", "Labels every link, path of a file and git hash on the screen with a letter or two: typing them opens the link or file and copies the hash, with Shift copies whichever; any other key stops", &["Ctrl+Shift+E"]).cmd(&["Cmd+Shift+E"]),
    Binding::new(Action::SelectMode, "select-mode", "Selects with the keys: a cursor moves over the screen and the history as vi does (h j k l, w b e, 0 ^ $, g G, H M L, Ctrl+U Ctrl+D), v selects by characters and V by lines, o goes to the other end, y or Enter copies, Esc ends", &["Ctrl+Shift+Space"]),
    Binding::new(Action::Split, "split", SPLIT, &["Ctrl+Shift+D"]),
    Binding::new(Action::SplitRight, "split-right", SPLIT_RIGHT, &[]).cmd(&["Cmd+D"]),
    Binding::new(Action::SplitDown, "split-down", SPLIT_DOWN, &[]).cmd(&["Cmd+Shift+D"]),
    Binding::new(Action::SplitLeft, "split-left", SPLIT_LEFT, &[]),
    Binding::new(Action::SplitUp, "split-up", SPLIT_UP, &[]),
    Binding::new(Action::FocusLeft, "focus-left", FOCUS_LEFT, &["Ctrl+Shift+Left"]),
    Binding::new(Action::FocusRight, "focus-right", FOCUS_RIGHT, &["Ctrl+Shift+Right"]),
    Binding::new(Action::FocusUp, "focus-up", FOCUS_UP, &["Ctrl+Shift+Up"]),
    Binding::new(Action::FocusDown, "focus-down", FOCUS_DOWN, &["Ctrl+Shift+Down"]),
    Binding::new(Action::NextPane, "next-pane", NEXT_PANE, &["Ctrl+Shift+]"]).cmd(&["Cmd+]"]),
    Binding::new(Action::PreviousPane, "previous-pane", PREVIOUS_PANE, &["Ctrl+Shift+["]).cmd(&["Cmd+["]),
    Binding::new(Action::PromotePane, "promote-pane", PROMOTE_PANE, &["Ctrl+Shift+M"]),
    Binding::new(Action::MovePaneLeft, "move-pane-left", MOVE_PANE_LEFT, &[]),
    Binding::new(Action::MovePaneRight, "move-pane-right", MOVE_PANE_RIGHT, &[]),
    Binding::new(Action::MovePaneUp, "move-pane-up", MOVE_PANE_UP, &[]),
    Binding::new(Action::MovePaneDown, "move-pane-down", MOVE_PANE_DOWN, &[]),
    Binding::new(Action::ResizePanes, "resize-panes", RESIZE_PANES, &["Ctrl+Shift+S"]),
    Binding::new(Action::EqualizePanes, "equalize-panes", EQUALIZE_PANES, &[]),
    Binding::new(Action::RetilePanes, "retile-panes", RETILE_PANES, &[]),
    Binding::new(Action::ArrangePanes, "arrange-panes", ARRANGE_PANES, &[]),
    Binding::new(Action::TransposePanes, "transpose-panes", TRANSPOSE_PANES, &[]),
    Binding::new(Action::ZoomPane, "zoom-pane", ZOOM_PANE, &["Ctrl+Shift+Enter"]).cmd(&["Cmd+Shift+Enter"]),
    Binding::new(Action::FoldPane, "fold-pane", FOLD_PANE, &[]),
    Binding::new(Action::FoldPanes, "fold-panes", FOLD_PANES, &["Ctrl+Shift+\\"]),
    Binding::new(Action::ViewPanes, "view-panes", VIEW_PANES, &["Ctrl+Shift+I"]),
    Binding::new(Action::ClosePane, "close-pane", CLOSE_PANE, &["Ctrl+Shift+W"]).cmd(&["Cmd+W"]),
    Binding::new(Action::PaneToWindow, "pane-to-window", PANE_TO_WINDOW, &[]),
    Binding::new(Action::MoveSessionUp, "move-session-up", MOVE_SESSION_UP, &["Ctrl+Shift+PageUp"]),
    Binding::new(Action::MoveSessionDown, "move-session-down", MOVE_SESSION_DOWN, &["Ctrl+Shift+PageDown"]),
    Binding::new(Action::GoTo(1), "session-1", "Shows the list's first running session here", &["Ctrl+1"]).cmd(&["Cmd+1"]),
    Binding::new(Action::GoTo(2), "session-2", "The second", &["Ctrl+2"]).cmd(&["Cmd+2"]),
    Binding::new(Action::GoTo(3), "session-3", "The third", &["Ctrl+3"]).cmd(&["Cmd+3"]),
    Binding::new(Action::GoTo(4), "session-4", "The fourth", &["Ctrl+4"]).cmd(&["Cmd+4"]),
    Binding::new(Action::GoTo(5), "session-5", "The fifth", &["Ctrl+5"]).cmd(&["Cmd+5"]),
    Binding::new(Action::GoTo(6), "session-6", "The sixth", &["Ctrl+6"]).cmd(&["Cmd+6"]),
    Binding::new(Action::GoTo(7), "session-7", "The seventh", &["Ctrl+7"]).cmd(&["Cmd+7"]),
    Binding::new(Action::GoTo(8), "session-8", "The eighth", &["Ctrl+8"]).cmd(&["Cmd+8"]),
    Binding::new(Action::GoTo(9), "session-9", "The ninth", &["Ctrl+9"]).cmd(&["Cmd+9"]),
];

/// Every name in `[keys]`, what it does and its default keys: the actions, then the screens'.
pub(crate) fn listed() -> impl Iterator<Item = (&'static str, &'static str, Vec<&'static str>)> {
    let actions = ACTIONS.iter().map(|b| (b.name, b.about, b.keys().collect()));
    actions.chain(LOCALS.iter().map(|b| (b.name, b.about, b.keys().collect())))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Combo {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub logo: bool,
    pub key: Keysym,
}

/// Names a key goes by in a combination, besides its character.
const NAMES: &[(&str, Keysym)] = &[
    ("pageup", Keysym::Page_Up),
    ("pagedown", Keysym::Page_Down),
    ("home", Keysym::Home),
    ("end", Keysym::End),
    ("insert", Keysym::Insert),
    ("delete", Keysym::Delete),
    ("up", Keysym::Up),
    ("down", Keysym::Down),
    ("left", Keysym::Left),
    ("right", Keysym::Right),
    ("tab", Keysym::Tab),
    ("enter", Keysym::Return),
    ("return", Keysym::Return),
    ("escape", Keysym::Escape),
    ("esc", Keysym::Escape),
    ("space", Keysym::space),
    ("backspace", Keysym::BackSpace),
    ("plus", Keysym::plus),
    ("minus", Keysym::minus),
    ("comma", Keysym::comma),
];

/// What a key gives with Shift on a US keyboard, for combinations written with the plain key.
const SHIFTED: &[(char, char)] = &[
    ('1', '!'),
    ('2', '@'),
    ('3', '#'),
    ('4', '$'),
    ('5', '%'),
    ('6', '^'),
    ('7', '&'),
    ('8', '*'),
    ('9', '('),
    ('0', ')'),
    ('-', '_'),
    ('=', '+'),
    ('[', '{'),
    (']', '}'),
    (';', ':'),
    ('\'', '"'),
    ('`', '~'),
    ('\\', '|'),
    (',', '<'),
    ('.', '>'),
    ('/', '?'),
];

fn key_named(name: &str) -> Option<Keysym> {
    let lower = name.to_lowercase();
    if let Some((_, k)) = NAMES.iter().find(|(n, _)| *n == lower) {
        return Some(*k);
    }
    if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=24).contains(n)) {
        return Some(Keysym::new(Keysym::F1.raw() + n - 1));
    }
    let mut chars = lower.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Some(Keysym::from_char(c)),
        _ => None,
    }
}

/// How the logo key is written: Cmd on a Mac.
const LOGO: &str = if cfg!(target_os = "macos") { "Cmd+" } else { "Super+" };

/// How a key pressed with modifiers is written in `[keys]`, as `Combo::parse` reads it; none
/// for a modifier pressed alone.
pub(crate) fn combo_text(sym: Keysym, m: &Modifiers) -> Option<String> {
    const SHOWN: &[(Keysym, &str)] = &[
        (Keysym::Page_Up, "PageUp"),
        (Keysym::Page_Down, "PageDown"),
        (Keysym::Home, "Home"),
        (Keysym::End, "End"),
        (Keysym::Insert, "Insert"),
        (Keysym::Delete, "Delete"),
        (Keysym::Up, "Up"),
        (Keysym::Down, "Down"),
        (Keysym::Left, "Left"),
        (Keysym::Right, "Right"),
        (Keysym::Tab, "Tab"),
        (Keysym::ISO_Left_Tab, "Tab"),
        (Keysym::Return, "Enter"),
        (Keysym::KP_Enter, "Enter"),
        (Keysym::Escape, "Escape"),
        (Keysym::space, "Space"),
        (Keysym::BackSpace, "Backspace"),
    ];
    let key = if let Some((_, name)) = SHOWN.iter().find(|(k, _)| *k == sym) {
        name.to_string()
    } else if (Keysym::F1.raw()..=Keysym::F24.raw()).contains(&sym.raw()) {
        format!("F{}", sym.raw() - Keysym::F1.raw() + 1)
    } else {
        let c = sym.key_char().filter(|c| !c.is_control())?;
        let c = if m.shift { crate::keys::UNSHIFTED.iter().find(|(s, _)| *s == c).map_or(c, |(_, u)| *u) } else { c };
        c.to_uppercase().to_string()
    };
    let mut out = String::new();
    for (on, name) in [(m.ctrl, "Ctrl+"), (m.shift, "Shift+"), (m.alt, "Alt+"), (m.logo, LOGO)] {
        if on {
            out.push_str(name);
        }
    }
    out.push_str(&key);
    Some(out)
}

impl Combo {
    /// `Ctrl+Shift+C`, `Shift+PageUp`, `Ctrl++`, `Cmd+C`: modifiers, then one key.
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        let (mods, key) = match text.strip_suffix("++") {
            Some(mods) => (mods, "+"),
            None => text.rsplit_once('+').unwrap_or(("", text)),
        };
        let key = key_named(key).ok_or_else(|| format!("no key {key:?} in {text:?}"))?;
        let mut combo = Combo { ctrl: false, shift: false, alt: false, logo: false, key };
        for m in mods.split('+').filter(|m| !m.is_empty()) {
            match m.to_lowercase().as_str() {
                "ctrl" | "control" => combo.ctrl = true,
                "shift" => combo.shift = true,
                "alt" => combo.alt = true,
                "super" | "logo" | "cmd" | "command" => combo.logo = true,
                _ => return Err(format!("no modifier {m:?} in {text:?}")),
            }
        }
        Ok(combo)
    }

    /// The character Shift makes of the key on a US keyboard, when the combination has Shift
    /// and such a key: `?` of Shift+/.
    pub fn shifted(&self) -> Option<char> {
        let key = self.key.key_char().filter(|_| self.shift)?;
        SHIFTED.iter().find(|(plain, _)| *plain == key).map(|(_, shifted)| *shifted)
    }

    /// Whether one press may be both.
    fn overlaps(&self, other: &Self) -> bool {
        let held = |c: &Self| Modifiers { ctrl: c.ctrl, shift: c.shift, alt: c.alt, logo: c.logo, ..Default::default() };
        self.matches(other.key, &held(other)) || other.matches(self.key, &held(self))
    }

    pub(crate) fn matches(&self, sym: Keysym, m: &Modifiers) -> bool {
        if (self.ctrl, self.shift, self.alt, self.logo) != (m.ctrl, m.shift, m.alt, m.logo) {
            return false;
        }
        // Shift+Tab arrives as ISO_Left_Tab, the keypad's Enter as its own.
        let sym = match sym {
            Keysym::ISO_Left_Tab => Keysym::Tab,
            Keysym::KP_Enter => Keysym::Return,
            sym => sym,
        };
        let lower = |k: Keysym| k.key_char().map(|c| c.to_lowercase().next().unwrap_or(c));
        if sym == self.key || (lower(sym).is_some() && lower(sym) == lower(self.key)) {
            return true;
        }
        // Shift+= arrives as plus.
        self.shift && self.key.key_char().and_then(|c| SHIFTED.iter().find(|(p, _)| *p == c)).is_some_and(|(_, s)| sym.key_char() == Some(*s))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Keymap {
    actions: Vec<(Combo, Action)>,
    locals: Vec<(Combo, Local)>,
}

fn defaults<T: Copy>(table: &[Binding<T>]) -> Vec<(Combo, T)> {
    table.iter().flat_map(|b| b.keys().map(move |k| (Combo::parse(k).expect("a default key"), b.action))).collect()
}

/// `what`'s keys from now on, before any default that has them too; none turns it off.
fn rebind<T: Copy + PartialEq>(bound: &mut Vec<(Combo, T)>, what: T, combos: Vec<Combo>) {
    bound.retain(|(_, w)| *w != what);
    bound.splice(0..0, combos.into_iter().map(|c| (c, what)));
}

/// A key of `what`'s as the screens show it: `^⇧,`, `⌘,`, `⇧⏎`; on a Mac a key with Cmd before
/// the others.
fn short<T: PartialEq>(bound: &[(Combo, T)], what: T) -> Option<String> {
    let mut keys = bound.iter().filter(|(_, w)| *w == what).map(|(c, _)| c);
    let first = keys.clone().next()?;
    let c = if cfg!(target_os = "macos") { keys.find(|c| c.logo).unwrap_or(first) } else { first };
    let key = match c.key {
        Keysym::Return => "⏎".to_owned(),
        Keysym::Delete => "Del".to_owned(),
        Keysym::Left => "←".to_owned(),
        Keysym::Right => "→".to_owned(),
        Keysym::Up => "↑".to_owned(),
        Keysym::Down => "↓".to_owned(),
        key => combo_text(key, &Modifiers::default())?,
    };
    let mods = [(c.ctrl, "^"), (c.alt, "⌥"), (c.shift, "⇧"), (c.logo, "⌘")];
    Some(mods.iter().filter(|(on, _)| *on).map(|(_, m)| *m).chain([key.as_str()]).collect())
}

impl Default for Keymap {
    fn default() -> Self {
        Self { actions: defaults(ACTIONS), locals: defaults(LOCALS) }
    }
}

impl Keymap {
    pub(crate) fn set(&mut self, action: Action, combos: Vec<Combo>) {
        rebind(&mut self.actions, action, combos);
    }

    pub(crate) fn set_local(&mut self, local: Local, combos: Vec<Combo>) {
        rebind(&mut self.locals, local, combos);
    }

    pub(crate) fn action(&self, sym: Keysym, m: &Modifiers) -> Option<Action> {
        self.actions.iter().find(|(c, _)| c.matches(sym, m)).map(|(_, a)| *a)
    }

    /// What the key does on the screen `place`, of that screen's own keys.
    pub(crate) fn local(&self, place: Place, sym: Keysym, m: &Modifiers) -> Option<Local> {
        self.locals.iter().find(|(c, l)| l.place() == place && c.matches(sym, m)).map(|(_, l)| *l)
    }

    /// The names in `[keys]` that share a combination with another where both are listened to,
    /// each with those others: of two only one is done. A screen's own key meets the actions
    /// and the keys of its screen; while the panes are resized no action is listened to. A pair
    /// the default keys share is meant to: the screen's own key goes first there.
    pub(crate) fn clashes(&self) -> HashMap<&'static str, Vec<&'static str>> {
        let meant = Self::default().shared();
        let mut out: HashMap<&'static str, Vec<&'static str>> = HashMap::new();
        for pair in self.shared().into_iter().filter(|pair| !meant.contains(pair)) {
            let (_, name, other) = pair;
            for (of, with) in [(name, other), (other, name)] {
                let all = out.entry(of).or_default();
                if !all.contains(&with) {
                    all.push(with);
                }
            }
        }
        out
    }

    /// The pairs of names that share a combination, each with the first one's.
    fn shared(&self) -> Vec<(Combo, &'static str, &'static str)> {
        let actions = ACTIONS.iter().flat_map(|b| self.actions.iter().filter(|(_, a)| *a == b.action).map(|(c, _)| (*c, b.name, None)));
        let locals = LOCALS.iter().flat_map(|b| self.locals.iter().filter(|(_, l)| *l == b.action).map(|(c, l)| (*c, b.name, Some(l.place()))));
        let all: Vec<(Combo, &'static str, Option<Place>)> = actions.chain(locals).collect();
        let meet = |a: Option<Place>, b: Option<Place>| match (a, b) {
            (None, place) | (place, None) => place != Some(Place::Resize),
            (a, b) => a == b,
        };
        let mut out = Vec::new();
        for (i, (combo, name, place)) in all.iter().enumerate() {
            let shares = all[i + 1..].iter().filter(|(other, other_name, at)| name != other_name && meet(*place, *at) && combo.overlaps(other));
            out.extend(shares.map(|(_, other_name, _)| (*combo, *name, *other_name)));
        }
        out
    }

    /// The combinations that do `action`, first the one the screens show.
    pub fn combos(&self, action: Action) -> impl Iterator<Item = &Combo> {
        self.actions.iter().filter(move |(_, a)| *a == action).map(|(c, _)| c)
    }

    pub(crate) fn short_of(&self, action: Action) -> Option<String> {
        short(&self.actions, action)
    }

    pub(crate) fn short_of_local(&self, local: Local) -> Option<String> {
        short(&self.locals, local)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_buttons_key_is_short_and_follows_the_keymap() {
        let mut k = Keymap::default();
        let want = if cfg!(target_os = "macos") { "⌘," } else { "^⇧," };
        assert_eq!(k.short_of(Action::OpenConfig).as_deref(), Some(want));
        k.set(Action::OpenConfig, vec![Combo::parse("Alt+F2").unwrap()]);
        assert_eq!(k.short_of(Action::OpenConfig).as_deref(), Some("⌥F2"));
        k.set(Action::OpenConfig, vec![]);
        assert_eq!(k.short_of(Action::OpenConfig), None);
    }

    fn mods(ctrl: bool, shift: bool) -> Modifiers {
        Modifiers { ctrl, shift, ..Default::default() }
    }

    #[test]
    fn keys_that_share_a_combination_where_both_are_listened_to_are_told() {
        let mut k = Keymap::default();
        assert_eq!(k.clashes(), HashMap::new(), "none as they come");
        let combo = |text| vec![Combo::parse(text).unwrap()];
        k.set(Action::Hints, combo("Ctrl+Shift+f"));
        k.set(Action::SplitUp, combo("Ctrl++"));
        let clashes = k.clashes();
        assert_eq!((&clashes["hints"], &clashes["find"]), (&vec!["find"], &vec!["hints"]), "whatever the letter's case");
        assert_eq!(clashes["split-up"], ["font-bigger"]);
        let mut k = Keymap::default();
        k.set_local(Local::ListRename, combo("Ctrl+N"));
        k.set_local(Local::HistoryCopy, combo("Ctrl+N"));
        assert_eq!(k.clashes(), HashMap::from([("list-new", vec!["list-rename"]), ("list-rename", vec!["list-new"])]), "not on another screen");
        k = Keymap::default();
        k.set(Action::Hints, combo("Ctrl+Left"));
        assert_eq!(k.clashes(), HashMap::new(), "resizing listens to no action");
        k.set(Action::Hints, combo("Ctrl+Tab"));
        assert_eq!(k.clashes()["hints"], ["next-session", "settings-sessions"], "with both of a pair that is meant to share");
        assert_eq!(k.clashes()["next-session"], ["hints"]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn on_macos_the_keys_are_linuxs_and_cmds_beside_some() {
        let k = Keymap::default();
        let cmd = |shift| Modifiers { logo: true, shift, ..Default::default() };
        assert_eq!(k.action(Keysym::C, &mods(true, true)), Some(Action::Copy));
        assert_eq!(k.action(Keysym::c, &cmd(false)), Some(Action::Copy));
        assert_eq!(k.action(Keysym::c, &mods(true, false)), None, "Ctrl+C is the program's");
        assert_eq!(k.action(Keysym::N, &mods(true, true)), Some(Action::NewWindow));
        assert_eq!(k.action(Keysym::n, &cmd(false)), Some(Action::NewWindow));
        assert_eq!(k.action(Keysym::equal, &cmd(false)), Some(Action::FontBigger));
        assert_eq!(k.action(Keysym::plus, &cmd(true)), Some(Action::FontBigger), "Cmd+Shift+= arrives as plus");
        assert_eq!(k.action(Keysym::comma, &cmd(false)), Some(Action::OpenConfig));
        assert_eq!(k.action(Keysym::t, &cmd(false)), None, "Cmd+T is macOS's");
        assert_eq!(k.action(Keysym::Up, &cmd(false)), None);
        assert_eq!(k.action(Keysym::Left, &cmd(false)), Some(Action::LineStart));
        assert_eq!(k.action(Keysym::Right, &cmd(false)), Some(Action::LineEnd));
        let alt = Modifiers { alt: true, ..Default::default() };
        assert_eq!(k.action(Keysym::Left, &alt), None, "Option is the window manager's");
        assert_eq!(k.action(Keysym::Right, &alt), None);
        assert_eq!(k.action(Keysym::BackSpace, &cmd(false)), Some(Action::DeleteToLineStart));
        assert_eq!(k.action(Keysym::Delete, &cmd(false)), Some(Action::DeleteToLineEnd));
        assert_eq!(k.action(Keysym::Delete, &alt), None);
        assert_eq!(k.action(Keysym::BackSpace, &alt), None, "Alt+Backspace is the program's: a word back");
        assert_eq!(k.action(Keysym::k, &cmd(false)), Some(Action::ClearHistory));
        assert_eq!(k.action(Keysym::Page_Up, &mods(false, true)), Some(Action::ScrollPageUp));
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn combinations_read_and_match_as_the_keys_arrive() {
        let k = Keymap::default();
        assert_eq!(k.action(Keysym::C, &mods(true, true)), Some(Action::Copy), "Shift makes it a capital");
        assert_eq!(k.action(Keysym::c, &mods(true, false)), None, "Ctrl+C is the program's");
        assert_eq!(k.action(Keysym::equal, &mods(true, false)), Some(Action::FontBigger));
        assert_eq!(k.action(Keysym::plus, &mods(true, true)), Some(Action::FontBigger), "Ctrl+Shift+= arrives as plus");
        assert_eq!(k.action(Keysym::plus, &mods(true, false)), Some(Action::FontBigger), "a keypad's or a layout's plus");
        assert_eq!(k.action(Keysym::parenright, &mods(true, true)), Some(Action::FontReset));
        assert_eq!(k.action(Keysym::underscore, &mods(true, true)), Some(Action::FontSmaller));
        assert_eq!(k.action(Keysym::Page_Up, &mods(false, true)), Some(Action::ScrollPageUp));
        assert_eq!(k.action(Keysym::less, &mods(true, true)), Some(Action::OpenConfig));
        assert_eq!(Combo::parse("Ctrl++").unwrap().key, Keysym::plus);
        assert_eq!(Combo::parse("F5").unwrap().key, Keysym::F5);
        assert!(Combo::parse("Hyper+C").is_err());
        assert!(Combo::parse("Ctrl+Nope").is_err());
    }

    #[test]
    fn every_key_is_in_one_category_and_every_category_has_keys_and_a_name() {
        let names: Vec<&str> = listed().map(|(name, ..)| name).collect();
        for (i, name) in names.iter().enumerate() {
            assert!(!names[..i].contains(name), "{name} twice: it would have two categories");
            assert!(Category::of(name).is_some(), "{name}");
        }
        assert_eq!(Category::of("no-such-key"), None);
        assert!(Category::ALL.is_sorted() && Category::ALL.windows(2).all(|w| w[0] != w[1]), "in their order, each once");
        for lang in [crate::lang::Lang::Ko, crate::lang::Lang::En, crate::lang::Lang::Ja] {
            crate::lang::set(lang);
            let called: Vec<&str> = Category::ALL.iter().map(|c| c.name()).collect();
            for (i, c) in Category::ALL.into_iter().enumerate() {
                assert!(names.iter().any(|name| Category::of(name) == Some(c)), "{c:?} has no key");
                assert!(!called[i].is_empty() && !called[..i].contains(&called[i]), "{c:?} in {lang:?}");
            }
        }
        crate::lang::set(crate::lang::Lang::Ko);
        assert_eq!(
            ["find", "find-older", "history", "history-copy", "list-new", "settings-off", "line-start", "resize-equalize"].map(Category::of),
            [Category::Screen, Category::Screen, Category::History, Category::History, Category::List, Category::Settings, Category::Line, Category::Panes]
                .map(Some),
            "a screen's keys go with what opens it"
        );
    }

    #[test]
    fn no_default_key_holds_alt() {
        for (name, _, keys) in listed() {
            for key in keys {
                assert!(!Combo::parse(key).unwrap().alt, "{name}'s {key}: window managers such as rift-grid keep Alt");
            }
        }
        assert_eq!(Keymap::default().action(Keysym::G, &mods(true, true)), Some(Action::ToggleWrap));
    }

    #[test]
    fn a_screens_keys_are_its_own_and_rebound_like_the_rest() {
        let mut k = Keymap::default();
        let ctrl = mods(true, false);
        assert_eq!(k.local(Place::List, Keysym::x, &ctrl), Some(Local::ListEnd));
        assert_eq!(k.local(Place::Settings, Keysym::x, &ctrl), Some(Local::SettingsOff), "the same key, another screen");
        assert_eq!(k.local(Place::History, Keysym::x, &ctrl), None);
        assert_eq!(k.action(Keysym::x, &ctrl), None, "in the session it is the program's");
        assert_eq!(k.local(Place::Find, Keysym::KP_Enter, &mods(false, true)), Some(Local::FindNewer), "the keypad's Enter too");
        let none = Modifiers::default();
        assert_eq!(k.local(Place::Resize, Keysym::s, &none), Some(Local::ResizeEqualize));
        assert_eq!(k.local(Place::Resize, Keysym::equal, &none), Some(Local::ResizeEqualize));
        assert_eq!(k.local(Place::Resize, Keysym::Left, &ctrl), Some(Local::ResizeMoveLeft));
        assert_eq!(k.local(Place::Resize, Keysym::Left, &none), Some(Local::ResizeLeft));
        assert_eq!(k.short_of_local(Local::ResizeEqualize).as_deref(), Some("S"), "the letter of resize-panes's key first");
        assert_eq!(k.short_of_local(Local::ListEnd).as_deref(), Some("^X"));
        assert_eq!(k.short_of_local(Local::SettingsDefault).as_deref(), Some("Del"));
        assert_eq!(k.short_of_local(Local::FindNewer).as_deref(), Some("⇧⏎"));
        k.set_local(Local::ListEnd, vec![Combo::parse("Alt+K").unwrap()]);
        assert_eq!(k.local(Place::List, Keysym::x, &ctrl), None);
        assert_eq!(k.local(Place::List, Keysym::Delete, &Modifiers::default()), None, "the list replaces the defaults");
        assert_eq!(k.local(Place::List, Keysym::k, &Modifiers { alt: true, ..Default::default() }), Some(Local::ListEnd));
        assert_eq!(k.local(Place::Settings, Keysym::x, &ctrl), Some(Local::SettingsOff));
        for (i, Binding { name, .. }) in LOCALS.iter().enumerate() {
            assert!(!ACTIONS.iter().any(|b| b.name == *name), "{name} is one name in [keys]");
            assert!(!LOCALS[..i].iter().any(|b| b.name == *name), "{name} twice");
        }
    }

    #[test]
    fn ending_the_session_has_a_key_that_is_not_the_windows() {
        let k = Keymap::default();
        assert_eq!(k.action(Keysym::Q, &mods(true, true)), Some(Action::EndSession));
        assert_eq!(k.action(Keysym::W, &mods(true, true)), Some(Action::ClosePane), "with one pane it closes the window");
        assert_eq!(k.action(Keysym::q, &Modifiers { logo: true, ..Default::default() }), None, "Cmd+Q is the app's");
    }

    #[test]
    fn the_sessions_have_number_keys_and_page_keys_are_the_programs() {
        let k = Keymap::default();
        let ctrl = mods(true, false);
        assert_eq!(k.action(Keysym::_1, &ctrl), Some(Action::GoTo(1)));
        assert_eq!(k.action(Keysym::_9, &ctrl), Some(Action::GoTo(9)));
        assert_eq!(k.action(Keysym::_0, &ctrl), Some(Action::FontReset));
        assert_eq!(k.action(Keysym::Page_Down, &ctrl), None, "a program's tabs");
        assert_eq!(k.action(Keysym::Page_Up, &ctrl), None);
        assert_eq!(k.action(Keysym::Tab, &ctrl), Some(Action::NextSession));
        assert_eq!(k.action(Keysym::K, &mods(true, true)), Some(Action::ClearHistory));
        assert_eq!(k.action(Keysym::O, &mods(true, true)), Some(Action::OpenOutput), "the sessions have one key, L: O opens output");
        let copies = k.local(Place::History, Keysym::c, &Modifiers { logo: true, ..Default::default() });
        assert_eq!(copies, cfg!(target_os = "macos").then_some(Local::HistoryCopy));
    }

    #[test]
    fn the_panes_keys_are_ctrl_shift_and_close_pane_takes_close_windows() {
        let k = Keymap::default();
        let cs = mods(true, true);
        assert_eq!(k.action(Keysym::D, &cs), Some(Action::Split));
        assert_eq!(k.action(Keysym::Left, &cs), Some(Action::FocusLeft));
        assert_eq!(k.action(Keysym::Down, &cs), Some(Action::FocusDown));
        assert_eq!(k.action(Keysym::braceright, &cs), Some(Action::NextPane), "Shift+] arrives as }}");
        assert_eq!(k.action(Keysym::braceleft, &cs), Some(Action::PreviousPane));
        assert_eq!(k.action(Keysym::M, &cs), Some(Action::PromotePane));
        assert_eq!(k.action(Keysym::S, &cs), Some(Action::ResizePanes));
        assert_eq!(k.action(Keysym::Return, &cs), Some(Action::ZoomPane));
        assert_eq!(k.action(Keysym::KP_Enter, &cs), Some(Action::ZoomPane), "the keypad's Enter too");
        assert_eq!(k.short_of(Action::FocusUp).as_deref(), Some("^⇧↑"));
        assert_eq!(k.short_of(Action::CloseWindow), None, "no key: close-pane closes the last pane's window");
        let cmd = |shift| Modifiers { logo: true, shift, ..Default::default() };
        let mac = cfg!(target_os = "macos");
        assert_eq!(k.action(Keysym::d, &cmd(false)), mac.then_some(Action::SplitRight));
        assert_eq!(k.action(Keysym::D, &cmd(true)), mac.then_some(Action::SplitDown));
        assert_eq!(k.action(Keysym::bracketright, &cmd(false)), mac.then_some(Action::NextPane));
        assert_eq!(k.action(Keysym::w, &cmd(false)), mac.then_some(Action::ClosePane));
        assert_eq!(k.action(Keysym::Return, &cmd(true)), mac.then_some(Action::ZoomPane));
    }

    #[test]
    fn an_action_rebound_or_turned_off() {
        let mut k = Keymap::default();
        k.set(Action::NewWindow, vec![Combo::parse("Ctrl+N").unwrap()]);
        k.set(Action::Copy, vec![]);
        assert_eq!(k.action(Keysym::n, &mods(true, false)), Some(Action::NewWindow));
        assert_eq!(k.action(Keysym::N, &mods(true, true)), None);
        assert_eq!(k.action(Keysym::C, &mods(true, true)), None);
    }

    #[test]
    fn a_key_pressed_is_written_as_it_is_read() {
        for (sym, m, text) in [
            (Keysym::L, mods(true, true), "Ctrl+Shift+L"),
            (Keysym::less, mods(true, true), "Ctrl+Shift+,"),
            (Keysym::Page_Up, Modifiers { shift: true, ..Default::default() }, "Shift+PageUp"),
            (Keysym::F5, Modifiers::default(), "F5"),
        ] {
            let written = combo_text(sym, &m).unwrap();
            assert_eq!(written, text);
            assert!(Combo::parse(&written).unwrap().matches(sym, &m), "{written} reads back");
        }
        assert_eq!(combo_text(Keysym::Shift_L, &mods(false, true)), None);
        let cmd = Modifiers { logo: true, ..Default::default() };
        assert!(Combo::parse(&combo_text(Keysym::k, &cmd).unwrap()).unwrap().matches(Keysym::k, &cmd));
        assert_eq!(Combo::parse("Cmd+K").unwrap(), Combo::parse("Super+K").unwrap());
    }
}
