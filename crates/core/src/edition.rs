//! A window edition owns its typography, controls and colours. Switching editions leaves
//! the user's ordinary values and the adjustments to every other edition in the file.

use crate::{
    choice::choice,
    config::{Config, Style},
};

choice! {
    pub(crate) enum Edition {
        #[default]
        Custom = "custom",
        Classic = "classic",
        Editorial = "editorial",
        EditorialNight = "editorial-night",
        Workstation = "workstation",
        WorkstationDay = "workstation-day",
        Silence = "silence",
        Garden = "garden",
        Instrument = "instrument",
        Gameboy = "gameboy",
    }
}

impl Edition {
    /// Each edition starts from the same defaults as an empty file, not from the preceding edition.
    pub(crate) fn defaults(self) -> Config {
        let (style, body, title, size, line, width, theme) = match self {
            Self::Custom => return Config::default(),
            Self::Classic => {
                return Config { edition: self, font: Some("D2Coding".into()), color_theme: "ayu-dark".into(), ..Config::default() };
            }
            Self::Gameboy => (Style::Gameboy, "NeoDunggeunmo", "NeoDunggeunmo", 16.0, 1.25, 264.0, "gameboy"),
            Self::Silence => (Style::Silence, "Iosevka", "Helvetica Neue", 16.0, 1.42, 224.0, "silence"),
            Self::Garden => (Style::Garden, "Iosevka", "Georgia", 17.0, 1.38, 276.0, "garden"),
            Self::Instrument => (Style::Instrument, "Iosevka", "Avenir Next", 16.0, 1.27, 248.0, "instrument"),
            Self::Editorial => (Style::Editorial, "Iosevka", "Baskerville", 16.0, 1.35, 256.0, "paper"),
            Self::EditorialNight => (Style::Editorial, "Iosevka", "Baskerville", 16.0, 1.35, 256.0, "paper-dark"),
            Self::Workstation => (Style::Workstation, "NeoDunggeunmo", "NeoDunggeunmo", 16.0, 1.25, 252.0, "gruvbox-dark"),
            Self::WorkstationDay => (Style::Workstation, "GalmuriMono11", "GalmuriMono11", 12.0, 1.25, 252.0, "gruvbox-light"),
        };
        Config {
            edition: self,
            style,
            font: Some(body.into()),
            ui_font: Some(title.into()),
            size,
            line_height: line,
            ui_sidebar_width: width,
            color_theme: theme.into(),
            ..Config::default()
        }
    }

    pub(crate) fn owns(key: &str) -> bool {
        matches!(key, "font" | "size" | "line_height" | "ui.font" | "ui.scale" | "ui.style" | "ui.sidebar_width" | "sessions.sidebar_width")
            || key.starts_with("colors.")
    }

    /// Where an adjustment is written. Other settings belong to the whole application.
    pub(crate) fn path(self, key: &str) -> String {
        if self != Self::Custom && Self::owns(key) { format!("editions.{}.{key}", self.name()) } else { key.to_owned() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Appearance;

    #[test]
    fn editions_replace_only_the_design_even_when_the_os_has_a_theme() {
        for &edition in &Edition::ALL[1..] {
            let text = format!(
                r##"font = "Mine"
size = 21
wrap = false
[colors]
theme_dark = "nord"
background = "#123456"
[ui]
scale = 1.4
edition = "{}"
"##,
                edition.name()
            );
            let (c, warnings) = Config::parse_in(&text, Appearance::Dark);
            assert!(warnings.is_empty(), "{warnings:?}");
            let defaults = edition.defaults();
            assert_eq!(c.font, defaults.font);
            assert_eq!(c.size, defaults.size);
            assert_eq!(c.ui_scale, defaults.ui_scale);
            assert_eq!(c.style, defaults.style);
            assert_eq!(c.theme_in_use(), defaults.color_theme);
            let palette = crate::color_themes::load(&defaults.color_theme).unwrap().palette_of().unwrap();
            assert_eq!(c.palette.background, palette.background);
            assert!(!c.wrap);
        }
    }

    #[test]
    fn an_adjustment_cannot_change_how_a_session_starts() {
        let (c, warnings) = Config::parse("[ui]\nedition = 'editorial'\n[editions.editorial]\nshell = 'other'\n[editions.workstation]\nsize = -1");
        assert_eq!(c.text_of("shell"), Config::default().text_of("shell"));
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings.iter().any(|w| w.starts_with("editions.editorial.shell:")));
        assert!(warnings.iter().any(|w| w.starts_with("editions.workstation.size:")));
    }
}
