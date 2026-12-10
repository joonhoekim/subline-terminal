//! What the window says on its line for a while: why something asked for was not done, what a
//! change to the panes did, and the hint of the first split, shown once as the state file keeps.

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

/// How long the first split's hint stays.
const HINT_FOR: Duration = Duration::from_secs(10);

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

impl View {
    /// The first time a window is split: which keys are the panes' now, once.
    pub(super) fn first_split_hint(&mut self) {
        if self.panes.all.len() != 2 || hint_seen(&self.state_file) {
            return;
        }
        use bindings::Action;
        let keys = &self.shared.config.keys;
        let taken = [
            Action::FocusLeft,
            Action::FocusRight,
            Action::FocusUp,
            Action::FocusDown,
            Action::NextPane,
            Action::PreviousPane,
            Action::PromotePane,
            Action::ResizePanes,
            Action::ZoomPane,
        ];
        let said: Vec<String> = taken.iter().filter_map(|a| keys.short_of(*a)).collect();
        if said.is_empty() {
            return;
        }
        self.tell((lang::t().split_hint)(&said_together(&said)), Tone::Look, HINT_FOR);
        if let Err(err) = write_hint_seen(&self.state_file) {
            self.failed(format!("cannot write {}: {err}", self.state_file.display()));
        }
    }
}

/// Keys said in a short line: one with the modifiers of the key before it by its key alone,
/// arrows run together (`^⇧←→↑↓ ] [ M`, `←→↑↓`).
pub(super) fn said_together(keys: &[String]) -> String {
    fn split(k: &str) -> Option<(&str, char)> {
        k.char_indices().last().map(|(i, c)| (&k[..i], c))
    }
    let modifiers = |p: &str| p.chars().last().is_some_and(|c| !c.is_alphanumeric());
    let arrow = |c: char| matches!(c, '←' | '→' | '↑' | '↓');
    let mut out = String::new();
    let mut before: Option<(&str, char)> = None;
    for key in keys {
        match (split(key), before) {
            (Some((prefix, c)), Some((was, last))) if prefix == was && (modifiers(prefix) || (prefix.is_empty() && arrow(c) && arrow(last))) => {
                if !(arrow(c) && arrow(last)) {
                    out.push(' ');
                }
                out.push(c);
            }
            _ => {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(key);
            }
        }
        before = split(key);
    }
    out
}

/// Whether the state file says the first split's hint was shown.
fn hint_seen(path: &std::path::Path) -> bool {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.parse::<toml::Table>().ok().and_then(|t| t.get("split_hint").and_then(toml::Value::as_bool)).unwrap_or(false)
}

fn write_hint_seen(path: &std::path::Path) -> std::io::Result<()> {
    let mut doc: toml_edit::DocumentMut = std::fs::read_to_string(path).unwrap_or_default().parse().unwrap_or_default();
    doc["split_hint"] = toml_edit::value(true);
    path.parent().map_or(Ok(()), std::fs::create_dir_all)?;
    std::fs::write(path, doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::said_together;

    #[test]
    fn keys_of_the_same_modifiers_are_said_by_their_key_and_arrows_run_together() {
        let keys = |k: &[&str]| k.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(said_together(&keys(&["^⇧←", "^⇧→", "^⇧↑", "^⇧↓", "^⇧]", "^⇧[", "^⇧M", "^⇧S", "^⇧⏎"])), "^⇧←→↑↓ ] [ M S ⏎");
        assert_eq!(said_together(&keys(&["^⇧←", "⌘→", "⌘M"])), "^⇧← ⌘→ M", "rebound apart");
        assert_eq!(said_together(&keys(&["F5", "F6"])), "F5 F6", "no modifiers to share");
        assert_eq!(said_together(&keys(&["←", "→", "↑", "↓", "M"])), "←→↑↓ M", "arrows alone run together too");
    }
}
