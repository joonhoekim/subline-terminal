//! The settings as a page of the list's screen (Ctrl+Shift+,): every setting and key of the
//! schema in groups, its value as the file has it, changed in place and written back at once
//! (the file's comments and order kept), which open windows follow.
//!
//! ←→ steps a number or a choice and flips a switch, Enter types a value or records a key,
//! Delete puts the default back, ^X turns a key off (keys of the page's own, in `[keys]` too);
//! typing searches. A value refused stays as
//! typed with why beside it.
//!
//! A colour is the colour theme's: changed, it is written into a theme of one's own
//! (`colors/NAME.toml`, made from the carried one in use), not into `[colors]`.

use std::{cell::Cell, path::PathBuf};

use subline_terminal_proto::{Color, flags};
use toml_edit::{DocumentMut, Item, Value};

use crate::{
    bindings::{self, Local, Place, combo_text},
    color_themes::{self, Scheme},
    config::{self, Kind},
    keys::{self, Key, Keysym, Modifiers},
    lang::{self, t},
    start::StartOn,
    tui::{self, ACCENT, Canvas, DIM, RED, SURFACE, YELLOW, fit, fuzzy, more_marks, scrollbar, width, wrap},
};

/// One line of the page: a setting (`colors.palette` as two, eight colours each), or an
/// action's keys.
struct Entry {
    key: String,
    about: String,
    kind: Kind,
    default: String,
    unit: &'static str,
    group: &'static str,
    /// Of the palette's lines, the first of its eight colours.
    from: usize,
}

/// The colours on one of the palette's lines.
const SWATCHES: usize = 8;

const NAMED: [&str; 16] = [
    "black",
    "red",
    "green",
    "yellow",
    "blue",
    "magenta",
    "cyan",
    "white",
    "bright black",
    "bright red",
    "bright green",
    "bright yellow",
    "bright blue",
    "bright magenta",
    "bright cyan",
    "bright white",
];

fn group(key: &str) -> &'static str {
    match key.split('.').next() {
        _ if key.starts_with("keys.") => "keys",
        Some("colors") => "colors",
        Some("window") | Some("wrap") | Some("sessions") | Some("hints") | Some("panes") => "window",
        Some("prompt") => "prompt",
        Some("language") => "language",
        Some("start") => "start",
        Some("shell") | Some("open") => "programs",
        _ => "text",
    }
}

fn group_name(id: &str) -> &'static str {
    match id {
        "keys" => t().group_keys,
        "colors" => t().group_colors,
        "window" => t().group_window,
        "prompt" => t().group_prompt,
        "language" => t().group_language,
        "start" => t().group_start,
        "programs" => t().group_programs,
        _ => t().group_text,
    }
}

/// What an entry is called in the screens' language: a setting's name, or what a key's action
/// does. Empty for one without (a screen's own key).
fn label(key: &str) -> &'static str {
    match key.strip_prefix("keys.") {
        Some(name) => bindings::ACTIONS.iter().find(|(_, n, ..)| *n == name).map_or("", |(action, ..)| (t().action)(*action)),
        None => (t().setting)(key),
    }
}

fn entries() -> Vec<Entry> {
    let mut out = Vec::new();
    for k in config::KNOBS {
        if matches!(k.kind, Kind::Colors) {
            for from in (0..NAMED.len()).step_by(SWATCHES) {
                out.push(Entry {
                    key: format!("colors.palette.{from}-{}", from + SWATCHES - 1),
                    about: format!("The named colors {}", NAMED[from..from + SWATCHES].join(", ")),
                    kind: Kind::Colors,
                    default: String::new(),
                    unit: "",
                    group: "colors",
                    from,
                });
            }
            continue;
        }
        out.push(Entry { key: k.key.to_owned(), about: k.about.to_owned(), kind: k.kind, default: k.default(), unit: k.unit, group: group(k.key), from: 0 });
    }
    for (name, about, keys) in bindings::listed() {
        let default = format!("[{}]", keys.iter().map(|k| format!("\"{k}\"")).collect::<Vec<_>>().join(", "));
        out.push(Entry { key: format!("keys.{name}"), about: about.to_string(), kind: Kind::Keys, default, unit: "", group: "keys", from: 0 });
    }
    out.sort_by_key(|e| GROUPS.iter().position(|g| *g == e.group));
    out
}

/// The groups, in the page's order.
const GROUPS: [&str; 8] = ["start", "programs", "text", "colors", "window", "prompt", "language", "keys"];

/// The page is this many cells wide or more: the groups are listed at the left and the list
/// has the chosen one's entries alone.
const RAIL_COLS: usize = 104;

/// A colour of the colour theme's, by its key in `[colors]`.
fn theme_color(key: &str) -> bool {
    key.starts_with("colors.") && key != "colors.theme"
}

/// What a settings file has in `[colors]` over the theme: the page moves them into the theme.
const OVER: [&str; 5] = ["colors.foreground", "colors.background", "colors.cursor", "colors.selection", "colors.palette"];

/// The colour theme in use, as the page shows and changes its colours.
struct Theme {
    name: String,
    /// With the colours the file has in `[colors]` over it.
    scheme: Scheme,
    /// The carried theme it is or was made from: what a colour goes back to.
    base: Option<Scheme>,
}

impl Theme {
    fn of(doc: &DocumentMut) -> Result<Self, String> {
        let colors = doc.get("colors");
        let name = colors.and_then(|c| c.get("theme")).and_then(Item::as_str).unwrap_or(color_themes::DEFAULT).to_owned();
        let mut scheme = color_themes::load(&name)?;
        let base = if color_themes::carried(&name) { Some(scheme.clone()) } else { scheme.base.as_deref().and_then(|b| color_themes::load(b).ok()) };
        let mut over = |key: String, value: Option<&str>| {
            if let Some(v) = value.filter(|v| config::hex(v).is_some()) {
                scheme.set(&key, v.trim().to_owned());
            }
        };
        for key in OVER {
            let item = colors.and_then(|c| c.get(key.trim_start_matches("colors.")));
            match item.and_then(Item::as_array) {
                Some(list) => list.iter().enumerate().for_each(|(i, v)| over(format!("{key}.{i}"), v.as_str())),
                None => over(key.to_owned(), item.and_then(Item::as_str)),
            }
        }
        Ok(Self { name, scheme, base })
    }

    /// What the colour at `key` goes back to.
    fn default(&self, key: &str) -> Option<String> {
        self.base.as_ref()?.value(key)
    }
}

/// The page is this many cells wide or more: the chosen entry is told about beside the list.
const PANE_COLS: usize = 72;

/// What a press on the page does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Hit {
    Entry(usize),
    /// A group of the list at the left, into `GROUPS`.
    Group(usize),
    /// A colour of a palette's line: the entry, and which of its eight.
    Swatch(usize, usize),
    Less,
    More,
    Edit,
    Default,
    Off,
    File,
    Back,
    /// A theme of the list (Enter on prompt.theme), into those found.
    Theme(usize),
    Preview,
    /// Every family in the fonts' list, or those of one width alone.
    AllFonts,
    /// The colour theme chosen in the list: a copy of one's own made, renamed, removed.
    ThemeCopy,
    ThemeRename,
    ThemeRemove,
    /// The line that brings the integration into a shell opened without it, copied.
    CopyIntegration,
}

/// What the page asks of the window.
#[derive(Debug, PartialEq)]
pub(crate) enum Done {
    /// The file was written: read it again now.
    Written,
    /// The prompt's theme was written: the open sessions' prompts are to be drawn again.
    Prompt,
    OpenFile,
    Close,
    Copy(String),
    /// The window in this colour theme for now, or (none) in its own again.
    Preview(Option<String>),
    /// The window in these colours for now (a colour being changed, as it is typed), or (none)
    /// in its own again.
    Colors(Option<Scheme>),
    /// The window's text in this family for now (empty: the one it has when the settings name
    /// none), or (none) in its own again.
    Font(Option<String>),
}

/// What brings the integration into a bash opened without it.
const INTEGRATION: &str = "eval \"$(subline-terminal shell-integration bash)\"";

pub(crate) struct Settings {
    path: PathBuf,
    doc: DocumentMut,
    entries: Vec<Entry>,
    query: String,
    /// Into the entries found.
    selected: usize,
    /// Which colour of a palette's line is the chosen one.
    swatch: usize,
    /// A value being typed, or a key waited for.
    editing: Option<String>,
    recording: bool,
    /// Why the value typed (or the change) was refused, until it changes.
    line_error: Option<String>,
    /// The themes listed, each drawn, to choose from.
    gallery: Option<Gallery>,
    /// What the open sessions did with the theme last written.
    pub(crate) redrawn: Option<subline_terminal_proto::Redrawn>,
    /// The page's own keys.
    pub(crate) keymap: bindings::Keymap,
    /// The colour theme the file names, or why there is none.
    theme: Result<Theme, String>,
    turned: Turned,
    /// What the wheel turned short of a whole line.
    wheel: f64,
}

/// How far a list is turned: its first line (or card) shown and the furthest that can be, as
/// last drawn, and whether it keeps the chosen one in sight (the wheel turns it away, a key
/// brings it back).
struct Turned {
    first: Cell<usize>,
    most: Cell<usize>,
    /// How many of its items were shown.
    room: Cell<usize>,
    follows: bool,
}

impl Default for Turned {
    fn default() -> Self {
        Self { first: Cell::new(0), most: Cell::new(0), room: Cell::new(0), follows: true }
    }
}

impl Turned {
    fn by(&mut self, lines: f64) {
        self.follows = false;
        self.first.set((self.first.get() as f64 + lines).clamp(0.0, self.most.get() as f64) as usize);
    }
}

struct Gallery {
    /// Prompt themes or colour themes.
    what: Kind,
    query: String,
    /// Into the themes found.
    selected: usize,
    /// The colour theme or the font chosen shown on the window as it is chosen, not yet written.
    preview: bool,
    /// The fonts' list has every family, not those of one width alone.
    all: bool,
    turned: Turned,
    /// A name being typed for the colour theme chosen: its copy's, or (not `copy`) its own.
    naming: Option<Naming>,
    /// The colour theme whose removal was asked once.
    removing: Option<String>,
}

struct Naming {
    of: String,
    typed: String,
    copy: bool,
}

impl Gallery {
    fn found(&self) -> Vec<String> {
        let q = tui::query(&self.query);
        let names = if matches!(self.what, Kind::Font { .. }) { font_names(self.all) } else { names(self.what) };
        let mut found: Vec<(i32, usize, String)> = names
            .into_iter()
            .enumerate()
            .filter_map(|(i, n)| {
                let about = card(self.what, &n).0;
                let s = fuzzy(&q, &n).map(|(s, _)| s + 10).max(fuzzy(&q, &about).map(|(s, _)| s))?;
                Some((s, i, n))
            })
            .collect();
        if !q.is_empty() {
            found.sort_by_key(|&(s, i, _)| (-s, i));
        }
        found.into_iter().map(|(.., n)| n).collect()
    }

    fn chosen(&self) -> Option<String> {
        let found = self.found();
        found.get(self.selected.min(found.len().saturating_sub(1))).cloned()
    }

    /// About how many rows a card takes: what a turn of the wheel is measured in.
    fn card_rows(&self) -> f64 {
        match self.what {
            Kind::Font { .. } => 2.0,
            Kind::Choice { .. } => 3.0,
            _ => 4.0,
        }
    }
}

/// Chosen from a list of them all rather than stepped through: the themes, and choices of more
/// than three.
fn listed(kind: Kind) -> bool {
    match kind {
        Kind::Theme { .. } | Kind::Scheme { .. } | Kind::Font { .. } => true,
        Kind::Choice { names: choices, .. } => choices.len() > 3,
        _ => false,
    }
}

/// The fonts' list: the one the settings leave it to first, then the families installed, of one
/// width or (`all`) every one.
fn font_names(all: bool) -> Vec<String> {
    let installed = crate::font::installed().iter().filter(|f| all || f.mono).map(|f| f.name.clone());
    std::iter::once(t().font_default.to_owned()).chain(installed).collect()
}

/// What a name of a list is written as: none for the fonts' first, which leaves it unset.
fn value_of(what: Kind, name: &str) -> Option<Value> {
    (!(matches!(what, Kind::Font { .. }) && name == t().font_default)).then(|| Value::from(name))
}

fn names(what: Kind) -> Vec<String> {
    match what {
        Kind::Font { .. } => font_names(false),
        Kind::Scheme { .. } => crate::color_themes::names(),
        Kind::Choice { names: choices, .. } => choices.iter().map(|c| c.to_string()).collect(),
        _ => crate::prompt::names(),
    }
}

/// A card in the list: what it is, then how it looks, a line each.
fn card(what: Kind, name: &str) -> (String, Vec<String>) {
    if let Kind::Choice { names: choices, .. } = what {
        // The languages' list shows each in its own words.
        return match choices {
            _ if choices == lang::Choice::NAMES => lang::Choice::named(name).map(lang::card).unwrap_or_default(),
            _ if choices == StartOn::NAMES => (if name == StartOn::New.name() { t().start_new } else { t().start_recent }.to_owned(), Vec::new()),
            _ => (String::new(), Vec::new()),
        };
    }
    if matches!(what, Kind::Font { .. }) {
        let about = match crate::font::installed().iter().find(|f| f.name == name) {
            _ if name == t().font_default => crate::font::default_family().unwrap_or_default().to_owned(),
            Some(f) if !f.mono => t().font_not_mono.to_owned(),
            _ => String::new(),
        };
        return (about, Vec::new());
    }
    if matches!(what, Kind::Scheme { .. }) {
        return match crate::color_themes::load(name) {
            Ok(s) => (s.about.clone(), s.sample().split('\n').map(str::to_owned).collect()),
            Err(why) => (why, Vec::new()),
        };
    }
    match crate::prompt::load(name) {
        _ if name == "shell" => (t().shell_card.into(), Vec::new()),
        Ok(t) => {
            let about = t.about.clone();
            let t = crate::prompt::Theme { space_before: false, ..t };
            let moments = crate::prompt::moments();
            let shown = moments.iter().take(2).map(|m| format!("{}ls -l", crate::prompt::shown(&crate::prompt::render(&t, m)))).collect::<Vec<_>>().join("\n");
            (about, shown.split('\n').map(str::to_owned).collect())
        }
        Err(why) => (why, Vec::new()),
    }
}

impl Settings {
    /// The settings file as it is now (none: an empty one, made when first written).
    pub(crate) fn load() -> Self {
        Self::open(config::path())
    }

    /// The file at `path`. One that cannot be read as settings shows as an empty one, with why
    /// said: it is not written while it stays so.
    fn open(path: PathBuf) -> Self {
        let (doc, line_error) = match read(&path) {
            Ok(doc) => (doc, None),
            Err(why) => (DocumentMut::default(), Some(why)),
        };
        Self {
            path,
            theme: Theme::of(&doc),
            doc,
            entries: entries(),
            query: String::new(),
            selected: 0,
            swatch: 0,
            editing: None,
            recording: false,
            line_error,
            gallery: None,
            redrawn: None,
            keymap: bindings::Keymap::default(),
            turned: Turned::default(),
            wheel: 0.0,
        }
    }

    fn found(&self) -> Vec<usize> {
        let q = tui::query(&self.query);
        let mut found: Vec<(i32, usize)> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| {
                let key = fuzzy(&q, &e.key).map(|(s, _)| s + 10);
                let name = fuzzy(&q, label(&e.key)).map(|(s, _)| s + 5);
                key.max(name).max(fuzzy(&q, &e.about).map(|(s, _)| s)).map(|s| (s, i))
            })
            .collect();
        if !q.is_empty() {
            found.sort_by_key(|&(s, i)| (-s, i));
        }
        found.into_iter().map(|(_, i)| i).collect()
    }

    fn chosen(&self) -> Option<&Entry> {
        let found = self.found();
        found.get(self.selected.min(found.len().saturating_sub(1))).map(|&i| &self.entries[i])
    }

    /// The setting `e` stands for: a palette's line is the colour chosen on it.
    fn target(&self, e: &Entry) -> String {
        match e.kind {
            Kind::Colors => format!("colors.palette.{}", e.from + self.swatch),
            _ => e.key.clone(),
        }
    }

    /// The file's item at a dotted key (a palette colour within its list).
    fn item(&self, key: &str) -> Option<Item> {
        if let Some(i) = key.strip_prefix("colors.palette.").and_then(|i| i.parse::<usize>().ok()) {
            return self.doc.get("colors")?.get("palette")?.as_array()?.get(i).cloned().map(Item::Value);
        }
        let mut item = self.doc.as_item();
        for part in key.split('.') {
            item = item.get(part)?;
        }
        Some(item.clone())
    }

    /// The value as shown: the file's, else the default (dim); a colour is the theme's, dim
    /// while it is the one the theme was made with.
    fn shown(&self, e: &Entry) -> (String, bool) {
        if theme_color(&e.key) {
            return self.color(&self.target(e));
        }
        let text = |v: &Value| match v {
            Value::String(s) => s.value().clone(),
            Value::Array(a) => {
                let all: Vec<String> = a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect();
                if all.is_empty() { t().off.into() } else { all.join(", ") }
            }
            Value::Integer(i) => i.value().to_string(),
            Value::Float(f) => f.value().to_string(),
            Value::Boolean(b) => b.value().to_string(),
            v => v.to_string().trim().to_owned(),
        };
        match self.item(&e.key).as_ref().and_then(Item::as_value) {
            Some(v) => (text(v), true),
            None => {
                let v: Option<Value> = e.default.parse().ok();
                (v.as_ref().map_or_else(|| t().automatic.to_owned(), text), false)
            }
        }
    }

    /// The theme's colour at `key` as it is written, and whether it is not the one the theme
    /// was made with.
    fn color(&self, key: &str) -> (String, bool) {
        let Ok(theme) = &self.theme else { return (t().automatic.into(), false) };
        let value = theme.scheme.value(key).unwrap_or_default();
        let own = theme.default(key).is_none_or(|d| !d.eq_ignore_ascii_case(&value));
        (value, own)
    }

    /// The file read again, so that a change is made to what it has now and not to what it had
    /// when the page opened. A file that cannot be read as settings is left alone: why is said
    /// and nothing is changed.
    fn reread(&mut self) -> Option<()> {
        match read(&self.path) {
            Ok(doc) => {
                self.theme = Theme::of(&doc);
                self.doc = doc;
                Some(())
            }
            Err(why) => {
                self.line_error = Some(why);
                None
            }
        }
    }

    /// The file with `key` set to `value` (none: taken out), checked and written; refused, the
    /// file stays as it was and why is said. A colour goes into the colour theme.
    fn set(&mut self, key: &str, value: Option<Value>) -> Option<Done> {
        self.reread()?;
        if theme_color(key) {
            return self.set_color(key, value.as_ref().and_then(Value::as_str));
        }
        let mut doc = self.doc.clone();
        put(&mut doc, key, value);
        self.store(doc, key)?;
        if key == "prompt.theme" {
            self.redrawn = None;
            return Some(Done::Prompt);
        }
        Some(Done::Written)
    }

    /// `doc`, made from the file as [`Self::reread`] found it, as the file from now on:
    /// written when what it has at `key` is taken; else why not is said.
    fn store(&mut self, doc: DocumentMut, key: &str) -> Option<()> {
        let text = doc.to_string();
        let (_, warnings) = config::Config::parse(&text);
        if let Some(w) = warnings.iter().find(|w| w.starts_with(&format!("{key}:"))) {
            self.line_error = Some(w.split_once(": ").map_or(w.as_str(), |(_, why)| why).to_owned());
            return None;
        }
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let new = self.path.with_extension("toml.new");
        if let Err(err) = std::fs::write(&new, &text).and_then(|_| std::fs::rename(&new, &self.path)) {
            self.line_error = Some(err.to_string());
            return None;
        }
        self.theme = Theme::of(&doc);
        self.doc = doc;
        self.line_error = None;
        Some(())
    }

    /// The colour theme with the colour at `key` as `value` (none: as the theme it was made
    /// from has it). A carried theme stays as it is: a theme of one's own is made from it and
    /// taken up, unless every colour is the carried one's again. The colours the file has in
    /// `[colors]` go into the theme with it.
    fn set_color(&mut self, key: &str, value: Option<&str>) -> Option<Done> {
        let theme = match &self.theme {
            Ok(theme) => theme,
            Err(why) => {
                self.line_error = Some(why.clone());
                return None;
            }
        };
        let Some(value) = value.map(|v| v.trim().to_owned()).or_else(|| theme.default(key)) else {
            self.line_error = Some(t().no_base.into());
            return None;
        };
        if config::hex(&value).is_none() {
            self.line_error = Some(format!("{value:?} is not #rrggbb"));
            return None;
        }
        let mut scheme = theme.scheme.clone();
        scheme.set(key, value);
        let mut doc = self.doc.clone();
        for over in OVER {
            put(&mut doc, over, None);
        }
        let carried = color_themes::carried(&theme.name);
        if !(carried && theme.base.as_ref().is_some_and(|base| scheme.same_colors(base))) {
            let name = if carried { color_themes::free_name(&theme.name) } else { theme.name.clone() };
            if carried {
                put(&mut doc, "colors.theme", Some(Value::from(name.as_str())));
            }
            if let Err(err) = color_themes::write(&name, &scheme.made_from(&theme.name)) {
                self.line_error = Some(err.to_string());
                return None;
            }
        }
        self.store(doc, "colors.theme")?;
        Some(Done::Written)
    }

    /// `key` written to the settings file as `value`, or why it was not.
    pub(crate) fn write(key: &str, value: Value) -> Result<(), String> {
        let mut page = Self::load();
        match page.set(key, Some(value)) {
            Some(_) => Ok(()),
            None => Err(page.line_error.unwrap_or_default()),
        }
    }

    /// The first entry of `group` chosen, out of a search.
    fn go_to_group(&mut self, group: &str) {
        self.query.clear();
        self.selected = self.found().iter().position(|&i| self.entries[i].group == group).unwrap_or(0);
        (self.editing, self.recording, self.line_error) = (None, false, None);
        self.turned.follows = true;
    }

    /// Tab: the group after the chosen entry's (`by` less than 0: before), round.
    fn group_step(&mut self, by: i32) {
        let now = self.chosen().map_or(0, |e| GROUPS.iter().position(|g| *g == e.group).unwrap_or(0));
        self.go_to_group(GROUPS[(now as i32 + by).rem_euclid(GROUPS.len() as i32) as usize]);
    }

    /// ←→: a number by a step, a choice to the next, a switch flipped.
    fn nudge(&mut self, by: i32) -> Option<Done> {
        let e = self.chosen()?;
        let (key, kind) = (e.key.clone(), e.kind);
        let (now, _) = self.shown(e);
        let value: Value = match kind {
            Kind::Colors => {
                self.swatch = (self.swatch as i32 + by).rem_euclid(SWATCHES as i32) as usize;
                self.line_error = None;
                return None;
            }
            Kind::Number { min, max, step, .. } => {
                let (min, max, step) = (f64::from(min), f64::from(max), f64::from(step));
                let v = now.parse::<f64>().unwrap_or(min) + f64::from(by) * step;
                let v = (v.clamp(min, max) * 100.0).round() / 100.0;
                if v.fract() == 0.0 { Value::from(v as i64) } else { Value::from(v) }
            }
            Kind::Choice { names: choices, .. } => {
                let i = choices.iter().position(|c| *c == now).unwrap_or(0) as i32;
                Value::from(choices[(i + by).rem_euclid(choices.len() as i32) as usize])
            }
            Kind::Theme { .. } | Kind::Scheme { .. } | Kind::Font { .. } => {
                let names = names(kind);
                let i = names.iter().position(|c| *c == now).unwrap_or(0) as i32;
                let name = &names[(i + by).rem_euclid(names.len() as i32) as usize];
                return self.set(&key, value_of(kind, name));
            }
            Kind::Bool { .. } => Value::from(now != "true"),
            _ => return None,
        };
        self.set(&key, Some(value))
    }

    /// The name in its list of what `e` is now: the fonts' first when no font is set.
    fn now(&self, e: &Entry) -> String {
        match self.shown(e) {
            (_, false) if matches!(e.kind, Kind::Font { .. }) => t().font_default.into(),
            (now, _) => now,
        }
    }

    /// Enter: a switch flipped, a key waited for, or a value to type from what it is now.
    fn edit(&mut self) -> Option<Done> {
        let e = self.chosen()?;
        match e.kind {
            kind if listed(kind) => {
                let now = self.now(e);
                // A family not of one width is in the list of them all.
                let font = matches!(e.kind, Kind::Font { .. });
                let all = font && !names(e.kind).contains(&now) && font_names(true).contains(&now);
                let selected = if all { font_names(true) } else { names(e.kind) }.iter().position(|n| *n == now).unwrap_or(0);
                self.gallery =
                    Some(Gallery { what: e.kind, query: String::new(), selected, preview: font, all, turned: Turned::default(), naming: None, removing: None });
                None
            }
            Kind::Bool { .. } | Kind::Choice { .. } => self.nudge(1),
            Kind::Keys => {
                self.recording = true;
                None
            }
            _ => {
                self.editing = Some(self.shown(e).0).filter(|v| v != t().automatic).or(Some(String::new()));
                None
            }
        }
    }

    /// The value typed, as the file writes it.
    fn typed_value(&self, e: &Entry, text: &str) -> Value {
        match e.kind {
            Kind::Number { .. } => text
                .trim()
                .parse::<i64>()
                .map(Value::from)
                .or_else(|_| text.trim().parse::<f64>().map(Value::from))
                .unwrap_or_else(|_| Value::from(text.trim())),
            _ => Value::from(text.trim()),
        }
    }

    fn default(&mut self) -> Option<Done> {
        let key = self.target(self.chosen()?);
        self.set(&key, None)
    }

    fn off(&mut self) -> Option<Done> {
        let e = self.chosen().filter(|e| matches!(e.kind, Kind::Keys))?;
        let key = e.key.clone();
        self.set(&key, Some(Value::Array(Default::default())))
    }

    /// The theme chosen in the list, written.
    fn pick(&mut self) -> Option<Done> {
        let g = self.gallery.as_ref()?;
        let value = value_of(g.what, &g.chosen()?);
        let key = self.chosen()?.key.clone();
        let done = self.set(&key, value);
        if done.is_some() {
            self.gallery = None;
        }
        done
    }

    /// A name asked for the colour theme chosen: its copy's (one no theme has yet offered), or
    /// its own, which a carried theme does not change.
    fn name_theme(&mut self, copy: bool) -> Option<Done> {
        let g = self.gallery.as_mut().filter(|g| matches!(g.what, Kind::Scheme { .. }))?;
        let of = g.chosen()?;
        g.removing = None;
        if !copy && color_themes::carried(&of) {
            self.line_error = Some(t().carried_theme.into());
            return None;
        }
        let typed = if copy { color_themes::free_name(&of) } else { of.clone() };
        g.naming = Some(Naming { of, typed, copy });
        self.line_error = None;
        None
    }

    /// The name typed taken: the copy made and chosen in the list, or the theme renamed (in
    /// the settings file too, when it is the one in use).
    fn named(&mut self) -> Option<Done> {
        let Naming { of, typed, copy } = self.gallery.as_ref()?.naming.as_ref()?;
        let (of, to, copy) = (of.clone(), typed.trim().to_owned(), *copy);
        if !copy {
            self.reread()?;
        }
        let g = self.gallery.as_mut()?;
        let done = match copy {
            true => color_themes::name_free(&to)
                .and_then(|_| color_themes::load(&of))
                .and_then(|s| color_themes::write(&to, &s.made_from(&of)).map_err(|e| e.to_string())),
            false if to == of => Ok(()),
            false => color_themes::rename(&of, &to),
        };
        if let Err(why) = done {
            self.line_error = Some(why);
            return None;
        }
        g.naming = None;
        g.query.clear();
        g.selected = g.found().iter().position(|n| *n == to).unwrap_or(0);
        g.turned.follows = true;
        self.line_error = None;
        self.theme_gone(&of, copy, Some(&to)).or_else(|| self.previewed())
    }

    /// The colour theme chosen removed, asked twice; a carried one stays. The one in use gives
    /// way to the theme it was made from.
    fn remove_theme(&mut self) -> Option<Done> {
        let g = self.gallery.as_mut().filter(|g| matches!(g.what, Kind::Scheme { .. }))?;
        let name = g.chosen()?;
        if color_themes::carried(&name) {
            self.line_error = Some(t().carried_theme.into());
            return None;
        }
        if g.removing.as_deref() != Some(name.as_str()) {
            g.removing = Some(name);
            self.line_error = Some(t().sure.into());
            return None;
        }
        g.removing = None;
        self.reread()?;
        let base = color_themes::load(&name).ok().and_then(|s| s.base).filter(|b| color_themes::carried(b));
        if let Err(why) = color_themes::remove(&name) {
            self.line_error = Some(why);
            return None;
        }
        self.line_error = None;
        self.theme_gone(&name, false, base.as_deref()).or_else(|| self.previewed())
    }

    /// The settings file after the theme `name` got another name or went (`kept`: it is still
    /// there, copied): when it was the one in use, the file names `now` (none: the default).
    /// A theme is renamed or removed only after [`Self::reread`], so the file is known to name
    /// it or not.
    fn theme_gone(&mut self, name: &str, kept: bool, now: Option<&str>) -> Option<Done> {
        let used = self.doc.get("colors").and_then(|c| c.get("theme")).and_then(Item::as_str) == Some(name);
        if kept || !used {
            self.theme = Theme::of(&self.doc);
            return None;
        }
        let mut doc = self.doc.clone();
        put(&mut doc, "colors.theme", now.map(Value::from));
        self.store(doc, "colors.theme")?;
        Some(Done::Written)
    }

    /// P with nothing searched in the colour themes: the preview on or off.
    fn toggles_preview(g: &Gallery, text: &str) -> bool {
        matches!(g.what, Kind::Scheme { .. }) && g.query.is_empty() && matches!(text, "p" | "P" | "ㅔ")
    }

    fn toggle_preview(&mut self) -> Option<Done> {
        let g = self.gallery.as_mut()?;
        g.preview = !g.preview;
        Some(Done::Preview(g.preview.then(|| g.chosen()).flatten()))
    }

    /// The preview following the theme chosen, when it is on.
    fn previewed(&self) -> Option<Done> {
        let g = self.gallery.as_ref().filter(|g| g.preview)?;
        if matches!(g.what, Kind::Font { .. }) {
            return Some(Done::Font(g.chosen().map(|name| if name == t().font_default { String::new() } else { name })));
        }
        Some(Done::Preview(g.chosen()))
    }

    /// A with nothing searched in the fonts: every family, or those of one width.
    fn toggles_all(g: &Gallery, text: &str) -> bool {
        matches!(g.what, Kind::Font { .. }) && g.query.is_empty() && matches!(text, "a" | "A" | "ㅁ")
    }

    /// The fonts' list with every family or without, the one chosen kept where it still is.
    fn toggle_all(&mut self) -> Option<Done> {
        let g = self.gallery.as_mut()?;
        let chosen = g.chosen();
        g.all = !g.all;
        g.selected = chosen.and_then(|c| g.found().iter().position(|n| *n == c)).unwrap_or(0);
        self.previewed()
    }

    /// The list put away: the window in its own colours again if it was showing another's.
    fn close_gallery(&mut self) -> Option<Done> {
        let g = self.gallery.take().filter(|g| g.preview)?;
        Some(if matches!(g.what, Kind::Font { .. }) { Done::Font(None) } else { Done::Preview(None) })
    }

    pub(crate) fn previewing(&self) -> bool {
        self.gallery.as_ref().is_some_and(|g| g.preview) || self.tinting()
    }

    /// A colour is being typed: the window shows it as it goes.
    fn tinting(&self) -> bool {
        self.editing.is_some() && self.chosen().is_some_and(|e| matches!(e.kind, Kind::Color { .. } | Kind::Colors))
    }

    /// What the window is asked when `done` asks nothing else: the colours with the one being
    /// typed, once it reads as a colour, or its own again when the typing ended (`was`).
    fn tinted(&self, was: bool, done: Option<Done>) -> Option<Done> {
        if done.is_some() || !(was || self.tinting()) {
            return done;
        }
        if !self.tinting() {
            return Some(Done::Colors(None));
        }
        let value = self.editing.as_deref().filter(|v| config::hex(v).is_some())?;
        let mut scheme = self.theme.as_ref().ok()?.scheme.clone();
        scheme.set(&self.target(self.chosen()?), value.trim().to_owned());
        Some(Done::Colors(Some(scheme)))
    }

    /// The colour being typed turned by the keys: ↑↓ its lightness, ←→ its hue, the page keys
    /// its saturation. False when the key is none of them or what is typed is no colour yet.
    fn shift(&mut self, sym: Keysym) -> bool {
        let (hue, saturation, lightness) = match sym {
            Keysym::Up => (0.0, 0.0, 0.02),
            Keysym::Down => (0.0, 0.0, -0.02),
            Keysym::Right => (5.0, 0.0, 0.0),
            Keysym::Left => (-5.0, 0.0, 0.0),
            Keysym::Page_Up => (0.0, 0.05, 0.0),
            Keysym::Page_Down => (0.0, -0.05, 0.0),
            _ => return false,
        };
        let Some(rgb) = self.editing.as_deref().filter(|_| self.tinting()).and_then(config::hex_bytes) else { return false };
        self.editing = Some(config::hex_text(crate::palette::shifted(rgb, hue, saturation, lightness)));
        self.line_error = None;
        true
    }

    /// A key is awaited, to be written as a key's combination.
    pub(crate) fn recording(&self) -> bool {
        self.recording
    }

    fn gallery_key(&mut self, event: &Key, m: &Modifiers) -> Option<Done> {
        let g = self.gallery.as_mut()?;
        g.turned.follows = true;
        if let Some(naming) = &mut g.naming {
            match event.keysym {
                Keysym::Return | Keysym::KP_Enter => return self.named(),
                Keysym::Escape => g.naming = None,
                Keysym::BackSpace => {
                    naming.typed.pop();
                }
                _ => {
                    if let Some(t) = keys::line_text(event, m) {
                        naming.typed.push_str(t);
                    }
                }
            }
            self.line_error = None;
            return None;
        }
        let last = g.found().len().saturating_sub(1);
        let text = keys::search_text(event, m).unwrap_or("");
        let local = self.keymap.local(Place::Settings, event.keysym, m);
        if matches!(g.what, Kind::Scheme { .. }) {
            match local {
                Some(Local::SettingsThemeCopy) => return self.name_theme(true),
                Some(Local::SettingsThemeRename) => return self.name_theme(false),
                Some(Local::SettingsOff | Local::SettingsDefault) => return self.remove_theme(),
                _ => g.removing = None,
            }
        }
        if (local == Some(Local::SettingsPreview) && matches!(g.what, Kind::Scheme { .. })) || Self::toggles_preview(g, text) {
            return self.toggle_preview();
        }
        if (local == Some(Local::SettingsAllFonts) && matches!(g.what, Kind::Font { .. })) || Self::toggles_all(g, text) {
            return self.toggle_all();
        }
        match event.keysym {
            Keysym::Up | Keysym::Left => g.selected = g.selected.min(last).saturating_sub(1),
            Keysym::Down | Keysym::Right => g.selected = (g.selected + 1).min(last),
            Keysym::Page_Up => g.selected = g.selected.min(last).saturating_sub(crate::tui::page_of(g.turned.room.get())),
            Keysym::Page_Down => g.selected = (g.selected + crate::tui::page_of(g.turned.room.get())).min(last),
            Keysym::Return | Keysym::KP_Enter => return self.pick(),
            Keysym::Escape if !g.query.is_empty() => {
                g.query.clear();
                g.selected = 0;
            }
            Keysym::Escape => return self.close_gallery(),
            Keysym::BackSpace => {
                g.query.pop();
                g.selected = 0;
            }
            _ => {
                if let Some(t) = keys::search_text(event, m) {
                    g.query.push_str(t);
                    g.selected = 0;
                }
            }
        }
        self.line_error = None;
        self.previewed()
    }

    pub(crate) fn act(&mut self, what: Hit) -> Option<Done> {
        let was = self.tinting();
        let done = self.acted(what);
        self.tinted(was, done)
    }

    fn acted(&mut self, what: Hit) -> Option<Done> {
        if let Some(g) = &mut self.gallery {
            match what {
                Hit::Theme(i) if i == g.selected => return self.pick(),
                Hit::Theme(i) => g.selected = i,
                Hit::Edit => return self.pick(),
                Hit::Back => return self.close_gallery(),
                Hit::Preview => return self.toggle_preview(),
                Hit::AllFonts => return self.toggle_all(),
                Hit::ThemeCopy => return self.name_theme(true),
                Hit::ThemeRename => return self.name_theme(false),
                Hit::ThemeRemove => return self.remove_theme(),
                _ => return None,
            }
            return self.previewed();
        }
        match what {
            Hit::Entry(i) | Hit::Swatch(i, _) => {
                let swatch = if let Hit::Swatch(_, n) = what { n } else { self.swatch };
                if (i, swatch) == (self.selected, self.swatch) {
                    return self.edit();
                }
                (self.selected, self.swatch) = (i, swatch);
                self.editing = None;
                self.recording = false;
                self.line_error = None;
                None
            }
            Hit::Group(g) => {
                self.go_to_group(GROUPS[g]);
                None
            }
            Hit::Less => self.nudge(-1),
            Hit::More => self.nudge(1),
            Hit::Edit => self.edit(),
            Hit::Default => self.default(),
            Hit::Off => self.off(),
            Hit::File => Some(Done::OpenFile),
            Hit::Back => Some(Done::Close),
            Hit::Theme(_) | Hit::Preview | Hit::AllFonts | Hit::ThemeCopy | Hit::ThemeRename | Hit::ThemeRemove => None,
            Hit::CopyIntegration => Some(Done::Copy(INTEGRATION.into())),
        }
    }

    /// The list (the cards, while they are up) turned `lines` down (less than 0: up) by the
    /// wheel; the chosen one stays the chosen one.
    pub(crate) fn scroll(&mut self, lines: f64) {
        let (turned, each) = match &mut self.gallery {
            Some(g) => {
                let each = g.card_rows();
                (&mut g.turned, each)
            }
            None => (&mut self.turned, 1.0),
        };
        self.wheel += lines / each;
        let whole = self.wheel.trunc();
        self.wheel -= whole;
        turned.by(whole);
    }

    pub(crate) fn key(&mut self, event: &Key, m: &Modifiers) -> Option<Done> {
        let was = self.tinting();
        let done = self.keyed(event, m);
        self.tinted(was, done)
    }

    fn keyed(&mut self, event: &Key, m: &Modifiers) -> Option<Done> {
        let sym = event.keysym;
        if self.gallery.is_some() {
            return self.gallery_key(event, m);
        }
        self.turned.follows = true;
        if self.recording {
            match sym {
                Keysym::Escape => self.recording = false,
                _ => {
                    let combo = combo_text(sym, m)?;
                    self.recording = false;
                    let key = self.target(self.chosen()?);
                    return self.set(&key, Some(Value::from(combo.as_str())));
                }
            }
            return None;
        }
        if self.shift(sym) {
            return None;
        }
        if let Some(text) = &mut self.editing {
            match sym {
                Keysym::Return | Keysym::KP_Enter => {
                    let text = text.clone();
                    let e = self.chosen()?;
                    let (key, value) = (self.target(e), self.typed_value(e, &text));
                    let done = self.set(&key, Some(value));
                    if done.is_some() {
                        self.editing = None;
                    }
                    return done;
                }
                Keysym::Escape => {
                    self.editing = None;
                    self.line_error = None;
                }
                Keysym::BackSpace => {
                    text.pop();
                    self.line_error = None;
                }
                _ => {
                    if let Some(t) = keys::line_text(event, m) {
                        text.push_str(t);
                        self.line_error = None;
                    }
                }
            }
            return None;
        }
        let last = self.found().len().saturating_sub(1);
        match self.keymap.local(Place::Settings, sym, m) {
            Some(Local::SettingsDefault) => return self.default(),
            Some(Local::SettingsOff) => return self.off(),
            _ => {}
        }
        match sym {
            Keysym::Tab | Keysym::ISO_Left_Tab if !m.ctrl && !m.alt => self.group_step(if m.shift || sym == Keysym::ISO_Left_Tab { -1 } else { 1 }),
            Keysym::Up => self.selected = self.selected.saturating_sub(1),
            Keysym::Down => self.selected = (self.selected + 1).min(last),
            Keysym::Page_Up => self.selected = self.selected.saturating_sub(crate::tui::page_of(self.turned.room.get())),
            Keysym::Page_Down => self.selected = (self.selected + crate::tui::page_of(self.turned.room.get())).min(last),
            Keysym::Left => return self.nudge(-1),
            Keysym::Right => return self.nudge(1),
            Keysym::Return | Keysym::KP_Enter => return self.edit(),
            Keysym::Escape if !self.query.is_empty() => {
                self.query.clear();
                self.selected = 0;
            }
            Keysym::Escape => return Some(Done::Close),
            Keysym::BackSpace => {
                self.query.pop();
                self.selected = 0;
            }
            _ => {
                if let Some(t) = keys::search_text(event, m) {
                    self.query.push_str(t);
                    self.selected = 0;
                }
            }
        }
        self.line_error = None;
        None
    }

    /// Typed text (an input method's commit): into the value being typed, or the search.
    pub(crate) fn typed(&mut self, text: &str) -> Option<Done> {
        let was = self.tinting();
        let done = self.typed_in(text);
        self.tinted(was, done)
    }

    fn typed_in(&mut self, text: &str) -> Option<Done> {
        self.turned.follows = true;
        if let Some(g) = &mut self.gallery {
            g.turned.follows = true;
            if let Some(naming) = &mut g.naming {
                naming.typed.push_str(text);
                self.line_error = None;
                return None;
            }
            if Self::toggles_preview(g, text) {
                return self.toggle_preview();
            }
            g.query.push_str(text);
            g.selected = 0;
            return self.previewed();
        }
        match &mut self.editing {
            Some(v) => v.push_str(text),
            None => {
                self.query.push_str(text);
                self.selected = 0;
            }
        }
        self.line_error = None;
        None
    }

    /// The search line's text and where its cursor is.
    pub(crate) fn line(&self) -> (String, usize) {
        if let Some(naming) = self.gallery.as_ref().and_then(|g| g.naming.as_ref()) {
            return (format!("{}{}", t().new_name, naming.typed), 2 + width(t().new_name) + width(&naming.typed));
        }
        if let Some(g) = &self.gallery {
            let label = match g.what {
                Kind::Scheme { .. } => t().scheme_search,
                Kind::Theme { .. } => t().theme_search,
                Kind::Font { .. } => t().font_search,
                _ => t().search,
            };
            return (format!("{label}{}", g.query), 2 + width(label) + width(&g.query));
        }
        let (label, text) = match (&self.editing, self.recording) {
            (_, true) => (t().press_key, ""),
            (Some(v), _) => (t().value, v.as_str()),
            (None, _) => (t().search, self.query.as_str()),
        };
        (format!("{label}{text}"), 2 + width(label) + width(text))
    }

    /// Draws the page under the frame's top (the tabs) from row `top`.
    pub(crate) fn draw<H: Copy + From<Hit>>(&self, c: &mut Canvas<H>, top: usize) {
        let (cols, rows) = (c.cols, c.rows);
        let bottom = rows - 2;
        let pane = cols >= PANE_COLS;
        // The groups' column ends at `rail` (0: none), the list at `split`.
        let rail = if cols >= RAIL_COLS { GROUPS.iter().map(|g| width(group_name(g))).max().unwrap_or(0) + 8 } else { 0 };
        let split = if pane { rail + ((cols - rail) * 11 / 20).max(30) } else { cols - 1 };
        self.draw_line(c);
        if let Some(g) = &self.gallery {
            return self.draw_gallery(c, top, g);
        }
        c.put(2, 0..cols, &format!("├{}┤", "─".repeat(cols - 2)), DIM, Color::Background, 0);
        for line in [rail, split].into_iter().filter(|line| (1..cols - 1).contains(line)) {
            c.put(2, line..cols, "┬", DIM, Color::Background, 0);
            c.put(bottom, line..cols, "┴", DIM, Color::Background, 0);
            for r in top..bottom {
                c.put(r, line..cols, "│", DIM, Color::Background, 0);
            }
        }
        if rail > 0 {
            self.draw_groups(c, top, bottom, rail);
        }
        self.draw_entries(c, (top, bottom), (rail + 1, split), rail > 0);
        if pane && let Some(e) = self.chosen() {
            self.draw_chosen(c, top, bottom, (split + 2, cols - 2), e);
        }
        let sessions = self.short(Local::SettingsSessions);
        let buttons = self.buttons();
        let mut keys: Vec<(&str, &str, Option<H>)> = buttons.iter().map(|(key, words, what)| (key.as_str(), *words, what.map(H::from))).collect();
        if self.editing.is_none() && !self.recording {
            keys.push(("↑↓", t().choose, None));
            keys.push(("Tab", t().section, None));
            if !sessions.is_empty() {
                keys.push((sessions.as_str(), t().sessions, None));
            }
        }
        c.keys(rows - 1, 0..cols, &keys);
    }

    /// The keys along the page's bottom: what they do to the chosen entry as it is, each a
    /// button; while a value is typed or a key awaited, what ends that.
    fn buttons(&self) -> Vec<(String, &'static str, Option<Hit>)> {
        if self.recording {
            return vec![("Esc".into(), t().stop, None)];
        }
        if self.editing.is_some() {
            let mut keys = vec![("Enter".into(), t().this_one, None), ("Esc".into(), t().stop, None)];
            if self.tinting() {
                keys.extend([("↑↓".into(), t().lightness, None), ("←→".into(), t().hue, None), ("PgUp PgDn".into(), t().saturation, None)]);
            }
            return keys;
        }
        let mut keys: Vec<(&str, &'static str, Hit)> = match self.chosen().map(|e| e.kind) {
            Some(kind) if listed(kind) => vec![("Enter", t().see_all, Hit::Edit), ("←", t().previous, Hit::Less), ("→", t().next, Hit::More)],
            Some(Kind::Number { .. }) => vec![("←", t().less, Hit::Less), ("→", t().more, Hit::More), ("Enter", t().type_in, Hit::Edit)],
            Some(Kind::Choice { .. }) => vec![("←", t().previous, Hit::Less), ("→", t().next, Hit::More)],
            Some(Kind::Bool { .. }) => vec![("Enter", t().switch, Hit::Edit)],
            Some(Kind::Keys) => vec![("Enter", t().record, Hit::Edit)],
            Some(Kind::Color { .. }) => vec![("Enter", t().mend, Hit::Edit)],
            Some(Kind::Colors) => vec![("←", t().previous, Hit::Less), ("→", t().next, Hit::More), ("Enter", t().mend, Hit::Edit)],
            Some(_) => vec![("Enter", t().type_in, Hit::Edit)],
            None => Vec::new(),
        };
        let mut keys: Vec<(String, &'static str, Option<Hit>)> = keys.drain(..).map(|(key, words, what)| (key.to_owned(), words, Some(what))).collect();
        if self.chosen().is_some_and(|e| matches!(e.kind, Kind::Keys)) {
            keys.push((self.short(Local::SettingsOff), t().turn_off, Some(Hit::Off)));
        }
        if self.chosen().is_some() {
            keys.push((self.short(Local::SettingsDefault), t().default_short, Some(Hit::Default)));
        }
        keys.push(("Esc".into(), t().back, Some(Hit::Back)));
        keys.retain(|(key, ..)| !key.is_empty());
        keys
    }

    /// The key of the page's own as a button shows it; empty when it has none.
    fn short(&self, local: Local) -> String {
        self.keymap.short_of_local(local).unwrap_or_default()
    }

    /// The search line, or the value being typed, with what it says on its right.
    fn draw_line<H: Copy + From<Hit>>(&self, c: &mut Canvas<H>) {
        let cols = c.cols;
        let (line, _) = self.line();
        let naming = self.gallery.as_ref().is_some_and(|g| g.naming.is_some());
        let colour = if self.editing.is_some() || self.recording || naming { YELLOW } else { ACCENT };
        let label_end = line.find('›').map_or(0, |i| i + '›'.len_utf8());
        let col = c.put(1, 2..cols - 1, &line[..label_end], colour, Color::Background, flags::BOLD);
        c.put(1, col..cols - 1, &line[label_end..], Color::Foreground, Color::Background, 0);
        if let Some(why) = &self.line_error {
            let said = format!("⚠ {why}");
            let at = cols.saturating_sub(2 + width(&said)).max(2 + width(&line) + 4);
            c.put(1, at..cols - 1, &said, RED, Color::Background, flags::BOLD);
        } else if self.gallery.is_some() {
            let hint = (t().now)(&self.chosen().map(|e| self.shown(e).0).unwrap_or_default());
            c.put(1, cols.saturating_sub(2 + width(&hint))..cols - 1, &hint, DIM, Color::Background, 0);
        } else if self.editing.is_none() && !self.recording {
            // The file, whole from its end while there is room: a press opens it.
            let room = (cols - 2).saturating_sub(2 + width(&line) + 4 + width(&(t().file)("")));
            let hint = (t().file)(&tui::fit_end(&tui::tilde(&self.path.display().to_string()), room));
            let at = cols.saturating_sub(2 + width(&hint));
            if room > 8 {
                let end = c.put(1, at..cols - 1, &hint, DIM, Color::Background, 0);
                c.hit(1, at..end, H::from(Hit::File));
            }
        }
    }

    /// The entries in the columns `x..end`: with a heading where the group changes, or
    /// (`grouped`, the groups being listed beside) those of the chosen one's group alone. What
    /// a search found is listed whole.
    fn draw_entries<H: Copy + From<Hit>>(&self, c: &mut Canvas<H>, (top, bottom): (usize, usize), (x, end): (usize, usize), grouped: bool) {
        let found = self.found();
        let selected = self.selected.min(found.len().saturating_sub(1));
        let only = self.chosen().map(|e| e.group).filter(|_| grouped && self.query.is_empty());
        let mut lines: Vec<(Option<usize>, &str)> = Vec::new();
        let mut last = "";
        for (k, &i) in found.iter().enumerate() {
            let g = self.entries[i].group;
            if only.is_some_and(|only| only != g) {
                continue;
            }
            if g != last && self.query.is_empty() && only.is_none() {
                lines.push((None, g));
                last = g;
            }
            lines.push((Some(k), ""));
        }
        let room = bottom - top;
        let most = lines.len().saturating_sub(room);
        let mut first = self.turned.first.get().min(most);
        if self.turned.follows {
            let at = lines.iter().position(|(k, _)| *k == Some(selected)).unwrap_or(0);
            // The first of a group comes with its heading.
            let from = if at > 0 && lines[at - 1].0.is_none() { at - 1 } else { at };
            if from < first {
                first = from;
            } else if at >= first + room {
                first = at + 1 - room;
            }
        }
        self.turned.first.set(first);
        self.turned.most.set(most);
        self.turned.room.set(lines.iter().skip(first).take(room).filter(|(k, _)| k.is_some()).count());
        for (n, &(k, heading)) in lines.iter().enumerate().skip(first).take(room) {
            let r = top + n - first;
            let Some(k) = k else {
                c.put(r, x + 1..end, &format!("── {} ", group_name(heading)), DIM, Color::Background, flags::BOLD);
                continue;
            };
            let e = &self.entries[found[k]];
            let chosen = k == selected;
            let bg = if chosen { SURFACE } else { Color::Background };
            c.fill(r, x..end, bg);
            if chosen {
                c.put(r, x..end, "▌", ACCENT, bg, 0);
            }
            c.hit(r, x..end, H::from(Hit::Entry(k)));
            // Its name in the screens' language, then its key in the file, dim, while it fits.
            let name = |c: &mut Canvas<H>, vcol: usize| {
                let (fg, bold) = if chosen { (ACCENT, flags::BOLD) } else { (Color::Foreground, 0) };
                let end = vcol.saturating_sub(1);
                let called = label(&e.key);
                if called.is_empty() {
                    c.put(r, x + 2..end, &fit(&e.key, end.saturating_sub(x + 3)), fg, bg, bold);
                    return;
                }
                let col = c.put(r, x + 2..end, &fit(called, end.saturating_sub(x + 3)), fg, bg, bold);
                if col + 2 + width(&e.key) < end {
                    c.put(r, col + 2..end, &e.key, DIM, bg, 0);
                }
            };
            // The colour being typed shows as it is typed.
            let typed = self.editing.as_deref().filter(|_| chosen).and_then(hex);
            if matches!(e.kind, Kind::Colors) {
                // Eight colours side by side, a cell between them while there is room; the
                // chosen line marks the one the keys change.
                let each = if end - x >= 48 { 3 } else { 2 };
                let vcol = end.saturating_sub(each * SWATCHES + 2);
                name(c, vcol);
                for i in 0..SWATCHES {
                    let (at, picked) = (vcol + i * each, chosen && i == self.swatch);
                    let rgb = typed.filter(|_| picked).or_else(|| hex(&self.color(&format!("colors.palette.{}", e.from + i)).0));
                    c.put(r, at + each - 2..end, "██", rgb.unwrap_or(DIM), bg, 0);
                    if picked {
                        c.put(r, at..end, "▸", Color::Foreground, bg, flags::BOLD);
                    }
                    c.hit(r, at..at + each, H::from(Hit::Swatch(k, i)));
                }
                continue;
            }
            let (value, set) = self.shown(e);
            let value = if e.unit.is_empty() { value } else { format!("{value} {}", e.unit) };
            let value = fit(&value, ((end - x) / 2).saturating_sub(2));
            let vcol = end.saturating_sub(width(&value) + 2);
            // A colour's swatch stands before its value.
            name(c, if matches!(e.kind, Kind::Color { .. }) { vcol.saturating_sub(3) } else { vcol });
            if let (Kind::Color { .. }, Some(rgb)) = (e.kind, typed.or_else(|| hex(&value))) {
                c.put(r, vcol.saturating_sub(3)..end, "██", rgb, bg, 0);
            }
            c.put(r, vcol..end - 1, &value, if set { Color::Foreground } else { DIM }, bg, 0);
        }
        more_marks(c, (top, bottom), end, first, lines.len().saturating_sub(first + room));
        scrollbar(c, end - 1, (top, bottom), (first, room, lines.len()));
    }

    /// The groups down the page's left, in the columns before `end`: the chosen entry's marked,
    /// each with how many entries it has (of those found, while searching); a press goes to
    /// its first.
    fn draw_groups<H: Copy + From<Hit>>(&self, c: &mut Canvas<H>, top: usize, bottom: usize, end: usize) {
        let found = self.found();
        let now = self.chosen().map(|e| e.group);
        for (n, group) in GROUPS.iter().enumerate().take(bottom - top) {
            let r = top + n;
            let chosen = now == Some(*group);
            let count = found.iter().filter(|&&i| self.entries[i].group == *group).count();
            let bg = if chosen { SURFACE } else { Color::Background };
            c.fill(r, 1..end, bg);
            if chosen {
                c.put(r, 1..end, "▌", ACCENT, bg, 0);
            }
            let fg = match (chosen, count) {
                (true, _) => ACCENT,
                (false, 0) => DIM,
                (false, _) => Color::Foreground,
            };
            c.put(r, 3..end, group_name(group), fg, bg, if chosen { flags::BOLD } else { 0 });
            let count = count.to_string();
            c.put(r, end.saturating_sub(width(&count) + 1)..end, &count, DIM, bg, 0);
            c.hit(r, 1..end, H::from(Hit::Group(n)));
        }
    }

    /// The chosen entry in `x..end`: what it does, its default and range, and buttons.
    fn draw_chosen<H: Copy + From<Hit>>(&self, c: &mut Canvas<H>, top: usize, bottom: usize, (x, end): (usize, usize), e: &Entry) {
        let mut r = top;
        let key = self.target(e);
        let called = label(&e.key);
        if !called.is_empty() {
            c.put(r, x..end, &fit(called, end - x), ACCENT, Color::Background, flags::BOLD);
            r += 1;
        }
        c.put(r, x..end, &fit(&key, end - x), if called.is_empty() { ACCENT } else { DIM }, Color::Background, if called.is_empty() { flags::BOLD } else { 0 });
        r += 1;
        // A palette's line tells of the colour chosen on it.
        let about = match e.kind {
            Kind::Colors => {
                let (value, _) = self.color(&key);
                let col = c.put(r, x..end, "██", hex(&value).unwrap_or(DIM), Color::Background, 0);
                c.put(r, col + 1..end, &format!("{} {value}", NAMED[e.from + self.swatch]), Color::Foreground, Color::Background, flags::BOLD);
                r += 2;
                &e.about
            }
            _ => &e.about,
        };
        for line in wrap(about, end - x) {
            if r + 8 >= bottom {
                break;
            }
            c.put(r, x..end, &line, Color::Foreground, Color::Background, 0);
            r += 1;
        }
        r += 1;
        let range = match e.kind {
            Kind::Number { min, max, .. } => format!("{min}~{max} {}", e.unit),
            Kind::Choice { names: choices, .. } => choices.join(" · "),
            Kind::Theme { .. } | Kind::Scheme { .. } | Kind::Font { .. } => names(e.kind).join(" · "),
            Kind::Bool { .. } => t().on_off.into(),
            Kind::Color { .. } | Kind::Colors => "#rrggbb".into(),
            Kind::Keys => t().keys_range.into(),
            Kind::Text { .. } => t().text_range.into(),
        };
        if matches!(e.kind, Kind::Theme { .. }) {
            r = self.draw_theme(c, r, (x, end), bottom, e);
        }
        if matches!(e.kind, Kind::Scheme { .. }) {
            r = self.draw_scheme(c, r, (x, end), e);
        }
        if matches!(e.kind, Kind::Color { .. } | Kind::Colors) {
            r = self.draw_color(c, r, (x, end));
        }
        let default = match (e.kind, &self.theme) {
            (Kind::Color { .. } | Kind::Colors, Ok(theme)) => theme.default(&key).unwrap_or_default(),
            _ => e.default.clone(),
        };
        c.put(r, x..end, &(t().default_is)(if default.is_empty() { t().automatic } else { &default }), DIM, Color::Background, 0);
        r += 1;
        c.put(r, x..end, &fit(&(t().values)(&range), end - x), DIM, Color::Background, 0);
    }

    /// The prompt theme chosen, as it draws, and how the open sessions took it, from row `r`;
    /// the row after.
    fn draw_theme<H: Copy + From<Hit>>(&self, c: &mut Canvas<H>, mut r: usize, (x, end): (usize, usize), bottom: usize, e: &Entry) -> usize {
        let now = self.shown(e).0;
        let theme = crate::prompt::load(&now);
        let about = if now == "shell" { t().shell_about.to_owned() } else { theme.as_ref().map_or_else(|why| why.clone(), |t| t.about.clone()) };
        for line in wrap(&format!("{now}: {about}"), end - x) {
            c.put(r, x..end, &line, YELLOW, Color::Background, 0);
            r += 1;
        }
        r += 1;
        // The theme as it draws, in the moments the demo shows, as far as there is room.
        if let Ok(t) = theme {
            let t = crate::prompt::Theme { space_before: false, ..t };
            for m in crate::prompt::moments() {
                let shown = crate::prompt::shown(&crate::prompt::render(&t, &m));
                if r + shown.matches('\n').count() + 9 >= bottom {
                    break;
                }
                r = c.put_sgr(r, x..end, &format!("{shown}ls -l"));
            }
            r += 1;
        }
        // The open sessions: drawn again, at their next prompt, or without the integration.
        match &self.redrawn {
            None => {
                c.put(r, x..end, &fit(t().applies_soon, end - x), DIM, Color::Background, 0);
                r += 2;
            }
            Some(done) => {
                let names = |v: &[String]| fit(&v.join(", "), end - x - 4);
                if !done.now.is_empty() {
                    c.put(r, x..end, &fit(&(t().applied_now)(done.now.len()), end - x), crate::tui::GREEN, Color::Background, 0);
                    r += 1;
                }
                if !done.next.is_empty() {
                    c.put(r, x..end, &fit(&(t().applied_next)(done.next.len(), &names(&done.next)), end - x), DIM, Color::Background, 0);
                    r += 1;
                }
                if !done.without.is_empty() {
                    c.put(r, x..end, &fit(&(t().without)(done.without.len(), &names(&done.without)), end - x), YELLOW, Color::Background, 0);
                    r += 1;
                    c.put(r, x..end, &fit(t().without_hint, end - x), DIM, Color::Background, 0);
                    r += 1;
                    c.put(r, x + 2..end, &fit(INTEGRATION, end - x - 2), Color::Foreground, Color::Background, 0);
                    r += 2;
                    if r + 1 < bottom {
                        c.ribbon(r, x..end, t().copy, t().that_line, DIM, Some(H::from(Hit::CopyIntegration)));
                        r += 1;
                    }
                }
                r += 1;
            }
        }
        r
    }

    /// The colour theme chosen, drawn, and how many colours go over it, from row `r`; the row
    /// after.
    fn draw_scheme<H: Copy + From<Hit>>(&self, c: &mut Canvas<H>, mut r: usize, (x, end): (usize, usize), e: &Entry) -> usize {
        let now = self.shown(e).0;
        let (about, lines) = card(e.kind, &now);
        for line in wrap(&format!("{now}: {about}"), end - x) {
            c.put(r, x..end, &line, YELLOW, Color::Background, 0);
            r += 1;
        }
        r += 1;
        for line in &lines {
            c.put_sgr(r, x..end, line);
            r += 1;
        }
        r += 1;
        let over = self.entries.iter().filter(|o| theme_color(&o.key) && self.item(&o.key).is_some()).count();
        if over > 0 {
            for line in wrap(&(t().over)(over), end - x) {
                c.put(r, x..end, &line, DIM, Color::Background, 0);
                r += 1;
            }
            r += 1;
        }
        r
    }

    /// Where a colour changed goes (a theme of one's own, made now or there already) and the
    /// theme drawn with its colours as they are, from row `r`; the row after.
    fn draw_color<H: Copy + From<Hit>>(&self, c: &mut Canvas<H>, mut r: usize, (x, end): (usize, usize)) -> usize {
        let theme = match &self.theme {
            Ok(theme) => theme,
            Err(why) => {
                for line in wrap(why, end - x) {
                    c.put(r, x..end, &line, RED, Color::Background, 0);
                    r += 1;
                }
                return r + 1;
            }
        };
        let goes = if color_themes::carried(&theme.name) {
            (t().makes_theme)(&theme.name, &color_themes::free_name(&theme.name))
        } else {
            (t().own_theme)(&theme.name, &format!("colors/{}.toml", theme.name))
        };
        for line in wrap(&goes, end - x) {
            c.put(r, x..end, &line, YELLOW, Color::Background, 0);
            r += 1;
        }
        r = c.put_sgr(r + 1, x..end, &theme.scheme.sample());
        r + 1
    }
}

impl Settings {
    /// The themes as cards, each drawn as the prompt would be, the chosen one marked and kept in
    /// sight.
    fn draw_gallery<H: Copy + From<Hit>>(&self, c: &mut Canvas<H>, top: usize, g: &Gallery) {
        let (cols, rows) = (c.cols, c.rows);
        let bottom = rows - 2;
        c.put(2, 0..cols, &format!("├{}┤", "─".repeat(cols - 2)), DIM, Color::Background, 0);
        // Beside the colour themes, when there is room: a scene drawn in the palette's own colours,
        // which the preview (P) shows in the theme chosen.
        let scene = matches!(g.what, Kind::Scheme { .. }) && cols >= 100;
        let right = if scene { cols - 50 } else { cols - 1 };
        if scene {
            c.put(2, right..cols, "┬", DIM, Color::Background, 0);
            c.put(bottom, right..cols, "┴", DIM, Color::Background, 0);
            for r in top..bottom {
                c.put(r, right..cols, "│", DIM, Color::Background, 0);
            }
            let state = if g.preview { t().preview_on } else { t().preview_off };
            c.put(top, right + 2..cols - 1, state, if g.preview { crate::tui::GREEN } else { DIM }, Color::Background, flags::BOLD);
            for (n, line) in crate::color_themes::scene().iter().enumerate() {
                if top + 2 + n >= bottom {
                    break;
                }
                c.put_sgr(top + 2 + n, right + 2..cols - 1, line);
            }
        }
        let found = g.found();
        let selected = g.selected.min(found.len().saturating_sub(1));
        let now = self.chosen().map(|e| self.now(e)).unwrap_or_default();
        let cards: Vec<(String, Vec<String>)> = found.iter().map(|n| card(g.what, n)).collect();
        // Fonts are many and a line each; a theme has its sample under it and a line between.
        let font = matches!(g.what, Kind::Font { .. });
        let height = |k: usize| if font { 2 } else { 2 + cards[k].1.len().max(1) };
        let room = bottom - top;
        // A card's last row is the line between it and the next: the last one shown needs none.
        let fits = |cards: std::ops::RangeInclusive<usize>| cards.map(height).sum::<usize>() <= room + 1;
        let mut most = found.len().saturating_sub(1);
        while most > 0 && fits(most - 1..=found.len() - 1) {
            most -= 1;
        }
        let mut first = g.turned.first.get().min(most);
        if g.turned.follows {
            first = first.min(selected);
            while first < selected && !fits(first..=selected) {
                first += 1;
            }
        }
        g.turned.first.set(first);
        g.turned.most.set(most);
        let mut r = top;
        let mut last = first;
        for (k, (name, (about, lines))) in found.iter().zip(&cards).enumerate().skip(first) {
            if r + height(k) - 1 > bottom {
                break;
            }
            last = k + 1;
            let chosen = k == selected;
            let rows_of = r..r + height(k) - 1;
            c.fill(r, 1..right, if chosen { SURFACE } else { Color::Background });
            let col = c.put(r, 3..right, name, if chosen { ACCENT } else { Color::Foreground }, if chosen { SURFACE } else { Color::Background }, flags::BOLD);
            let mark = if *name == now { t().now_mark } else { "" };
            let about_end = right.saturating_sub(2 + width(mark));
            c.put(
                r,
                col + 2..about_end,
                &fit(about, about_end.saturating_sub(col + 2)),
                if chosen { Color::Foreground } else { DIM },
                if chosen { SURFACE } else { Color::Background },
                0,
            );
            if !mark.is_empty() {
                c.put(r, about_end + 1..right, mark, crate::tui::GREEN, if chosen { SURFACE } else { Color::Background }, flags::BOLD);
            }
            for (n, line) in lines.iter().enumerate() {
                c.put_sgr(r + 1 + n, 5..right - 1, line);
            }
            for row in rows_of {
                if chosen {
                    c.put(row, 1..right, "▌", ACCENT, if row == r { SURFACE } else { Color::Background }, 0);
                }
                c.hit(row, 1..right, H::from(Hit::Theme(k)));
            }
            r += height(k);
        }
        g.turned.room.set(last - first);
        more_marks(c, (top, bottom), right, first, found.len().saturating_sub(last));
        scrollbar(c, right - 1, (top, bottom), (first, last - first, found.len()));
        if found.is_empty() {
            c.put(top, 3..right, if matches!(g.what, Kind::Font { .. }) { t().no_font } else { t().no_theme }, DIM, Color::Background, 0);
        }
        let mut keys = vec![("Enter", t().this_one, Some(H::from(Hit::Edit))), ("Esc", t().stop, Some(H::from(Hit::Back))), ("↑↓", t().choose, None)];
        let (copy, rename, remove) = (self.short(Local::SettingsThemeCopy), self.short(Local::SettingsThemeRename), self.short(Local::SettingsOff));
        if g.naming.is_some() {
            keys = vec![("Enter", t().this_one, None), ("Esc", t().stop, None)];
        } else if matches!(g.what, Kind::Scheme { .. }) {
            keys.insert(1, ("P", t().preview, Some(H::from(Hit::Preview))));
            // A carried theme is copied; one's own is renamed and removed too.
            let own = g.chosen().is_some_and(|n| !color_themes::carried(&n));
            let all = [
                (copy.as_str(), t().copy, Hit::ThemeCopy),
                (rename.as_str(), t().rename_session, Hit::ThemeRename),
                (remove.as_str(), t().remove, Hit::ThemeRemove),
            ];
            for (n, (key, words, what)) in all.into_iter().enumerate().filter(|(n, (key, ..))| !key.is_empty() && (*n == 0 || own)) {
                keys.insert(2 + n.min(keys.len() - 2), (key, words, Some(H::from(what))));
            }
        }
        if matches!(g.what, Kind::Font { .. }) {
            keys.insert(1, ("A", if g.all { t().fonts_mono } else { t().fonts_all }, Some(H::from(Hit::AllFonts))));
        }
        c.keys(rows - 1, 0..cols, &keys);
    }
}

/// `key` set in `doc` (none: taken out), tables made as needed.
/// The settings file at `path` (none: an empty one), or why it cannot be read as settings.
fn read(path: &std::path::Path) -> Result<DocumentMut, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(DocumentMut::default()),
        Err(err) => return Err(err.to_string()),
    };
    text.parse::<DocumentMut>().map_err(|err| {
        let at = err.span().map_or(0, |span| span.start.min(text.len()));
        (t().file_not_toml)(1 + text.as_bytes()[..at].iter().filter(|b| **b == b'\n').count())
    })
}

fn put(doc: &mut DocumentMut, key: &str, value: Option<Value>) {
    let parts: Vec<&str> = key.split('.').collect();
    let (last, tables) = parts.split_last().expect("a key");
    let mut table = doc.as_table_mut() as &mut dyn toml_edit::TableLike;
    for t in tables {
        if value.is_none() && !table.contains_key(t) {
            return;
        }
        let entry = table.entry(t).or_insert(toml_edit::table());
        if let Some(inner) = entry.as_table_mut() {
            inner.set_implicit(false);
        }
        table = entry.as_table_like_mut().expect("a table");
    }
    match value {
        Some(mut v) => {
            match table.get_mut(last) {
                // In place, the key (and the comment before it) kept.
                Some(item) => {
                    if let Some(old) = item.as_value() {
                        *v.decor_mut() = old.decor().clone();
                    }
                    *item = Item::Value(v);
                }
                None => {
                    table.insert(last, Item::Value(v));
                }
            }
        }
        None => {
            table.remove(last);
        }
    }
}

fn hex(text: &str) -> Option<Color> {
    config::hex_bytes(text).map(|[r, g, b]| Color::Rgb(r, g, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(s: &mut Settings, sym: Keysym, text: Option<&str>, m: Modifiers) -> Option<Done> {
        s.key(&Key { keysym: sym, utf8: text.map(str::to_owned) }, &m)
    }

    fn typing(s: &mut Settings, text: &str) {
        for c in text.chars() {
            key(s, Keysym::new(c as u32), Some(&c.to_string()), Modifiers::default());
        }
    }

    /// A page on a settings file of its own that has `text` (empty: no file yet), in the
    /// test's folder.
    fn page(text: &str) -> (Settings, PathBuf) {
        static PAGES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = PAGES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = config::path().with_file_name(format!("page-{n}")).join("config.toml");
        if !text.is_empty() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
        }
        (Settings::open(path.clone()), path)
    }

    fn choose(s: &mut Settings, wanted: &str) {
        s.query.clear();
        typing(s, wanted);
        assert_eq!(s.chosen().map(|e| e.key.as_str()), Some(wanted));
    }

    #[test]
    fn a_file_that_is_not_toml_is_never_written_over() {
        let was = "# mine\nsize = 14\nwrap = false\n[window\nopacity = 0.9\n[keys]\ncopy = \"Ctrl+Shift+Y\"\n";
        let why = (t().file_not_toml)(4);
        std::fs::write(config::path(), was).unwrap();
        assert_eq!(Settings::write("sessions.sidebar_width", Value::from(30)), Err(why.clone()), "as the window writes one");
        assert_eq!(std::fs::read_to_string(config::path()).unwrap(), was);

        let (mut s, path) = page(was);
        assert_eq!(s.line_error.as_ref(), Some(&why), "said as the page opens");
        choose(&mut s, "size");
        assert_eq!(key(&mut s, Keysym::Right, None, Modifiers::default()), None);
        assert_eq!(s.line_error.as_ref(), Some(&why));
        recolor(&mut s, "colors.cursor", "#ff0000");
        assert_eq!(s.line_error.as_ref(), Some(&why), "nor a colour, which would make a theme");
        assert!(!color_themes::names().iter().any(|n| n.ends_with("-custom")), "{:?}", color_themes::names());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), was);

        std::fs::write(&path, was.replace("[window\n", "[window]\n")).unwrap();
        s.editing = None;
        choose(&mut s, "size");
        assert_eq!(key(&mut s, Keysym::Right, None, Modifiers::default()), Some(Done::Written), "mended, it is written again");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# mine\nsize = 15\n") && text.contains("opacity = 0.9") && text.contains("Ctrl+Shift+Y"), "{text}");
    }

    #[test]
    fn a_change_goes_onto_what_the_file_has_now() {
        let (mut s, path) = page("size = 14\n");
        std::fs::write(&path, "# by hand\nsize = 20\nwrap = false\n").unwrap();
        choose(&mut s, "window.topbar");
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), Some(Done::Written));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# by hand\nsize = 20\nwrap = false\n") && text.contains("topbar = false"), "{text}");
        choose(&mut s, "size");
        assert_eq!(key(&mut s, Keysym::Right, None, Modifiers::default()), Some(Done::Written));
        assert!(std::fs::read_to_string(&path).unwrap().contains("size = 21"), "a step from what the file had");
    }

    #[test]
    fn steps_and_switches_write_the_file_keeping_its_comments() {
        let (mut s, path) = page("# mine\nsize = 14 # the text\n");
        choose(&mut s, "size");
        assert_eq!(key(&mut s, Keysym::Right, None, Modifiers::default()), Some(Done::Written));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# mine\n") && text.contains("size = 15"), "{text}");
        choose(&mut s, "wrap");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        assert!(std::fs::read_to_string(&path).unwrap().contains("wrap = false"));
        choose(&mut s, "window.decorations");
        key(&mut s, Keysym::Right, None, Modifiers::default());
        assert!(std::fs::read_to_string(&path).unwrap().contains("[window]\ndecorations = \"client\""), "{}", std::fs::read_to_string(&path).unwrap());
        assert_eq!(key(&mut s, Keysym::Delete, None, Modifiers::default()), Some(Done::Written));
        assert!(!std::fs::read_to_string(&path).unwrap().contains("decorations"), "back to the default");
    }

    #[test]
    fn a_value_refused_stays_as_typed_and_keys_are_recorded() {
        let (mut s, path) = page("");
        choose(&mut s, "colors.background");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        assert_eq!(s.line().0, "값 › #1e1e2e");
        for _ in 0..7 {
            key(&mut s, Keysym::BackSpace, None, Modifiers::default());
        }
        typing(&mut s, "red");
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), None);
        assert!(s.line_error.is_some() && s.line().0 == "값 › red", "refused, kept");
        key(&mut s, Keysym::Escape, None, Modifiers::default());
        assert!(!path.exists(), "nothing written");

        choose(&mut s, "keys.find");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        assert!(s.line().0.starts_with("누를 키를"));
        key(&mut s, Keysym::Control_L, None, Modifiers { ctrl: true, ..Default::default() });
        key(&mut s, Keysym::f, Some("\u{6}"), Modifiers { ctrl: true, alt: true, ..Default::default() });
        assert!(std::fs::read_to_string(&path).unwrap().contains("find = \"Ctrl+Alt+F\""));
        key(&mut s, Keysym::x, Some("\u{18}"), Modifiers { ctrl: true, ..Default::default() });
        assert!(std::fs::read_to_string(&path).unwrap().contains("find = []"));
        // The page's own keys are the keymap's.
        s.keymap.set_local(Local::SettingsOff, vec![bindings::Combo::parse("Alt+O").unwrap()]);
        key(&mut s, Keysym::Delete, None, Modifiers::default());
        assert!(!std::fs::read_to_string(&path).unwrap().contains("find ="), "Delete: the default back");
        key(&mut s, Keysym::x, Some("\u{18}"), Modifiers { ctrl: true, ..Default::default() });
        assert!(!std::fs::read_to_string(&path).unwrap().contains("find ="), "Ctrl+X turns nothing off now");
        key(&mut s, Keysym::o, Some("o"), Modifiers { alt: true, ..Default::default() });
        assert!(std::fs::read_to_string(&path).unwrap().contains("find = []"));
    }

    #[test]
    fn the_keys_along_the_bottom_are_what_the_chosen_entry_takes() {
        let (mut s, _) = page("");
        let words = |s: &Settings| s.buttons().iter().map(|b| b.1).collect::<Vec<_>>();
        choose(&mut s, "wrap");
        assert_eq!(words(&s), [t().switch, t().default_short, t().back]);
        choose(&mut s, "size");
        assert_eq!(words(&s), [t().less, t().more, t().type_in, t().default_short, t().back]);
        choose(&mut s, "colors.theme");
        assert_eq!(words(&s)[..3], [t().see_all, t().previous, t().next]);
        choose(&mut s, "keys.find");
        assert_eq!(words(&s), [t().record, t().turn_off, t().default_short, t().back]);
        let mut c = Canvas::<Hit>::new(100, 20);
        s.draw(&mut c, 3);
        let bottom: String = c.cells[19 * 100..].iter().filter(|c| c.flags & flags::WIDE_SPACER == 0).map(|c| c.c).collect();
        assert!(bottom.contains(t().turn_off) && bottom.contains(t().choose), "{bottom}");
        assert_eq!(c.at(1, 96), Some(Hit::File), "the file's path opens it");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        assert_eq!(words(&s), [t().stop], "a key is awaited");
    }

    /// The colour at `wanted` typed anew.
    fn recolor(s: &mut Settings, wanted: &str, value: &str) -> Option<Done> {
        choose(s, wanted);
        key(s, Keysym::Return, Some("\r"), Modifiers::default());
        for _ in 0..7 {
            key(s, Keysym::BackSpace, None, Modifiers::default());
        }
        typing(s, value);
        key(s, Keysym::Return, Some("\r"), Modifiers::default())
    }

    /// No themes of one's own made from `base` by a test before.
    fn fresh(base: &str) {
        for name in color_themes::names().iter().filter(|n| n.starts_with(&format!("{base}-custom"))) {
            let _ = std::fs::remove_file(color_themes::dir().join(format!("{name}.toml")));
        }
    }

    #[test]
    fn a_colour_changed_makes_a_theme_of_ones_own_and_the_next_goes_into_it() {
        fresh("dracula");
        let dracula = color_themes::load("dracula").unwrap();
        let (mut s, path) = page("[colors]\ntheme = \"dracula\"\nselection = \"#111111\"\n");
        // The palette's first line, and the sixth colour on it.
        choose(&mut s, "colors.palette.0-7");
        for _ in 0..5 {
            assert_eq!(key(&mut s, Keysym::Right, None, Modifiers::default()), None);
        }
        assert_eq!(s.shown(s.chosen().unwrap()), (dracula.palette[5].clone(), false), "the theme's, dim");
        assert_eq!(recolor(&mut s, "colors.palette.0-7", "#ff0000"), Some(Done::Written));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("theme = \"dracula-custom\"") && !text.contains("selection") && !text.contains("palette"), "{text}");
        let own = color_themes::load("dracula-custom").unwrap();
        assert_eq!(
            (own.base.as_deref(), own.palette[5].as_str(), own.selection.as_str()),
            (Some("dracula"), "#ff0000", "#111111"),
            "the one in [colors] with it"
        );
        assert_eq!(
            (&own.palette[..5], &own.palette[6..], &own.cursor),
            (&dracula.palette[..5], &dracula.palette[6..], &dracula.cursor),
            "the others the theme's"
        );
        assert_eq!(s.shown(s.chosen().unwrap()), ("#ff0000".to_owned(), true));

        // The next goes into the same theme, and Delete gives the carried theme's back.
        assert_eq!(recolor(&mut s, "colors.cursor", "#00ff00"), Some(Done::Written));
        assert_eq!(color_themes::load("dracula-custom").unwrap().cursor, "#00ff00");
        assert!(!color_themes::names().contains(&"dracula-custom-2".to_owned()) && std::fs::read_to_string(&path).unwrap() == text);
        assert_eq!(key(&mut s, Keysym::Delete, None, Modifiers::default()), Some(Done::Written));
        assert_eq!(color_themes::load("dracula-custom").unwrap().cursor, dracula.cursor);
        assert_eq!(s.shown(s.chosen().unwrap()), (dracula.cursor.clone(), false));
        assert_eq!(recolor(&mut s, "colors.cursor", "red"), None);
        assert!(s.line_error.is_some() && color_themes::load("dracula-custom").unwrap().cursor == dracula.cursor, "refused");
        let mut c = Canvas::<Hit>::new(110, 40);
        s.draw(&mut c, 3);
        let drawn: String = c.cells.iter().map(|c| c.c).collect();
        assert!(
            drawn.contains("colors/dracula-custom.toml") && c.cells.iter().any(|c| c.c == '█' && c.fg == Color::Rgb(0xff, 0, 0)),
            "where it goes, and the theme drawn"
        );
        fresh("dracula");
    }

    #[test]
    fn the_palette_is_two_lines_of_eight_and_the_arrows_or_a_press_choose_one() {
        let (mut s, _) = page("[colors]\ntheme = \"nord\"\n");
        let nord = color_themes::load("nord").unwrap();
        choose(&mut s, "colors.palette.8-15");
        let mut c = Canvas::<Hit>::new(110, 20);
        s.draw(&mut c, 3);
        let rgb = |text: &str| hex(text).unwrap();
        let row = (0..20).find(|r| (0..110).any(|col| c.at(*r, col) == Some(Hit::Swatch(0, 0)))).expect("the line's swatches");
        let line = &c.cells[row * 110..][..80];
        for i in 0..8 {
            assert!(line.iter().any(|cell| cell.c == '█' && cell.fg == rgb(&nord.palette[8 + i])), "bright colour {i}");
        }
        assert_eq!(line.iter().filter(|cell| cell.c == '▸').count(), 1, "the one chosen marked");
        key(&mut s, Keysym::Left, None, Modifiers::default());
        assert_eq!((s.swatch, s.target(s.chosen().unwrap())), (7, "colors.palette.15".to_owned()), "round to the last");
        assert_eq!(s.act(Hit::Swatch(0, 2)), None);
        assert_eq!(s.shown(s.chosen().unwrap()).0, nord.palette[10]);
        s.act(Hit::Swatch(0, 2));
        assert_eq!(s.editing.as_deref(), Some(nord.palette[10].as_str()), "pressed again, typed anew");
        typing(&mut s, "x");
        key(&mut s, Keysym::BackSpace, None, Modifiers::default());
        key(&mut s, Keysym::Escape, None, Modifiers::default());
        let mut c = Canvas::<Hit>::new(110, 20);
        s.draw(&mut c, 3);
        let text: String = c.cells.iter().map(|c| c.c).collect();
        assert!(text.contains("colors.palette.10") && text.contains("bright green"), "told beside: {text}");
    }

    #[test]
    fn a_colour_being_typed_shows_on_the_window_and_the_arrows_turn_it() {
        fresh("one-dark");
        let (mut s, path) = page("[colors]\ntheme = \"one-dark\"\n");
        let cursor = |done: Option<Done>| match done {
            Some(Done::Colors(Some(scheme))) => scheme.cursor,
            other => panic!("{other:?}"),
        };
        choose(&mut s, "colors.cursor");
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), Some(Done::Colors(Some(color_themes::load("one-dark").unwrap()))));
        assert!(s.previewing());
        for _ in 0..7 {
            key(&mut s, Keysym::BackSpace, None, Modifiers::default());
        }
        assert_eq!(key(&mut s, Keysym::f, Some("#"), Modifiers::default()), None, "no colour yet");
        typing(&mut s, "ff000");
        assert_eq!(cursor(key(&mut s, Keysym::_0, Some("0"), Modifiers::default())), "#ff0000");
        assert_eq!(cursor(key(&mut s, Keysym::Right, None, Modifiers::default())), "#ff1500", "the hue on");
        assert_eq!(cursor(key(&mut s, Keysym::Left, None, Modifiers::default())), "#ff0000");
        assert_eq!(cursor(key(&mut s, Keysym::Down, None, Modifiers::default())), "#f50000", "darker");
        assert_eq!(cursor(key(&mut s, Keysym::Page_Down, None, Modifiers::default())), "#ef0606", "greyer");
        assert_eq!(s.line().0, "값 › #ef0606");
        assert_eq!(s.buttons().iter().map(|b| b.1).collect::<Vec<_>>(), [t().this_one, t().stop, t().lightness, t().hue, t().saturation]);
        assert_eq!(key(&mut s, Keysym::Escape, None, Modifiers::default()), Some(Done::Colors(None)), "the window's own again");
        assert!(std::fs::read_to_string(&path).unwrap() == "[colors]\ntheme = \"one-dark\"\n" && !s.previewing(), "nothing written");
        // A press elsewhere ends it too; Enter writes what the arrows left.
        s.query.clear();
        s.selected = s.entries.iter().position(|e| e.key == "colors.cursor").unwrap();
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        assert_eq!(s.act(Hit::Entry(0)), Some(Done::Colors(None)));
        choose(&mut s, "colors.cursor");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        key(&mut s, Keysym::Up, None, Modifiers::default());
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), Some(Done::Written));
        assert_ne!(color_themes::load("one-dark-custom").unwrap().cursor, color_themes::load("one-dark").unwrap().cursor);
        // A number being typed is no colour: the arrows are not taken.
        choose(&mut s, "size");
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), None);
        assert_eq!(key(&mut s, Keysym::Up, None, Modifiers::default()), None);
        assert_eq!(s.editing.as_deref(), Some("14"));
        fresh("one-dark");
    }

    #[test]
    fn a_theme_is_copied_under_a_name_renamed_and_removed_from_the_themes_list() {
        fresh("material");
        for name in ["mine", "ours"] {
            let _ = color_themes::remove(name);
        }
        let (mut s, path) = page("[colors]\ntheme = \"material\"\n");
        let ctrl = Modifiers { ctrl: true, ..Default::default() };
        choose(&mut s, "colors.theme");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        typing(&mut s, "material");
        // A carried theme is copied, not renamed or removed.
        assert_eq!(key(&mut s, Keysym::r, Some("\u{12}"), ctrl), None);
        assert_eq!(s.line_error.as_deref(), Some(t().carried_theme));
        assert_eq!(key(&mut s, Keysym::x, Some("\u{18}"), ctrl), None);
        assert!(color_themes::carried("material") && s.line_error.as_deref() == Some(t().carried_theme));
        key(&mut s, Keysym::d, Some("\u{4}"), ctrl);
        assert_eq!(s.line().0, format!("{}material-custom", t().new_name), "a name no theme has, offered");
        for _ in 0.."material-custom".len() {
            key(&mut s, Keysym::BackSpace, None, Modifiers::default());
        }
        typing(&mut s, "nord");
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), None);
        assert!(s.line_error.is_some() && s.line().0.ends_with("nord"), "a name taken is refused and stays");
        for _ in 0..4 {
            key(&mut s, Keysym::BackSpace, None, Modifiers::default());
        }
        typing(&mut s, "mine");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        let mine = color_themes::load("mine").unwrap();
        assert!(mine.base.as_deref() == Some("material") && mine.same_colors(&color_themes::load("material").unwrap()));
        assert_eq!(s.gallery.as_ref().unwrap().chosen().as_deref(), Some("mine"), "chosen in the list");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[colors]\ntheme = \"material\"\n", "the one in use stays");
        // Taken up, then renamed: the settings file follows.
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), Some(Done::Written));
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        key(&mut s, Keysym::r, Some("\u{12}"), ctrl);
        assert_eq!(s.line().0, format!("{}mine", t().new_name));
        for _ in 0..4 {
            key(&mut s, Keysym::BackSpace, None, Modifiers::default());
        }
        typing(&mut s, "ours");
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), Some(Done::Written));
        assert!(std::fs::read_to_string(&path).unwrap().contains("theme = \"ours\"") && color_themes::load("mine").is_err());
        let mut c = Canvas::<Hit>::new(100, 30);
        s.draw(&mut c, 3);
        let bottom: String = c.cells[29 * 100..].iter().filter(|c| c.flags & flags::WIDE_SPACER == 0).map(|c| c.c).collect();
        assert!(bottom.contains("^D") && bottom.contains("^R") && bottom.contains("^X"), "{bottom}");
        // The file may name the theme while it is not TOML: the theme stays, and the file.
        let named = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, "[colors\n").unwrap();
        s.act(Hit::ThemeRemove);
        assert_eq!(s.act(Hit::ThemeRemove), None);
        assert!(s.line_error == Some((t().file_not_toml)(1)) && color_themes::load("ours").is_ok(), "{:?}", s.line_error);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[colors\n");
        std::fs::write(&path, named).unwrap();
        // Removed, asked twice: the file names the theme it was made from.
        assert_eq!(s.act(Hit::ThemeRemove), None);
        assert_eq!(s.line_error.as_deref(), Some(t().sure));
        key(&mut s, Keysym::Up, None, Modifiers::default());
        key(&mut s, Keysym::Down, None, Modifiers::default());
        assert_eq!(key(&mut s, Keysym::x, Some("\u{18}"), ctrl), None, "asked again after another key");
        assert_eq!(key(&mut s, Keysym::Delete, None, Modifiers::default()), Some(Done::Written));
        assert!(std::fs::read_to_string(&path).unwrap().contains("theme = \"material\"") && color_themes::load("ours").is_err());
        assert!(s.theme.as_ref().is_ok_and(|t| t.name == "material"));
    }

    #[test]
    fn a_colour_given_back_leaves_the_carried_theme_and_a_theme_made_by_hand_has_none_to_give() {
        fresh("gruvbox-dark");
        let (mut s, path) = page("[colors]\ntheme = \"gruvbox-dark\"\ncursor = \"#ff0000\"\n");
        choose(&mut s, "colors.cursor");
        assert_eq!(s.shown(s.chosen().unwrap()), ("#ff0000".to_owned(), true));
        assert_eq!(key(&mut s, Keysym::Delete, None, Modifiers::default()), Some(Done::Written));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("theme = \"gruvbox-dark\"") && !text.contains("cursor"), "{text}");
        assert!(!color_themes::names().iter().any(|n| n.starts_with("gruvbox-dark-custom")), "no theme made");

        let monokai = color_themes::load("monokai").unwrap();
        color_themes::write("by-hand", &monokai).unwrap();
        let (mut s, path) = page("[colors]\ntheme = \"by-hand\"\n");
        choose(&mut s, "colors.cursor");
        assert_eq!(s.shown(s.chosen().unwrap()), (monokai.cursor.clone(), true));
        assert_eq!(key(&mut s, Keysym::Delete, None, Modifiers::default()), None);
        assert_eq!(s.line_error.as_deref(), Some(t().no_base));
        assert_eq!(recolor(&mut s, "colors.cursor", "#123456"), Some(Done::Written));
        assert_eq!(color_themes::load("by-hand").unwrap().cursor, "#123456");
        assert!(std::fs::read_to_string(&path).unwrap().contains("theme = \"by-hand\""));
        std::fs::remove_file(color_themes::dir().join("by-hand.toml")).unwrap();
    }

    #[test]
    fn page_keys_go_a_screen_of_the_settings_and_of_the_themes() {
        let (mut s, _) = page("");
        let draw = |s: &Settings, rows: usize| {
            let mut c = Canvas::<Hit>::new(100, rows);
            s.draw(&mut c, 3);
        };
        for rows in [20, 40] {
            s.selected = 0;
            draw(&s, rows);
            let room = s.turned.room.get();
            assert!(room > 2 && room < rows, "{room}");
            key(&mut s, Keysym::Page_Down, None, Modifiers::default());
            assert_eq!(s.selected, room - 1, "{rows} rows");
            key(&mut s, Keysym::Page_Up, None, Modifiers::default());
            assert_eq!(s.selected, 0);
        }
        assert!({
            draw(&s, 20);
            let small = s.turned.room.get();
            draw(&s, 40);
            s.turned.room.get() > small
        });

        choose(&mut s, "colors.theme");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        draw(&s, 20);
        let (from, room) = (s.gallery.as_ref().unwrap().selected, s.gallery.as_ref().unwrap().turned.room.get());
        assert!(room > 1, "{room}");
        key(&mut s, Keysym::Page_Down, None, Modifiers::default());
        assert_eq!(s.gallery.as_ref().unwrap().selected, from + room - 1);
    }

    #[test]
    fn the_wheel_turns_the_list_and_the_cards_and_a_key_brings_the_chosen_one_back() {
        let (mut s, _) = page("");
        let drawn = |s: &Settings| {
            let mut c = Canvas::<Hit>::new(100, 20);
            s.draw(&mut c, 3);
            c.cells.chunks(c.cols).map(|r| r.iter().map(|c| c.c).collect::<String>()).collect::<Vec<_>>()
        };
        let thumb = |rows: &[String]| rows.iter().position(|r| r.contains('▐'));
        let top = drawn(&s);
        assert!(top[4].contains('▌') && thumb(&top) == Some(3), "{top:#?}");
        s.scroll(6.0);
        let turned = drawn(&s);
        assert!(!turned.iter().any(|r| r.contains('▌')) && turned[2].contains("↑ +6"), "the chosen one out of sight: {turned:#?}");
        assert_eq!(s.chosen().map(|e| e.key.as_str()), Some("start"), "and still the chosen one");
        s.scroll(5000.0);
        let end = drawn(&s);
        assert!(thumb(&end) > thumb(&turned) && !end[18].contains('↓'), "{end:#?}");
        s.scroll(-1.0);
        assert_ne!(drawn(&s), end, "held at the end, a line back from it");
        key(&mut s, Keysym::Down, None, Modifiers::default());
        assert!(drawn(&s).iter().any(|r| r.contains('▌') && r.contains("shell")), "a key shows what it chose");
        // Up again from further down, the list moves no more than it must.
        for _ in 0..40 {
            key(&mut s, Keysym::Down, None, Modifiers::default());
        }
        let below = drawn(&s);
        key(&mut s, Keysym::Up, None, Modifiers::default());
        assert_eq!(drawn(&s)[3][..30], below[3][..30], "the chosen one a line up, the list where it was");

        choose(&mut s, "colors.theme");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        let cards = drawn(&s);
        assert!(cards[3].contains("catppuccin-mocha") && thumb(&cards) == Some(3), "{cards:#?}");
        s.scroll(8.0);
        let turned = drawn(&s);
        assert!(turned[3].contains("catppuccin-frappe") && thumb(&turned) > Some(3), "two cards on: {turned:#?}");
        assert_eq!(s.gallery.as_ref().unwrap().chosen().as_deref(), Some("catppuccin-mocha"));
        assert_eq!(key(&mut s, Keysym::Down, None, Modifiers::default()), None);
        assert!(drawn(&s).iter().any(|r| r.contains('▌') && r.contains("catppuccin-macchiato")));
    }

    #[test]
    fn the_theme_draws_beside_its_setting_and_follows_the_arrows() {
        let (mut s, _) = page("");
        choose(&mut s, "prompt.theme");
        key(&mut s, Keysym::Right, None, Modifiers::default());
        let drawn = |s: &Settings| {
            let mut c = Canvas::<Hit>::new(110, 40);
            s.draw(&mut c, 0);
            let text: Vec<String> = c.cells.chunks(c.cols).map(|r| r.iter().map(|c| c.c).collect()).collect();
            (text, c.cells)
        };
        let (text, cells) = drawn(&s);
        assert!(text.iter().filter(|r| r.contains("ls -l")).count() >= 2, "{text:#?}");
        assert!(cells.iter().any(|c| c.bg != crate::tui::SURFACE && matches!(c.bg, Color::Indexed(_) | Color::Rgb(..)) && c.c != ' '), "the ribbon's colours");
        key(&mut s, Keysym::Right, None, Modifiers::default());
        let (after, _) = drawn(&s);
        assert_ne!(text, after, "another theme");
    }

    #[test]
    fn enter_on_the_theme_lists_them_drawn_and_one_is_chosen_from_the_list() {
        let (mut s, path) = page("");
        choose(&mut s, "prompt.theme");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        let text = |s: &Settings| {
            let mut c = Canvas::<Hit>::new(100, 40);
            s.draw(&mut c, 3);
            c.cells.chunks(c.cols).map(|r| r.iter().map(|c| c.c).collect::<String>()).collect::<Vec<_>>()
        };
        let shown = text(&s);
        assert!(shown.iter().any(|r| r.contains("shell") && r.contains("●")), "the one set now, marked: {shown:#?}");
        assert!(shown.iter().filter(|r| r.contains("ls -l")).count() >= 4, "drawn: {shown:#?}");
        typing(&mut s, "quiet");
        let shown = text(&s);
        assert!(shown[1].contains("› quiet") && !shown.iter().any(|r| r.contains("bold-candy")), "{shown:#?}");
        key(&mut s, Keysym::Down, None, Modifiers::default());
        let picked = s.gallery.as_ref().unwrap().chosen().unwrap();
        assert!(picked.starts_with("quiet-"));
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), Some(Done::Prompt));
        assert!(s.gallery.is_none(), "back to the page");
        assert!(std::fs::read_to_string(&path).unwrap().contains(&format!("theme = \"{picked}\"")));
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        key(&mut s, Keysym::Escape, None, Modifiers::default());
        assert!(s.gallery.is_none(), "Esc puts the list away, the page stays");
    }

    #[test]
    fn a_colour_theme_is_chosen_from_its_list_and_its_colours_shown_as_defaults() {
        let (mut s, path) = page("[colors]\ncursor = \"#ff0000\"\n");
        choose(&mut s, "colors.background");
        assert_eq!(s.shown(s.chosen().unwrap()), ("#1e1e2e".to_owned(), false));
        choose(&mut s, "colors.theme");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        typing(&mut s, "latte");
        let mut c = Canvas::<Hit>::new(100, 40);
        s.draw(&mut c, 3);
        assert!(c.cells.iter().any(|c| c.c == '█' && c.fg == Color::Rgb(0xd2, 0x0f, 0x39)), "its red drawn");
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), Some(Done::Written));
        assert!(std::fs::read_to_string(&path).unwrap().contains("theme = \"catppuccin-latte\""));
        let mut c = Canvas::<Hit>::new(110, 40);
        s.draw(&mut c, 3);
        let text: String = c.cells.iter().map(|c| c.c).collect();
        assert!(text.contains("1개"), "the cursor set apart is told: {text}");
        choose(&mut s, "colors.background");
        assert_eq!(s.shown(s.chosen().unwrap()), ("#eff1f5".to_owned(), false), "the theme's, dim");
    }

    #[test]
    fn a_font_is_tried_on_the_window_from_its_list_and_the_first_leaves_it_to_the_system() {
        let (mut s, path) = page("font = \"No Such Family\"\n");
        choose(&mut s, "font");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        let g = s.gallery.as_ref().unwrap();
        let mono = g.found();
        assert_eq!(mono[0], t().font_default);
        assert!(mono[1..].iter().all(|n| crate::font::installed().iter().any(|f| f.name == *n && f.mono)), "those of one width");
        // The window follows the choice without being asked: the first is the system's own.
        key(&mut s, Keysym::Down, None, Modifiers::default());
        assert_eq!(key(&mut s, Keysym::Up, None, Modifiers::default()), Some(Done::Font(Some(String::new()))));
        if let Some(second) = mono.get(1) {
            assert_eq!(key(&mut s, Keysym::Down, None, Modifiers::default()), Some(Done::Font(Some(second.clone()))));
            key(&mut s, Keysym::Up, None, Modifiers::default());
        }
        // A: every family, the one chosen still chosen.
        key(&mut s, Keysym::a, Some("a"), Modifiers::default());
        let g = s.gallery.as_ref().unwrap();
        assert_eq!((g.found().len(), g.chosen().as_deref()), (crate::font::installed().len() + 1, Some(t().font_default)));
        assert_eq!(key(&mut s, Keysym::Escape, None, Modifiers::default()), Some(Done::Font(None)), "back to its own");
        assert_eq!(s.shown(s.chosen().unwrap()).0, "No Such Family", "nothing written");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), Some(Done::Written));
        assert!(!std::fs::read_to_string(&path).unwrap().contains("font"), "the first takes the setting out");
    }

    #[test]
    fn p_previews_the_colour_theme_chosen_until_esc_and_writes_nothing() {
        let (mut s, path) = page("");
        choose(&mut s, "colors.theme");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        assert_eq!(key(&mut s, Keysym::p, Some("p"), Modifiers::default()), Some(Done::Preview(Some("catppuccin-mocha".into()))));
        assert_eq!(key(&mut s, Keysym::Down, None, Modifiers::default()), Some(Done::Preview(Some("catppuccin-macchiato".into()))));
        let mut c = Canvas::<Hit>::new(120, 40);
        s.draw(&mut c, 3);
        let text: String = c.cells.iter().map(|c| c.c).collect();
        assert!(text.contains("cargo build") && text.contains("error[E0425]"), "the scene beside");
        assert_eq!(key(&mut s, Keysym::Escape, None, Modifiers::default()), Some(Done::Preview(None)), "back to its own");
        assert!(!std::fs::read_to_string(&path).unwrap_or_default().contains("macchiato"), "nothing written");
        // Off, the arrows only choose; P while searching is searched for.
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        assert_eq!(key(&mut s, Keysym::Down, None, Modifiers::default()), None);
        typing(&mut s, "ro");
        assert_eq!(key(&mut s, Keysym::p, Some("p"), Modifiers::default()), None);
        assert_eq!(s.gallery.as_ref().unwrap().query, "rop");
        assert!(
            matches!(key(&mut s, Keysym::p, Some("\u{10}"), Modifiers { ctrl: true, ..Default::default() }), Some(Done::Preview(Some(_)))),
            "Ctrl+P always"
        );
    }

    #[test]
    fn a_choice_of_more_than_three_is_chosen_from_a_list_each_in_its_words() {
        let (mut s, path) = page("[window]\ndecorations = \"none\"\n");
        choose(&mut s, "window.decorations");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        assert!(s.gallery.is_none(), "two: Enter steps");
        choose(&mut s, "language");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        let mut c = Canvas::<Hit>::new(100, 40);
        s.draw(&mut c, 3);
        let text: String = c.cells.iter().map(|c| c.c).collect();
        assert!(text.contains("English") && text.contains("Sessions · Settings") && text.contains("日 本 語"), "{text}");
        typing(&mut s, "ja");
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), Some(Done::Written));
        assert!(std::fs::read_to_string(&path).unwrap().contains("language = \"ja\""));
    }

    #[test]
    fn every_setting_has_a_name_in_each_language_and_is_found_by_it() {
        let (mut s, _) = page("");
        for lang in [crate::lang::Lang::En, crate::lang::Lang::Ja, crate::lang::Lang::Ko] {
            crate::lang::set(lang);
            for e in s.entries.iter().filter(|e| !e.key.starts_with("keys.")) {
                assert!(!label(&e.key).is_empty(), "{} in {lang:?}", e.key);
            }
        }
        assert_eq!((label("keys.copy"), label("keys.settings-off")), (t().copy, ""), "a key by what it does");
        typing(&mut s, "줄 높이");
        assert_eq!(s.chosen().map(|e| e.key.as_str()), Some("line_height"));
        let mut c = Canvas::<Hit>::new(110, 20);
        s.draw(&mut c, 3);
        let rows: Vec<String> = c.cells.chunks(110).map(|r| r.iter().filter(|c| c.flags & flags::WIDE_SPACER == 0).map(|c| c.c).collect()).collect();
        assert!(rows[3].contains("▌ 줄 높이  line_height"), "the name, then the key: {:?}", rows[3]);
    }

    #[test]
    fn a_wide_page_lists_the_groups_at_the_left_and_tab_goes_from_one_to_the_next() {
        let (mut s, _) = page("");
        let drawn = |s: &Settings, cols: usize| {
            let mut c = Canvas::<Hit>::new(cols, 24);
            s.draw(&mut c, 3);
            let rows: Vec<String> = c.cells.chunks(cols).map(|r| r.iter().filter(|c| c.flags & flags::WIDE_SPACER == 0).map(|c| c.c).collect()).collect();
            (rows, c)
        };
        let (narrow, _) = drawn(&s, 100);
        assert!(
            narrow[3].contains(&format!("── {}", t().group_start)) && narrow.iter().any(|r| r.contains(&format!("── {}", t().group_text))),
            "headings in one list"
        );
        let (wide, c) = drawn(&s, 130);
        assert!(
            wide[3].contains(&format!("▌ {}", t().group_start)) && wide[4].trim_start_matches('│').trim_start().starts_with(t().group_programs),
            "{wide:#?}"
        );
        assert!(!wide.iter().any(|r| r.contains("── ") || r.contains("line_height")), "the chosen group's entries alone: {wide:#?}");
        assert!(wide[3].contains(" 1 │"), "how many it has: {:?}", wide[3]);
        assert_eq!(c.at(6, 4), Some(Hit::Group(3)));
        assert_eq!(s.act(Hit::Group(3)), None);
        assert_eq!(s.chosen().map(|e| e.key.as_str()), Some("colors.theme"));
        let (colors, _) = drawn(&s, 130);
        assert!(colors[6].contains(&format!("▌ {}", t().group_colors)) && colors.iter().any(|r| r.contains("colors.selection")), "{colors:#?}");
        // Down goes on into the next group; Tab to a group's first, round.
        for _ in 0..7 {
            key(&mut s, Keysym::Down, None, Modifiers::default());
        }
        assert_eq!(s.chosen().map(|e| e.group), Some("window"));
        key(&mut s, Keysym::Tab, Some("\t"), Modifiers::default());
        assert_eq!(s.chosen().map(|e| e.key.as_str()), Some("prompt.theme"));
        key(&mut s, Keysym::Tab, Some("\t"), Modifiers { shift: true, ..Default::default() });
        key(&mut s, Keysym::ISO_Left_Tab, None, Modifiers { shift: true, ..Default::default() });
        assert_eq!(s.chosen().map(|e| e.key.as_str()), Some("colors.theme"));
        for _ in 0..4 {
            key(&mut s, Keysym::ISO_Left_Tab, None, Modifiers { shift: true, ..Default::default() });
        }
        assert_eq!(s.chosen().map(|e| e.group), Some("keys"), "round");
        // A search lists what it finds whole, and the groups count it.
        typing(&mut s, "sidebar");
        let (found, _) = drawn(&s, 130);
        assert!(found.iter().any(|r| r.contains("sessions.sidebar_width")) && found.iter().any(|r| r.contains("keys.sidebar")), "{found:#?}");
        assert!(found[3].contains(t().group_start) && found[3].contains(" 0 │"), "none of the start's: {:?}", found[3]);
    }

    #[test]
    fn every_setting_and_key_is_on_the_page() {
        let (s, _) = page("");
        for k in config::KNOBS.iter().filter(|k| !matches!(k.kind, Kind::Colors)) {
            assert!(s.entries.iter().any(|e| e.key == k.key), "{}", k.key);
        }
        assert_eq!(s.entries.iter().filter(|e| e.key.starts_with("keys.")).count(), bindings::listed().count());
        assert_eq!(s.entries.iter().filter(|e| e.key.starts_with("colors.palette.")).count(), 2, "eight colours a line");
    }
}
