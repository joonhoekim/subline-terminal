//! `$XDG_CONFIG_HOME/subline-terminal/config.toml`. Every key is a row of one table (`KNOBS`):
//! its description, its kind, and how it is read from a `Config` and put into one. The file's
//! reading, `subline-terminal config schema` and the settings' page all go by the table, and a
//! setting's default is what `Config::default()` has. A key missing keeps its default, and one
//! unknown, of the wrong kind or out of range is a warning (`config check`) and keeps it too:
//! nothing in the file stops the terminal.
//!
//! ```toml
//! font = "JetBrains Mono"
//! size = 14
//! [colors]
//! background = "#1e1e2e"
//! palette = ["#45475a", "#f38ba8", …]   # the 16 named colours
//! [window]
//! decorations = "client"
//! [keys]
//! new-window = "Ctrl+N"
//! copy = ["Ctrl+Shift+C"]
//! select-all = []                       # off
//! list-end = "Ctrl+X"                   # a key of one screen's, here the sessions'
//! ```

use std::path::PathBuf;

use subline_terminal_proto::{
    activity::{MotionStyle, TextEffect},
    env::SessionEnv,
    settings::{AWAY_AFTER, AWAY_AFTER_RANGE, DONE_AFTER, States, When},
};
use toml::Value;

use crate::{
    bindings::{self, Combo, Keymap},
    choice::choice,
    edition::Edition,
    hints, lang,
    palette::{Palette, Rgb, ThemeColor},
    panes::{Line, Mode, Small, Stack, Tiling},
    start::StartOn,
};

/// What a setting is, and with it where a `Config` has it: `get` reads it and `set` puts in
/// a value that has been checked against the kind.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Kind {
    /// From `min` to `max`. `step`: how far the settings screen's ←→ moves it.
    Number {
        min: f32,
        max: f32,
        step: f32,
        get: fn(&Config) -> f32,
        set: fn(&mut Config, f32),
    },
    Bool {
        get: fn(&Config) -> bool,
        set: fn(&mut Config, bool),
    },
    /// Text without the spaces round it; empty leaves it to what is found at run time.
    Text {
        get: fn(&Config) -> &str,
        set: fn(&mut Config, String),
    },
    /// A program and its arguments, a list of texts; empty for none.
    Command {
        get: fn(&Config) -> &[String],
        set: fn(&mut Config, Vec<String>),
    },
    /// An installed font family's name. `ui` lists all families without a terminal preview.
    Font {
        ui: bool,
        get: fn(&Config) -> Option<&str>,
        set: fn(&mut Config, Option<String>),
    },
    /// One of `names`: `set` takes one of them and refuses any other text.
    Choice {
        names: &'static [&'static str],
        get: fn(&Config) -> &'static str,
        set: fn(&mut Config, &str) -> Option<()>,
    },
    Color {
        get: fn(&Config) -> Rgb,
        set: fn(&mut Config, Rgb),
    },
    /// The palette's 16 named colours, or the first of them.
    Colors,
    /// A prompt theme's name (`prompt::names`).
    Theme {
        get: fn(&Config) -> &str,
        set: fn(&mut Config, String),
    },
    /// A colour theme's name; the palette becomes the theme's.
    ColorTheme {
        get: fn(&Config) -> &str,
        set: fn(&mut Config, String),
    },
    /// One key combination or a list of them; none turns the action off. The kind of what
    /// `[keys]` has, which `bindings` lists: no row of the table.
    Keys,
}

/// A setting: a row of `KNOBS`.
pub(crate) struct Knob {
    /// As the file has it, the table's name before a dot.
    pub(crate) key: &'static str,
    pub(crate) about: &'static str,
    pub(crate) kind: Kind,
    pub(crate) unit: &'static str,
}

impl Knob {
    /// The setting as `config` has it, as the file writes it; none when it is left to what is
    /// found at run time (no font named, an empty command line).
    pub(crate) fn value(&self, config: &Config) -> Option<Value> {
        let text = |s: &str| (!s.is_empty()).then(|| Value::from(s));
        match self.kind {
            Kind::Number { get, .. } => Some(number(get(config))),
            Kind::Bool { get, .. } => Some(Value::from(get(config))),
            Kind::Text { get, .. } | Kind::Theme { get, .. } | Kind::ColorTheme { get, .. } => text(get(config)),
            Kind::Command { get, .. } => {
                let words = get(config);
                (!words.is_empty()).then(|| Value::Array(words.iter().map(|w| Value::from(w.as_str())).collect()))
            }
            Kind::Font { get, .. } => get(config).and_then(text),
            Kind::Choice { get, .. } => Some(Value::from(get(config))),
            Kind::Color { get, .. } => Some(Value::from(rgb_text(get(config)))),
            Kind::Colors => Some(Value::Array(config.palette.colors().named.into_iter().map(|c| Value::from(hex_text(c))).collect())),
            Kind::Keys => None,
        }
    }

    /// The default as the file writes it; empty when it is found at run time.
    pub(crate) fn default(&self) -> String {
        self.value(&Config::default()).map(|v| v.to_string()).unwrap_or_default()
    }
}

/// A number as the file writes it: a whole one without a point, else the shortest decimal that
/// reads back as it.
fn number(v: f32) -> Value {
    if v.fract() == 0.0 { Value::Integer(v as i64) } else { Value::Float(v.to_string().parse().unwrap_or(v as f64)) }
}

choice! {
    /// The layout and lettering of the window controls.
    pub(crate) enum Style {
        #[default]
        Classic = "classic",
        Editorial = "editorial",
        Workstation = "workstation",
        Silence = "silence",
        Garden = "garden",
        Instrument = "instrument",
        Gameboy = "gameboy",
    }
}

choice! {
    /// Who draws the window's title bar.
    pub(crate) enum Decorations {
        /// No title bar: the window manager closes and moves windows.
        #[default]
        None = "none",
        /// The terminal draws one, with a close button.
        Client = "client",
    }
}

choice! {
    /// When pasting text of more than one line asks first.
    pub(crate) enum PasteConfirm {
        /// When the program has not turned bracketed paste on, so each line would run.
        #[default]
        Unbracketed = "unbracketed",
        Multiline = "multiline",
        Never = "never",
    }
}

choice! {
    /// The cursor's shape where the program chose none.
    pub(crate) enum CursorStyle {
        #[default]
        Block = "block",
        Beam = "beam",
        Underline = "underline",
    }
}

choice! {
    /// The click that opens a link.
    pub(crate) enum LinkClick {
        #[default]
        Ctrl = "ctrl",
        /// A click with nothing held, where the program does not take the mouse.
        Plain = "plain",
        /// None: the menu alone opens and copies links.
        Menu = "menu",
    }
}

choice! {
    /// A named look of the marks of messages between panes: the defaults of the keys of
    /// `FLOW_LOOK`, which those keys written in the file go over.
    pub(crate) enum FlowPreset {
        #[default]
        Default = "default",
        /// Only what is typed, short and thin.
        Quiet = "quiet",
        /// Thick, a long tail, in other colours.
        Vivid = "vivid",
        /// Slow enough to follow by eye.
        Slow = "slow",
    }
}

choice! {
    /// Who answers the permission or the question a session waits at that an agent started.
    pub(crate) enum Answers {
        /// The agent that started it.
        #[default]
        Agent = "agent",
        User = "user",
    }
}

choice! {
    /// What `send --enter` does about text the user typed into a session and did not send.
    pub(crate) enum Drafts {
        /// The text stays the user's: put aside, or waited for.
        #[default]
        Keep = "keep",
        Ignore = "ignore",
    }
}

/// The keys whose defaults a preset of the marks' look sets.
pub(crate) const FLOW_LOOK: [&str; 6] =
    ["panes.flow_duration", "panes.flow_width", "panes.flow_tail", "panes.flow_reads", "panes.flow_typed_color", "panes.flow_read_color"];

/// The marks' look: duration, width, tail, reads, the typed and the read colours.
type Look = (f32, f32, f32, bool, ThemeColor, ThemeColor);

impl FlowPreset {
    /// Its look; `Default`'s is the look of `Config::default`.
    fn look(self) -> Look {
        use ThemeColor::*;
        match self {
            Self::Default => (600.0, 3.0, 24.0, true, BrightBlue, BrightGreen),
            Self::Quiet => (400.0, 2.0, 12.0, false, Blue, Green),
            Self::Vivid => (900.0, 6.0, 48.0, true, BrightMagenta, BrightYellow),
            Self::Slow => (2400.0, 4.0, 40.0, true, BrightBlue, BrightGreen),
        }
    }

    /// The preset and its look put into `c`.
    fn apply(self, c: &mut Config) {
        c.flow_preset = self;
        (c.flow_duration, c.flow_width, c.flow_tail, c.flow_reads, c.flow_typed_color, c.flow_read_color) = self.look();
    }

    /// The settings `c` with this preset's look.
    pub(crate) fn applied(self, c: &Config) -> Config {
        let mut c = c.clone();
        self.apply(&mut c);
        c
    }

    /// The preset whose look `c` has; none when it is a look of its own.
    pub(crate) fn of(c: &Config) -> Option<Self> {
        let look = (c.flow_duration, c.flow_width, c.flow_tail, c.flow_reads, c.flow_typed_color, c.flow_read_color);
        Self::ALL.iter().copied().find(|p| p.look() == look)
    }
}

/// The `Kind` of a setting held in a field of `Config`, `get` and `set` reading and putting
/// that field: `Number` (a whole one `as usize`), `Bool`, `Color`, `Text`, `Theme`,
/// `ColorTheme`, and `Choice` of an enum made by `choice!`.
macro_rules! field {
    (Number $min:literal, $max:literal, $step:literal: $($f:ident).+ as usize) => {
        Kind::Number { min: $min, max: $max, step: $step, get: |c| c.$($f).+ as f32, set: |c, v| c.$($f).+ = v as usize }
    };
    (Number $min:literal, $max:literal, $step:literal: $($f:ident).+) => {
        Kind::Number { min: $min, max: $max, step: $step, get: |c| c.$($f).+, set: |c, v| c.$($f).+ = v }
    };
    (Bool: $($f:ident).+) => {
        Kind::Bool { get: |c| c.$($f).+, set: |c, v| c.$($f).+ = v }
    };
    (Color: $($f:ident).+) => {
        Kind::Color { get: |c| c.$($f).+, set: |c, v| c.$($f).+ = v }
    };
    ($kind:ident: $($f:ident).+) => {
        Kind::$kind { get: |c| &c.$($f).+, set: |c, v| c.$($f).+ = v }
    };
    (Choice $t:ty: $($f:ident).+) => {
        Kind::Choice { names: <$t>::NAMES, get: |c| c.$($f).+.name(), set: |c, name| <$t>::named(name).map(|v| c.$($f).+ = v) }
    };
}

const fn knob(key: &'static str, kind: Kind, unit: &'static str, about: &'static str) -> Knob {
    Knob { key, about, kind, unit }
}

/// The names of `panes::Mode::ALL`.
const LAYOUTS: &[&str] = &["master-stack", "bsp", "even", "auto"];

pub(crate) const KNOBS: &[Knob] = &[
    knob(
        "font",
        Kind::Font { ui: false, get: |c| c.font.as_deref(), set: |c, family| c.font = family },
        "",
        "The family text is drawn in (Enter on the page lists those installed, the window following the choice); others fill in what it lacks. Empty: the system's monospace (fontconfig's), else the first of JetBrains Mono, DejaVu Sans Mono, Noto Sans Mono, Liberation Mono",
    ),
    knob("size", field!(Number 6.0, 72.0, 1.0: size), "px", "The text's size, logical pixels"),
    knob(
        "wrap",
        field!(Bool: wrap),
        "",
        "Lines longer than the window go on in the next row; false shows them whole, to move along sideways (Ctrl+Shift+G switches a window)",
    ),
    knob("line_height", field!(Number 1.0, 2.5, 0.05: line_height), "×", "A row's height, times the text's size"),
    knob(
        "ui.font",
        Kind::Font { ui: true, get: |c| c.ui_font.as_deref(), set: |c, family| c.ui_font = family },
        "",
        "The font family for proportional interface labels and sidebar session names. Enter on the page lists all installed families. If unavailable, the styled panels use sans serif and Classic uses the terminal grid",
    ),
    knob(
        "ui.scale",
        field!(Number 0.7, 1.5, 0.05: ui_scale),
        "×",
        "A multiplier for interface titles and text in styled panels, limited by the available height",
    ),
    knob(
        "ui.edition",
        field!(Choice Edition: edition),
        "",
        "A complete interface, fonts and colours. Each edition remembers its adjustments. Choose custom to return to your own settings",
    ),
    knob("ui.style", field!(Choice Style: style), "", "The style of the window controls and layout. Leaves the terminal font and colour theme alone"),
    knob("ui.motion", field!(Bool: ui_motion), "", "Animate activity marks, status text and previews in all editions, and pane focus in Garden and Instrument"),
    knob(
        "ui.activity_style",
        Kind::Choice {
            names: MotionStyle::NAMES,
            get: |c| c.ui_activity_style.key(),
            set: |c, name| MotionStyle::named(name).map(|style| c.ui_activity_style = style),
        },
        "",
        "The working indicator in all editions. Press Enter to compare the styles. Turn on ui.motion to animate the previews",
    ),
    knob(
        "ui.text_effect",
        Kind::Choice {
            names: TextEffect::NAMES,
            get: |c| c.ui_text_effect.key(),
            set: |c, name| TextEffect::named(name).map(|effect| c.ui_text_effect = effect),
        },
        "",
        "The text effect while a session is working. Enter previews the effects. Off keeps only the working indicator moving",
    ),
    knob(
        "ui.waiting_effect",
        Kind::Choice {
            names: TextEffect::NAMES,
            get: |c| c.ui_waiting_effect.key(),
            set: |c, name| TextEffect::named(name).map(|effect| c.ui_waiting_effect = effect),
        },
        "",
        "The text effect while a session needs an answer. The question mark stays in place. Enter previews the effects",
    ),
    knob(
        "ui.sidebar_width",
        field!(Number 184.0, 440.0, 4.0: ui_sidebar_width),
        "px",
        "The sidebar width in logical pixels, used by all styles except Classic",
    ),
    knob(
        "colors.theme",
        field!(ColorTheme: color_theme),
        "",
        "The colors as a whole, a theme carried or colors/NAME.toml beside this file (Enter on the page lists them, drawn). A color changed on the page makes a theme of your own from it; colors written in [colors] go over it. The theme when the OS's light or dark mode is not known, or theme_light or theme_dark for it is not written",
    ),
    knob(
        "colors.theme_light",
        field!(ColorTheme: color_theme_light),
        "",
        "The color theme while the OS is in light mode (read on macOS and Windows), open windows following when it changes. Not written: colors.theme",
    ),
    knob(
        "colors.theme_dark",
        field!(ColorTheme: color_theme_dark),
        "",
        "The color theme while the OS is in dark mode (read on macOS and Windows), open windows following when it changes. Not written: colors.theme",
    ),
    knob("colors.foreground", field!(Color: palette.foreground), "", "Text"),
    knob("colors.background", field!(Color: palette.background), "", "Behind the text"),
    knob("colors.cursor", field!(Color: palette.cursor), "", "The cursor"),
    knob("colors.selection", field!(Color: palette.selection), "", "Behind selected text"),
    knob("colors.palette", Kind::Colors, "", "The 16 named colors, black to bright white; those left out keep theirs"),
    knob(
        "window.decorations",
        field!(Choice Decorations: decorations),
        "",
        "none: no title bar (the window manager closes and moves windows). client: the terminal draws a title bar with a close button, for desktops that give windows none",
    ),
    knob(
        "window.topbar",
        field!(Bool: topbar),
        "",
        "The bar along the top: the session's name, folder and program, with buttons for the sidebar, finding and the settings; with decorations = client it is the title bar too",
    ),
    knob(
        "window.topbar_folders",
        field!(Number 0.0, 9.0, 1.0: topbar_folders as usize),
        "folders",
        "How much of the session's folder the bar along the top shows: its last so many folders, or at 0 the whole path",
    ),
    knob(
        "prompt.theme",
        field!(Theme: prompt_theme),
        "",
        "The shell's prompt (bash): shell keeps the one bash's own setup makes (starship and the like), else a theme the terminal draws (Enter on the page lists them, drawn)",
    ),
    knob(
        "start",
        field!(Choice StartOn: start),
        "",
        "What subline-terminal opens with no arguments, beside the sessions: recent, the session used last that no other window shows (a new one when there is none); new, a new session (new, attach and run say it outright)",
    ),
    knob(
        "shell",
        field!(Text: shell),
        "",
        "The program a new session runs, with its arguments (zsh -l, pwsh -NoLogo, wsl.exe ~); \"…\" or '…' keep spaces in one, a program's whole path needs none. bash and PowerShell given alone get the terminal's integration. Empty: $SHELL, else the login shell, else /bin/sh; on Windows SHELL when it is a Windows path, else pwsh, else powershell",
    ),
    knob("web.auto_open", field!(Bool: web_auto_open), "", "Open new local inline HTML automatically. Live addresses always need a click"),
    knob("pictures.link_previews", field!(Bool: link_previews), "", "Preview visible local image links in the session folder and ~/Pictures/Subline"),
    knob(
        "open.url",
        field!(Text: open_url),
        "",
        "What opens a link (https:, mailto: and the like): a program and its arguments, the link in place of {} or after them. Empty: the desktop's (on Linux a known browser's new window, else xdg-open; on macOS the default app; on Windows web and mail links only, in theirs)",
    ),
    knob(
        "open.file",
        field!(Text: open_file),
        "",
        "What opens a file (a full path, a file: link, a path written in the session's text, the settings file too): a program and its arguments, the path in place of {} or after them, {line} and {col} the place written after a path (code --goto {}:{line}:{col}). A folder keeps the desktop's. Empty: on Linux a known editor's new window, else xdg-open; on macOS the text editor (open -t); on Windows Notepad",
    ),
    knob(
        "open.remote_file",
        field!(Text: open_remote_file),
        "",
        "What opens a file of another machine (remote HOST) in place, such as an editor's own remote mode: a program and its arguments, {host} the machine, {} the path there, {line} and {col} the place (code --remote ssh-remote+{host} --goto {}:{line}:{col}). Empty: the file is copied here and opened read-only as open.file says",
    ),
    knob(
        "open.remote_folder",
        field!(Text: open_remote_folder),
        "",
        "What opens a session's folder on another machine (Open the folder in the editor): a program and its arguments, {host} the machine and {} the folder (code --remote ssh-remote+{host} {})",
    ),
    knob(
        "language",
        field!(Choice lang::Choice: language),
        "",
        "The words of the terminal's own screens: auto follows LC_ALL, LC_MESSAGES, LANG (Korean, Japanese, else English)",
    ),
    knob(
        "sessions.sidebar",
        field!(Bool: sidebar),
        "",
        "A new window opens with the sessions beside the terminal; false, with the session alone (Ctrl+Shift+B collapses and brings them back in each window)",
    ),
    knob(
        "hints.style",
        field!(Choice hints::Style: hint_style),
        "",
        "How what hints label is shown (Ctrl+Shift+E): box, a box round the label and what it picks, which is underlined; underline, underlined alone; label, the label alone",
    ),
    knob(
        "hints.color",
        field!(Choice hints::Tint: hint_color),
        "",
        "The color of hints' labels and boxes: one of the color theme's named colors, so it follows the theme",
    ),
    knob(
        "text.minimum_contrast",
        field!(Number 1.0, 21.0, 0.5: minimum_contrast),
        ":1",
        "The least contrast between a program's text and what is behind it: text closer than that is drawn lighter or darker until it reads (4.5 is the usual least for text, 7 for small text). 1 leaves the colors as the program chose them. Pictures, block characters and powerline shapes keep theirs",
    ),
    knob(
        "cursor.style",
        field!(Choice CursorStyle: cursor_style),
        "",
        "The cursor's shape where the program chose none, as at most shells' prompts. A program that chooses one (an editor's insert mode) keeps its own",
    ),
    knob("cursor.blink", field!(Bool: cursor_blink), "", "Blink the cursor where the program chose no shape of its own"),
    knob(
        "cursor.opacity",
        field!(Number 0.1, 1.0, 0.05: cursor_opacity),
        "",
        "How solid the cursor is drawn: 1 covers what is behind it, less lets it show through",
    ),
    knob(
        "scroll.lines",
        field!(Number 1.0, 50.0, 1.0: scroll_lines),
        "rows",
        "How far one notch of the wheel moves through the history and the terminal's own lists. A touchpad moves as far as the fingers do",
    ),
    knob(
        "scroll.program_lines",
        field!(Number 1.0, 50.0, 1.0: scroll_program_lines),
        "steps",
        "How many steps one notch of the wheel sends a program that takes the mouse or fills the screen (an editor, a pager, an agent). What a step moves is the program's to say",
    ),
    knob(
        "scroll.history",
        field!(Number 100.0, 100_000.0, 1000.0: history),
        "rows",
        "How many rows of history each session keeps. A row takes 24 bytes a column whatever is on it: 10,000 rows of 100 columns are 24 MB in each session that filled them. Open sessions follow at once. Fewer rows hold from then on, without taking away those a session already has",
    ),
    knob(
        "scroll.mark_new",
        field!(Bool: mark_new),
        "",
        "Draw a line above the output you cannot have seen, once you are back: it came while no visible window showed the session, or while you were away (push.away_after). The line goes when you type",
    ),
    knob(
        "selection.copy",
        field!(Bool: copy_on_select),
        "",
        "Copy what the mouse selects to the clipboard as soon as the button is let go. A click that selects nothing leaves the clipboard alone, and a middle click pastes the selection either way",
    ),
    knob(
        "links.click",
        field!(Choice LinkClick: link_click),
        "",
        "What opens a link or a path on the screen: ctrl, Ctrl+click; plain, a click alone too (a program that takes the mouse keeps plain clicks); menu, only the right button's menu, which opens and copies links in every case",
    ),
    knob(
        "input.shift_enter_newline",
        field!(Bool: shift_enter_newline),
        "",
        "Shift+Enter pastes a newline at prompts that accept bracketed paste, including recognised chat programs on the alternate screen. Programs using the kitty keyboard protocol keep their own keys.",
    ),
    knob(
        "paste.confirm",
        field!(Choice PasteConfirm: paste_confirm),
        "",
        "Asks before pasting text of more than one line (Enter pastes, any other key does not): unbracketed, when the program has not turned bracketed paste on and each line would run; multiline, always; never",
    ),
    knob(
        "paste.strip_hidden",
        field!(Bool: strip_hidden),
        "",
        "Take characters that show nothing out of what is pasted, and say how many there were: spaces without a width, turns of the writing direction, tags. What joined emoji and scripts such as Persian or Hindi need stays",
    ),
    knob(
        "remote.upload_limit",
        field!(Number 1.0, 4096.0, 50.0: upload_limit),
        "MB",
        "The largest file copied to another machine when it is pasted into or dropped on a session there (remote HOST), megabytes of 1024 KB",
    ),
    knob(
        "remote.fetch_limit",
        field!(Number 1.0, 4096.0, 10.0: fetch_limit),
        "MB",
        "The largest file copied here from another machine when a path on its session's screen is opened, megabytes of 1024 KB",
    ),
    knob(
        "remote.offer_ports",
        field!(Bool: offer_ports),
        "",
        "Offers on the window's line to open a port here when a program of a session shown starts to listen on it on another machine. Nothing is opened unless you choose it",
    ),
    knob(
        "notify.command_after",
        field!(Number 0.0, 3600.0, 5.0: command_after),
        "s",
        "Tells when a command of the shell ends that ran this long, while the window is not focused or shows another session (the shell marks commands with OSC 133); 0 never",
    ),
    knob(
        "notify.states",
        Kind::Choice { names: States::NAMES, get: |c| c.notify_states.name(), set: |c, name| States::named(name).map(|v| c.notify_states = v) },
        "",
        "Which states a session comes to are told in a notification, unless you are looking at it: off, none; waiting, that it waits for you; waiting-done, that it waits, finished or failed. A program that sends its own notification at that moment is not told of twice",
    ),
    knob(
        "notify.done_after",
        field!(Number 0.0, 3600.0, 5.0: done_after),
        "s",
        "A turn that finished sooner than this is not told; 0 tells of every one. A failure is told however short its turn was",
    ),
    knob(
        "notify.workers",
        field!(Bool: notify_workers),
        "",
        "The states of the sessions that another session started are told too. Off, only the session that started them hears of them",
    ),
    knob(
        "push.command",
        field!(Command: push_command),
        "",
        "The program, with its arguments, that sends you a message with no window open, to your phone for one: {title}, {text}, {state} and {session} in an argument are the message's, which it also gets as JSON on its standard input and in SUBLINE_TERMINAL_PUSH_TITLE, _TEXT, _STATE and _SESSION. The daemon runs it. Empty: nothing is sent",
    ),
    knob(
        "push.states",
        Kind::Choice { names: States::NAMES, get: |c| c.push_states.name(), set: |c, name| States::named(name).map(|v| c.push_states = v) },
        "",
        "Which states a session comes to are sent with push.command: off, waiting or waiting-done, as for notify.states; notify.done_after and notify.workers hold here too",
    ),
    knob(
        "push.when",
        Kind::Choice { names: When::NAMES, get: |c| c.push_when.name(), set: |c, name| When::named(name).map(|v| c.push_when = v) },
        "",
        "When states are sent: away, only while nobody is at a window (none has the focus, or the one that has it was not used for push.away_after); always",
    ),
    knob(
        "push.away_after",
        Kind::Number { min: AWAY_AFTER_RANGE.0, max: AWAY_AFTER_RANGE.1, step: 1.0, get: |c| c.push_away_after, set: |c, v| c.push_away_after = v },
        "min",
        "A focused window that got no key, pointer or touch for this long has nobody at it, for push.when = away. What began while you seemed to be there and still lasts is sent then",
    ),
    knob(
        "power.keep_awake",
        field!(Bool: keep_awake),
        "",
        "While an agent works in a session the machine does not go to sleep by itself, with a window open or not; the screen may turn off",
    ),
    knob(
        "shell_integration.ssh",
        field!(Bool: ssh_integration),
        "",
        "bash's integration goes along over ssh: a plain ssh HOST typed in a session starts bash there with it (prompts to jump between, the output of a command, the history), writing nothing there. ssh with a command, a forward or a RemoteCommand is as it was. For new sessions",
    ),
    knob(
        "panes.layout",
        Kind::Choice { names: LAYOUTS, get: |c| c.layout.name(), set: |c, name| Mode::named(name).map(|v| c.layout = v) },
        "",
        "Where a new window puts a new pane, and the shape retiling gives the panes: auto, the main pane tall at the left, the agents' panes in a grid beside it and the others in a low strip under the grid; master-stack, a big pane (the master) and the others in a line beside it (the stack); bsp, the focused pane halved along its longer side; even, all the panes in one line at the same size",
    ),
    knob(
        "panes.auto_arrange",
        field!(Bool: auto_arrange),
        "",
        "In auto, the panes are arranged whenever one opens or closes and when a program known as an agent starts in one; false leaves a new pane at the end of the stack, as master-stack does, and the panes as they are until they are arranged (arrange-panes)",
    ),
    knob(
        "panes.stack",
        field!(Choice Stack: tiling.stack),
        "",
        "Where master-stack puts the stack when a window is first split and when a window is changed to master-stack: right, the master at the left and the stack one above another at its right; below, the master at the top and the stack side by side below it (transpose-panes turns a window's layout the other way)",
    ),
    knob(
        "panes.master",
        field!(Number 0.2, 0.8, 0.05: tiling.share),
        "",
        "How much the master pane takes, in master-stack, when the stack begins and when the panes are made even: of the width with the stack at its right, of the height with the stack below it",
    ),
    knob(
        "panes.even_direction",
        field!(Choice Line: tiling.line),
        "",
        "Which way even lines the panes up when a window is first split, when a window is changed to even and when the panes are retiled: auto, side by side while the terminal area is not taller than wide and one above another while it is; row, side by side; column, one above another. With auto, a line of panes turns as the terminal area's size changes once its other side is more than 10% longer, the panes' order and shares kept; a line set to row or column, and a layout whose shape was changed, stay as the window is resized",
    ),
    knob(
        "panes.small",
        field!(Choice Small: small),
        "",
        "What a window too small for its panes shows: titles, the focused pane large with the headers of them all above it, to press; alone, the focused pane only",
    ),
    knob(
        "panes.fold_viewed",
        field!(Bool: fold_viewed),
        "",
        "Viewing sessions in a new window from the list folds their panes in this window to their headers",
    ),
    knob("panes.dim", field!(Number 0.0, 1.0, 0.05: dim), "", "How far the panes without the keys fade toward the background; 0 not at all"),
    knob(
        "panes.flow",
        field!(Bool: flow),
        "",
        "What a program in one pane's session types into another's or reads of it (send, exec, capture, wait) is shown as a mark that moves along the borders from the one pane to the other",
    ),
    knob(
        "panes.flow_preset",
        Kind::Choice { names: FlowPreset::NAMES, get: |c| c.flow_preset.name(), set: |c, name| FlowPreset::named(name).map(|p| p.apply(c)) },
        "",
        "The marks' look at once: the defaults of flow_duration, flow_width, flow_tail, flow_reads, flow_typed_color and flow_read_color, which those written go over. default; quiet, only what is typed, short and thin; vivid, thick with a long tail in other colors; slow, to follow by eye",
    ),
    knob("panes.flow_duration", field!(Number 100.0, 10000.0, 50.0: flow_duration), "ms", "How long such a mark takes from one pane to the other"),
    knob(
        "panes.flow_reads",
        field!(Bool: flow_reads),
        "",
        "What a program reads of another pane's session (capture, history, exec's output, wait) is shown too, moving from that pane to the reader's; false shows only what is typed",
    ),
    knob(
        "panes.flow_typed_color",
        field!(Choice ThemeColor: flow_typed_color),
        "",
        "The color of the mark of what is typed: one of the color theme's named colors, so it follows the theme",
    ),
    knob(
        "panes.flow_read_color",
        field!(Choice ThemeColor: flow_read_color),
        "",
        "The color of the mark of what is read: one of the color theme's named colors, so it follows the theme",
    ),
    knob("panes.flow_width", field!(Number 1.0, 12.0, 1.0: flow_width), "px", "How thick the mark is, logical pixels (a border is 1)"),
    knob(
        "panes.flow_tail",
        field!(Number 0.0, 80.0, 2.0: flow_tail),
        "cells",
        "How long the mark's fading tail is, cells across; on a short way it is shorter (at most 0.6 of the way); 0 the head alone",
    ),
    knob(
        "sessions.preview_lines",
        field!(Number 0.0, 4.0, 1.0: preview_lines as usize),
        "lines",
        "How many of a session's last lines the sessions beside the terminal show under it: the end of its newest command's output, or what its program says (an agent's answer); 0 shows none",
    ),
    knob(
        "sessions.simple",
        field!(Bool: simple),
        "",
        "A new window's sessions beside the terminal take one row each, the name and when it last wrote: for many sessions in a small window (Simple at the sidebar's top switches each window)",
    ),
    knob("sessions.sidebar_width", field!(Number 16.0, 60.0, 1.0: sidebar_width), "cells", "The sidebar width in cells, used only by Classic"),
    knob(
        "agents.answers",
        field!(Choice Answers: answers),
        "",
        "Who answers the permission or the question a session waits at that an agent started: agent, the agent that started it, which reads what is asked and answers for the user; user, the user, and send from another session types nothing into a session that told it waits",
    ),
    knob(
        "agents.drafts",
        field!(Choice Drafts: drafts),
        "",
        "What send --enter does about text the user has typed into a session and not sent: keep, Claude Code puts it aside and brings it back, and with another program send waits until it is sent or cleared, a minute at most; ignore, the message is typed after it and sent with it",
    ),
    knob(
        "agents.hold_permissions",
        field!(Bool: hold_permissions),
        "",
        "A permission or a question an agent stops at can also be answered from elsewhere, with subline-terminal answer: its hook holds the request for up to 9.5 minutes, the agent's own prompt works meanwhile, and the first answer counts. Claude Code and OpenCode 2, with their hook set. Any program of yours that reaches the daemon can answer",
    ),
    knob("window.padding", field!(Number 0.0, 64.0, 1.0: padding), "px", "Padding on all four sides of each pane, in logical pixels"),
    knob(
        "window.opacity",
        field!(Number 0.1, 1.0, 0.05: palette.opacity),
        "",
        "How much the background hides what is behind the window: 1 wholly, less lets it show through (where the compositor allows)",
    ),
];

#[derive(Debug, Clone)]
pub struct Config {
    pub(crate) font: Option<String>,
    /// The proportional interface family; none uses the terminal grid.
    pub(crate) ui_font: Option<String>,
    /// The scale of UI labels and styled sidebar text.
    pub(crate) ui_scale: f32,
    pub(crate) ui_motion: bool,
    pub(crate) ui_activity_style: MotionStyle,
    pub(crate) ui_text_effect: TextEffect,
    pub(crate) ui_waiting_effect: TextEffect,
    pub(crate) edition: Edition,
    pub(crate) style: Style,
    /// Sidebar width in logical pixels for Editorial and Workstation.
    pub(crate) ui_sidebar_width: f32,
    /// Logical pixels.
    pub(crate) size: f32,
    pub(crate) palette: Palette,
    pub(crate) decorations: Decorations,
    pub(crate) topbar: bool,
    pub(crate) topbar_folders: usize,
    pub keys: Keymap,
    /// Long lines wrapped as the terminal wrapped them, or shown whole.
    pub(crate) wrap: bool,
    pub prompt_theme: String,
    pub(crate) color_theme: String,
    /// The themes for the OS's light and dark modes; empty: `color_theme`.
    pub(crate) color_theme_light: String,
    pub(crate) color_theme_dark: String,
    /// The OS's mode the colours were chosen for.
    pub(crate) appearance: Appearance,
    pub(crate) language: lang::Choice,
    pub(crate) start: StartOn,
    pub(crate) shift_enter_newline: bool,
    pub(crate) paste_confirm: PasteConfirm,
    pub(crate) strip_hidden: bool,
    /// WCAG's ratio; 1 leaves every colour as it is.
    pub(crate) minimum_contrast: f32,
    pub(crate) cursor_style: CursorStyle,
    pub(crate) cursor_blink: bool,
    pub(crate) cursor_opacity: f32,
    /// Rows a notch of the wheel moves in the history, and steps it sends a program.
    pub(crate) scroll_lines: f32,
    pub(crate) scroll_program_lines: f32,
    /// The daemon reads it for itself (`scroll.history`); here for the settings page.
    pub(crate) history: f32,
    pub(crate) mark_new: bool,
    pub(crate) copy_on_select: bool,
    pub(crate) link_click: LinkClick,
    /// Mebibytes.
    pub(crate) upload_limit: f32,
    pub(crate) fetch_limit: f32,
    pub(crate) offer_ports: bool,
    pub(crate) hint_style: hints::Style,
    pub(crate) hint_color: hints::Tint,
    /// Times the text's size.
    pub(crate) line_height: f32,
    /// Logical pixels.
    pub(crate) padding: f32,
    pub(crate) sidebar: bool,
    /// Sidebar width in cells for Classic.
    pub(crate) sidebar_width: f32,
    pub(crate) preview_lines: usize,
    pub(crate) simple: bool,
    /// bash's integration wraps ssh in new sessions.
    pub(crate) ssh_integration: bool,
    /// Seconds a command runs before its end is told; 0 never.
    pub(crate) command_after: f32,
    /// The sessions' states the user is told of.
    pub(crate) notify_states: States,
    /// Seconds a turn takes before its end is told.
    pub(crate) done_after: f32,
    pub(crate) notify_workers: bool,
    /// Kept for the settings' page, as those after it: the daemon reads them itself.
    pub(crate) keep_awake: bool,
    pub(crate) push_command: Vec<String>,
    pub(crate) push_states: States,
    pub(crate) push_when: When,
    /// Minutes unused after which nobody is at a focused window.
    pub(crate) push_away_after: f32,
    /// Where a new window puts a new pane, and the shape the panes are retiled into.
    pub(crate) layout: Mode,
    pub(crate) auto_arrange: bool,
    /// The master pane's share, where the stack begins, and the direction of even's line.
    pub(crate) tiling: Tiling,
    /// How far the panes without the keys fade toward the background, 0 to 1.
    pub(crate) small: Small,
    pub(crate) fold_viewed: bool,
    pub(crate) dim: f32,
    /// What passes between two panes' sessions is shown moving along the borders.
    pub(crate) flow: bool,
    /// The preset the file names, whose look the keys of the look written go over.
    pub(crate) flow_preset: FlowPreset,
    /// Milliseconds such a mark takes.
    pub(crate) flow_duration: f32,
    /// What is read is shown too, not only what is typed.
    pub(crate) flow_reads: bool,
    pub(crate) flow_typed_color: ThemeColor,
    pub(crate) flow_read_color: ThemeColor,
    /// Logical pixels across.
    pub(crate) flow_width: f32,
    /// Cells: how long a mark's tail is at most.
    pub(crate) flow_tail: f32,
    /// A command line; empty: the daemon's own choice.
    pub(crate) shell: String,
    /// Command lines; empty: the desktop's.
    pub(crate) open_url: String,
    pub(crate) web_auto_open: bool,
    pub(crate) link_previews: bool,
    pub(crate) open_file: String,
    pub(crate) open_remote_file: String,
    pub(crate) open_remote_folder: String,
    pub(crate) answers: Answers,
    pub(crate) drafts: Drafts,
    pub(crate) hold_permissions: bool,
}

impl Default for Config {
    fn default() -> Self {
        let (flow_duration, flow_width, flow_tail, flow_reads, flow_typed_color, flow_read_color) = FlowPreset::Default.look();
        Self {
            font: None,
            ui_font: None,
            ui_scale: 1.0,
            ui_motion: true,
            ui_activity_style: MotionStyle::default(),
            ui_text_effect: TextEffect::default(),
            ui_waiting_effect: TextEffect::Breathe,
            edition: Edition::Custom,
            style: Style::default(),
            ui_sidebar_width: 256.0,
            size: 14.0,
            palette: Palette::default(),
            decorations: Decorations::None,
            topbar: true,
            topbar_folders: 0,
            keys: Keymap::default(),
            wrap: true,
            prompt_theme: "shell".into(),
            color_theme: crate::color_themes::DEFAULT.into(),
            color_theme_light: String::new(),
            color_theme_dark: String::new(),
            appearance: Appearance::Unknown,
            language: lang::Choice::Auto,
            start: StartOn::Recent,
            shift_enter_newline: true,
            paste_confirm: PasteConfirm::Unbracketed,
            strip_hidden: true,
            minimum_contrast: 1.0,
            cursor_style: CursorStyle::Block,
            cursor_blink: false,
            cursor_opacity: 1.0,
            scroll_lines: 3.0,
            scroll_program_lines: 3.0,
            history: subline_terminal_proto::settings::HISTORY as f32,
            mark_new: true,
            copy_on_select: false,
            link_click: LinkClick::Ctrl,
            upload_limit: 100.0,
            fetch_limit: 20.0,
            offer_ports: true,
            hint_style: hints::Style::Box,
            hint_color: hints::Tint::Yellow,
            line_height: 1.3,
            padding: 0.0,
            sidebar: true,
            sidebar_width: 28.0,
            preview_lines: 2,
            simple: false,
            command_after: 30.0,
            notify_states: States::default(),
            done_after: DONE_AFTER,
            notify_workers: false,
            keep_awake: false,
            push_command: Vec::new(),
            push_states: States::default(),
            push_when: When::default(),
            push_away_after: AWAY_AFTER,
            ssh_integration: false,
            layout: Mode::Auto,
            auto_arrange: true,
            tiling: Tiling { share: 0.667, stack: Stack::Right, line: Line::Auto },
            small: Small::Titles,
            fold_viewed: true,
            dim: 0.3,
            flow: true,
            flow_preset: FlowPreset::Default,
            flow_duration,
            flow_reads,
            flow_typed_color,
            flow_read_color,
            flow_width,
            flow_tail,
            shell: String::new(),
            open_url: String::new(),
            web_auto_open: true,
            link_previews: true,
            open_file: String::new(),
            open_remote_file: String::new(),
            open_remote_folder: String::new(),
            answers: Answers::Agent,
            drafts: Drafts::Keep,
            hold_permissions: false,
        }
    }
}

/// The OS's light or dark mode, as the window reads it: it chooses between `colors.theme_light`
/// and `colors.theme_dark`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Appearance {
    #[default]
    Unknown,
    Light,
    Dark,
}

/// The keys that name a colour theme: the one for any mode, then those for each.
pub(crate) const THEME_KEYS: [&str; 3] = ["colors.theme", "colors.theme_light", "colors.theme_dark"];

impl Appearance {
    /// The key whose colour theme is used in this mode: its own when `written` says it is
    /// written, else `colors.theme`.
    pub(crate) fn theme_key(self, written: impl Fn(&str) -> bool) -> &'static str {
        match self {
            Self::Light if written(THEME_KEYS[1]) => THEME_KEYS[1],
            Self::Dark if written(THEME_KEYS[2]) => THEME_KEYS[2],
            _ => THEME_KEYS[0],
        }
    }
}

/// The unit tests write settings as the window does, each test into a folder of its own that
/// goes when the test ends: not into the user's file.
#[cfg(test)]
pub(crate) fn path() -> PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use subline_terminal_testkit::Scratch;
    static MADE: AtomicUsize = AtomicUsize::new(0);
    thread_local! {
        static FOLDER: Scratch = Scratch::new(&format!("subline-terminal-test-{}", MADE.fetch_add(1, Ordering::Relaxed)));
    }
    FOLDER.with(|folder| folder.join("config.toml"))
}

#[cfg(not(test))]
pub use subline_terminal_proto::settings::path;

/// What the window keeps of its own beside the settings: hints it has shown once.
pub(crate) fn state_path() -> PathBuf {
    path().with_file_name("state.toml")
}

pub(crate) fn hex(s: &str) -> Option<Rgb> {
    hex_bytes(s).map(|c| c.map(|v| v as f32 / 255.0))
}

/// `#rrggbb`'s three bytes.
pub(crate) fn hex_bytes(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().strip_prefix('#')?;
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// Three bytes as `#rrggbb`.
pub fn hex_text([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// A colour as the `#rrggbb` that `hex` reads back as it.
fn rgb_text(rgb: Rgb) -> String {
    hex_text(rgb.map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8))
}

fn combos(value: &Value) -> Result<Vec<Combo>, String> {
    match value {
        Value::String(s) if s.trim().is_empty() => Ok(Vec::new()),
        Value::String(s) => Ok(vec![Combo::parse(s)?]),
        Value::Array(list) => list.iter().map(|v| v.as_str().ok_or("a key combination is text".to_owned()).and_then(Combo::parse)).collect(),
        _ => Err("keys are text or a list of text".into()),
    }
}

/// Settings are either bare names or a section and a name. Editions are read separately.
fn fields(table: &toml::Table) -> Vec<(String, &Value)> {
    let mut fields = Vec::new();
    for (key, value) in table {
        if key != "editions"
            && let Some(inner) = value.as_table()
        {
            fields.extend(inner.iter().map(|(part, value)| (format!("{key}.{part}"), value)));
        } else {
            fields.push((key.clone(), value));
        }
    }
    fields
}

impl Config {
    /// What the sessions started with these settings take from them: the shell, and whether
    /// its integration goes along over ssh. Their variables are the process's own.
    pub fn session_env(&self) -> SessionEnv {
        SessionEnv { shell: self.shell.clone(), ssh: self.ssh_integration, given: None }
    }

    /// The settings a window starts with, its colours those of the OS's `appearance`: the
    /// file's warnings go to stderr, and the words are in the settings' language from here on.
    pub fn for_window(appearance: Appearance) -> Self {
        let (config, warnings) = Self::load_in(appearance);
        for w in &warnings {
            eprintln!("subline-terminal: {}: {w}", path().display());
        }
        lang::set(lang::resolve(config.language));
        config
    }

    /// The file's settings and its warnings; no file is the defaults.
    pub fn load() -> (Self, Vec<String>) {
        Self::load_in(Appearance::Unknown)
    }

    /// As [`Self::load`], the colours those of the OS's `appearance`.
    pub(crate) fn load_in(appearance: Appearance) -> (Self, Vec<String>) {
        match std::fs::read_to_string(path()) {
            Ok(text) => Self::parse_in(&text, appearance),
            Err(_) => (Self { appearance, ..Self::default() }, Vec::new()),
        }
    }

    /// The colours a window has in the OS's `appearance`.
    pub fn colors_in(appearance: Appearance) -> subline_terminal_proto::Colors {
        Self::load_in(appearance).0.palette.colors()
    }

    pub fn parse(text: &str) -> (Self, Vec<String>) {
        Self::parse_in(text, Appearance::Unknown)
    }

    /// The key whose colour theme is in use.
    pub(crate) fn theme_key(&self) -> &'static str {
        self.appearance.theme_key(|key| KNOBS.iter().find(|k| k.key == key).is_some_and(|k| k.value(self).is_some()))
    }

    /// The colour theme in use: the one for the OS's mode, else `colors.theme`.
    pub(crate) fn theme_in_use(&self) -> &str {
        match self.theme_key() {
            "colors.theme_light" => &self.color_theme_light,
            "colors.theme_dark" => &self.color_theme_dark,
            _ => &self.color_theme,
        }
    }

    /// The setting at `key`, not one of `[keys]`, as the file writes it but text without its
    /// quotes: empty when it is left to what is found at run time, none when there is no such
    /// setting.
    pub fn text_of(&self, key: &str) -> Option<String> {
        let knob = KNOBS.iter().find(|k| k.key == key)?;
        Some(match knob.value(self) {
            Some(Value::String(s)) => s,
            value => value.map(|v| v.to_string()).unwrap_or_default(),
        })
    }

    /// How a program's screen is drawn where the program leaves it to the window.
    pub(crate) fn look(&self) -> crate::scene::Look {
        use subline_terminal_proto::CursorShape;
        let cursor = match self.cursor_style {
            CursorStyle::Block => CursorShape::Block,
            CursorStyle::Beam => CursorShape::Beam,
            CursorStyle::Underline => CursorShape::Underline,
        };
        crate::scene::Look { contrast: self.minimum_contrast, cursor, opacity: self.cursor_opacity }
    }

    /// Whether `cursor` blinks: as the program asked, else as the settings do where it chose
    /// no shape.
    pub(crate) fn blinks(&self, cursor: &subline_terminal_proto::Cursor) -> bool {
        cursor.blinking || (self.cursor_blink && cursor.shape == subline_terminal_proto::CursorShape::Default)
    }

    /// What a session an agent started waits at is left to the user.
    pub fn user_answers(&self) -> bool {
        self.answers == Answers::User
    }

    /// Whether an agent's hook holds a permission for an answer from elsewhere.
    pub fn holds_permissions(&self) -> bool {
        self.hold_permissions
    }

    /// `send --enter` leaves the user's draft as it was.
    pub fn keeps_drafts(&self) -> bool {
        self.drafts == Drafts::Keep
    }

    /// The text of a settings file read with the colours of the OS's `appearance`.
    pub(crate) fn parse_in(text: &str, appearance: Appearance) -> (Self, Vec<String>) {
        let mut warnings = Vec::new();
        let table = match text.parse::<toml::Table>() {
            Ok(table) => table,
            Err(err) => return (Self { appearance, ..Self::default() }, vec![err.to_string()]),
        };
        let edition = table.get("ui").and_then(|ui| ui.get("edition")).and_then(Value::as_str).and_then(Edition::named).unwrap_or_default();
        let mut config = Self { appearance, ..edition.defaults() };
        let mut seen = Vec::new();
        let mut layers = vec![(Edition::Custom, &table)];
        if let Some(editions) = table.get("editions").and_then(Value::as_table) {
            for (name, item) in editions {
                match (Edition::named(name), item.as_table()) {
                    (None | Some(Edition::Custom), _) => warnings.push(format!("editions.{name}: no such edition")),
                    (Some(_), None) => warnings.push(format!("editions.{name}: expected a table")),
                    (Some(which), Some(values)) => layers.push((which, values)),
                }
            }
        }
        for (layer, values) in layers {
            let mut inactive = Self::default();
            for (key, value) in fields(values) {
                if layer == Edition::Custom && key == "editions" && value.is_table() {
                    continue;
                }
                if layer == Edition::Custom
                    && let Some(name) = key.strip_prefix("keys.")
                {
                    let action = bindings::ACTIONS.iter().find(|b| b.name == name).map(|b| b.action);
                    let local = bindings::LOCALS.iter().find(|b| b.name == name).map(|b| b.action);
                    match (action, local, combos(value)) {
                        (None, None, _) => warnings.push(format!("{key}: no such action")),
                        (_, _, Err(err)) => warnings.push(format!("{key}: {err}")),
                        (Some(action), _, Ok(combos)) => config.keys.set(action, combos),
                        (None, Some(local), Ok(combos)) => config.keys.set_local(local, combos),
                    }
                    continue;
                }
                let Some(knob) = KNOBS.iter().find(|k| k.key == key) else {
                    warnings.push(format!("{}: no such setting", layer.path(&key)));
                    continue;
                };
                if layer != Edition::Custom && !Edition::owns(&key) {
                    warnings.push(format!("editions.{}.{key}: not an edition setting", layer.name()));
                } else if edition != layer && Edition::owns(&key) {
                    if let Err(why) = inactive.set(knob, value) {
                        warnings.push(format!("{}: {why}", layer.path(&key)));
                    }
                } else {
                    seen.push((knob, value));
                }
            }
        }
        // The colour themes and the marks' preset first: the keys whose defaults they set go over
        // them. The palette is the theme in use's once all three are read.
        let theme = |key: &str| THEME_KEYS.contains(&key);
        seen.sort_by_key(|(knob, _)| (!theme(knob.key), knob.key != "panes.flow_preset"));
        let mut painted = edition == Edition::Custom && !seen.iter().any(|(knob, _)| theme(knob.key));
        for (knob, value) in seen {
            if !painted && !theme(knob.key) {
                painted = true;
                config.paint();
            }
            if let Err(err) = config.set(knob, value) {
                warnings.push(format!("{}: {err}", edition.path(knob.key)));
            }
        }
        if !painted {
            config.paint();
        }
        (config, warnings)
    }

    /// The palette the theme in use's, at the opacity it has. A theme gone since it was read
    /// leaves the palette as it is.
    fn paint(&mut self) {
        if let Ok(palette) = crate::color_themes::load(self.theme_in_use()).and_then(|t| t.palette_of()) {
            let opacity = self.palette.opacity;
            self.palette = palette;
            self.palette.opacity = opacity;
        }
    }

    /// `value`, as the file has it at `knob`'s key, put in when it is of the knob's kind; else
    /// why it is not, and nothing is changed.
    fn set(&mut self, knob: &Knob, value: &Value) -> Result<(), String> {
        match (knob.kind, value) {
            (Kind::Number { min, max, set, .. }, Value::Integer(_) | Value::Float(_)) => {
                let v = value.as_float().or_else(|| value.as_integer().map(|i| i as f64)).unwrap_or_default();
                if !(min..=max).contains(&(v as f32)) {
                    return Err(format!("{v} is outside {min}~{max}"));
                }
                set(self, v as f32);
            }
            (Kind::Bool { set, .. }, Value::Boolean(on)) => set(self, *on),
            (Kind::Text { set, .. }, Value::String(s)) => set(self, s.trim().to_owned()),
            (Kind::Command { set, .. }, Value::Array(list)) => {
                let words = list.iter().map(|v| v.as_str().map(str::to_owned).ok_or_else(|| format!("{v} is not text"))).collect::<Result<_, _>>()?;
                set(self, words);
            }
            (Kind::Font { set, .. }, Value::String(s)) => set(self, Some(s.trim().to_owned()).filter(|s| !s.is_empty())),
            (Kind::Choice { names, set, .. }, Value::String(s)) => set(self, s).ok_or_else(|| format!("{s:?} is not one of {}", names.join(", ")))?,
            (Kind::Color { set, .. }, Value::String(s)) => set(self, hex(s).ok_or_else(|| format!("{s:?} is not #rrggbb"))?),
            (Kind::Colors, Value::Array(list)) => {
                if list.len() > 16 {
                    return Err(format!("{} colors, 16 at most", list.len()));
                }
                let colors: Vec<Rgb> = list.iter().map(|v| v.as_str().and_then(hex).ok_or_else(|| format!("{v} is not #rrggbb"))).collect::<Result<_, _>>()?;
                for (i, rgb) in colors.into_iter().enumerate() {
                    self.palette.set_named(i, rgb);
                }
            }
            (Kind::Theme { set, .. }, Value::String(s)) => {
                if s != "shell" {
                    crate::prompt::load(s)?;
                }
                set(self, s.clone());
            }
            (Kind::ColorTheme { set, .. }, Value::String(s)) => {
                crate::color_themes::load(s)?;
                set(self, s.clone());
            }
            (kind, value) => return Err(format!("{value} is not {}", kind_text(kind))),
        }
        Ok(())
    }
}

fn kind_text(kind: Kind) -> String {
    match kind {
        Kind::Number { min, max, .. } => format!("{min}~{max}"),
        Kind::Text { .. } => "text".into(),
        Kind::Command { .. } => "a program and its arguments, a list of texts".into(),
        Kind::Font { .. } => "a font family's name".into(),
        Kind::Choice { names, .. } => names.join(", "),
        Kind::Color { .. } => "#rrggbb".into(),
        Kind::Colors => "a list of #rrggbb".into(),
        Kind::Keys => "a key combination or a list of them".into(),
        Kind::Bool { .. } => "true, false".into(),
        Kind::Theme { .. } => "a theme's name: those carried, one in themes/NAME.toml beside this file, or shell".into(),
        Kind::ColorTheme { .. } => "a color theme's name: those carried, or one in colors/NAME.toml beside this file".into(),
    }
}

/// The table `config schema` prints: settings, then `[keys]`.
pub fn schema() -> String {
    let mut out = String::from("| key | what it does | unit | values | default |\n| --- | --- | --- | --- | --- |\n");
    for k in KNOBS {
        out.push_str(&format!("| `{}` | {} | {} | {} | {} |\n", k.key, k.about, k.unit, kind_text(k.kind), k.default()));
    }
    for (name, about, keys) in bindings::listed() {
        let keys: Vec<String> = keys.iter().map(|k| format!("\"{k}\"")).collect();
        out.push_str(&format!("| `keys.{name}` | {about} |  | {} | [{}] |\n", kind_text(Kind::Keys), keys.join(", ")));
    }
    out
}

/// Values a setting takes that are not its default, as the file writes them.
#[cfg(test)]
pub(crate) fn other_values(knob: &Knob) -> Vec<Value> {
    let named = |names: &[(&str, &str)]| names.iter().map(|(name, _)| Value::from(*name)).collect();
    let all: Vec<Value> = match knob.kind {
        Kind::Number { min, max, step, .. } => vec![number(min), number(max), number((min + step).min(max))],
        Kind::Bool { .. } => vec![Value::from(true), Value::from(false)],
        Kind::Text { .. } => vec![Value::from("some program --with {}")],
        Kind::Command { .. } => vec![Value::Array(["some program", "--with", "{text}"].map(Value::from).to_vec())],
        Kind::Font { .. } => vec![Value::from("Some Family")],
        Kind::Choice { names, .. } => names.iter().map(|name| Value::from(*name)).collect(),
        Kind::Color { .. } => vec![Value::from("#123456")],
        Kind::Colors => vec![Value::Array((0..16).map(|i| Value::from(format!("#0000{i:02x}"))).collect())],
        Kind::Theme { .. } => named(crate::prompt::THEMES),
        Kind::ColorTheme { .. } => named(crate::color_themes::COLOR_THEMES),
        Kind::Keys => Vec::new(),
    };
    let default = knob.value(&Config::default());
    all.into_iter().filter(|value| Some(value) != default.as_ref()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::{Keysym, Modifiers};

    #[test]
    fn a_setting_is_read_as_text_by_its_key() {
        let (c, warnings) = Config::parse("size = 15\n[agents]\nanswers = \"user\"\n");
        assert!(warnings.is_empty() && c.user_answers(), "{warnings:?}");
        let of = |key| c.text_of(key);
        assert_eq!((of("agents.answers").as_deref(), of("size").as_deref(), of("font").as_deref()), (Some("user"), Some("15"), Some("")));
        assert_eq!((of("agents"), of("keys.palette")), (None, None));
        assert!(!Config::default().user_answers(), "the agent answers");
    }

    #[test]
    fn the_settings_page_offers_the_history_the_daemon_takes() {
        let knob = KNOBS.iter().find(|k| k.key == "scroll.history").unwrap();
        let Kind::Number { min, max, .. } = knob.kind else { panic!("a number") };
        let (least, most) = subline_terminal_proto::settings::HISTORY_RANGE;
        assert_eq!((min, max), (least as f32, most as f32));
    }

    #[test]
    fn the_sidebar_style_and_widths_are_read_from_the_file() {
        let (c, warnings) = Config::parse("");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!((c.style, c.ui_sidebar_width, c.sidebar_width), (Style::Classic, 256.0, 28.0));

        for &style in Style::ALL {
            let name = style.name();
            let (c, warnings) = Config::parse(&format!("[ui]\nstyle = \"{name}\"\nsidebar_width = 320\n[sessions]\nsidebar_width = 32\n"));
            assert!(warnings.is_empty(), "{warnings:?}");
            assert_eq!((c.style, c.ui_sidebar_width, c.sidebar_width), (style, 320.0, 32.0));
        }
    }

    #[test]
    fn every_setting_written_as_its_default_is_the_default() {
        let text: String = KNOBS.iter().filter(|k| !k.default().is_empty()).map(|k| format!("{} = {}\n", k.key, k.default())).collect();
        let (c, warnings) = Config::parse(&text);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(format!("{c:?}"), format!("{:?}", Config::default()));
    }

    #[test]
    fn the_colour_theme_goes_under_the_colours_set_whatever_the_order() {
        let (c, warnings) = Config::parse("[colors]\nbackground = \"#000000\"\ntheme = \"nord\"\n[window]\nopacity = 0.5\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(c.palette.background, [0.0, 0.0, 0.0], "the one set wins");
        assert_eq!(c.palette.foreground, hex("#d8dee9").unwrap(), "nord's text");
        assert_eq!(c.palette.opacity, 0.5);
        let (_, warnings) = Config::parse("[colors]\ntheme = \"nope\"\n");
        assert!(warnings[0].starts_with("colors.theme: no color theme"), "{warnings:?}");
    }

    #[test]
    fn the_theme_in_use_is_the_one_for_the_os_mode_else_colors_theme() {
        let paper = || hex("#fbfaf7").unwrap();
        let golden = || hex("#13271b").unwrap();
        let pair = "[colors]\ntheme = \"paper\"\ntheme_dark = \"golden-tree-dark\"\n";
        for (appearance, background, key) in
            [(Appearance::Unknown, paper(), "colors.theme"), (Appearance::Light, paper(), "colors.theme"), (Appearance::Dark, golden(), "colors.theme_dark")]
        {
            let (c, warnings) = Config::parse_in(pair, appearance);
            assert!(warnings.is_empty(), "{warnings:?}");
            assert_eq!((c.palette.background, c.theme_key()), (background, key), "{appearance:?}");
        }
        let (c, _) = Config::parse_in("[colors]\ntheme_light = \"paper\"\ntheme_dark = \"golden-tree-dark\"\n", Appearance::Unknown);
        assert_eq!(c.palette.background, Palette::default().background, "not known: colors.theme, its default");
        let (c, _) = Config::parse_in("[colors]\ntheme_light = \"paper\"\n", Appearance::Dark);
        assert_eq!((c.theme_in_use(), c.palette.background), (crate::color_themes::DEFAULT, Palette::default().background), "the other mode's alone");

        let over = "[window]\nopacity = 0.5\n[colors]\nbackground = \"#000000\"\ntheme_light = \"paper\"\ntheme_dark = \"golden-tree-dark\"\n";
        for appearance in [Appearance::Light, Appearance::Dark] {
            let (c, _) = Config::parse_in(over, appearance);
            assert_eq!((c.palette.background, c.palette.opacity), ([0.0, 0.0, 0.0], 0.5), "[colors] over either");
        }
        let (c, _) = Config::parse_in(over, Appearance::Light);
        assert_eq!(c.palette.foreground, hex("#2b2b29").unwrap(), "paper's text under it");

        let (c, warnings) = Config::parse_in("[colors]\ntheme = \"paper\"\ntheme_dark = \"nope\"\n", Appearance::Dark);
        assert!(warnings.len() == 1 && warnings[0].starts_with("colors.theme_dark: no color theme"), "{warnings:?}");
        assert_eq!((c.theme_key(), c.palette.background), ("colors.theme", paper()), "a theme that is not there is not written");
    }

    #[test]
    fn the_files_settings_the_rest_default() {
        let (c, warnings) = Config::parse(
            "font = \"Noto Sans Mono\"\nsize = 16\nline_height = 1.5\n[colors]\nbackground = \"#000000\"\npalette = [\"#ff0000\"]\n[window]\ndecorations = \"client\"\npadding = 8\nopacity = 0.8\n",
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!((c.line_height, c.padding, c.palette.opacity), (1.5, 8.0, 0.8));
        assert_eq!((c.font.as_deref(), c.size, c.decorations), (Some("Noto Sans Mono"), 16.0, Decorations::Client));
        assert_eq!(c.palette.background, [0.0, 0.0, 0.0]);
        assert_eq!(c.palette.rgb(subline_terminal_proto::Color::Indexed(0)), [1.0, 0.0, 0.0]);
        assert_eq!(c.palette.foreground, Palette::default().foreground);
    }

    #[test]
    fn what_is_wrong_is_a_warning_and_keeps_the_default() {
        let (c, warnings) = Config::parse(
            "fnt = 1\nsize = 200\n[colors]\ncursor = \"red\"\n[window]\ndecorations = \"fancy\"\n[keys]\nfly = \"Ctrl+F\"\ncopy = \"Ctrl+Nope\"\n",
        );
        assert_eq!(c.size, 14.0);
        assert_eq!(c.decorations, Decorations::None);
        assert_eq!(c.palette.cursor, Palette::default().cursor);
        let copy = Combo::parse(bindings::ACTIONS[0].keys().next().unwrap()).unwrap();
        let held = Modifiers { ctrl: copy.ctrl, shift: copy.shift, alt: copy.alt, logo: copy.logo, ..Default::default() };
        assert_eq!(c.keys.action(copy.key, &held), Some(bindings::Action::Copy), "the default kept");
        let text = warnings.join("\n");
        for key in ["fnt", "size", "colors.cursor", "window.decorations", "keys.fly", "keys.copy"] {
            assert!(text.contains(&format!("{key}:")), "{key} in {text}");
        }
        let (_, broken) = Config::parse("size = ");
        assert_eq!(broken.len(), 1);
    }

    #[test]
    fn keys_rebound_and_turned_off() {
        let (c, warnings) = Config::parse("[keys]\nnew-window = \"Ctrl+N\"\nselect-all = []\ncopy = [\"Ctrl+Shift+C\", \"Ctrl+Shift+Y\"]\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        let ctrl = Modifiers { ctrl: true, ..Default::default() };
        let both = Modifiers { ctrl: true, shift: true, ..Default::default() };
        assert_eq!(c.keys.action(Keysym::n, &ctrl), Some(bindings::Action::NewWindow));
        assert_eq!(c.keys.action(Keysym::A, &both), None);
        assert_eq!(c.keys.action(Keysym::Y, &both), Some(bindings::Action::Copy));
        assert_eq!(c.keys.action(Keysym::Insert, &ctrl), None, "the list replaces the defaults");
    }

    #[test]
    fn a_screens_keys_are_rebound_in_the_same_table() {
        use bindings::{Local, Place};
        let (c, warnings) = Config::parse("[keys]\nlist-end = \"Alt+K\"\nfind-older = [\"F3\", \"Enter\"]\nhistory-copy = []\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        let none = Modifiers::default();
        assert_eq!(c.keys.local(Place::List, Keysym::k, &Modifiers { alt: true, ..none }), Some(Local::ListEnd));
        assert_eq!(c.keys.local(Place::List, Keysym::x, &Modifiers { ctrl: true, ..none }), None);
        assert_eq!(c.keys.local(Place::Find, Keysym::F3, &none), Some(Local::FindOlder));
        assert_eq!(c.keys.local(Place::History, Keysym::c, &Modifiers { ctrl: true, ..none }), None);
    }

    #[test]
    fn panes_are_laid_out_as_set_within_their_ranges() {
        let c = Config::default();
        let as_set = Tiling { share: 0.667, stack: Stack::Right, line: Line::Auto };
        assert_eq!((c.layout, c.auto_arrange, c.tiling, c.dim), (Mode::Auto, true, as_set, 0.3));
        let (c, warnings) = Config::parse("[panes]\nlayout = \"bsp\"\nstack = \"below\"\nmaster = 0.5\ndim = 0\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!((c.layout, c.tiling, c.dim), (Mode::Bsp, Tiling { share: 0.5, stack: Stack::Below, line: Line::Auto }, 0.0));
        let (c, tabs) = Config::parse("[panes]\nlayout = \"tabs\"\nstack = \"left\"\nmaster = 0.9\ndim = 1.5\n");
        assert_eq!((c.layout, c.tiling, c.dim), (Mode::Auto, as_set, 0.3), "the defaults kept");
        let (c, warnings) = Config::parse("[panes]\nlayout = \"master-stack\"\nauto_arrange = false\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!((c.layout, c.auto_arrange), (Mode::MasterStack, false));
        let text = tabs.join("\n");
        for key in ["panes.layout:", "panes.stack:", "panes.master:", "panes.dim:"] {
            assert!(text.contains(key), "{key} in {text}");
        }
        let (c, warnings) = Config::parse("[panes]\nlayout = \"even\"\neven_direction = \"column\"\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!((c.layout, c.tiling.line), (Mode::Even, Line::Column));
        let (c, warnings) = Config::parse("[panes]\neven_direction = \"diagonal\"\n");
        assert_eq!(c.tiling.line, Line::Auto, "the default kept");
        assert!(warnings.join("\n").contains("panes.even_direction:"), "{warnings:?}");
    }

    #[test]
    fn messages_between_panes_are_shown_unless_turned_off_for_as_long_as_set() {
        let c = Config::default();
        assert_eq!((c.flow, c.flow_duration), (true, 600.0));
        let (c, warnings) = Config::parse("[panes]\nflow = false\nflow_duration = 1200\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!((c.flow, c.flow_duration), (false, 1200.0));
        let (c, warnings) = Config::parse("[panes]\nflow_duration = 10000\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(c.flow_duration, 10000.0, "ten seconds at most");
        let (c, warnings) = Config::parse("[panes]\nflow = 1\nflow_duration = 20\n");
        assert_eq!((c.flow, c.flow_duration), (true, 600.0), "the defaults kept");
        let text = warnings.join("\n");
        assert!(text.contains("panes.flow:") && text.contains("panes.flow_duration:"), "{text}");
    }

    #[test]
    fn the_look_of_a_messages_mark_is_read_within_its_ranges_and_defaults_to_the_accent_and_green_3_pixels_and_24_cells() {
        let c = Config::default();
        assert!(c.flow_reads);
        assert_eq!(
            (c.flow_typed_color.color(), c.flow_read_color.color()),
            (crate::tui::ACCENT, crate::tui::GREEN),
            "the theme's bright blue and bright green"
        );
        assert_eq!((c.flow_width, c.flow_tail), (3.0, 24.0));

        let (c, warnings) =
            Config::parse("[panes]\nflow_reads = false\nflow_typed_color = \"magenta\"\nflow_read_color = \"bright-yellow\"\nflow_width = 6\nflow_tail = 0\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            (c.flow_reads, c.flow_typed_color, c.flow_read_color, c.flow_width, c.flow_tail),
            (false, ThemeColor::Magenta, ThemeColor::BrightYellow, 6.0, 0.0)
        );

        let (c, warnings) = Config::parse(
            "[panes]\nflow_reads = \"no\"\nflow_typed_color = \"#ff0000\"\nflow_read_color = \"bright green\"\nflow_width = 0.5\nflow_tail = 100\n",
        );
        let d = Config::default();
        assert_eq!(
            (c.flow_reads, c.flow_typed_color, c.flow_read_color, c.flow_width, c.flow_tail),
            (true, d.flow_typed_color, d.flow_read_color, 3.0, 24.0),
            "the defaults kept"
        );
        let text = warnings.join("\n");
        for key in [
            "panes.flow_reads:",
            "panes.flow_typed_color: \"#ff0000\" is not one of black,",
            "panes.flow_read_color:",
            "panes.flow_width: 0.5 is outside 1~12",
            "panes.flow_tail: 100 is outside 0~80",
        ] {
            assert!(text.contains(key), "{key} in {text}");
        }
    }

    #[test]
    fn a_preset_sets_the_marks_look_and_the_keys_written_go_over_it_in_any_order() {
        let look = |c: &Config| (c.flow_duration, c.flow_width, c.flow_tail, c.flow_reads, c.flow_typed_color, c.flow_read_color);
        let d = Config::default();
        assert_eq!((d.flow_preset, FlowPreset::of(&d)), (FlowPreset::Default, Some(FlowPreset::Default)), "the defaults are the default preset's");
        let (c, warnings) = Config::parse("[panes]\nflow_preset = \"vivid\"\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(look(&c), (900.0, 6.0, 48.0, true, ThemeColor::BrightMagenta, ThemeColor::BrightYellow));
        assert_eq!(FlowPreset::of(&c), Some(FlowPreset::Vivid));
        let (c, warnings) = Config::parse("[panes]\nflow_preset = \"quiet\"\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(look(&c), (400.0, 2.0, 12.0, false, ThemeColor::Blue, ThemeColor::Green));
        let (c, warnings) = Config::parse("[panes]\nflow_width = 5\nflow_preset = \"slow\"\n");
        assert!(warnings.is_empty(), "together, no warning: {warnings:?}");
        assert_eq!((c.flow_duration, c.flow_width, c.flow_preset), (2400.0, 5.0, FlowPreset::Slow), "the key written goes over, whatever the order");
        assert_eq!(FlowPreset::of(&c), None, "a look of its own");
        let (c, warnings) = Config::parse("[panes]\nflow_preset = \"loud\"\nflow_tail = 30\n");
        assert_eq!(warnings, ["panes.flow_preset: \"loud\" is not one of default, quiet, vivid, slow"]);
        assert_eq!((c.flow_preset, c.flow_duration, c.flow_tail), (FlowPreset::Default, 600.0, 30.0));
        let names: Vec<&str> = FlowPreset::ALL.iter().map(|p| p.name()).collect();
        for (i, p) in FlowPreset::ALL.iter().enumerate() {
            let c = p.applied(&d);
            assert_eq!(FlowPreset::of(&c), Some(*p), "{}", names[i]);
            for knob in KNOBS.iter().filter(|k| FLOW_LOOK.contains(&k.key)) {
                let (back, warnings) = Config::parse(&written(knob.key, &knob.value(&c).unwrap()));
                assert!(warnings.is_empty(), "{}'s {}: {warnings:?}", names[i], knob.key);
                assert_eq!(knob.value(&back), knob.value(&c), "{}'s {} in its range", names[i], knob.key);
            }
        }
    }

    #[test]
    fn the_schema_lists_the_settings_of_the_table_and_the_actions_each_once() {
        let s = schema();
        let listed: Vec<&str> = s.lines().skip(2).map(|row| row.split('`').nth(1).expect("a key")).collect();
        let keys: Vec<String> = KNOBS.iter().map(|k| k.key.to_owned()).chain(bindings::listed().map(|(name, ..)| format!("keys.{name}"))).collect();
        assert_eq!(listed, keys);
        assert!(keys.iter().enumerate().all(|(i, key)| !keys[..i].contains(key)), "a key twice");
        assert_eq!(s.lines().filter(|row| row.matches(" | ").count() != 4).count(), 0, "five columns a row");
    }

    /// `key = value` as a file has it, in its table.
    fn written(key: &str, value: &Value) -> String {
        match key.split_once('.') {
            Some((table, name)) => format!("[{table}]\n{name} = {value}\n"),
            None => format!("{key} = {value}\n"),
        }
    }

    #[test]
    fn every_setting_is_read_back_as_the_file_has_it_and_changes_no_other() {
        let defaults = Config::default();
        for knob in KNOBS {
            let others = other_values(knob);
            assert!(!others.is_empty(), "{}: a value that is not the default", knob.key);
            for value in others {
                let (c, warnings) = Config::parse(&written(knob.key, &value));
                assert!(warnings.is_empty(), "{} = {value}: {warnings:?}", knob.key);
                assert_eq!(knob.value(&c), Some(value.clone()), "{}", knob.key);
                // A colour theme is its colours too, and a preset its look.
                let theme = matches!(knob.kind, Kind::ColorTheme { .. });
                let preset = knob.key == "panes.flow_preset";
                for other in KNOBS.iter().filter(|other| {
                    other.key != knob.key
                        && !(theme && other.key.starts_with("colors."))
                        && !(preset && FLOW_LOOK.contains(&other.key))
                        && !(knob.key == "ui.edition" && Edition::owns(other.key))
                }) {
                    assert_eq!(other.value(&c), other.value(&defaults), "{} with {} = {value}", other.key, knob.key);
                }
            }
        }
    }

    #[test]
    fn a_value_that_is_not_taken_is_warned_of_with_what_is_and_the_default_stays() {
        let defaults = format!("{:?}", Config::default());
        for knob in KNOBS {
            let outside = |v: f32, min: f32, max: f32| (number(v), format!("{} is outside {min}~{max}", number(v)));
            let mut bad: Vec<(Value, String)> = match knob.kind {
                Kind::Number { min, max, .. } => vec![outside(max + 1.0, min, max), outside(min - 1.0, min, max)],
                Kind::Choice { names, .. } => vec![(Value::from("nope"), format!("\"nope\" is not one of {}", names.join(", ")))],
                Kind::Color { .. } => vec![(Value::from("red"), "\"red\" is not #rrggbb".into())],
                Kind::Colors => vec![
                    (Value::Array(vec![Value::from("#000000"); 17]), "17 colors, 16 at most".into()),
                    (Value::Array(vec![Value::from("#000000"), Value::from("red")]), "\"red\" is not #rrggbb".into()),
                    (Value::Array(vec![Value::from("#000000"), Value::from(3)]), "3 is not #rrggbb".into()),
                ],
                Kind::Theme { .. } => vec![(Value::from("no-such"), "no theme \"no-such\" (carried: ".into())],
                Kind::ColorTheme { .. } => vec![(Value::from("no-such"), "no color theme \"no-such\" (carried: ".into())],
                Kind::Command { .. } => vec![(Value::Array(vec![Value::from("send"), Value::from(3)]), "3 is not text".into())],
                Kind::Bool { .. } | Kind::Text { .. } | Kind::Font { .. } | Kind::Keys => Vec::new(),
            };
            let other = match knob.kind {
                Kind::Number { .. } | Kind::Bool { .. } | Kind::Colors => Value::from("much"),
                _ => Value::from(3),
            };
            bad.push((other.clone(), format!("{other} is not {}", kind_text(knob.kind))));
            for (value, why) in bad {
                let (c, warnings) = Config::parse(&written(knob.key, &value));
                assert_eq!(warnings.len(), 1, "{} = {value}: {warnings:?}", knob.key);
                assert!(warnings[0].starts_with(&format!("{}: {why}", knob.key)), "{} = {value}: {warnings:?}", knob.key);
                assert_eq!(format!("{c:?}"), defaults, "{} = {value}", knob.key);
            }
        }
    }

    #[test]
    fn every_choice_has_names_of_its_own_that_are_read_back() {
        for knob in KNOBS {
            let Kind::Choice { names, get, set } = knob.kind else { continue };
            assert!(names.len() > 1 && names.contains(&get(&Config::default())), "{}", knob.key);
            for (i, name) in names.iter().enumerate() {
                assert!(!names[..i].contains(name), "{}: {name} twice", knob.key);
                let mut c = Config::default();
                assert_eq!((set(&mut c, name), get(&c)), (Some(()), *name), "{}", knob.key);
                assert_eq!((set(&mut c, "no such name"), get(&c)), (None, *name), "{}: refused, as it was", knob.key);
            }
        }
        fn agree<T: Copy + PartialEq + std::fmt::Debug>(all: &[T], names: &[&str], name: fn(T) -> &'static str, named: fn(&str) -> Option<T>) {
            assert_eq!(all.iter().map(|value| name(*value)).collect::<Vec<_>>(), names);
            assert_eq!(names.iter().map(|name| named(name)).collect::<Vec<_>>(), all.iter().map(|value| Some(*value)).collect::<Vec<_>>());
            assert_eq!(named("no such name"), None);
        }
        agree(Decorations::ALL, Decorations::NAMES, Decorations::name, Decorations::named);
        agree(PasteConfirm::ALL, PasteConfirm::NAMES, PasteConfirm::name, PasteConfirm::named);
        agree(StartOn::ALL, StartOn::NAMES, StartOn::name, StartOn::named);
        agree(hints::Style::ALL, hints::Style::NAMES, hints::Style::name, hints::Style::named);
        agree(hints::Tint::ALL, hints::Tint::NAMES, hints::Tint::name, hints::Tint::named);
        agree(ThemeColor::ALL, ThemeColor::NAMES, ThemeColor::name, ThemeColor::named);
        agree(FlowPreset::ALL, FlowPreset::NAMES, FlowPreset::name, FlowPreset::named);
        agree(&MotionStyle::ALL, MotionStyle::NAMES, MotionStyle::key, MotionStyle::named);
        agree(&TextEffect::ALL, TextEffect::NAMES, TextEffect::key, TextEffect::named);
        agree(lang::Choice::ALL, lang::Choice::NAMES, lang::Choice::name, lang::Choice::named);
        agree(&Mode::ALL, LAYOUTS, Mode::name, Mode::named);
        agree(Small::ALL, Small::NAMES, Small::name, Small::named);
        agree(Stack::ALL, Stack::NAMES, Stack::name, Stack::named);
        agree(Line::ALL, Line::NAMES, Line::name, Line::named);
    }

    #[test]
    fn the_shell_and_what_opens_links_and_files_are_the_desktops_unless_set() {
        let c = Config::default();
        assert_eq!((c.shell.as_str(), c.open_url.as_str(), c.open_file.as_str()), ("", "", ""));
        let (c, warnings) = Config::parse(
            r#"shell = '"C:\Program Files\Git\bin\bash.exe" -l'
font = "Iosevka"
[open]
url = " firefox --new-tab "
file = "code --goto {}"
"#,
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(c.shell, r#""C:\Program Files\Git\bin\bash.exe" -l"#);
        assert_eq!((c.open_url.as_str(), c.open_file.as_str(), c.font.as_deref()), ("firefox --new-tab", "code --goto {}", Some("Iosevka")));
        let (c, warnings) = Config::parse("shell = 1\n[open]\nfile = [\"code\"]\nweb = \"x\"\n");
        assert_eq!((c.shell.as_str(), c.open_file.as_str()), ("", ""));
        let text = warnings.join("\n");
        for key in ["shell:", "open.file:", "open.web:"] {
            assert!(text.contains(key), "{key} in {text}");
        }
        let s = schema();
        assert!(["`shell`", "`open.url`", "`open.file`"].iter().all(|k| s.contains(k)));
    }

    #[test]
    fn the_start_is_the_sessions_unless_a_new_one_is_chosen() {
        assert_eq!(Config::parse("").0.start, StartOn::Recent);
        assert_eq!(Config::parse("start = \"new\"\n").0.start, StartOn::New);
        let (c, warnings) = Config::parse("start = \"list\"\n");
        assert_eq!((c.start, warnings.len()), (StartOn::Recent, 1));
    }

    #[test]
    fn a_name_of_an_earlier_format_is_warned_of_as_any_unknown_one() {
        let warned = |text: &str| Config::parse(text).1;
        assert_eq!(warned("start = \"pick\"\n"), ["start: \"pick\" is not one of recent, new"]);
        assert_eq!(warned("[sessions]\nsplit = 20\n"), ["sessions.split: no such setting"]);
        assert_eq!(warned("[keys]\npick-session = \"Ctrl+Shift+O\"\n"), ["keys.pick-session: no such action"]);
        assert_eq!(Config::parse("start = \"pick\"\n").0.start, StartOn::Recent, "the default stays");
    }
}
