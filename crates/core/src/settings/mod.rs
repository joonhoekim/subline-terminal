//! The settings as a page over the window (Ctrl+Shift+,): every setting and key of the
//! schema in groups, its value as the file has it, changed in place and written back at once
//! (the file's comments and order kept), which open windows follow.
//!
//! ←→ steps a number or a choice and flips a switch, Enter types a value or records a key,
//! Delete puts the default back, ^X turns a key off (keys of the page's own, in `[keys]` too);
//! typing searches. A value refused stays as typed with why beside it.
//!
//! A colour is the colour theme's: changed, it is written into a theme of one's own
//! (`colors/NAME.toml`, made from the carried one in use), not into `[colors]`. Enter on it opens
//! the bars it is chosen on (`bars`), which are its value being typed too.
//!
//! Here are the page's entries, what is chosen on it and what its keys do. The settings file
//! is read and written in `file`, the colour theme and its colours are changed in `themes`,
//! the lists a value is chosen from are in `gallery`, a colour is chosen on the bars of `bars`,
//! and `draw` draws them all.

mod bars;
mod draw;
pub(crate) use draw::{EDITION_COLS, PANE_COLS};
mod file;
mod gallery;
mod themes;

use std::{cell::Cell, collections::HashMap, path::PathBuf};

use subline_terminal_proto::activity::{Motion, MotionStyle, TextEffect};
use toml_edit::{DocumentMut, Item, Value};

use self::{
    bars::Bars,
    file::read,
    gallery::{Gallery, Listed},
    themes::{Theme, theme_color},
};
use crate::{
    bindings::{self, Category, Local, Place, combo_text},
    color_themes::ColorTheme,
    config::{self, FlowPreset, Kind},
    edition::Edition,
    keys::{self, Key, Keysym, Modifiers},
    lang::t,
    palette::ThemeColor,
    tui::{self, Edit, fuzzy, width},
};

/// One line of the page: a setting (`colors.palette` as two, eight colours each), or an
/// action's keys.
struct Entry {
    key: String,
    about: String,
    kind: Kind,
    default: String,
    unit: &'static str,
    group: Group,
    /// A key's category.
    category: Option<Category>,
    /// Of the palette's lines, the first of its eight colours.
    from: usize,
}

/// The colours on one of the palette's lines.
const SWATCHES: usize = 8;

/// The name of the palette's colour `i` as the page shows it: `bright red`.
fn named(i: usize) -> String {
    ThemeColor::NAMES[i].replace('-', " ")
}

/// A group of the page's entries, in the page's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Group {
    Appearance,
    Start,
    Programs,
    Colors,
    /// The text on the screen, the cursor, the wheel, selecting and pasting.
    Terminal,
    Window,
    Prompt,
    Agents,
    Language,
    Keys,
}

/// Keep the complete design next to the controls that can be mixed independently.
const APPEARANCE: &[&str] = &[
    "ui.edition",
    "ui.style",
    "colors.theme",
    "font",
    "size",
    "line_height",
    "ui.font",
    "ui.scale",
    "ui.sidebar_width",
    "ui.motion",
    "ui.activity_style",
    "ui.text_effect",
    "ui.waiting_effect",
];

impl Group {
    const ALL: [Self; 10] =
        [Self::Appearance, Self::Start, Self::Programs, Self::Colors, Self::Terminal, Self::Window, Self::Prompt, Self::Agents, Self::Language, Self::Keys];

    /// The group the setting at `key` is listed in, by the table it is in.
    fn of(key: &str) -> Self {
        if APPEARANCE.contains(&key) {
            return Self::Appearance;
        }
        match key.split('.').next() {
            Some("keys") => Self::Keys,
            Some("colors") => Self::Colors,
            Some("text" | "cursor" | "wrap" | "scroll" | "selection" | "links" | "hints" | "input" | "paste") => Self::Terminal,
            Some("window" | "sessions" | "panes") => Self::Window,
            Some("prompt") => Self::Prompt,
            Some("agents") => Self::Agents,
            Some("language") => Self::Language,
            Some("start") => Self::Start,
            _ => Self::Programs,
        }
    }

    /// What it is called in the screens' language.
    fn name(self) -> &'static str {
        match self {
            Self::Start => t().group_start,
            Self::Programs => t().group_programs,
            Self::Appearance => t().group_appearance,
            Self::Colors => t().group_colors,
            Self::Terminal => t().group_terminal,
            Self::Window => t().group_window,
            Self::Prompt => t().group_prompt,
            Self::Agents => t().group_agents,
            Self::Language => t().group_language,
            Self::Keys => t().group_keys,
        }
    }
}

/// What the list at the left has a line for, in the page's order: a group, or a category of
/// the keys under the Keys group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    Group(Group),
    Keys(Category),
}

impl Section {
    /// Where Tab goes, in order: the groups, the keys' categories in place of Keys.
    fn all() -> impl Iterator<Item = Self> {
        Group::ALL.into_iter().flat_map(|g| match g {
            Group::Keys => Category::ALL.map(Self::Keys).to_vec(),
            g => vec![Self::Group(g)],
        })
    }

    /// `e` is listed in it.
    fn holds(self, e: &Entry) -> bool {
        match self {
            Self::Group(g) => e.group == g,
            Self::Keys(c) => e.category == Some(c),
        }
    }

    /// Its heading in a list that has no groups beside it.
    fn heading(self) -> String {
        match self {
            Self::Group(g) => g.name().to_owned(),
            Self::Keys(c) => format!("{} › {}", t().group_keys, c.name()),
        }
    }
}

impl Entry {
    /// The line of the list at the left it is under: a key's category, else its group.
    fn section(&self) -> Section {
        self.category.map_or(Section::Group(self.group), Section::Keys)
    }
}

/// What an entry is called in the screens' language: a setting's name, or what a key's action
/// does. Empty for one without (a screen's own key).
fn label(key: &str) -> &'static str {
    match key.strip_prefix("keys.") {
        Some(name) => bindings::ACTIONS.iter().find(|b| b.name == name).map_or("", |b| (t().action)(b.action)),
        None => (t().setting)(key),
    }
}

fn entries() -> Vec<Entry> {
    let mut out = Vec::new();
    for k in config::KNOBS {
        if matches!(k.kind, Kind::Colors) {
            for from in (0..ThemeColor::NAMES.len()).step_by(SWATCHES) {
                out.push(Entry {
                    key: format!("colors.palette.{from}-{}", from + SWATCHES - 1),
                    about: format!("The named colors {}", (from..from + SWATCHES).map(named).collect::<Vec<_>>().join(", ")),
                    kind: Kind::Colors,
                    default: String::new(),
                    unit: "",
                    group: Group::Colors,
                    category: None,
                    from,
                });
            }
            continue;
        }
        out.push(Entry {
            key: k.key.to_owned(),
            about: k.about.to_owned(),
            kind: k.kind,
            default: k.default(),
            unit: k.unit,
            group: Group::of(k.key),
            category: None,
            from: 0,
        });
    }
    for (name, about, keys) in bindings::listed() {
        let default = format!("[{}]", keys.iter().map(|k| format!("\"{k}\"")).collect::<Vec<_>>().join(", "));
        let category = Category::of(name);
        out.push(Entry { key: format!("keys.{name}"), about: about.to_string(), kind: Kind::Keys, default, unit: "", group: Group::Keys, category, from: 0 });
    }
    out.sort_by_key(|e| (e.group, e.category, APPEARANCE.iter().position(|&key| key == e.key)));
    out
}

/// What a press on the page does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Hit {
    Entry(usize),
    /// Click the value to edit it or step it without a separate selection click.
    Value(usize),
    Step(usize, i32),
    ClearSearch,
    /// The keys that share a combination listed alone, or every setting again.
    Clashes,
    /// A line of the list at the left.
    Section(Section),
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
    /// A cell of a colour's bars: which bar (lightness, chroma, hue), the cell, of how many.
    Bar(usize, usize, usize),
    /// The room the bars cover the list with, where a press does nothing.
    Bars,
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
    Colors(Option<ColorTheme>),
    /// The window's text in this family for now (empty: the one it has when the settings name
    /// none), or (none) in its own again.
    Font(Option<String>),
}

/// The marks' preset, which the page shows as the look the file makes.
const FLOW_PRESET: &str = "panes.flow_preset";

/// What brings the integration into a bash opened without it.
const INTEGRATION: &str = "eval \"$(subline-terminal shell-integration bash)\"";

pub(crate) struct Settings {
    path: PathBuf,
    doc: DocumentMut,
    /// The settings `doc` makes, read when it changes.
    config: config::Config,
    motion: Option<Motion>,
    motion_shown: Cell<bool>,
    entries: Vec<Entry>,
    /// The keys' names in `[keys]` that share a combination, each with the others.
    clashes: HashMap<&'static str, Vec<&'static str>>,
    /// Those alone are listed, while there are any.
    clashes_only: bool,
    query: String,
    /// Into the entries found.
    selected: usize,
    /// Which colour of a palette's line is the chosen one.
    swatch: usize,
    /// A value being typed, or a key waited for.
    editing: Option<String>,
    /// The bars a colour is chosen on, while it is being typed.
    bars: Option<Bars>,
    recording: bool,
    /// Why the value typed (or the change) was refused, until it changes.
    line_error: Option<String>,
    /// The themes listed, each drawn, to choose from.
    gallery: Option<Gallery>,
    /// What the open sessions did with the theme last written.
    pub(crate) redrawn: Option<subline_terminal_proto::Redrawn>,
    /// The page's own keys.
    pub(crate) keymap: bindings::Keymap,
    /// The colour theme in use, or why there is none.
    theme: Result<Theme, String>,
    /// The OS's mode, which chooses the colour theme in use.
    appearance: config::Appearance,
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

impl Settings {
    pub(crate) fn begin_frame(&mut self, motion: Option<Motion>) {
        self.motion = motion.filter(|_| self.config.ui_motion);
        self.motion_shown.set(false);
    }

    pub(crate) fn motion_shown(&self) -> bool {
        self.motion_shown.get()
    }

    fn sample(&self, style: MotionStyle) -> &'static str {
        self.motion_shown.set(self.motion.is_some());
        style.glyph(self.motion.unwrap_or_default())
    }

    /// The settings file as it is now (none: an empty one, made when first written), its
    /// colours those of the theme of the OS's `appearance`.
    pub(crate) fn load(appearance: config::Appearance) -> Self {
        Self::open(config::path(), appearance)
    }

    /// The OS's mode from now on, and the colours of its theme.
    pub(crate) fn set_appearance(&mut self, appearance: config::Appearance) {
        if let Some(g) = &mut self.gallery {
            g.load_editions(&self.doc, appearance);
        }
        self.appearance = appearance;
        self.theme = Theme::of(&self.doc, appearance);
    }

    /// The file at `path`. One that cannot be read as settings shows as an empty one, with why
    /// said: it is not written while it stays so.
    fn open(path: PathBuf, appearance: config::Appearance) -> Self {
        let (doc, line_error) = match read(&path) {
            Ok(doc) => (doc, None),
            Err(why) => (DocumentMut::default(), Some(why)),
        };
        let config = config::Config::parse(&doc.to_string()).0;
        Self {
            path,
            theme: Theme::of(&doc, appearance),
            appearance,
            clashes: config.keys.clashes(),
            clashes_only: false,
            config,
            motion: None,
            motion_shown: Cell::new(false),
            doc,
            entries: entries(),
            query: String::new(),
            selected: 0,
            swatch: 0,
            editing: None,
            bars: None,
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
        if q.is_empty() {
            return (0..self.entries.len()).filter(|&i| !self.only_clashes() || self.clash(&self.entries[i]).is_some()).collect();
        }
        let term = self.query.trim();
        if term.contains('.')
            && let Some(i) = self.entries.iter().position(|e| e.key.eq_ignore_ascii_case(term))
        {
            return vec![i];
        }
        let mut found: Vec<(i32, usize)> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| {
                let named = match e.key.as_str() {
                    "ui.edition" => Edition::NAMES.iter().any(|name| name.eq_ignore_ascii_case(term)),
                    "ui.style" => config::Style::NAMES.iter().any(|name| name.eq_ignore_ascii_case(term)),
                    "ui.activity_style" => MotionStyle::named(term).is_some(),
                    "ui.text_effect" | "ui.waiting_effect" => TextEffect::named(term).is_some(),
                    "colors.theme" => crate::color_themes::COLOR_THEMES.iter().any(|(name, _)| name.eq_ignore_ascii_case(term)),
                    _ => false,
                };
                if named {
                    return Some((i32::MAX, i));
                }
                let key = fuzzy(&q, &e.key).map(|(s, _)| s + 10);
                let name = fuzzy(&q, label(&e.key)).map(|(s, _)| s + 5);
                key.max(name).max(fuzzy(&q, &e.about).map(|(s, _)| s)).map(|s| (s, i))
            })
            .collect();
        found.sort_by_key(|&(s, i)| (-s, i));
        found.into_iter().map(|(_, i)| i).collect()
    }

    /// The names in `[keys]` of the others that share a combination with the key `e` is.
    fn clash(&self, e: &Entry) -> Option<&[&'static str]> {
        self.clashes.get(e.key.strip_prefix("keys.")?).map(Vec::as_slice)
    }

    /// Only the keys that share a combination are listed: until none does.
    fn only_clashes(&self) -> bool {
        self.clashes_only && !self.clashes.is_empty() && self.query.is_empty()
    }

    /// The keys that share a combination listed alone, the one chosen kept, or every setting.
    fn toggle_clashes(&mut self) {
        let now = self.found().get(self.selected).copied();
        self.query.clear();
        self.clashes_only = !self.clashes_only && !self.clashes.is_empty();
        self.selected = self.found().iter().position(|i| Some(*i) == now).unwrap_or(0);
        self.turned.follows = true;
        self.line_error = None;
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
            return self.item("colors.palette")?.as_array()?.get(i).cloned().map(Item::Value);
        }
        let mut item = self.doc.as_item();
        for part in self.config.edition.path(key).split('.') {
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
        if matches!(e.key.as_str(), "ui.activity_style" | "ui.text_effect" | "ui.waiting_effect")
            && let Kind::Choice { get, .. } = e.kind
        {
            return (get(&self.config).to_owned(), self.item(&e.key).is_some());
        }
        // The theme of one mode, not written, is the one for any.
        if config::THEME_KEYS[1..].contains(&e.key.as_str()) && self.item(&e.key).is_none() {
            let any = self.item(config::THEME_KEYS[0]).and_then(|i| i.as_str().map(str::to_owned));
            return (any.unwrap_or_else(|| self.config.edition.defaults().color_theme), false);
        }
        // The preset whose look the file makes, or none's.
        if e.key == FLOW_PRESET {
            let preset = FlowPreset::of(&self.config);
            let set = [FLOW_PRESET].iter().chain(config::FLOW_LOOK.iter()).any(|key| self.item(key).is_some());
            return (preset.map_or(t().custom, FlowPreset::name).to_owned(), set);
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
            Some(v) if v.as_str() == Some("") && matches!(e.kind, Kind::Font { .. }) => {
                (Listed::of(e.kind).and_then(Listed::font_default).unwrap_or_default().into(), true)
            }
            // As a line, which is how it is typed here.
            Some(Value::Array(a)) if matches!(e.kind, Kind::Command { .. }) => {
                let words: Vec<String> = a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect();
                (if words.is_empty() { t().automatic.to_owned() } else { subline_terminal_proto::program::line(&words) }, true)
            }
            Some(v) => (text(v), true),
            None => {
                let v: Option<Value> = self.default_of(e).parse().ok();
                (v.as_ref().map_or_else(|| t().automatic.to_owned(), text), false)
            }
        }
    }

    /// What `e` is when the file does not have it, as the file writes it: of the marks' look,
    /// the preset's the file chose.
    fn default_of(&self, e: &Entry) -> String {
        match config::KNOBS.iter().find(|k| k.key == e.key) {
            Some(knob) if self.config.edition != Edition::Custom && Edition::owns(&e.key) => {
                knob.value(&self.config.edition.defaults()).map(|v| v.to_string()).unwrap_or_default()
            }
            Some(knob) if config::FLOW_LOOK.contains(&knob.key) => {
                let preset = self.config.flow_preset.applied(&config::Config::default());
                knob.value(&preset).map(|v| v.to_string()).unwrap_or_default()
            }
            _ => e.default.clone(),
        }
    }

    /// The first entry of `section` chosen, out of a search.
    fn go_to(&mut self, section: Section) {
        self.query.clear();
        self.clashes_only = false;
        self.selected = self.found().iter().position(|&i| section.holds(&self.entries[i])).unwrap_or(0);
        (self.editing, self.recording, self.line_error) = (None, false, None);
        self.turned.follows = true;
    }

    /// Tab: the group or the keys' category after the chosen entry's (`by` less than 0:
    /// before), round.
    fn section_step(&mut self, by: i32) {
        let all: Vec<Section> = Section::all().collect();
        let now = self.chosen().and_then(|e| all.iter().position(|s| *s == e.section())).unwrap_or(0) as i32;
        self.go_to(all[(now + by).rem_euclid(all.len() as i32) as usize]);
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
            Kind::Theme { .. } | Kind::ColorTheme { .. } | Kind::Font { .. } => {
                let list = Listed::of(kind)?;
                let names = list.names();
                let i = names.iter().position(|c| *c == now).unwrap_or(0) as i32;
                let name = &names[(i + by).rem_euclid(names.len() as i32) as usize];
                return self.set(&key, list.value(name, self.config.edition));
            }
            Kind::Bool { .. } => Value::from(now != "true"),
            _ => return None,
        };
        self.set(&key, Some(value))
    }

    /// The name in its list of what `e` is now: the fonts' first when no font is set.
    fn now(&self, e: &Entry) -> String {
        let (now, written) = self.shown(e);
        if ((!written && self.config.edition == Edition::Custom) || now.trim().is_empty() || now == t().automatic)
            && let Some(unset) = Listed::of(e.kind).and_then(Listed::font_default)
        {
            return unset.into();
        }
        now
    }

    /// Enter: a switch flipped, a key waited for, or a value to type from what it is now.
    fn edit(&mut self) -> Option<Done> {
        let e = self.chosen()?;
        if let Some(what) = Listed::of(e.kind) {
            let mut gallery = Gallery::of(what, &self.now(e));
            gallery.load_editions(&self.doc, self.appearance);
            self.gallery = Some(gallery);
            return None;
        }
        match e.kind {
            Kind::Bool { .. } | Kind::Choice { .. } => self.nudge(1),
            Kind::Keys => {
                self.recording = true;
                None
            }
            Kind::Color { .. } | Kind::Colors => {
                let (now, _) = self.shown(e);
                self.bars = config::hex_bytes(&now).map(Bars::of);
                self.editing = Some(now).filter(|v| v != t().automatic).or(Some(String::new()));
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
            Kind::Command { .. } => Value::Array(subline_terminal_proto::program::words(text).iter().map(String::as_str).collect()),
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

    pub(crate) fn previewing(&self) -> bool {
        self.gallery.as_ref().is_some_and(|g| g.preview) || self.tinting()
    }

    /// A key is awaited, to be written as a key's combination.
    pub(crate) fn recording(&self) -> bool {
        self.recording
    }

    pub(crate) fn act(&mut self, what: Hit) -> Option<Done> {
        let was = self.tinting();
        let done = self.acted(what);
        self.tinted(was, done)
    }

    fn clear_search(&mut self) {
        self.selected = self.found().get(self.selected).copied().unwrap_or(0);
        self.query.clear();
        self.turned.follows = true;
        self.line_error = None;
    }

    fn select(&mut self, i: usize) {
        self.selected = i;
        self.editing = None;
        self.recording = false;
        self.bars = None;
        self.line_error = None;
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
                self.select(i);
                self.swatch = swatch;
                None
            }
            Hit::Value(i) => {
                self.select(i);
                self.edit()
            }
            Hit::Step(i, by) => {
                self.select(i);
                self.nudge(by)
            }
            Hit::ClearSearch => {
                self.clear_search();
                None
            }
            Hit::Clashes => {
                self.toggle_clashes();
                None
            }
            Hit::Section(section) => {
                self.go_to(section);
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
            Hit::Bar(bar, cell, cells) => {
                self.press_bar(bar, cell, cells);
                None
            }
            Hit::Bars => None,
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
        if self.bar_key(sym, m) {
            return None;
        }
        if let Some(text) = &mut self.editing {
            match tui::edit_line(text, event, m) {
                Edit::Commit => {
                    let text = text.clone();
                    let e = self.chosen()?;
                    let (key, value) = (self.target(e), self.typed_value(e, &text));
                    let done = self.set(&key, Some(value));
                    if done.is_some() {
                        self.editing = None;
                    }
                    return done;
                }
                Edit::Cancel => {
                    self.editing = None;
                    self.line_error = None;
                }
                Edit::Changed => self.line_error = None,
                Edit::Ignored => {}
            }
            self.follow_typed();
            return None;
        }
        let found = self.found().len();
        match self.keymap.local(Place::Settings, sym, m) {
            Some(Local::SettingsDefault) => return self.default(),
            Some(Local::SettingsOff) => return self.off(),
            Some(Local::SettingsClashes) => {
                self.toggle_clashes();
                return None;
            }
            _ => {}
        }
        match sym {
            Keysym::Tab | Keysym::ISO_Left_Tab if !m.ctrl && !m.alt => self.section_step(if m.shift || sym == Keysym::ISO_Left_Tab { -1 } else { 1 }),
            Keysym::Up | Keysym::Down | Keysym::Page_Up | Keysym::Page_Down => {
                self.selected = tui::moved(sym, self.selected, found, tui::page_of(self.turned.room.get())).unwrap_or(self.selected);
            }
            Keysym::Left => return self.nudge(-1),
            Keysym::Right => return self.nudge(1),
            Keysym::Return | Keysym::KP_Enter => return self.edit(),
            Keysym::Escape if !self.query.is_empty() => self.clear_search(),
            Keysym::Escape if self.only_clashes() => self.toggle_clashes(),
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
            Some(v) => {
                v.push_str(text);
                self.follow_typed();
            }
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
                Listed::Colors => t().color_theme_search,
                Listed::Prompts => t().theme_search,
                Listed::Fonts | Listed::UiFonts => t().font_search,
                Listed::Choice(_) => t().search,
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{color_themes, tui::Canvas};
    use subline_terminal_proto::flags;

    pub(super) fn key(s: &mut Settings, sym: Keysym, text: Option<&str>, m: Modifiers) -> Option<Done> {
        s.key(&Key { keysym: sym, utf8: text.map(str::to_owned) }, &m)
    }

    pub(super) fn typing(s: &mut Settings, text: &str) {
        for c in text.chars() {
            key(s, Keysym::new(c as u32), Some(&c.to_string()), Modifiers::default());
        }
    }

    /// A page on a settings file of its own that has `text` (empty: no file yet), in the
    /// test's folder.
    pub(super) fn page(text: &str) -> (Settings, PathBuf) {
        static PAGES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = PAGES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = config::path().with_file_name(format!("page-{n}")).join("config.toml");
        if !text.is_empty() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
        }
        (Settings::open(path.clone(), config::Appearance::Unknown), path)
    }

    pub(super) fn choose(s: &mut Settings, wanted: &str) {
        s.query.clear();
        typing(s, wanted);
        assert_eq!(s.chosen().map(|e| e.key.as_str()), Some(wanted));
    }

    #[test]
    fn up_and_down_go_round_the_settings_found_and_the_page_keys_stop_at_their_ends() {
        let (mut s, _) = page("");
        typing(&mut s, "window");
        let n = s.found().len();
        assert!(n > 2, "{n}");
        let mut at = |sym| {
            key(&mut s, sym, None, Modifiers::default());
            s.selected
        };
        assert_eq!(at(Keysym::Up), n - 1, "above the first, the last");
        assert_eq!(at(Keysym::Page_Down), n - 1);
        assert_eq!(at(Keysym::Down), 0, "below the last, the first");
        assert_eq!(at(Keysym::Page_Up), 0);
    }

    #[test]
    fn a_value_refused_stays_as_typed_and_nothing_is_written() {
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
    }

    /// `keys.find` chosen and its recording started.
    fn recording_find() -> (Settings, PathBuf) {
        let (mut s, path) = page("");
        choose(&mut s, "keys.find");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        assert!(s.line().0.starts_with("누를 키를"));
        (s, path)
    }

    #[test]
    fn a_key_is_recorded_with_its_modifiers() {
        let (mut s, path) = recording_find();
        key(&mut s, Keysym::Control_L, None, Modifiers { ctrl: true, ..Default::default() });
        key(&mut s, Keysym::f, Some("\u{6}"), Modifiers { ctrl: true, alt: true, ..Default::default() });
        assert!(std::fs::read_to_string(&path).unwrap().contains("find = \"Ctrl+Alt+F\""));
    }

    #[test]
    fn ctrl_x_turns_a_key_off() {
        let (mut s, path) = page("");
        choose(&mut s, "keys.find");
        key(&mut s, Keysym::x, Some("\u{18}"), Modifiers { ctrl: true, ..Default::default() });
        assert!(std::fs::read_to_string(&path).unwrap().contains("find = []"));
    }

    #[test]
    fn the_pages_own_keys_are_the_keymaps() {
        let (mut s, path) = page("");
        choose(&mut s, "keys.find");
        s.keymap.set_local(Local::SettingsOff, vec![bindings::Combo::parse("Alt+O").unwrap()]);
        key(&mut s, Keysym::x, Some("\u{18}"), Modifiers { ctrl: true, ..Default::default() });
        assert!(!path.exists(), "Ctrl+X turns nothing off now");
        key(&mut s, Keysym::o, Some("o"), Modifiers { alt: true, ..Default::default() });
        assert!(std::fs::read_to_string(&path).unwrap().contains("find = []"));
        key(&mut s, Keysym::Delete, None, Modifiers::default());
        assert!(!std::fs::read_to_string(&path).unwrap().contains("find ="), "Delete: the default back");
    }

    #[test]
    fn keys_that_share_a_combination_are_marked_and_listed_alone_until_none_does() {
        let (mut s, _) = page("[keys]\nhints = \"Ctrl+Shift+F\"\n");
        choose(&mut s, "keys.find");
        let shown = |s: &Settings, cols| {
            let mut c = Canvas::<Hit>::new(cols, 30);
            s.draw(&mut c, 3);
            c.cells.chunks(cols).map(|row| row.iter().map(|cell| cell.c).collect::<String>() + "\n").collect::<String>()
        };
        for cols in [60, 120] {
            assert!(shown(&s, cols).contains("⚠ keys.hints"), "{cols}: {}", shown(&s, cols));
        }
        let ctrl = Modifiers { ctrl: true, ..Default::default() };
        key(&mut s, Keysym::k, Some("\u{b}"), ctrl);
        let listed = |s: &Settings| s.found().iter().map(|&i| s.entries[i].key.clone()).collect::<Vec<_>>();
        let mut both = listed(&s);
        both.sort();
        assert_eq!(both, ["keys.find", "keys.hints"]);
        assert_eq!(s.chosen().unwrap().key, "keys.find", "the one chosen stays");
        assert!(shown(&s, 120).contains("hints") && shown(&s, 120).contains("find"), "whatever category it is in");
        key(&mut s, Keysym::Escape, None, Modifiers::default());
        assert_eq!(listed(&s).len(), s.entries.len());
        s.act(Hit::Clashes);
        key(&mut s, Keysym::x, Some("\u{18}"), ctrl);
        assert_eq!(listed(&s).len(), s.entries.len(), "one turned off, and none shares");
        assert!(!shown(&s, 120).contains('⚠'));
    }

    /// The colour at `wanted` typed anew.
    pub(super) fn recolor(s: &mut Settings, wanted: &str, value: &str) -> Option<Done> {
        choose(s, wanted);
        key(s, Keysym::Return, Some("\r"), Modifiers::default());
        for _ in 0..7 {
            key(s, Keysym::BackSpace, None, Modifiers::default());
        }
        typing(s, value);
        key(s, Keysym::Return, Some("\r"), Modifiers::default())
    }

    /// No themes of one's own made from `base` by a test before.
    pub(super) fn fresh(base: &str) {
        for name in color_themes::names().iter().filter(|n| n.starts_with(&format!("{base}-custom"))) {
            let _ = std::fs::remove_file(color_themes::dir().join(format!("{name}.toml")));
        }
    }

    fn draw_rows(s: &Settings, rows: usize) {
        let mut c = Canvas::<Hit>::new(100, rows);
        s.draw(&mut c, 3);
    }

    #[test]
    fn page_keys_go_a_screen_of_the_settings() {
        let (mut s, _) = page("");
        for rows in [20, 40] {
            s.selected = 0;
            draw_rows(&s, rows);
            let room = s.turned.room.get();
            assert!(room > 2 && room < rows, "{room}");
            key(&mut s, Keysym::Page_Down, None, Modifiers::default());
            assert_eq!(s.selected, room - 1, "{rows} rows");
            key(&mut s, Keysym::Page_Up, None, Modifiers::default());
            assert_eq!(s.selected, 0);
        }
    }

    #[test]
    fn a_taller_page_has_room_for_more_settings() {
        let (s, _) = page("");
        draw_rows(&s, 20);
        let small = s.turned.room.get();
        draw_rows(&s, 40);
        assert!(s.turned.room.get() > small);
    }

    #[test]
    fn page_keys_go_a_screen_of_the_themes() {
        let (mut s, _) = page("");
        choose(&mut s, "colors.theme");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        draw_rows(&s, 20);
        let (from, room) = (s.gallery.as_ref().unwrap().selected, s.gallery.as_ref().unwrap().turned.room.get());
        assert!(room > 1, "{room}");
        key(&mut s, Keysym::Page_Down, None, Modifiers::default());
        assert_eq!(s.gallery.as_ref().unwrap().selected, from + room - 1);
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

    fn flow_keys(s: &Settings) -> Vec<&Entry> {
        s.entries.iter().filter(|e| e.key.starts_with("panes.flow")).collect()
    }

    #[test]
    fn the_look_of_messages_between_sessions_is_together_in_the_window_group_in_order() {
        let (s, _) = page("");
        let flow: Vec<&str> = flow_keys(&s).iter().map(|e| e.key.as_str()).collect();
        assert_eq!(
            flow,
            [
                "panes.flow",
                "panes.flow_preset",
                "panes.flow_duration",
                "panes.flow_reads",
                "panes.flow_typed_color",
                "panes.flow_read_color",
                "panes.flow_width",
                "panes.flow_tail"
            ],
            "together, in this order"
        );
        let at = |s: &Settings, key: &str| s.entries.iter().position(|e| e.key == key).unwrap();
        assert_eq!(at(&s, "panes.flow_tail") - at(&s, "panes.flow"), 7, "one after another");
        assert!(flow_keys(&s).iter().all(|e| e.group == Group::Window));
    }

    #[test]
    fn the_look_of_messages_between_sessions_has_its_defaults() {
        let (s, _) = page("");
        let defaults: Vec<&str> = s.entries.iter().filter(|e| e.key.starts_with("panes.flow_")).map(|e| e.default.as_str()).collect();
        assert_eq!(defaults, ["\"default\"", "600", "true", "\"bright-blue\"", "\"bright-green\"", "3", "24"]);
    }

    #[test]
    fn the_arrows_step_a_named_colour_and_a_number_of_the_look() {
        let (mut s, path) = page("");
        choose(&mut s, "panes.flow_typed_color");
        key(&mut s, Keysym::Right, None, Modifiers::default());
        assert!(std::fs::read_to_string(&path).unwrap().contains("flow_typed_color = \"bright-magenta\""), "→ the next named colour");
        choose(&mut s, "panes.flow_width");
        key(&mut s, Keysym::Right, None, Modifiers::default());
        assert!(std::fs::read_to_string(&path).unwrap().contains("flow_width = 4"));
    }

    fn shown_at(s: &Settings, key: &str) -> (String, bool) {
        s.shown(s.entries.iter().find(|e| e.key == key).unwrap())
    }

    #[test]
    fn a_look_of_values_no_preset_has_reads_as_custom() {
        let (s, _) = page("[panes]\nflow_width = 9\nflow_tail = 30\nflow = true\n");
        assert_eq!(shown_at(&s, FLOW_PRESET), (t().custom.to_owned(), true), "a look of its own");
    }

    #[test]
    fn a_preset_chosen_from_its_list_is_written_alone_with_the_keys_of_the_look_taken_out() {
        let (mut s, path) = page("[panes]\nflow_width = 9\nflow_tail = 30\nflow = true\n");
        choose(&mut s, FLOW_PRESET);
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        typing(&mut s, "vivid");
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), Some(Done::Written));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("flow_preset = \"vivid\"") && text.contains("flow = true"), "{text}");
        assert!(!text.contains("flow_width") && !text.contains("flow_tail"), "{text}");
        assert_eq!(shown_at(&s, FLOW_PRESET), ("vivid".to_owned(), true));
        assert_eq!(shown_at(&s, "panes.flow_width"), ("6".to_owned(), false), "the preset's, dim");
        assert_eq!(shown_at(&s, "panes.flow_typed_color"), ("bright-magenta".to_owned(), false));
    }

    #[test]
    fn a_value_changed_from_a_presets_makes_the_look_custom() {
        let (mut s, _) = page("[panes]\nflow_preset = \"vivid\"\n");
        choose(&mut s, "panes.flow_width");
        key(&mut s, Keysym::Right, None, Modifiers::default());
        assert_eq!(shown_at(&s, "panes.flow_width"), ("7".to_owned(), true), "a step from the preset's");
        assert_eq!(shown_at(&s, FLOW_PRESET).0, t().custom);
    }

    #[test]
    fn the_values_of_another_preset_read_as_that_preset() {
        let (s, _) = page("[panes]\nflow_duration = 2400\nflow_width = 4\nflow_tail = 40\n");
        assert_eq!(shown_at(&s, FLOW_PRESET), ("slow".to_owned(), true), "the values make it, the preset unnamed");
    }

    #[test]
    fn delete_on_the_preset_takes_the_default_and_the_keys_of_the_look_out() {
        let (mut s, path) = page("[panes]\nflow_duration = 2400\nflow_width = 4\nflow_tail = 40\n");
        choose(&mut s, FLOW_PRESET);
        assert_eq!(key(&mut s, Keysym::Delete, None, Modifiers::default()), Some(Done::Written));
        assert!(!std::fs::read_to_string(&path).unwrap().contains("flow"));
        assert_eq!(shown_at(&s, FLOW_PRESET), ("default".to_owned(), false));
    }

    #[test]
    fn the_arrows_step_through_the_presets_from_custom_too() {
        let (mut s, path) = page("[panes]\nflow_width = 11\n");
        choose(&mut s, FLOW_PRESET);
        key(&mut s, Keysym::Right, None, Modifiers::default());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("flow_preset = \"quiet\"") && !text.contains("flow_width"), "{text}");
    }

    #[test]
    fn the_interface_font_scale_steps_from_one_by_five_hundredths() {
        let (mut s, path) = page("");
        choose(&mut s, "ui.scale");
        assert_eq!(s.shown(s.chosen().unwrap()), ("1".into(), false));
        assert_eq!(key(&mut s, Keysym::Right, None, Modifiers::default()), Some(Done::Written));
        let (c, warnings) = config::Config::parse(&std::fs::read_to_string(&path).unwrap());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(c.ui_scale, 1.05);
    }

    #[test]
    fn a_command_is_typed_as_a_line_and_written_as_its_words() {
        let (mut s, path) = page("[push]\ncommand = [\"send\", \"to {title}\"]\n");
        choose(&mut s, "push.command");
        assert_eq!(shown_at(&s, "push.command"), ("send 'to {title}'".to_owned(), true));
        key(&mut s, Keysym::Return, None, Modifiers::default());
        key(&mut s, Keysym::a, Some(" 'a b'"), Modifiers::default());
        assert_eq!(key(&mut s, Keysym::Return, None, Modifiers::default()), Some(Done::Written));
        let (c, warnings) = config::Config::parse(&std::fs::read_to_string(&path).unwrap());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(c.push_command, ["send", "to {title}", "a b"]);
    }

    #[test]
    fn every_setting_and_key_is_on_the_page() {
        let (s, _) = page("");
        for k in config::KNOBS.iter().filter(|k| !matches!(k.kind, Kind::Colors)) {
            assert!(s.entries.iter().any(|e| e.key == k.key), "{}", k.key);
        }
        assert_eq!(s.entries.iter().filter(|e| e.key.starts_with("keys.")).count(), bindings::listed().count());
        assert_eq!(s.entries.iter().filter(|e| e.key.starts_with("colors.palette.")).count(), 2, "eight colours a line");
        for e in &s.entries {
            assert_eq!(Section::all().filter(|section| section.holds(e)).count(), 1, "{} under one line at the left", e.key);
            assert_eq!(e.category.is_some(), e.group == Group::Keys, "{}: a key, and a key alone, has a category", e.key);
        }
    }
}
