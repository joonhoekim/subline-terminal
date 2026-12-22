//! The settings the daemon goes by, read from the settings file of the machine it runs on: it
//! does what they say with no window open.

use std::{
    io::Read,
    path::PathBuf,
    time::{Duration, Instant, SystemTime},
};

use subline_terminal_proto::settings::path;
use toml::Value;

/// How long what was read is taken without looking at the file again.
const FRESH: Duration = Duration::from_secs(1);
/// The most a settings file has in it.
const MOST: u64 = 1 << 20;

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Settings {
    /// `power.keep_awake`
    pub(crate) keep_awake: bool,
}

/// The settings as last read.
#[derive(Default)]
pub(crate) struct SettingsFile {
    read: Settings,
    looked: Option<Instant>,
    stamp: Option<(PathBuf, SystemTime, u64)>,
}

impl SettingsFile {
    pub(crate) fn now(&mut self) -> &Settings {
        if self.looked.is_none_or(|at| at.elapsed() >= FRESH) {
            self.looked = Some(Instant::now());
            self.look();
        }
        &self.read
    }

    /// The file read when it is another than before. One that cannot be read as settings leaves
    /// those read before, as it may be half written; one that is gone is every default.
    fn look(&mut self) {
        let path = path();
        let found = std::fs::metadata(&path).ok().filter(|m| m.is_file() && m.len() <= MOST);
        let stamp = found.and_then(|m| Some((path.clone(), m.modified().ok()?, m.len())));
        if stamp == self.stamp {
            return;
        }
        self.stamp = stamp;
        if self.stamp.is_none() {
            self.read = Settings::default();
            return;
        }
        let mut text = String::new();
        let read = std::fs::File::open(&path).and_then(|f| f.take(MOST).read_to_string(&mut text));
        if let Some(settings) = read.ok().and_then(|_| parse(&text)) {
            self.read = settings;
        }
    }
}

/// The settings in `text`: a value that is not of its kind is its default, which the window
/// warns of.
fn parse(text: &str) -> Option<Settings> {
    let table: toml::Table = text.parse().ok()?;
    let of = |group: &str, key: &str| table.get(group).and_then(|g| g.get(key));
    Some(Settings { keep_awake: of("power", "keep_awake").and_then(Value::as_bool).unwrap_or_default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setting_is_read_however_it_is_written_and_a_wrong_one_is_its_default() {
        for text in ["power.keep_awake = true", "[power]\nkeep_awake = true"] {
            assert!(parse(text).unwrap().keep_awake, "{text}");
        }
        assert_eq!(parse("power.keep_awake = \"yes\""), Some(Settings::default()));
        assert_eq!(parse("power = 3"), Some(Settings::default()));
        assert_eq!(parse("[power\n"), None);
    }
}
