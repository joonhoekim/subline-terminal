//! The locks a session's programs hold and wait for (`subline-terminal lock`), as its row in
//! the sidebar says them.

use super::side::ago;
use super::*;

impl Picker {
    /// The words for each lock session `s` holds or waits for: its name and for how long it has
    /// held it, or its name and who holds it.
    pub(super) fn lock_words(&self, s: &SessionInfo) -> Vec<(String, Color)> {
        let by = |holder: &subline_terminal_proto::Locker| match holder.session.and_then(|id| self.sessions.iter().find(|s| s.id == id)) {
            Some(s) => s.name.clone(),
            None => format!("pid {}", holder.pid),
        };
        s.locks
            .iter()
            .map(|lock| match &lock.holder {
                None => ((t().lock_held)(&lock.name, &ago(lock.since_ms)), ACCENT),
                Some(holder) => ((t().lock_waits)(&lock.name, &by(holder)), YELLOW),
            })
            .collect()
    }
}
