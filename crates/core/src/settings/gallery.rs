//! The list a value is chosen from (Enter on a theme, the font, a choice of many): what it
//! lists and finds, each one's card, the preview on the window, and its keys.

use toml_edit::Value;

use super::{Done, Settings, Turned};
use crate::{
    bindings::{Local, Place},
    config::{Config, FlowPreset, Kind},
    edition::Edition,
    keys::{self, Key, Keysym, Modifiers},
    lang::{self, t},
    tui::{self, Edit, fuzzy},
};

/// What a list is of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Listed {
    /// The terminal font families, with a preview.
    Fonts,
    /// All installed font families, for the interface only.
    UiFonts,
    /// The prompt themes.
    Prompts,
    /// The colour themes.
    Colors,
    /// The names a setting is one of.
    Choice(&'static [&'static str]),
}

impl Listed {
    /// The list a setting of `kind` is chosen from; none for one that is stepped through or
    /// typed, as a choice of three or fewer is.
    pub(super) fn of(kind: Kind) -> Option<Self> {
        match kind {
            Kind::Font { ui: false, .. } => Some(Self::Fonts),
            Kind::Font { ui: true, .. } => Some(Self::UiFonts),
            Kind::Theme { .. } => Some(Self::Prompts),
            Kind::ColorTheme { .. } => Some(Self::Colors),
            Kind::Choice { names, .. } if names.len() > 3 => Some(Self::Choice(names)),
            _ => None,
        }
    }

    /// The name of the unset option in each font list.
    pub(super) fn font_default(self) -> Option<&'static str> {
        match self {
            Self::Fonts => Some(t().font_default),
            Self::UiFonts => Some(t().ui_font_default),
            _ => None,
        }
    }

    /// What is listed; terminal fonts start with the families of one width.
    pub(super) fn names(self) -> Vec<String> {
        match self {
            Self::Fonts => font_names(t().font_default, false),
            Self::UiFonts => font_names(t().ui_font_default, true),
            Self::Prompts => crate::prompt::names(),
            Self::Colors => crate::color_themes::names(),
            Self::Choice(names) => names.iter().map(|name| name.to_string()).collect(),
        }
    }

    /// What a name of the list is written as: none for the fonts' first, which leaves it unset.
    pub(super) fn value(self, name: &str, edition: Edition) -> Option<Value> {
        if self.font_default() == Some(name) { (edition != Edition::Custom).then(|| Value::from("")) } else { Some(Value::from(name)) }
    }

    /// A card in the list: what it is, then how it looks, a line each.
    pub(super) fn card(self, name: &str) -> (String, Vec<String>) {
        match self {
            // The languages' list shows each in its own words.
            Self::Choice(names) if names == lang::Choice::NAMES => lang::Choice::named(name).map(lang::card).unwrap_or_default(),
            // The marks' presets each with its look.
            Self::Choice(names) if names == FlowPreset::NAMES => FlowPreset::named(name).map(preset_card).unwrap_or_default(),
            Self::Choice(_) | Self::UiFonts => (String::new(), Vec::new()),
            Self::Fonts => {
                let about = match crate::font::installed().iter().find(|f| f.name == name) {
                    _ if name == t().font_default => crate::font::default_family().unwrap_or_default().to_owned(),
                    Some(f) if !f.mono => t().font_not_mono.to_owned(),
                    _ => String::new(),
                };
                (about, Vec::new())
            }
            Self::Colors => match crate::color_themes::load(name) {
                Ok(s) => (s.about.clone(), s.sample().split('\n').map(str::to_owned).collect()),
                Err(why) => (why, Vec::new()),
            },
            Self::Prompts => match crate::prompt::load(name) {
                _ if name == "shell" => (t().shell_card.into(), Vec::new()),
                Ok(t) => {
                    let about = t.about.clone();
                    let t = crate::prompt::Theme { space_before: false, ..t };
                    let moments = crate::prompt::moments();
                    let shown =
                        moments.iter().take(2).map(|m| format!("{}ls -l", crate::prompt::shown(&crate::prompt::render(&t, m)))).collect::<Vec<_>>().join("\n");
                    (about, shown.split('\n').map(str::to_owned).collect())
                }
                Err(why) => (why, Vec::new()),
            },
        }
    }
}

/// A preset of the marks' look as its card tells it: the time, width and tail, then the
/// colours of what is typed and (when shown) what is read.
fn preset_card(preset: FlowPreset) -> (String, Vec<String>) {
    let c = preset.applied(&Config::default());
    let about = format!("{} ms · {} px · {} cells", c.flow_duration, c.flow_width, c.flow_tail);
    let colors = if c.flow_reads { format!("{} · {}", c.flow_typed_color.name(), c.flow_read_color.name()) } else { c.flow_typed_color.name().to_owned() };
    (about, vec![colors])
}

/// The fonts' list: the one the settings leave it to first, then the families installed, of one
/// width or (`all`) every one.
fn font_names(unset: &str, all: bool) -> Vec<String> {
    let installed = crate::font::installed().iter().filter(|f| all || f.mono).map(|f| f.name.clone());
    std::iter::once(unset.to_owned()).chain(installed).collect()
}

pub(super) struct Gallery {
    /// Effective settings for the edition cards, read once rather than on every hit test.
    editions: Vec<Config>,
    pub(super) what: Listed,
    pub(super) query: String,
    /// Into the names found.
    pub(super) selected: usize,
    /// The colour theme or the font chosen shown on the window as it is chosen, not yet written.
    pub(super) preview: bool,
    /// The terminal font list has every family, not those of one width alone.
    pub(super) all: bool,
    pub(super) turned: Turned,
    /// A name being typed for the colour theme chosen: its copy's, or (not `copy`) its own.
    pub(super) naming: Option<Naming>,
    /// The colour theme whose removal was asked once.
    pub(super) removing: Option<String>,
}

pub(super) struct Naming {
    pub(super) of: String,
    pub(super) typed: String,
    pub(super) copy: bool,
}

impl Gallery {
    /// The list of `what` with `now`, the setting's value, chosen in it. A terminal font follows the
    /// choice on the window from the start, and one not of one width is found in the list of
    /// every family.
    pub(super) fn of(what: Listed, now: &str) -> Self {
        let font = what == Listed::Fonts;
        let all = font && !what.names().iter().any(|n| n == now) && font_names(t().font_default, true).iter().any(|n| n == now);
        let mut list =
            Self { editions: Vec::new(), what, query: String::new(), selected: 0, preview: font, all, turned: Turned::default(), naming: None, removing: None };
        list.selected = list.names().iter().position(|n| n == now).unwrap_or(0);
        list
    }

    pub(super) fn load_editions(&mut self, doc: &toml_edit::DocumentMut, appearance: crate::config::Appearance) {
        if self.what != Listed::Choice(Edition::NAMES) {
            return;
        }
        let mut copy = doc.clone();
        self.editions = Edition::ALL
            .iter()
            .filter_map(|edition| {
                super::file::put(&mut copy, "ui.edition", Some(Value::from(edition.name()))).ok()?;
                Some(Config::parse_in(&copy.to_string(), appearance).0)
            })
            .collect();
    }

    fn edition(&self, name: &str) -> Option<&Config> {
        self.editions.iter().find(|c| c.edition.name() == name)
    }

    fn about(&self, name: &str) -> String {
        let Some(c) = self.edition(name) else { return self.what.card(name).0 };
        let body = c.font.as_deref().unwrap_or(t().font_default);
        let title = c.ui_font.as_deref().unwrap_or(t().ui_font_default);
        format!("{body} · {} px · {title}", c.size)
    }

    pub(super) fn card(&self, name: &str, cols: usize) -> (String, Vec<String>) {
        let Some(c) = self.edition(name) else {
            let (about, mut lines) = self.what.card(name);
            if self.what == Listed::Colors
                && cols < 34
                && let Some(swatches) = lines.get_mut(1)
            {
                *swatches = swatches.replace("██", "█");
            }
            return (about, lines);
        };
        let colour = |channel: u8, rgb: [f32; 3]| {
            let [r, g, b] = rgb.map(|v| (v * 255.0).round() as u8);
            format!("\x1b[{channel};2;{r};{g};{b}m")
        };
        let p = &c.palette;
        let ink = colour(38, p.foreground);
        let paper = colour(48, p.background);
        let swatches: String = [tui::ACCENT, tui::GREEN, tui::YELLOW, tui::RED].into_iter().map(|c| format!("{}  ", colour(48, p.rgb(c)))).collect();
        let sample = format!("{ink}{paper} Aa {swatches}\x1b[0m");
        let label = format!("{} · {}", c.style.name(), c.theme_in_use());
        let lines = if 14 + tui::width(&label) <= cols { vec![format!("{sample}  {label}")] } else { vec![sample, label] };
        (self.about(name), lines)
    }

    fn names(&self) -> Vec<String> {
        if self.what == Listed::Fonts { font_names(t().font_default, self.all) } else { self.what.names() }
    }

    pub(super) fn found(&self) -> Vec<String> {
        let q = tui::query(&self.query);
        if q.is_empty() {
            return self.names();
        }
        let mut found: Vec<(i32, usize, String)> = self
            .names()
            .into_iter()
            .enumerate()
            .filter_map(|(i, n)| {
                let about = self.about(&n);
                let s = fuzzy(&q, &n).map(|(s, _)| s + 10).max(fuzzy(&q, &about).map(|(s, _)| s))?;
                Some((s, i, n))
            })
            .collect();
        found.sort_by_key(|&(s, i, _)| (-s, i));
        found.into_iter().map(|(.., n)| n).collect()
    }

    pub(super) fn chosen(&self) -> Option<String> {
        let found = self.found();
        found.get(self.selected.min(found.len().saturating_sub(1))).cloned()
    }

    /// About how many rows a card takes: what a turn of the wheel is measured in.
    pub(super) fn card_rows(&self) -> f64 {
        match self.what {
            Listed::Fonts | Listed::UiFonts => 2.0,
            Listed::Choice(_) => 3.0,
            Listed::Prompts | Listed::Colors => 4.0,
        }
    }
}

impl Settings {
    pub(crate) fn edition_preview(&self) -> Option<&Config> {
        let list = self.gallery.as_ref().filter(|g| !g.editions.is_empty())?;
        Some(list.chosen().and_then(|name| list.edition(&name)).unwrap_or(&self.config))
    }

    /// The value chosen in the list, written.
    pub(super) fn pick(&mut self) -> Option<Done> {
        let g = self.gallery.as_ref()?;
        let value = g.what.value(&g.chosen()?, self.config.edition);
        let key = self.chosen()?.key.clone();
        let done = self.set(&key, value);
        if done.is_some() {
            self.gallery = None;
        }
        done
    }

    /// P with nothing searched in the colour themes: the preview on or off.
    pub(super) fn toggles_preview(g: &Gallery, text: &str) -> bool {
        g.what == Listed::Colors && g.query.is_empty() && matches!(text, "p" | "P" | "ㅔ")
    }

    pub(super) fn toggle_preview(&mut self) -> Option<Done> {
        let g = self.gallery.as_mut().filter(|g| g.what == Listed::Colors)?;
        g.preview = !g.preview;
        Some(Done::Preview(g.preview.then(|| g.chosen()).flatten()))
    }

    /// The preview following the theme chosen, when it is on.
    pub(super) fn previewed(&self) -> Option<Done> {
        let g = self.gallery.as_ref().filter(|g| g.preview)?;
        if g.what == Listed::Fonts {
            return Some(Done::Font(g.chosen().map(|name| if name == t().font_default { String::new() } else { name })));
        }
        Some(Done::Preview(g.chosen()))
    }

    /// A with nothing searched in the terminal fonts: every family, or those of one width.
    fn toggles_all(g: &Gallery, text: &str) -> bool {
        g.what == Listed::Fonts && g.query.is_empty() && matches!(text, "a" | "A" | "ㅁ")
    }

    /// The terminal fonts' list with every family or without, keeping the choice where it still is.
    pub(super) fn toggle_all(&mut self) -> Option<Done> {
        let g = self.gallery.as_mut().filter(|g| g.what == Listed::Fonts)?;
        let chosen = g.chosen();
        g.all = !g.all;
        g.selected = chosen.and_then(|c| g.found().iter().position(|n| *n == c)).unwrap_or(0);
        self.previewed()
    }

    /// The list put away: the window in its own colours again if it was showing another's.
    pub(super) fn close_gallery(&mut self) -> Option<Done> {
        let g = self.gallery.take().filter(|g| g.preview)?;
        Some(if g.what == Listed::Fonts { Done::Font(None) } else { Done::Preview(None) })
    }

    pub(super) fn gallery_key(&mut self, event: &Key, m: &Modifiers) -> Option<Done> {
        let g = self.gallery.as_mut()?;
        g.turned.follows = true;
        if let Some(naming) = &mut g.naming {
            match tui::edit_line(&mut naming.typed, event, m) {
                Edit::Commit => return self.named(),
                Edit::Cancel => g.naming = None,
                Edit::Changed | Edit::Ignored => {}
            }
            self.line_error = None;
            return None;
        }
        let found = g.found().len();
        let text = keys::search_text(event, m).unwrap_or("");
        let local = self.keymap.local(Place::Settings, event.keysym, m);
        if g.what == Listed::Colors {
            match local {
                Some(Local::SettingsThemeCopy) => return self.name_theme(true),
                Some(Local::SettingsThemeRename) => return self.name_theme(false),
                Some(Local::SettingsOff | Local::SettingsDefault) => return self.remove_theme(),
                _ => g.removing = None,
            }
        }
        if (local == Some(Local::SettingsPreview) && g.what == Listed::Colors) || Self::toggles_preview(g, text) {
            return self.toggle_preview();
        }
        if (local == Some(Local::SettingsAllFonts) && g.what == Listed::Fonts) || Self::toggles_all(g, text) {
            return self.toggle_all();
        }
        match event.keysym {
            Keysym::Up | Keysym::Left => g.selected = crate::tui::step(g.selected, found, false),
            Keysym::Down | Keysym::Right => g.selected = crate::tui::step(g.selected, found, true),
            sym @ (Keysym::Page_Up | Keysym::Page_Down) => {
                g.selected = crate::tui::moved(sym, g.selected, found, crate::tui::page_of(g.turned.room.get())).unwrap_or(g.selected);
            }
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::tests::{choose, key, page, typing};
    use crate::{settings::Hit, tui::Canvas};
    use subline_terminal_proto::Color;

    #[test]
    fn edition_cards_show_saved_fonts_and_the_theme_for_the_current_os_mode() {
        let (mut s, _) = page("[editions.editorial]\nfont = 'Mine'\nsize = 19\n[editions.editorial.colors]\ntheme_dark = 'nord'\n");
        choose(&mut s, "ui.edition");
        s.edit();
        let g = s.gallery.as_mut().unwrap();
        g.query = "Mine".into();
        assert_eq!(g.chosen().as_deref(), Some("editorial"));
        let (about, lines) = g.card("editorial", 80);
        assert!(about.contains("Mine · 19 px"));
        assert!(lines[0].ends_with("paper"));
        s.set_appearance(crate::config::Appearance::Dark);
        assert_eq!(s.edition_preview().unwrap().theme_in_use(), "nord");
        assert!(s.gallery.as_ref().unwrap().card("editorial", 80).1[0].ends_with("nord"));
    }

    #[test]
    fn up_and_down_and_left_and_right_go_round_the_themes_and_the_page_keys_stop_at_their_ends() {
        let (mut s, _) = page("");
        choose(&mut s, "colors.theme");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        s.gallery.as_mut().unwrap().selected = 0;
        let n = s.gallery.as_ref().unwrap().found().len();
        let mut at = |sym| {
            key(&mut s, sym, None, Modifiers::default());
            s.gallery.as_ref().unwrap().selected
        };
        assert_eq!(at(Keysym::Up), n - 1, "above the first, the last");
        assert_eq!(at(Keysym::Page_Down), n - 1);
        assert_eq!(at(Keysym::Right), 0, "after the last, the first");
        assert_eq!(at(Keysym::Left), n - 1);
        assert_eq!(at(Keysym::Down), 0);
        assert_eq!(at(Keysym::Page_Up), 0);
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
    fn the_interface_font_list_includes_all_families_without_a_preview() {
        let (mut s, path) = page("font = \"Terminal Family\"\n[ui]\nfont = \"No Such Interface Family\"\n");
        choose(&mut s, "ui.font");
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), None);
        let names = s.gallery.as_ref().unwrap().found();
        assert_eq!(names[0], t().ui_font_default);
        assert!(names[1..].iter().map(String::as_str).eq(crate::font::installed().iter().map(|f| f.name.as_str())));
        assert_eq!(key(&mut s, Keysym::Down, None, Modifiers::default()), None);
        assert_eq!(key(&mut s, Keysym::Escape, None, Modifiers::default()), None);
        assert!(s.gallery.is_none());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("No Such Interface Family"));

        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        let selected = crate::font::installed().iter().position(|f| !f.mono).map_or(0, |i| i + 1);
        s.gallery.as_mut().unwrap().selected = selected;
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), Some(Done::Written));
        let (c, warnings) = Config::parse(&std::fs::read_to_string(&path).unwrap());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(c.font.as_deref(), Some("Terminal Family"));
        assert_eq!(c.ui_font.as_deref(), (selected != 0).then(|| names[selected].as_str()));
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
}
