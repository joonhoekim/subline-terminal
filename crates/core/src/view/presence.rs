//! Whether somebody is at the window: it has the focus and was used a moment ago. The daemon is
//! told when that changes, for it to send to the user's phone while nobody is.

use super::*;

pub(super) struct Presence {
    /// The last key, pointer or touch.
    last: Instant,
    /// What the daemon was told.
    told: bool,
}

impl Default for Presence {
    fn default() -> Self {
        Self { last: Instant::now(), told: false }
    }
}

impl View {
    /// The user did something with the window: every key, pointer and touch comes by here, also
    /// one a page over the window takes.
    pub fn used(&mut self) {
        self.presence.last = Instant::now();
        if !self.presence.told {
            self.tell_presence();
        }
    }

    /// Looked at at every TICK, which costs no wake of its own.
    pub(super) fn tell_presence(&mut self) {
        let away_after = Duration::from_secs_f32(self.shared.config.push_away_after * 60.0);
        let here = self.focused && self.presence.last.elapsed() < away_after;
        if here != self.presence.told {
            self.presence.told = here;
            self.conns.window.send(&Request::Present(here));
        }
    }

    /// A daemon newly connected to, which takes nobody to be there until told.
    pub(super) fn presence_again(&mut self) {
        if self.presence.told {
            self.conns.window.send(&Request::Present(true));
        }
    }

    #[cfg(test)]
    pub(super) fn unused_for(&mut self, time: Duration) {
        self.presence.last = Instant::now().checked_sub(time).expect("a machine up for as long");
    }
}
