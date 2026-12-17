//! The terminal's colour themes (`colors.theme`): background, text, cursor, selection and the 16
//! named colours as data (`colors/*.toml`, and `colors/NAME.toml` beside the settings file). A
//! colour changed on the settings' page makes a theme of one's own from the carried one, and
//! the colours a settings file has in `[colors]` go over the theme's.

use serde::Deserialize;

use crate::palette::Palette;

pub(crate) const COLOR_THEMES: &[(&str, &str)] = &[
    ("catppuccin-mocha", include_str!("../colors/catppuccin-mocha.toml")),
    ("catppuccin-macchiato", include_str!("../colors/catppuccin-macchiato.toml")),
    ("catppuccin-frappe", include_str!("../colors/catppuccin-frappe.toml")),
    ("catppuccin-latte", include_str!("../colors/catppuccin-latte.toml")),
    ("dracula", include_str!("../colors/dracula.toml")),
    ("nord", include_str!("../colors/nord.toml")),
    ("gruvbox-dark", include_str!("../colors/gruvbox-dark.toml")),
    ("gruvbox-light", include_str!("../colors/gruvbox-light.toml")),
    ("solarized-dark", include_str!("../colors/solarized-dark.toml")),
    ("solarized-light", include_str!("../colors/solarized-light.toml")),
    ("tokyo-night", include_str!("../colors/tokyo-night.toml")),
    ("tokyo-night-storm", include_str!("../colors/tokyo-night-storm.toml")),
    ("tokyo-night-day", include_str!("../colors/tokyo-night-day.toml")),
    ("one-dark", include_str!("../colors/one-dark.toml")),
    ("one-light", include_str!("../colors/one-light.toml")),
    ("rose-pine", include_str!("../colors/rose-pine.toml")),
    ("rose-pine-moon", include_str!("../colors/rose-pine-moon.toml")),
    ("rose-pine-dawn", include_str!("../colors/rose-pine-dawn.toml")),
    ("everforest", include_str!("../colors/everforest.toml")),
    ("everforest-light", include_str!("../colors/everforest-light.toml")),
    ("kanagawa", include_str!("../colors/kanagawa.toml")),
    ("nightfox", include_str!("../colors/nightfox.toml")),
    ("night-owl", include_str!("../colors/night-owl.toml")),
    ("ayu-dark", include_str!("../colors/ayu-dark.toml")),
    ("ayu-light", include_str!("../colors/ayu-light.toml")),
    ("github-dark", include_str!("../colors/github-dark.toml")),
    ("github-light", include_str!("../colors/github-light.toml")),
    ("material", include_str!("../colors/material.toml")),
    ("golden-tree-dark", include_str!("../colors/golden-tree-dark.toml")),
    ("golden-tree-light", include_str!("../colors/golden-tree-light.toml")),
    ("paper", include_str!("../colors/paper.toml")),
    ("newsprint", include_str!("../colors/newsprint.toml")),
    ("paper-dark", include_str!("../colors/paper-dark.toml")),
    ("newsprint-dark", include_str!("../colors/newsprint-dark.toml")),
    ("silence", include_str!("../colors/silence.toml")),
    ("gameboy", include_str!("../colors/gameboy.toml")),
    ("garden", include_str!("../colors/garden.toml")),
    ("instrument", include_str!("../colors/instrument.toml")),
];

pub(crate) const DEFAULT: &str = "catppuccin-mocha";

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ColorTheme {
    #[serde(default)]
    pub(crate) about: String,
    /// The carried theme one of one's own was made from: what its colours go back to.
    #[serde(default)]
    pub(crate) base: Option<String>,
    pub(crate) background: String,
    pub(crate) foreground: String,
    pub(crate) cursor: String,
    pub(crate) selection: String,
    pub(crate) palette: Vec<String>,
}

/// Where colour themes of one's own are: `colors/NAME.toml` beside the settings file.
pub(crate) fn dir() -> std::path::PathBuf {
    crate::config::path().with_file_name("colors")
}

/// Those carried, then those of one's own.
pub(crate) fn names() -> Vec<String> {
    let mut own: Vec<String> = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".toml").map(str::to_owned))
        .filter(|n| !COLOR_THEMES.iter().any(|(s, _)| s == n))
        .collect();
    own.sort();
    COLOR_THEMES.iter().map(|(n, _)| n.to_string()).chain(own).collect()
}

/// The size and time of the settings file and of the theme `name` when it is one's own: what
/// the window watches to see either change.
pub(crate) fn stamp(name: &str) -> String {
    let stamp = subline_terminal_proto::program::stamp;
    format!("{} {}", stamp(&crate::config::path()), stamp(&dir().join(format!("{name}.toml"))))
}

pub(crate) fn carried(name: &str) -> bool {
    COLOR_THEMES.iter().any(|(n, _)| *n == name)
}

/// A name no theme has yet for one made from `base`: `base-custom`, then `base-custom-2` and on.
pub(crate) fn free_name(base: &str) -> String {
    let taken = names();
    let first = format!("{base}-custom");
    std::iter::once(first.clone()).chain((2..).map(|n| format!("{first}-{n}"))).find(|n| !taken.contains(n)).expect("names without end")
}

/// Whether a theme of one's own can be called `name`: a file's name, and no theme's yet.
pub(crate) fn name_free(name: &str) -> Result<(), String> {
    if name.is_empty() || name.starts_with('.') || name.contains(['/', '\\']) || name.ends_with(".toml") {
        return Err(format!("{name:?} is not a name for a theme"));
    }
    if names().iter().any(|n| n == name) {
        return Err(format!("there is a theme {name:?} already"));
    }
    Ok(())
}

/// The theme `from` of one's own called `to` from now on.
pub(crate) fn rename(from: &str, to: &str) -> Result<(), String> {
    name_free(to)?;
    std::fs::rename(dir().join(format!("{from}.toml")), dir().join(format!("{to}.toml"))).map_err(|e| e.to_string())
}

/// The theme `name` of one's own, gone.
pub(crate) fn remove(name: &str) -> Result<(), String> {
    std::fs::remove_file(dir().join(format!("{name}.toml"))).map_err(|e| e.to_string())
}

/// `color_theme` kept as the theme `name` of one's own.
pub(crate) fn write(name: &str, color_theme: &ColorTheme) -> std::io::Result<()> {
    let path = dir().join(format!("{name}.toml"));
    std::fs::create_dir_all(dir())?;
    let new = path.with_extension("toml.new");
    std::fs::write(&new, color_theme.text())?;
    std::fs::rename(&new, &path)
}

pub(crate) fn load(name: &str) -> Result<ColorTheme, String> {
    let color_theme: ColorTheme = if let Some((_, text)) = COLOR_THEMES.iter().find(|(n, _)| *n == name) {
        toml::from_str(text).map_err(|e| e.to_string())?
    } else {
        if name.contains('/') || name.is_empty() {
            return Err(format!("no color theme {name:?}"));
        }
        let path = dir().join(format!("{name}.toml"));
        let text = std::fs::read_to_string(&path).map_err(|_| {
            format!("no color theme {name:?} (carried: {}; or {})", COLOR_THEMES.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", "), path.display())
        })?;
        toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?
    };
    color_theme.palette_of().map(|_| color_theme)
}

impl ColorTheme {
    pub(crate) fn palette_of(&self) -> Result<Palette, String> {
        let hex = |s: &str| crate::config::hex(s).ok_or_else(|| format!("{s:?} is not #rrggbb"));
        if self.palette.len() != 16 {
            return Err(format!("{} named colors, 16 wanted", self.palette.len()));
        }
        let mut p = Palette::default();
        (p.foreground, p.background, p.cursor, p.selection) = (hex(&self.foreground)?, hex(&self.background)?, hex(&self.cursor)?, hex(&self.selection)?);
        for (i, c) in self.palette.iter().enumerate() {
            p.set_named(i, hex(c)?);
        }
        Ok(p)
    }

    /// The colour a setting of `[colors]` has in this theme, as the file writes it.
    pub(crate) fn value(&self, key: &str) -> Option<String> {
        Some(match key {
            "colors.background" => self.background.clone(),
            "colors.foreground" => self.foreground.clone(),
            "colors.cursor" => self.cursor.clone(),
            "colors.selection" => self.selection.clone(),
            _ => self.palette.get(key.strip_prefix("colors.palette.")?.parse::<usize>().ok()?)?.clone(),
        })
    }

    /// The colour of `[colors]`' setting `key` as `value`; false when it is not one of a theme's.
    pub(crate) fn set(&mut self, key: &str, value: String) -> bool {
        let place = match key {
            "colors.background" => Some(&mut self.background),
            "colors.foreground" => Some(&mut self.foreground),
            "colors.cursor" => Some(&mut self.cursor),
            "colors.selection" => Some(&mut self.selection),
            _ => key.strip_prefix("colors.palette.").and_then(|i| i.parse::<usize>().ok()).and_then(|i| self.palette.get_mut(i)),
        };
        place.map(|p| *p = value).is_some()
    }

    /// As a theme of one's own made from the theme `name`: from a carried one, that is what
    /// its colours go back to; from one's own, what that one was made from.
    pub(crate) fn made_from(mut self, name: &str) -> Self {
        if carried(name) {
            self.about = format!("Your own, made from {name}");
            self.base = Some(name.to_owned());
        }
        self
    }

    /// Whether every colour is the one `other` has.
    pub(crate) fn same_colors(&self, other: &ColorTheme) -> bool {
        matches!((self.palette_of(), other.palette_of()), (Ok(a), Ok(b)) if a.colors() == b.colors())
    }

    /// As a theme's file is written.
    pub(crate) fn text(&self) -> String {
        let quoted = |s: &str| toml::Value::from(s).to_string();
        let mut out = format!("about = {}\n", quoted(&self.about));
        if let Some(base) = &self.base {
            out.push_str(&format!("base = {}\n", quoted(base)));
        }
        for (key, value) in [("background", &self.background), ("foreground", &self.foreground), ("cursor", &self.cursor), ("selection", &self.selection)] {
            out.push_str(&format!("{key} = {}\n", quoted(value)));
        }
        out.push_str("palette = [\n");
        for c in &self.palette {
            out.push_str(&format!("    {},\n", quoted(c)));
        }
        out.push_str("]\n");
        out
    }

    /// How it looks, as text with SGR escapes, two lines: words in its colours on its
    /// background, and its 16 colours.
    pub(crate) fn sample(&self) -> String {
        let rgb = |s: &str| crate::config::hex_bytes(s).unwrap_or_default();
        let fg = |s: &str| {
            let [r, g, b] = rgb(s);
            format!("\x1b[38;2;{r};{g};{b}m")
        };
        let bg = |s: &str| {
            let [r, g, b] = rgb(s);
            format!("\x1b[48;2;{r};{g};{b}m")
        };
        let (on, text, p) = (bg(&self.background), fg(&self.foreground), &self.palette);
        let mut words = format!("{on}{text} ");
        for (i, w) in [(4, "~/src"), (2, "main"), (1, "error"), (3, "warn"), (5, "note"), (6, "info")] {
            words.push_str(&format!("{}{w}{text} ", fg(&p[i])));
        }
        words.push_str(&format!("{}{text}selected{on} {}{} {on}  \x1b[0m", bg(&self.selection), bg(&self.cursor), fg(&self.background)));
        let mut swatches = format!("{on} ");
        for c in p {
            swatches.push_str(&format!("{}██", fg(c)));
        }
        swatches.push_str(" \x1b[0m");
        format!("{words}\n{swatches}")
    }
}

/// What a terminal shows on an ordinary day, in the palette's own colours (SGR, a line each):
/// the colour themes' preview draws it beside the list.
pub(crate) fn scene() -> Vec<String> {
    const B: &str = "\x1b[1;34m";
    const G: &str = "\x1b[32m";
    const R: &str = "\x1b[31m";
    const Y: &str = "\x1b[33m";
    const C: &str = "\x1b[36m";
    const M: &str = "\x1b[35m";
    const D: &str = "\x1b[90m";
    const O: &str = "\x1b[0m";
    let prompt = |cmd: &str| format!("{B}~/src/app{O} {M}main{O} {G}❯{O} {cmd}");
    vec![
        prompt("ls --color"),
        format!("{B}src{O}  {B}target{O}  Cargo.toml  README.md  {G}\x1b[1mrun.sh{O}"),
        prompt("git diff --stat"),
        format!(" src/main.rs | 12 {G}+++++++{O}{R}-----{O}"),
        format!(" 1 file, {G}7 insertions(+){O}, {R}5 deletions(-){O}"),
        prompt("cargo build"),
        format!("{Y}\x1b[1mwarning{O}\x1b[1m: unused variable: `x`{O}"),
        format!("  {C}-->{O} src/main.rs:4:9"),
        format!("{R}\x1b[1merror[E0425]{O}\x1b[1m: cannot find value `y`{O}"),
        format!("  {C}-->{O} src/main.rs:7:5"),
        format!("   {C}|{O}"),
        format!(" {C}7{O} {C}|{O}     y + 1"),
        format!("   {C}|{O}     {R}\x1b[1m^ not found{O}"),
        prompt("git log --oneline -3"),
        format!("{Y}a1b2c3d{O} ({C}\x1b[1mHEAD{O} -> {G}\x1b[1mmain{O}) Draw the scene"),
        format!("{Y}9f8e7d6{O} Color themes"),
        format!("{Y}5a4b3c2{O} {D}# a comment, dim{O}"),
        prompt(""),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_carried_theme_reads_and_has_its_sixteen() {
        for (name, _) in COLOR_THEMES {
            let s = load(name).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(!s.about.is_empty(), "{name}");
            assert_eq!(s.sample().lines().count(), 2);
        }
        let mocha = load(DEFAULT).unwrap().palette_of().unwrap();
        let default = Palette::default();
        assert_eq!((mocha.background, mocha.foreground), (default.background, default.foreground), "the default is the protocol's");
        assert!(load("nope").is_err() && load("../x").is_err());
    }

    #[test]
    fn a_theme_of_ones_own_is_written_as_the_carried_are_and_read_back() {
        let mut nord = load("nord").unwrap();
        assert!(nord.set("colors.cursor", "#ff0000".into()) && nord.set("colors.palette.15", "#010203".into()));
        assert!(!nord.set("colors.theme", "x".into()) && !nord.set("colors.palette.16", "#000000".into()));
        assert!(!nord.same_colors(&load("nord").unwrap()));
        nord.base = Some("nord".into());
        let name = free_name("nord");
        assert_eq!(name, "nord-custom");
        write(&name, &nord).unwrap();
        let back = load(&name).unwrap();
        assert!(back.same_colors(&nord) && back.base.as_deref() == Some("nord") && back.about == nord.about);
        assert_eq!((back.value("colors.cursor").unwrap(), back.value("colors.palette.15").unwrap()), ("#ff0000".to_owned(), "#010203".to_owned()));
        assert!(names().contains(&name) && !carried(&name) && carried("nord"));
        assert_eq!(free_name("nord"), "nord-custom-2", "the next one made does not take its place");
        std::fs::remove_file(dir().join(format!("{name}.toml"))).unwrap();
    }

    #[test]
    fn every_theme_in_colors_is_carried_once() {
        let mut files: Vec<String> = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/colors"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_str().unwrap().strip_suffix(".toml").unwrap().to_owned())
            .collect();
        files.sort();
        let mut carried: Vec<String> = COLOR_THEMES.iter().map(|(n, _)| n.to_string()).collect();
        carried.sort();
        assert_eq!(files, carried);
    }
}
