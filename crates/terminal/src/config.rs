//! `$XDG_CONFIG_HOME/subline-terminal/config.toml`: the font and the colours. A missing file or
//! key keeps the default; a broken file is reported and the defaults are used.
//!
//! ```toml
//! font = "JetBrains Mono"
//! size = 14
//! [colors]
//! foreground = "#cdd6f4"
//! background = "#1e1e2e"
//! cursor = "#f5e0dc"
//! selection = "#b4befe"
//! palette = ["#45475a", "#f38ba8", …]   # the 16 named colours
//! ```

use std::path::PathBuf;

use serde::Deserialize;

use crate::palette::{Palette, Rgb};

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub font: Option<String>,
    /// Logical pixels.
    pub size: Option<f32>,
    pub colors: Colors,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Colors {
    foreground: Option<String>,
    background: Option<String>,
    cursor: Option<String>,
    selection: Option<String>,
    palette: Vec<String>,
}

pub fn path() -> PathBuf {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    config.join("subline-terminal/config.toml")
}

fn hex(s: &str) -> Option<Rgb> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([((v >> 16) & 0xff) as f32 / 255.0, ((v >> 8) & 0xff) as f32 / 255.0, (v & 0xff) as f32 / 255.0])
}

impl Config {
    pub fn load() -> Self {
        let path = path();
        let Ok(text) = std::fs::read_to_string(&path) else { return Self::default() };
        match Self::parse(&text) {
            Ok(config) => config,
            Err(err) => {
                eprintln!("subline-terminal: {}: {err}", path.display());
                Self::default()
            }
        }
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }

    pub fn palette(&self) -> Palette {
        let mut p = Palette::default();
        let c = &self.colors;
        for (from, to) in [(&c.foreground, &mut p.foreground), (&c.background, &mut p.background), (&c.cursor, &mut p.cursor), (&c.selection, &mut p.selection)]
        {
            if let Some(rgb) = from.as_deref().and_then(hex) {
                *to = rgb;
            }
        }
        for (i, s) in c.palette.iter().take(16).enumerate() {
            if let Some(rgb) = hex(s) {
                p.set_named(i, rgb);
            }
        }
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_and_font_from_the_file_the_rest_default() {
        let c = Config::parse("font = \"Noto Sans Mono\"\nsize = 16\n[colors]\nbackground = \"#000000\"\npalette = [\"#ff0000\"]\n").unwrap();
        assert_eq!((c.font.as_deref(), c.size), (Some("Noto Sans Mono"), Some(16.0)));
        let p = c.palette();
        assert_eq!(p.background, [0.0, 0.0, 0.0]);
        assert_eq!(p.rgb(subline_terminal_proto::Color::Indexed(0)), [1.0, 0.0, 0.0]);
        assert_eq!(p.foreground, Palette::default().foreground);
        assert!(Config::parse("fnt = 1").is_err(), "an unknown key is an error, not silence");
    }
}
