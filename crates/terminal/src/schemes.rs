//! The terminal's colour themes (`colors.theme`): background, text, cursor, selection and the 16
//! named colours as data (`colors/*.toml`, and `colors/NAME.toml` beside the settings file); the
//! settings' own colours go over the theme's.

use serde::Deserialize;

use crate::palette::Palette;

pub const SCHEMES: &[(&str, &str)] = &[
    ("catppuccin-mocha", include_str!("../colors/catppuccin-mocha.toml")),
    ("catppuccin-latte", include_str!("../colors/catppuccin-latte.toml")),
    ("dracula", include_str!("../colors/dracula.toml")),
    ("nord", include_str!("../colors/nord.toml")),
    ("gruvbox-dark", include_str!("../colors/gruvbox-dark.toml")),
    ("gruvbox-light", include_str!("../colors/gruvbox-light.toml")),
    ("solarized-dark", include_str!("../colors/solarized-dark.toml")),
    ("solarized-light", include_str!("../colors/solarized-light.toml")),
    ("tokyo-night", include_str!("../colors/tokyo-night.toml")),
    ("one-dark", include_str!("../colors/one-dark.toml")),
    ("rose-pine", include_str!("../colors/rose-pine.toml")),
    ("everforest", include_str!("../colors/everforest.toml")),
];

pub const DEFAULT: &str = "catppuccin-mocha";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scheme {
    #[serde(default)]
    pub about: String,
    pub background: String,
    pub foreground: String,
    pub cursor: String,
    pub selection: String,
    pub palette: Vec<String>,
}

/// Where colour themes of one's own are: `colors/NAME.toml` beside the settings file.
pub fn dir() -> std::path::PathBuf {
    crate::config::path().with_file_name("colors")
}

/// Those carried, then those of one's own.
pub fn names() -> Vec<String> {
    let mut own: Vec<String> = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".toml").map(str::to_owned))
        .filter(|n| !SCHEMES.iter().any(|(s, _)| s == n))
        .collect();
    own.sort();
    SCHEMES.iter().map(|(n, _)| n.to_string()).chain(own).collect()
}

pub fn load(name: &str) -> Result<Scheme, String> {
    let scheme: Scheme = if let Some((_, text)) = SCHEMES.iter().find(|(n, _)| *n == name) {
        toml::from_str(text).map_err(|e| e.to_string())?
    } else {
        if name.contains('/') || name.is_empty() {
            return Err(format!("no colour theme {name:?}"));
        }
        let path = dir().join(format!("{name}.toml"));
        let text = std::fs::read_to_string(&path).map_err(|_| format!("no colour theme {name:?} (carried: {}; or {})", SCHEMES.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", "), path.display()))?;
        toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?
    };
    scheme.palette_of().map(|_| scheme)
}

impl Scheme {
    pub fn palette_of(&self) -> Result<Palette, String> {
        let hex = |s: &str| crate::config::hex(s).ok_or_else(|| format!("{s:?} is not #rrggbb"));
        if self.palette.len() != 16 {
            return Err(format!("{} named colours, 16 wanted", self.palette.len()));
        }
        let mut p = Palette::default();
        (p.foreground, p.background, p.cursor, p.selection) = (hex(&self.foreground)?, hex(&self.background)?, hex(&self.cursor)?, hex(&self.selection)?);
        for (i, c) in self.palette.iter().enumerate() {
            p.set_named(i, hex(c)?);
        }
        Ok(p)
    }

    /// The colour a setting of `[colors]` has in this theme, as the file writes it.
    pub fn value(&self, key: &str) -> Option<String> {
        Some(match key {
            "colors.background" => self.background.clone(),
            "colors.foreground" => self.foreground.clone(),
            "colors.cursor" => self.cursor.clone(),
            "colors.selection" => self.selection.clone(),
            _ => self.palette.get(key.strip_prefix("colors.palette.")?.parse::<usize>().ok()?)?.clone(),
        })
    }

    /// How it looks, as text with SGR escapes, two lines: words in its colours on its
    /// background, and its 16 colours.
    pub fn sample(&self) -> String {
        let rgb = |s: &str| crate::config::hex(s).map(|c| c.map(|v| (v * 255.0).round() as u8)).unwrap_or_default();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_carried_theme_reads_and_has_its_sixteen() {
        for (name, _) in SCHEMES {
            let s = load(name).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(!s.about.is_empty(), "{name}");
            assert_eq!(s.sample().lines().count(), 2);
        }
        let mocha = load(DEFAULT).unwrap().palette_of().unwrap();
        let default = Palette::default();
        assert_eq!((mocha.background, mocha.foreground), (default.background, default.foreground), "the default is the protocol's");
        assert!(load("nope").is_err() && load("../x").is_err());
    }
}
