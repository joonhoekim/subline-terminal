//! The colour theme on the page: the one in use with its colours, a colour changed (which goes
//! into a theme of one's own) or being typed (which the window shows), and a theme copied,
//! renamed and removed from the themes' list.

use toml_edit::{DocumentMut, Item, Value};

use super::{
    Done, Settings,
    file::put,
    gallery::{Listed, Naming},
};
use crate::{
    color_themes::{self, ColorTheme},
    config::{self, Kind},
    edition::Edition,
    lang::t,
};

/// A colour of the colour theme's, by its key in `[colors]`.
pub(super) fn theme_color(key: &str) -> bool {
    key.starts_with("colors.") && !config::THEME_KEYS.contains(&key)
}

/// The name the file has at one of `config::THEME_KEYS`.
fn colors_of(doc: &DocumentMut, edition: Edition) -> Option<&Item> {
    if edition == Edition::Custom { doc.get("colors") } else { doc.get("editions")?.get(edition.name())?.get("colors") }
}

fn named<'a>(colors: Option<&'a Item>, key: &str) -> Option<&'a str> {
    colors?.get(key.trim_start_matches("colors."))?.as_str()
}

/// What a settings file has in `[colors]` over the theme: the page moves them into the theme.
const OVER: [&str; 5] = ["colors.foreground", "colors.background", "colors.cursor", "colors.selection", "colors.palette"];

/// The colour theme in use, as the page shows and changes its colours.
pub(super) struct Theme {
    pub(super) name: String,
    /// Of `config::THEME_KEYS`, the one that names it.
    pub(super) key: &'static str,
    /// With the colours the file has in `[colors]` over it.
    pub(super) color_theme: ColorTheme,
    /// The carried theme it is or was made from: what a colour goes back to.
    pub(super) base: Option<ColorTheme>,
}

impl Theme {
    /// The theme in use in the OS's mode `appearance`, as the file `doc` names it.
    pub(super) fn of(doc: &DocumentMut, appearance: config::Appearance) -> Result<Self, String> {
        let edition = doc.get("ui").and_then(|ui| ui.get("edition")).and_then(Item::as_str).and_then(Edition::named).unwrap_or_default();
        let colors = colors_of(doc, edition);
        let key = appearance.theme_key(|key| named(colors, key).is_some_and(|n| color_themes::load(n).is_ok()));
        let name = named(colors, key).map_or_else(|| edition.defaults().color_theme, str::to_owned);
        let mut color_theme = color_themes::load(&name)?;
        let base = if color_themes::carried(&name) { Some(color_theme.clone()) } else { color_theme.base.as_deref().and_then(|b| color_themes::load(b).ok()) };
        let mut over = |key: String, value: Option<&str>| {
            if let Some(v) = value.filter(|v| config::hex(v).is_some()) {
                color_theme.set(&key, v.trim().to_owned());
            }
        };
        for key in OVER {
            let item = colors.and_then(|c| c.get(key.trim_start_matches("colors.")));
            match item.and_then(Item::as_array) {
                Some(list) => list.iter().enumerate().for_each(|(i, v)| over(format!("{key}.{i}"), v.as_str())),
                None => over(key.to_owned(), item.and_then(Item::as_str)),
            }
        }
        Ok(Self { name, key, color_theme, base })
    }

    /// What the colour at `key` goes back to.
    pub(super) fn default(&self, key: &str) -> Option<String> {
        self.base.as_ref()?.value(key)
    }
}

impl Settings {
    /// The theme's colour at `key` as it is written, and whether it is not the one the theme
    /// was made with.
    pub(super) fn color(&self, key: &str) -> (String, bool) {
        let Ok(theme) = &self.theme else { return (t().automatic.into(), false) };
        let value = theme.color_theme.value(key).unwrap_or_default();
        let own = theme.default(key).is_none_or(|d| !d.eq_ignore_ascii_case(&value));
        (value, own)
    }

    /// The colour theme with the colour at `key` as `value` (none: as the theme it was made
    /// from has it). A carried theme stays as it is: a theme of one's own is made from it and
    /// taken up, unless every colour is the carried one's again. The colours the file has in
    /// `[colors]` go into the theme with it.
    pub(super) fn set_color(&mut self, key: &str, value: Option<&str>) -> Option<Done> {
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
        let mut color_theme = theme.color_theme.clone();
        color_theme.set(key, value);
        let mut doc = self.doc.clone();
        for over in OVER {
            put(&mut doc, &self.config.edition.path(over), None).map_err(|why| self.line_error = Some(why)).ok()?;
        }
        let carried = color_themes::carried(&theme.name);
        if !(carried && theme.base.as_ref().is_some_and(|base| color_theme.same_colors(base))) {
            let name = if carried { color_themes::free_name(&theme.name) } else { theme.name.clone() };
            if carried {
                put(&mut doc, &self.config.edition.path(theme.key), Some(Value::from(name.as_str()))).map_err(|why| self.line_error = Some(why)).ok()?;
            }
            if let Err(err) = color_themes::write(&name, &color_theme.made_from(&theme.name)) {
                self.line_error = Some(err.to_string());
                return None;
            }
        }
        self.store(doc, &self.config.edition.path(theme.key))?;
        Some(Done::Written)
    }

    /// A name asked for the colour theme chosen: its copy's (one no theme has yet offered), or
    /// its own, which a carried theme does not change.
    pub(super) fn name_theme(&mut self, copy: bool) -> Option<Done> {
        let g = self.gallery.as_mut().filter(|g| g.what == Listed::Colors)?;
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
    pub(super) fn named(&mut self) -> Option<Done> {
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
    pub(super) fn remove_theme(&mut self) -> Option<Done> {
        let g = self.gallery.as_mut().filter(|g| g.what == Listed::Colors)?;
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
    /// there, copied): each key that named it names `now` (none: taken out, so `colors.theme`
    /// is the default). A theme is renamed or removed only after [`Self::reread`], so the file
    /// is known to name it or not.
    fn theme_gone(&mut self, name: &str, kept: bool, now: Option<&str>) -> Option<Done> {
        let mut keys = Vec::new();
        for &edition in Edition::ALL {
            let colors = colors_of(&self.doc, edition);
            keys.extend(config::THEME_KEYS.into_iter().filter(|key| named(colors, key) == Some(name)).map(|key| edition.path(key)));
        }
        if kept || keys.is_empty() {
            self.theme = Theme::of(&self.doc, self.appearance);
            return None;
        }
        let mut doc = self.doc.clone();
        for key in &keys {
            put(&mut doc, key, now.map(Value::from)).map_err(|why| self.line_error = Some(why)).ok()?;
        }
        self.store(doc, &keys[0])?;
        Some(Done::Written)
    }

    /// A colour is being typed: the window shows it as it goes.
    pub(super) fn tinting(&self) -> bool {
        self.editing.is_some() && self.chosen().is_some_and(|e| matches!(e.kind, Kind::Color { .. } | Kind::Colors))
    }

    /// What the window shows that is not written, asked for again: the theme or the font tried
    /// from the list, or the colour being typed over the theme in use now.
    pub(crate) fn preview_again(&self) -> Option<Done> {
        self.previewed().or_else(|| self.tinted(false, None))
    }

    /// What the window is asked when `done` asks nothing else: the colours with the one being
    /// typed, once it reads as a colour, or its own again when the typing ended (`was`).
    pub(super) fn tinted(&self, was: bool, done: Option<Done>) -> Option<Done> {
        if done.is_some() || !(was || self.tinting()) {
            return done;
        }
        if !self.tinting() {
            return Some(Done::Colors(None));
        }
        let value = self.editing.as_deref().filter(|v| config::hex(v).is_some())?;
        let mut color_theme = self.theme.as_ref().ok()?.color_theme.clone();
        color_theme.set(&self.target(self.chosen()?), value.trim().to_owned());
        Some(Done::Colors(Some(color_theme)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::tests::{choose, fresh, key, page, recolor, typing};
    use crate::{
        keys::{Keysym, Modifiers},
        settings::Hit,
        tui::Canvas,
    };
    use subline_terminal_proto::{Color, flags};

    /// A page that uses `base` with a selection of its own, whose palette's sixth colour is
    /// changed to red: it makes the theme `{base}-custom`.
    fn with_theme_of_ones_own(base: &str) -> (Settings, std::path::PathBuf, color_themes::ColorTheme) {
        fresh(base);
        let theme = color_themes::load(base).unwrap();
        let (mut s, path) = page(&format!("[colors]\ntheme = \"{base}\"\nselection = \"#111111\"\n"));
        // The palette's first line, and the sixth colour on it.
        choose(&mut s, "colors.palette.0-7");
        for _ in 0..5 {
            assert_eq!(key(&mut s, Keysym::Right, None, Modifiers::default()), None);
        }
        assert_eq!(s.shown(s.chosen().unwrap()), (theme.palette[5].clone(), false), "the theme's, dim");
        assert_eq!(recolor(&mut s, "colors.palette.0-7", "#ff0000"), Some(Done::Written));
        (s, path, theme)
    }

    #[test]
    fn a_colour_changed_makes_a_theme_of_ones_own_in_the_settings() {
        let (s, path, dracula) = with_theme_of_ones_own("dracula");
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
        fresh("dracula");
    }

    #[test]
    fn the_next_colour_goes_into_the_same_theme_and_delete_gives_the_carried_ones_back() {
        let (mut s, path, tokyo) = with_theme_of_ones_own("tokyo-night");
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(recolor(&mut s, "colors.cursor", "#00ff00"), Some(Done::Written));
        assert_eq!(color_themes::load("tokyo-night-custom").unwrap().cursor, "#00ff00");
        assert!(!color_themes::names().contains(&"tokyo-night-custom-2".to_owned()) && std::fs::read_to_string(&path).unwrap() == text);
        assert_eq!(key(&mut s, Keysym::Delete, None, Modifiers::default()), Some(Done::Written));
        assert_eq!(color_themes::load("tokyo-night-custom").unwrap().cursor, tokyo.cursor);
        assert_eq!(s.shown(s.chosen().unwrap()), (tokyo.cursor.clone(), false));
        fresh("tokyo-night");
    }

    #[test]
    fn a_colour_refused_leaves_the_theme_of_ones_own_and_the_page_says_where_it_goes() {
        let (mut s, _, kanagawa) = with_theme_of_ones_own("kanagawa");
        assert_eq!(recolor(&mut s, "colors.cursor", "red"), None);
        assert!(s.line_error.is_some() && color_themes::load("kanagawa-custom").unwrap().cursor == kanagawa.cursor, "refused");
        let mut c = Canvas::<Hit>::new(110, 40);
        s.draw(&mut c, 3);
        let drawn: String = c.cells.iter().map(|c| c.c).collect();
        assert!(
            drawn.contains("colors/kanagawa-custom.toml") && c.cells.iter().any(|c| c.c == '█' && c.fg == Color::Rgb(0xff, 0, 0)),
            "where it goes, and the theme drawn"
        );
        fresh("kanagawa");
    }

    fn ctrl() -> Modifiers {
        Modifiers { ctrl: true, ..Default::default() }
    }

    fn backspaces(s: &mut Settings, n: usize) {
        for _ in 0..n {
            key(s, Keysym::BackSpace, None, Modifiers::default());
        }
    }

    /// The themes' list of a page that uses `material`, with `^D` pressed over it: a name is asked for.
    fn copying() -> (Settings, std::path::PathBuf) {
        let (mut s, path) = page("[colors]\ntheme = \"material\"\n");
        choose(&mut s, "colors.theme");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        typing(&mut s, "material");
        key(&mut s, Keysym::d, Some("\u{4}"), ctrl());
        (s, path)
    }

    /// The same, and the copy made under `name`, chosen in the list.
    fn copied_as(name: &str) -> (Settings, std::path::PathBuf) {
        let _ = color_themes::remove(name);
        let (mut s, path) = copying();
        backspaces(&mut s, "material-custom".len());
        typing(&mut s, name);
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        (s, path)
    }

    /// The same, and the copy taken up by the settings and its list opened again over it.
    fn in_use_as(name: &str) -> (Settings, std::path::PathBuf) {
        let (mut s, path) = copied_as(name);
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), Some(Done::Written));
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        (s, path)
    }

    #[test]
    fn a_carried_theme_is_copied_and_not_renamed_or_removed() {
        let (mut s, _) = page("[colors]\ntheme = \"material\"\n");
        choose(&mut s, "colors.theme");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        typing(&mut s, "material");
        assert_eq!(key(&mut s, Keysym::r, Some("\u{12}"), ctrl()), None);
        assert_eq!(s.line_error.as_deref(), Some(t().carried_theme));
        assert_eq!(key(&mut s, Keysym::x, Some("\u{18}"), ctrl()), None);
        assert!(color_themes::carried("material") && s.line_error.as_deref() == Some(t().carried_theme));
        key(&mut s, Keysym::d, Some("\u{4}"), ctrl());
        assert_eq!(s.line().0, format!("{}material-custom", t().new_name), "a name no theme has, offered");
    }

    #[test]
    fn a_name_taken_is_refused_for_a_copy_and_stays_as_typed() {
        let (mut s, _) = copying();
        backspaces(&mut s, "material-custom".len());
        typing(&mut s, "nord");
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), None);
        assert!(s.line_error.is_some() && s.line().0.ends_with("nord"), "a name taken is refused and stays");
    }

    #[test]
    fn a_copy_has_the_colours_of_its_theme_and_is_chosen_while_the_one_in_use_stays() {
        let (s, path) = copied_as("mine");
        let mine = color_themes::load("mine").unwrap();
        assert!(mine.base.as_deref() == Some("material") && mine.same_colors(&color_themes::load("material").unwrap()));
        assert_eq!(s.gallery.as_ref().unwrap().chosen().as_deref(), Some("mine"), "chosen in the list");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[colors]\ntheme = \"material\"\n", "the one in use stays");
        let _ = color_themes::remove("mine");
    }

    #[test]
    fn a_theme_taken_up_and_renamed_is_followed_by_the_settings_file() {
        let (mut s, path) = in_use_as("ours-renamed-from");
        key(&mut s, Keysym::r, Some("\u{12}"), ctrl());
        assert_eq!(s.line().0, format!("{}ours-renamed-from", t().new_name));
        backspaces(&mut s, "ours-renamed-from".len());
        typing(&mut s, "ours-renamed");
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), Some(Done::Written));
        assert!(std::fs::read_to_string(&path).unwrap().contains("theme = \"ours-renamed\"") && color_themes::load("ours-renamed-from").is_err());
        let _ = color_themes::remove("ours-renamed");
    }

    #[test]
    fn the_themes_list_names_the_keys_that_copy_rename_and_remove() {
        let (s, _) = in_use_as("ours-hints");
        let mut c = Canvas::<Hit>::new(100, 30);
        s.draw(&mut c, 3);
        let bottom: String = c.cells[29 * 100..].iter().filter(|c| c.flags & flags::WIDE_SPACER == 0).map(|c| c.c).collect();
        assert!(bottom.contains("^D") && bottom.contains("^R") && bottom.contains("^X"), "{bottom}");
        let _ = color_themes::remove("ours-hints");
    }

    #[test]
    fn a_theme_is_kept_when_the_file_that_names_it_is_not_toml() {
        let (mut s, path) = in_use_as("ours-not-toml");
        std::fs::write(&path, "[colors\n").unwrap();
        s.act(Hit::ThemeRemove);
        assert_eq!(s.act(Hit::ThemeRemove), None);
        assert!(s.line_error == Some((t().file_not_toml)(1)) && color_themes::load("ours-not-toml").is_ok(), "{:?}", s.line_error);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[colors\n");
        let _ = color_themes::remove("ours-not-toml");
    }

    #[test]
    fn a_theme_removed_is_asked_twice_and_the_file_goes_back_to_the_theme_it_was_made_from() {
        let (mut s, path) = in_use_as("ours-removed");
        assert_eq!(s.act(Hit::ThemeRemove), None);
        assert_eq!(s.line_error.as_deref(), Some(t().sure));
        key(&mut s, Keysym::Up, None, Modifiers::default());
        key(&mut s, Keysym::Down, None, Modifiers::default());
        assert_eq!(key(&mut s, Keysym::x, Some("\u{18}"), ctrl()), None, "asked again after another key");
        assert_eq!(key(&mut s, Keysym::Delete, None, Modifiers::default()), Some(Done::Written));
        assert!(std::fs::read_to_string(&path).unwrap().contains("theme = \"material\"") && color_themes::load("ours-removed").is_err());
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

        let nord = color_themes::load("nord").unwrap();
        color_themes::write("by-hand", &nord).unwrap();
        let (mut s, path) = page("[colors]\ntheme = \"by-hand\"\n");
        choose(&mut s, "colors.cursor");
        assert_eq!(s.shown(s.chosen().unwrap()), (nord.cursor.clone(), true));
        assert_eq!(key(&mut s, Keysym::Delete, None, Modifiers::default()), None);
        assert_eq!(s.line_error.as_deref(), Some(t().no_base));
        assert_eq!(recolor(&mut s, "colors.cursor", "#123456"), Some(Done::Written));
        assert_eq!(color_themes::load("by-hand").unwrap().cursor, "#123456");
        assert!(std::fs::read_to_string(&path).unwrap().contains("theme = \"by-hand\""));
        std::fs::remove_file(color_themes::dir().join("by-hand.toml")).unwrap();
    }

    #[test]
    fn the_colours_are_the_theme_of_the_os_mode_and_its_key_names_the_theme_made() {
        fresh("nord");
        let nord = color_themes::load("nord").unwrap();
        let (mut s, path) = page("[colors]\ntheme = \"paper\"\ntheme_dark = \"nord\"\n");
        choose(&mut s, "colors.theme_light");
        assert_eq!(s.shown(s.chosen().unwrap()), ("paper".to_owned(), false), "not written: colors.theme's, dim");
        choose(&mut s, "colors.cursor");
        assert_eq!(s.shown(s.chosen().unwrap()).0, color_themes::load("paper").unwrap().cursor, "not known: colors.theme's colours");
        s.set_appearance(config::Appearance::Dark);
        assert_eq!(s.shown(s.chosen().unwrap()).0, nord.cursor, "dark: theme_dark's");

        assert_eq!(recolor(&mut s, "colors.cursor", "#00ff00"), Some(Done::Written));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("theme = \"paper\"") && text.contains("theme_dark = \"nord-custom\""), "{text}");
        assert_eq!(color_themes::load("nord-custom").unwrap().cursor, "#00ff00");

        // Removed, every key that named it goes back to the theme it was made from.
        std::fs::write(&path, "[colors]\ntheme = \"nord-custom\"\ntheme_dark = \"nord-custom\"\n").unwrap();
        choose(&mut s, "colors.theme_dark");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        assert_eq!(s.gallery.as_ref().unwrap().chosen().as_deref(), Some("nord-custom"));
        s.act(Hit::ThemeRemove);
        assert_eq!(s.act(Hit::ThemeRemove), Some(Done::Written));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[colors]\ntheme = \"nord\"\ntheme_dark = \"nord\"\n");
        fresh("nord");
    }
}
