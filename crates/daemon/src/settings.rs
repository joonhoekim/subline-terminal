//! The settings the daemon goes by, read from the settings file of the machine it runs on: it
//! does what they say with no window open.

use std::{
    io::Read,
    path::PathBuf,
    time::{Duration, Instant, SystemTime},
};

use subline_terminal_proto::settings::{AWAY_AFTER, AWAY_AFTER_RANGE, DONE_AFTER, HISTORY, HISTORY_RANGE, States, When, path};
use toml::Value;

/// How long what was read is taken without looking at the file again.
const FRESH: Duration = Duration::from_secs(1);
/// The most a settings file has in it.
const MOST: u64 = 1 << 20;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Settings {
    /// `power.keep_awake`
    pub(crate) keep_awake: bool,
    pub(crate) push: PushSettings,
    /// `scroll.history`: rows.
    pub(crate) history: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self { keep_awake: false, push: PushSettings::default(), history: HISTORY }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PushSettings {
    /// `push.command`: a program and its arguments; none, nothing is pushed.
    pub(crate) command: Vec<String>,
    /// `push.states`
    pub(crate) states: States,
    /// `push.when`: a state is pushed with somebody at a window too.
    pub(crate) always: bool,
    /// `push.away_after`, milliseconds.
    pub(crate) away_after_ms: u64,
    /// `notify.done_after`, milliseconds.
    pub(crate) done_after_ms: u64,
    /// `notify.workers`
    pub(crate) workers: bool,
}

impl Default for PushSettings {
    fn default() -> Self {
        Self {
            command: Vec::new(),
            states: States::default(),
            always: false,
            away_after_ms: minutes(AWAY_AFTER as f64),
            done_after_ms: ms(DONE_AFTER as f64),
            workers: false,
        }
    }
}

fn ms(seconds: f64) -> u64 {
    (seconds * 1000.0) as u64
}

fn minutes(n: f64) -> u64 {
    ms(n * 60.0)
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

    /// As [`Self::now`], the file looked at whenever it was last.
    pub(crate) fn anew(&mut self) -> &Settings {
        self.looked = None;
        self.now()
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
    let on = |group, key| of(group, key).and_then(Value::as_bool).unwrap_or_default();
    let named = |group, key| of(group, key).and_then(Value::as_str);
    let command = || of("push", "command")?.as_array()?.iter().map(|v| v.as_str().map(str::to_owned)).collect::<Option<Vec<_>>>();
    let away = |n: &f64| (AWAY_AFTER_RANGE.0 as f64..=AWAY_AFTER_RANGE.1 as f64).contains(n);
    let float = |v: &Value| v.as_float().or_else(|| v.as_integer().map(|n| n as f64));
    let default = PushSettings::default();
    let push = PushSettings {
        command: command().unwrap_or_default(),
        states: named("push", "states").and_then(States::named).unwrap_or(default.states),
        always: named("push", "when") == Some(When::Always.name()),
        away_after_ms: of("push", "away_after").and_then(float).filter(away).map_or(default.away_after_ms, minutes),
        done_after_ms: of("notify", "done_after").and_then(float).filter(|s| (0.0..=3600.0).contains(s)).map_or(default.done_after_ms, ms),
        workers: on("notify", "workers"),
    };
    let history = of("scroll", "history").and_then(Value::as_integer).and_then(|n| usize::try_from(n).ok());
    let history = history.filter(|n| (HISTORY_RANGE.0..=HISTORY_RANGE.1).contains(n)).unwrap_or(HISTORY);
    Some(Settings { keep_awake: on("power", "keep_awake"), push, history })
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

    #[test]
    fn the_history_is_read_within_its_bounds() {
        let rows = |value: &str| parse(&format!("scroll.history = {value}")).unwrap().history;
        assert_eq!([rows("500"), rows("100000")], [500, 100_000]);
        assert_eq!([rows("99"), rows("100001"), rows("-1"), rows("\"many\"")], [HISTORY; 4]);
    }

    #[test]
    fn what_is_pushed_is_read_from_its_settings_and_those_of_notifications() {
        let text =
            "[push]\ncommand = [\"send\", \"{text}\"]\nstates = \"waiting\"\nwhen = \"always\"\naway_after = 10\n[notify]\ndone_after = 5\nworkers = true\n";
        let push = PushSettings {
            command: vec!["send".into(), "{text}".into()],
            states: States::Waiting,
            always: true,
            away_after_ms: 600_000,
            done_after_ms: 5000,
            workers: true,
        };
        assert_eq!(parse(text).unwrap().push, push);
        let wrong = "[push]\ncommand = [\"send\", 3]\nstates = \"all\"\nwhen = 1\naway_after = 0\n[notify]\ndone_after = -1\n";
        assert_eq!(parse(wrong).unwrap().push, PushSettings::default());
    }
}
