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
    keys::Keysym,
    lang::t,
};

/// A colour of the colour theme's, by its key in `[colors]`.
pub(super) fn theme_color(key: &str) -> bool {
    key.starts_with("colors.") && !config::THEME_KEYS.contains(&key)
}

/// The name the file has at one of `config::THEME_KEYS`.
fn named<'a>(doc: &'a DocumentMut, key: &str) -> Option<&'a str> {
    doc.get("colors")?.get(key.trim_start_matches("colors."))?.as_str()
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
        let colors = doc.get("colors");
        let key = appearance.theme_key(|key| named(doc, key).is_some_and(|n| color_themes::load(n).is_ok()));
        let name = named(doc, key).unwrap_or(color_themes::DEFAULT).to_owned();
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
            put(&mut doc, over, None);
        }
        let carried = color_themes::carried(&theme.name);
        if !(carried && theme.base.as_ref().is_some_and(|base| color_theme.same_colors(base))) {
            let name = if carried { color_themes::free_name(&theme.name) } else { theme.name.clone() };
            if carried {
                put(&mut doc, theme.key, Some(Value::from(name.as_str())));
            }
            if let Err(err) = color_themes::write(&name, &color_theme.made_from(&theme.name)) {
                self.line_error = Some(err.to_string());
                return None;
            }
        }
        self.store(doc, theme.key)?;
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
        let keys: Vec<&str> = config::THEME_KEYS.into_iter().filter(|key| named(&self.doc, key) == Some(name)).collect();
        if kept || keys.is_empty() {
            self.theme = Theme::of(&self.doc, self.appearance);
            return None;
        }
        let mut doc = self.doc.clone();
        for key in &keys {
            put(&mut doc, key, now.map(Value::from));
        }
        self.store(doc, keys[0])?;
        Some(Done::Written)
    }

    /// A colour is being typed: the window shows it as it goes.
    pub(super) fn tinting(&self) -> bool {
        self.editing.is_some() && self.chosen().is_some_and(|e| matches!(e.kind, Kind::Color { .. } | Kind::Colors))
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

    /// The colour being typed turned by the keys: ↑↓ its lightness, ←→ its hue, the page keys
    /// its saturation. False when the key is none of them or what is typed is no colour yet.
    pub(super) fn shift(&mut self, sym: Keysym) -> bool {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::tests::{choose, fresh, key, page, recolor, typing};
    use crate::{keys::Modifiers, settings::Hit, tui::Canvas};
    use subline_terminal_proto::{Color, flags};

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
    fn a_colour_being_typed_shows_on_the_window_and_the_arrows_turn_it() {
        fresh("one-dark");
        let (mut s, path) = page("[colors]\ntheme = \"one-dark\"\n");
        let cursor = |done: Option<Done>| match done {
            Some(Done::Colors(Some(color_theme))) => color_theme.cursor,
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
