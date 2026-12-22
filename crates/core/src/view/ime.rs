//! The input method: what is being composed, and where its window goes.

use super::*;

/// What the input method is composing, shown at the cursor, and the cursor's rectangle as last
/// told to it.
#[derive(Default)]
pub(super) struct Ime {
    pub(super) preedit: String,
    cursor: Option<(i32, i32, i32, i32)>,
}

impl View {
    /// The input method's text: being composed, and what it committed. While the keys size the
    /// panes or select, text is no key of theirs: it ends them and is dropped.
    pub fn input_method(&mut self, preedit: String, commit: Option<String>) {
        if !preedit.is_empty() || commit.is_some() {
            self.used();
        }
        if self.viewer.is_some() {
            self.shared.out.push(Effect::DiscardComposing);
            return;
        }
        // The rest of an answer nobody waits for would show in the pane as it is composed.
        if (matches!(self.keys_to(), KeysTo::Resize | KeysTo::Select) || self.asked_takes_nothing()) && (!preedit.is_empty() || commit.is_some()) {
            self.ime.preedit.clear();
            self.shared.out.push(Effect::DiscardComposing);
            self.keys_away();
            self.pane_mut().select = None;
            return self.changed();
        }
        self.ime.preedit = preedit;
        if let Some(text) = commit {
            self.typed(text.into_bytes());
        }
        self.changed();
    }

    /// The input method went away: nothing is being composed.
    pub fn input_method_gone(&mut self) {
        self.ime.preedit.clear();
        self.changed();
    }

    /// What is being composed typed into the focused pane, and the input method told to drop
    /// it.
    pub(super) fn commit_preedit(&mut self) {
        if !self.ime.preedit.is_empty() {
            let text = std::mem::take(&mut self.ime.preedit);
            self.typed(text.into_bytes());
            self.shared.out.push(Effect::DiscardComposing);
        }
    }

    /// The cursor's rectangle, logical pixels, told to the input method when it moved.
    pub(super) fn tell_ime(&mut self, rect: (i32, i32, i32, i32)) {
        if self.ime.cursor != Some(rect) {
            self.ime.cursor = Some(rect);
            self.shared.out.push(Effect::ImeCursor(rect));
        }
    }
}
