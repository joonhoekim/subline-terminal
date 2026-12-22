//! `config check`: what is wrong in a settings file. `config get`: what a setting is.
//! `config colors`: the colours the settings come to.

use serde_json::{Value, json};
use subline_terminal_core::config::{self, Appearance, hex_text};

use super::Result;

/// The setting at `key`, on a line. The settings file's warnings go to stderr: one may be why
/// a setting is its default.
pub fn get(key: &str) -> Result<()> {
    let (config, warnings) = config::Config::load();
    let value = config.text_of(key).ok_or_else(|| format!("{key}: no such setting"))?;
    for w in &warnings {
        eprintln!("subline-terminal: {}: {w}", config::path().display());
    }
    println!("{value}");
    Ok(())
}

/// The settings file's warnings; none is success.
pub fn check(file: Option<std::path::PathBuf>) -> Result<()> {
    let path = file.unwrap_or_else(config::path);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (_, warnings) = config::Config::parse(&text);
    for w in &warnings {
        println!("{}: {w}", path.display());
    }
    if warnings.is_empty() { Ok(()) } else { Err(format!("{} warnings", warnings.len()).into()) }
}

/// The colours a window has in the light and in the dark mode of the OS, as JSON.
pub fn colors() {
    let of = |appearance| {
        let c = config::Config::colors_in(appearance);
        json!({
            "background": hex_text(c.background),
            "foreground": hex_text(c.foreground),
            "cursor": hex_text(c.cursor),
            "selection": hex_text(c.selection),
            "palette": (0..=255).map(|i| hex_text(c.indexed(i)).into()).collect::<Vec<Value>>(),
        })
    };
    println!("{}", json!({ "light": of(Appearance::Light), "dark": of(Appearance::Dark) }));
}
