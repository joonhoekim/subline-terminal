//! What the window says on its line for a while: why something asked for was not done, what a
//! change to the panes did, a hint.

use std::time::Instant;

use super::*;

/// What the window's line says for a while, and how.
pub(super) struct Told {
    pub(super) words: String,
    pub(super) tone: Tone,
    until: Instant,
}

/// How long the window's line says why something was not done, or what closing a pane did.
pub(super) const TOLD_FOR: Duration = Duration::from_secs(4);

impl Shared {
    /// `words` on the window's line for `long`.
    pub(super) fn tell(&mut self, words: String, tone: Tone, long: Duration) {
        self.told = Some(Told { words, tone, until: Instant::now() + long });
        self.changed();
    }

    /// Something asked for could not be done: why is said on the window's line, and in the log.
    pub(super) fn failed(&mut self, why: String) {
        eprintln!("subline-terminal: {why}");
        self.tell(why, Tone::Alarm, TOLD_FOR);
    }

    /// A setting written into the file, as the settings' page writes it; the window reads it
    /// back.
    pub(super) fn write_setting(&mut self, key: &str, value: impl Into<toml_edit::Value>) {
        if let Err(why) = crate::settings::Settings::write(key, value.into()) {
            self.failed(format!("{key} is not written to {}: {why}", config::path().display()));
        }
    }
}

impl View {
    /// `words` on the window's line for `long`.
    pub(super) fn tell(&mut self, words: String, tone: Tone, long: Duration) {
        self.shared.tell(words, tone, long);
    }

    /// Something asked for could not be done: why is said on the window's line, and in the log.
    pub(crate) fn failed(&mut self, why: String) {
        self.shared.failed(why);
    }

    /// Every TICK: what the window's line said goes once its time is up.
    pub(super) fn told_lapsed(&mut self) {
        if self.shared.told.as_ref().is_some_and(|t| t.until <= Instant::now()) {
            self.shared.told = None;
            self.changed();
        }
    }
}
