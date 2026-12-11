//! `config check`: what is wrong in a settings file. `config get`: what a setting is.

use subline_terminal_core::config;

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
