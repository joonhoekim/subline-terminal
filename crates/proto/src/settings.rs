//! The settings file, and values of the settings, that the window and the daemon both read.

use std::path::PathBuf;

/// The settings file: `subline-terminal/config.toml` in `$XDG_CONFIG_HOME`, else in `~/.config`.
pub fn path() -> PathBuf {
    // Windows has no HOME but in Git Bash: the window opened from the Start menu reads the same
    // file through the profile's folder.
    let home = std::env::var_os("HOME").or_else(|| if cfg!(windows) { std::env::var_os("USERPROFILE") } else { None });
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(home.unwrap_or_default()).join(".config"));
    config.join("subline-terminal").join("config.toml")
}

/// Which of the states a session comes to the user is told of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum States {
    Off,
    /// It waits for the user.
    Waiting,
    /// It waits, finished or failed.
    #[default]
    Done,
}

impl States {
    pub const NAMES: &'static [&'static str] = &["off", "waiting", "waiting-done"];

    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }

    pub fn named(name: &str) -> Option<Self> {
        [Self::Off, Self::Waiting, Self::Done].into_iter().find(|s| s.name() == name)
    }

    /// Whether `state` is told, a turn that finished after `ran_ms` only when it took `least_ms`
    /// or its start is not known. A failure is told however short the turn was.
    pub fn tells(self, state: crate::Activity, ran_ms: Option<u64>, least_ms: u64) -> bool {
        use crate::Activity::*;
        match state {
            Waiting => self != Self::Off,
            Error => self == Self::Done,
            Done => self == Self::Done && ran_ms.is_none_or(|ran| ran >= least_ms),
            Busy | Idle => false,
        }
    }
}

/// Whether a state is pushed while the user is at the machine: a window focused and in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum When {
    #[default]
    Away,
    Always,
}

impl When {
    pub const NAMES: &'static [&'static str] = &["away", "always"];

    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }

    pub fn named(name: &str) -> Option<Self> {
        [Self::Away, Self::Always].into_iter().find(|w| w.name() == name)
    }
}

/// Seconds a turn takes before its end is told, when the settings do not say (`notify.done_after`).
pub const DONE_AFTER: f32 = 30.0;

/// Minutes a focused window is not used before nobody is taken to be there, when the settings do
/// not say (`push.away_after`), and the least and the most they may say.
pub const AWAY_AFTER: f32 = 3.0;
pub const AWAY_AFTER_RANGE: (f32, f32) = (1.0, 120.0);

/// Rows of history a session keeps when the settings do not say (`scroll.history`), and the
/// least and the most they may say. A row takes 24 bytes a column whatever is on it: 10,000 rows
/// of 100 columns are 24 MB in each session that filled them.
pub const HISTORY: usize = 10_000;
pub const HISTORY_RANGE: (usize, usize) = (100, 100_000);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Activity::*;

    #[test]
    fn each_choice_tells_its_states_and_no_short_turn() {
        for (name, told) in [("off", [false; 4]), ("waiting", [true, false, false, false]), ("waiting-done", [true, true, false, true])] {
            let states = States::named(name).unwrap();
            assert_eq!(states.name(), name);
            let tells = |state, ran| states.tells(state, ran, 30_000);
            assert_eq!([tells(Waiting, None), tells(Done, Some(30_000)), tells(Done, Some(29_999)), tells(Error, Some(1))], told, "{name}");
            assert!(!tells(Busy, None) && !tells(Idle, None));
        }
        assert!(States::Done.tells(Done, None, 30_000), "a turn whose start nobody told");
        assert_eq!(States::named("done"), None);
    }
}
