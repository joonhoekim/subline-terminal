//! `$XDG_CONFIG_HOME/subline-terminal/config.toml`. Every key has its description, kind and
//! default in one table (`subline-terminal config schema`); a key missing keeps its default,
//! and one unknown, of the wrong kind or out of range is a warning (`config check`) and keeps it
//! too: nothing in the file stops the terminal.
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

use toml::Value;

use crate::{
    bindings::{self, Combo, Keymap},
    palette::{Palette, Rgb},
    panes::Mode,
};

#[derive(Debug, Clone, Copy)]
pub(crate) enum Kind {
    /// `step`: how far the settings screen's ←→ moves it.
    Number {
        min: f64,
        max: f64,
        step: f64,
    },
    Text,
    /// A font family's name, of those installed (`font::installed`).
    Font,
    Choice(&'static [&'static str]),
    Color,
    /// Up to 16 colours.
    Colors,
    /// One key combination or a list of them; none turns the action off.
    Keys,
    Bool,
    /// A prompt theme's name (`prompt::names`).
    Theme,
    /// A colour theme's name.
    Scheme,
}

pub(crate) struct Knob {
    pub(crate) key: &'static str,
    pub(crate) about: &'static str,
    pub(crate) kind: Kind,
    /// As written in the file; empty when the default is chosen at run time.
    pub(crate) default: &'static str,
    pub(crate) unit: &'static str,
}

/// An enum of a setting's named values, as `panes::Mode` is: `ALL` in the order written,
/// `NAMES` as the file has them in that order, `name()` and `named()` between the two.
macro_rules! choice {
    ($(#[$meta:meta])* $vis:vis enum $name:ident { $($(#[$of:meta])* $variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
        $vis enum $name {
            $($(#[$of])* $variant),+
        }

        impl $name {
            pub(crate) const ALL: &'static [Self] = &[$(Self::$variant),+];
            pub(crate) const NAMES: &'static [&'static str] = &[$($text),+];

            pub(crate) fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }

            pub(crate) fn named(name: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|c| c.name() == name)
            }
        }
    };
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

const fn knob(key: &'static str, kind: Kind, default: &'static str, unit: &'static str, about: &'static str) -> Knob {
    Knob { key, about, kind, default, unit }
}

pub(crate) const LANGUAGES: &[&str] = &["auto", "ko", "en", "ja"];
pub(crate) const STARTS: &[&str] = &["recent", "new"];
pub(crate) const HINT_STYLES: &[&str] = &["box", "underline", "label"];
/// `panes::Mode`'s names.
pub(crate) const LAYOUTS: &[&str] = &["master-stack", "bsp"];
/// The named colours a hint may take, as the colour theme has them.
pub(crate) const HINT_COLORS: &[&str] = &["yellow", "red", "green", "blue", "magenta", "cyan"];

pub(crate) const KNOBS: &[Knob] = &[
    knob(
        "font",
        Kind::Font,
        "",
        "",
        "The family text is drawn in (Enter on the page lists those installed, the window following the choice); others fill in what it lacks. Empty: the system's monospace (fontconfig's), else the first of JetBrains Mono, DejaVu Sans Mono, Noto Sans Mono, Liberation Mono",
    ),
    knob("size", Kind::Number { min: 6.0, max: 72.0, step: 1.0 }, "14", "px", "The text's size, logical pixels"),
    knob(
        "wrap",
        Kind::Bool,
        "true",
        "",
        "Lines longer than the window go on in the next row; false shows them whole, to move along sideways (Ctrl+Shift+G switches a window)",
    ),
    knob("line_height", Kind::Number { min: 1.0, max: 2.5, step: 0.05 }, "1.3", "×", "A row's height, times the text's size"),
    knob(
        "colors.theme",
        Kind::Scheme,
        "\"catppuccin-mocha\"",
        "",
        "The colors as a whole, a theme carried or colors/NAME.toml beside this file (Enter on the page lists them, drawn). A color changed on the page makes a theme of your own from it; colors written in [colors] go over it",
    ),
    knob("colors.foreground", Kind::Color, "\"#cdd6f4\"", "", "Text"),
    knob("colors.background", Kind::Color, "\"#1e1e2e\"", "", "Behind the text"),
    knob("colors.cursor", Kind::Color, "\"#f5e0dc\"", "", "The cursor"),
    knob("colors.selection", Kind::Color, "\"#b4befe\"", "", "Behind selected text"),
    knob("colors.palette", Kind::Colors, "", "", "The 16 named colors, black to bright white; those left out keep theirs"),
    knob(
        "window.decorations",
        Kind::Choice(Decorations::NAMES),
        "\"none\"",
        "",
        "none: no title bar (the window manager closes and moves windows). client: the terminal draws a title bar with a close button, for desktops that give windows none",
    ),
    knob(
        "window.topbar",
        Kind::Bool,
        "true",
        "",
        "The bar along the top: the session's name, folder and program, with buttons for the sidebar, finding and the settings; with decorations = client it is the title bar too",
    ),
    knob(
        "window.topbar_folders",
        Kind::Number { min: 0.0, max: 9.0, step: 1.0 },
        "0",
        "folders",
        "How much of the session's folder the bar along the top shows: its last so many folders, or at 0 the whole path",
    ),
    knob(
        "prompt.theme",
        Kind::Theme,
        "\"shell\"",
        "",
        "The shell's prompt (bash): shell keeps the one bash's own setup makes (starship and the like), else a theme the terminal draws (Enter on the page lists them, drawn)",
    ),
    knob(
        "start",
        Kind::Choice(STARTS),
        "\"recent\"",
        "",
        "What subline-terminal opens with no arguments, beside the sessions: recent, the session used last that no other window shows (a new one when there is none); new, a new session (new, attach and run say it outright)",
    ),
    knob(
        "shell",
        Kind::Text,
        "",
        "",
        "The program a new session runs, with its arguments (zsh -l, pwsh -NoLogo, wsl.exe ~); \"…\" or '…' keep spaces in one, a program's whole path needs none. bash and PowerShell given alone get the terminal's integration. Empty: $SHELL, else the login shell, else /bin/sh; on Windows SHELL when it is a Windows path, else pwsh, else powershell",
    ),
    knob(
        "open.url",
        Kind::Text,
        "",
        "",
        "What opens a link (https:, mailto: and the like): a program and its arguments, the link in place of {} or after them. Empty: the desktop's (xdg-open; on macOS the default app; on Windows web and mail links only, in theirs)",
    ),
    knob(
        "open.file",
        Kind::Text,
        "",
        "",
        "What opens a file (a full path, a file: link, a path written in the session's text, the settings file too): a program and its arguments, the path in place of {} or after them, {line} and {col} the place written after a path (code --goto {}:{line}:{col}). A folder keeps the desktop's. Empty: xdg-open; on macOS the text editor (open -t); on Windows Notepad",
    ),
    knob(
        "language",
        Kind::Choice(LANGUAGES),
        "\"auto\"",
        "",
        "The words of the terminal's own screens: auto follows LC_ALL, LC_MESSAGES, LANG (Korean, Japanese, else English)",
    ),
    knob(
        "sessions.sidebar",
        Kind::Bool,
        "true",
        "",
        "A new window opens with the sessions beside the terminal; false, with the session alone (Ctrl+Shift+B collapses and brings them back in each window)",
    ),
    knob(
        "hints.style",
        Kind::Choice(HINT_STYLES),
        "\"box\"",
        "",
        "How what hints label is shown (Ctrl+Shift+E): box, a box round the label and what it picks, which is underlined; underline, underlined alone; label, the label alone",
    ),
    knob(
        "hints.color",
        Kind::Choice(HINT_COLORS),
        "\"yellow\"",
        "",
        "The color of hints' labels and boxes: one of the color theme's named colors, so it follows the theme",
    ),
    knob(
        "paste.confirm",
        Kind::Choice(PasteConfirm::NAMES),
        "\"unbracketed\"",
        "",
        "Asks before pasting text of more than one line (Enter pastes, any other key does not): unbracketed, when the program has not turned bracketed paste on and each line would run; multiline, always; never",
    ),
    knob(
        "notify.command_after",
        Kind::Number { min: 0.0, max: 3600.0, step: 5.0 },
        "30",
        "s",
        "Tells when a command of the shell ends that ran this long, while the window is not focused or shows another session (the shell marks commands with OSC 133); 0 never",
    ),
    knob(
        "shell_integration.ssh",
        Kind::Bool,
        "false",
        "",
        "bash's integration goes along over ssh: a plain ssh HOST typed in a session starts bash there with it (prompts to jump between, the output of a command, the history), writing nothing there. ssh with a command, a forward or a RemoteCommand is as it was. For new sessions",
    ),
    knob(
        "panes.layout",
        Kind::Choice(LAYOUTS),
        "\"master-stack\"",
        "",
        "Where a new window puts a new pane, and the shape retiling gives the panes: master-stack, a big pane at the left and the others stacked at its right; bsp, the focused pane halved along its longer side",
    ),
    knob(
        "panes.master",
        Kind::Number { min: 0.2, max: 0.8, step: 0.05 },
        "0.667",
        "",
        "How much of the width the master pane takes, in master-stack, when the stack begins and when the panes are made even",
    ),
    knob(
        "panes.dim",
        Kind::Number { min: 0.0, max: 1.0, step: 0.05 },
        "0.3",
        "",
        "How far the panes without the keys fade toward the background; 0 not at all",
    ),
    knob(
        "sessions.preview_lines",
        Kind::Number { min: 0.0, max: 4.0, step: 1.0 },
        "2",
        "lines",
        "How many of a session's last lines the sessions beside the terminal show under it: the end of its newest command's output, or what its program says (an agent's answer); 0 shows none",
    ),
    knob(
        "sessions.simple",
        Kind::Bool,
        "false",
        "",
        "A new window's sessions beside the terminal take one row each, the name and when it last wrote: for many sessions in a small window (Simple at the sidebar's top switches each window)",
    ),
    knob("sessions.sidebar_width", Kind::Number { min: 16.0, max: 60.0, step: 1.0 }, "28", "cells", "The sessions beside the terminal, how wide"),
    knob("window.padding", Kind::Number { min: 0.0, max: 64.0, step: 1.0 }, "8", "px", "The margin round the text, logical pixels"),
    knob(
        "window.opacity",
        Kind::Number { min: 0.1, max: 1.0, step: 0.05 },
        "1",
        "",
        "How much the background hides what is behind the window: 1 wholly, less lets it show through (where the compositor allows)",
    ),
];

#[derive(Debug, Clone)]
pub struct Config {
    pub(crate) font: Option<String>,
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
    pub(crate) language: String,
    /// What the terminal opens with no arguments (`STARTS`).
    pub(crate) start: String,
    pub(crate) paste_confirm: PasteConfirm,
    /// How hints show what they pick (`HINT_STYLES`), and in which named colour (`HINT_COLORS`).
    pub(crate) hint_style: String,
    pub(crate) hint_color: String,
    /// Times the text's size.
    pub(crate) line_height: f32,
    /// Logical pixels.
    pub(crate) padding: f32,
    pub(crate) opacity: f32,
    pub(crate) sidebar: bool,
    /// Cells.
    pub(crate) sidebar_width: f32,
    pub(crate) preview_lines: usize,
    pub(crate) simple: bool,
    /// bash's integration wraps ssh in new sessions.
    pub(crate) ssh_integration: bool,
    /// Seconds a command runs before its end is told; 0 never.
    pub(crate) command_after: f32,
    /// Where a new window puts a new pane, and the shape the panes are retiled into.
    pub(crate) layout: Mode,
    /// The master pane's share of the width.
    pub(crate) master: f32,
    /// How far the panes without the keys fade toward the background, 0 to 1.
    pub(crate) dim: f32,
    /// A command line; empty: the daemon's own choice.
    pub(crate) shell: String,
    /// Command lines; empty: the desktop's.
    pub(crate) open_url: String,
    pub(crate) open_file: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            font: None,
            size: 14.0,
            palette: Palette::default(),
            decorations: Decorations::None,
            topbar: true,
            topbar_folders: 0,
            keys: Keymap::default(),
            wrap: true,
            prompt_theme: "shell".into(),
            color_theme: crate::color_themes::DEFAULT.into(),
            language: "auto".into(),
            start: "recent".into(),
            paste_confirm: PasteConfirm::Unbracketed,
            hint_style: "box".into(),
            hint_color: "yellow".into(),
            line_height: 1.3,
            padding: 8.0,
            opacity: 1.0,
            sidebar: true,
            sidebar_width: 28.0,
            preview_lines: 2,
            simple: false,
            command_after: 30.0,
            ssh_integration: false,
            layout: Mode::MasterStack,
            master: 0.667,
            dim: 0.3,
            shell: String::new(),
            open_url: String::new(),
            open_file: String::new(),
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
pub fn path() -> PathBuf {
    // Windows has no HOME but in Git Bash: the window opened from the Start menu reads the same
    // file through the profile's folder.
    let home = std::env::var_os("HOME").or_else(|| if cfg!(windows) { std::env::var_os("USERPROFILE") } else { None });
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(home.unwrap_or_default()).join(".config"));
    config.join("subline-terminal").join("config.toml")
}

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
pub(crate) fn hex_text([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn combos(value: &Value) -> Result<Vec<Combo>, String> {
    match value {
        Value::String(s) if s.trim().is_empty() => Ok(Vec::new()),
        Value::String(s) => Ok(vec![Combo::parse(s)?]),
        Value::Array(list) => list.iter().map(|v| v.as_str().ok_or("a key combination is text".to_owned()).and_then(Combo::parse)).collect(),
        _ => Err("keys are text or a list of text".into()),
    }
}

impl Config {
    /// What the sessions this process starts take from the settings: the shell, and whether
    /// its integration goes along over ssh.
    pub fn for_sessions(&self) {
        subline_terminal_proto::set_shell(&self.shell);
        subline_terminal_proto::set_ssh(self.ssh_integration);
    }

    /// The settings a window starts with, and `start` as they have it for a window opened with
    /// no word of what to show: the file's warnings go to stderr, and the words are in the
    /// settings' language from here on.
    pub fn for_window(start: crate::start::Start) -> (Self, crate::start::Start) {
        let (config, warnings) = Self::load();
        for w in &warnings {
            eprintln!("subline-terminal: {}: {w}", path().display());
        }
        crate::lang::set(crate::lang::resolve(&config.language));
        let start = start.with_setting(&config.start);
        (config, start)
    }

    /// The file's settings and its warnings; no file is the defaults.
    pub fn load() -> (Self, Vec<String>) {
        match std::fs::read_to_string(path()) {
            Ok(text) => Self::parse(&text),
            Err(_) => (Self::default(), Vec::new()),
        }
    }

    pub fn parse(text: &str) -> (Self, Vec<String>) {
        let mut config = Self::default();
        let mut warnings = Vec::new();
        let table = match text.parse::<toml::Table>() {
            Ok(table) => table,
            Err(err) => return (config, vec![err.to_string()]),
        };
        let mut seen = Vec::new();
        for (key, value) in &table {
            match (key.as_str(), value) {
                ("keys", Value::Table(keys)) => {
                    for (name, value) in keys {
                        let action = bindings::ACTIONS.iter().find(|(_, n, ..)| n == name).map(|(a, ..)| *a);
                        let local = bindings::LOCALS.iter().find(|(_, n, ..)| n == name).map(|(l, ..)| *l);
                        match (action, local, combos(value)) {
                            (None, None, _) => warnings.push(format!("keys.{name}: no such action")),
                            (_, _, Err(err)) => warnings.push(format!("keys.{name}: {err}")),
                            (Some(action), _, Ok(combos)) => config.keys.set(action, combos),
                            (None, Some(local), Ok(combos)) => config.keys.set_local(local, combos),
                        }
                    }
                }
                (section, Value::Table(inner)) => {
                    for (name, value) in inner {
                        seen.push((format!("{section}.{name}"), value.clone()));
                    }
                }
                (key, value) => seen.push((key.to_owned(), value.clone())),
            }
        }
        // The colour theme first: the colours of [colors] go over it.
        seen.sort_by_key(|(key, _)| key != "colors.theme");
        for (key, value) in seen {
            let Some(knob) = KNOBS.iter().find(|k| k.key == key) else {
                warnings.push(format!("{key}: no such setting"));
                continue;
            };
            if let Err(err) = config.set(knob, &value) {
                warnings.push(format!("{key}: {err}"));
            }
        }
        (config, warnings)
    }

    fn set(&mut self, knob: &Knob, value: &Value) -> Result<(), String> {
        let p = &mut self.palette;
        match (knob.kind, value) {
            (Kind::Number { min, max, .. }, Value::Integer(_) | Value::Float(_)) => {
                let v = value.as_float().or_else(|| value.as_integer().map(|i| i as f64)).unwrap_or_default();
                if !(min..=max).contains(&v) {
                    return Err(format!("{v} is outside {min}~{max}"));
                }
                match knob.key {
                    "size" => self.size = v as f32,
                    "line_height" => self.line_height = v as f32,
                    "window.padding" => self.padding = v as f32,
                    "window.topbar_folders" => self.topbar_folders = v as usize,
                    "sessions.sidebar_width" => self.sidebar_width = v as f32,
                    "sessions.preview_lines" => self.preview_lines = v as usize,
                    "notify.command_after" => self.command_after = v as f32,
                    "panes.master" => self.master = v as f32,
                    "panes.dim" => self.dim = v as f32,
                    "window.opacity" => {
                        self.opacity = v as f32;
                        self.palette.opacity = v as f32;
                    }
                    _ => unreachable!("a number knob is set here"),
                }
            }
            (Kind::Bool, Value::Boolean(b)) => match knob.key {
                "sessions.sidebar" => self.sidebar = *b,
                "sessions.simple" => self.simple = *b,
                "window.topbar" => self.topbar = *b,
                "shell_integration.ssh" => self.ssh_integration = *b,
                "wrap" => self.wrap = *b,
                _ => unreachable!("a true-or-false knob is set here"),
            },
            (Kind::Theme, Value::String(s)) => {
                if s != "shell" {
                    crate::prompt::load(s)?;
                }
                self.prompt_theme = s.clone();
            }
            (Kind::Scheme, Value::String(s)) => {
                let opacity = self.palette.opacity;
                self.palette = crate::color_themes::load(s)?.palette_of()?;
                self.palette.opacity = opacity;
                self.color_theme = s.clone();
            }
            (Kind::Font, Value::String(s)) => self.font = Some(s.trim().to_owned()).filter(|s| !s.is_empty()),
            (Kind::Text, Value::String(s)) => {
                let s = s.trim().to_owned();
                match knob.key {
                    "shell" => self.shell = s,
                    "open.url" => self.open_url = s,
                    "open.file" => self.open_file = s,
                    _ => unreachable!("a text knob is set here"),
                }
            }
            (Kind::Choice(choices), Value::String(s)) => {
                if !choices.contains(&s.as_str()) {
                    return Err(format!("{s:?} is not one of {}", choices.join(", ")));
                }
                match knob.key {
                    "language" => self.language = s.clone(),
                    "start" => self.start = s.clone(),
                    "paste.confirm" => self.paste_confirm = PasteConfirm::named(s).expect("one of its names"),
                    "hints.style" => self.hint_style = s.clone(),
                    "hints.color" => self.hint_color = s.clone(),
                    "panes.layout" => self.layout = Mode::named(s).expect("one of LAYOUTS"),
                    "window.decorations" => self.decorations = Decorations::named(s).expect("one of its names"),
                    _ => unreachable!("a choice knob is set here"),
                }
            }
            (Kind::Color, Value::String(s)) => {
                let rgb = hex(s).ok_or_else(|| format!("{s:?} is not #rrggbb"))?;
                match knob.key {
                    "colors.foreground" => p.foreground = rgb,
                    "colors.background" => p.background = rgb,
                    "colors.cursor" => p.cursor = rgb,
                    "colors.selection" => p.selection = rgb,
                    _ => unreachable!("a colour knob is set here"),
                }
            }
            (Kind::Colors, Value::Array(list)) => {
                if list.len() > 16 {
                    return Err(format!("{} colors, 16 at most", list.len()));
                }
                for (i, v) in list.iter().enumerate() {
                    let rgb = v.as_str().and_then(hex).ok_or_else(|| format!("{v} is not #rrggbb"))?;
                    p.set_named(i, rgb);
                }
            }
            (kind, value) => return Err(format!("{} is not {}", value.type_str(), kind_text(kind))),
        }
        Ok(())
    }
}

fn kind_text(kind: Kind) -> String {
    match kind {
        Kind::Number { min, max, .. } => format!("{min}~{max}"),
        Kind::Text => "text".into(),
        Kind::Font => "a font family's name".into(),
        Kind::Choice(choices) => choices.join(", "),
        Kind::Color => "#rrggbb".into(),
        Kind::Colors => "a list of #rrggbb".into(),
        Kind::Keys => "a key combination or a list of them".into(),
        Kind::Bool => "true, false".into(),
        Kind::Theme => "a theme's name: those carried, one in themes/NAME.toml beside this file, or shell".into(),
        Kind::Scheme => "a color theme's name: those carried, or one in colors/NAME.toml beside this file".into(),
    }
}

/// The table `config schema` prints: settings, then `[keys]`.
pub fn schema() -> String {
    let mut out = String::from("| key | what it does | unit | values | default |\n| --- | --- | --- | --- | --- |\n");
    for k in KNOBS {
        out.push_str(&format!("| `{}` | {} | {} | {} | {} |\n", k.key, k.about, k.unit, kind_text(k.kind), k.default));
    }
    for (name, about, keys) in bindings::listed() {
        let keys: Vec<String> = keys.iter().map(|k| format!("\"{k}\"")).collect();
        out.push_str(&format!("| `keys.{name}` | {about} |  | {} | [{}] |\n", kind_text(Kind::Keys), keys.join(", ")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::{Keysym, Modifiers};

    #[test]
    fn every_setting_written_as_its_default_is_the_default() {
        let text: String = KNOBS.iter().filter(|k| !k.default.is_empty()).map(|k| format!("{} = {}\n", k.key, k.default)).collect();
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
    fn the_files_settings_the_rest_default() {
        let (c, warnings) = Config::parse(
            "font = \"Noto Sans Mono\"\nsize = 16\nline_height = 1.5\n[colors]\nbackground = \"#000000\"\npalette = [\"#ff0000\"]\n[window]\ndecorations = \"client\"\npadding = 0\nopacity = 0.8\n",
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!((c.line_height, c.padding, c.opacity), (1.5, 0.0, 0.8));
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
        let copy = Combo::parse(bindings::ACTIONS[0].3[0]).unwrap();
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
        assert_eq!((c.layout, c.master, c.dim), (Mode::MasterStack, 0.667, 0.3));
        let (c, warnings) = Config::parse("[panes]\nlayout = \"bsp\"\nmaster = 0.5\ndim = 0\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!((c.layout, c.master, c.dim), (Mode::Bsp, 0.5, 0.0));
        let (c, warnings) = Config::parse("[panes]\nlayout = \"tabs\"\nmaster = 0.9\ndim = 1.5\n");
        assert_eq!((c.layout, c.master, c.dim), (Mode::MasterStack, 0.667, 0.3), "the defaults kept");
        let text = warnings.join("\n");
        for key in ["panes.layout:", "panes.master:", "panes.dim:"] {
            assert!(text.contains(key), "{key} in {text}");
        }
        assert!(LAYOUTS.iter().all(|name| Mode::named(name).is_some_and(|m| m.name() == *name)));
    }

    #[test]
    fn the_schema_has_every_setting_and_action() {
        let s = schema();
        for k in KNOBS {
            assert!(s.contains(&format!("`{}`", k.key)));
        }
        for (name, ..) in bindings::listed() {
            assert!(s.contains(&format!("`keys.{name}`")));
        }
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
        assert_eq!(Config::parse("").0.start, "recent");
        assert_eq!(Config::parse("start = \"new\"\n").0.start, "new");
        let (c, warnings) = Config::parse("start = \"list\"\n");
        assert_eq!((c.start.as_str(), warnings.len()), ("recent", 1));
    }

    #[test]
    fn a_name_of_an_earlier_format_is_warned_of_as_any_unknown_one() {
        let warned = |text: &str| Config::parse(text).1;
        assert_eq!(warned("start = \"pick\"\n"), ["start: \"pick\" is not one of recent, new"]);
        assert_eq!(warned("[sessions]\nsplit = 20\n"), ["sessions.split: no such setting"]);
        assert_eq!(warned("[keys]\npick-session = \"Ctrl+Shift+O\"\n"), ["keys.pick-session: no such action"]);
        assert_eq!(Config::parse("start = \"pick\"\n").0.start, "recent", "the default stays");
    }
}
