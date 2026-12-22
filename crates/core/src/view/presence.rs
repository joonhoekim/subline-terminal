//! Whether somebody is at the window: it has the focus and was used a moment ago; and whether its
//! panes can be seen. The daemon is told when that changes, for it to send to the user's phone
//! while nobody is there, and to know what output the user cannot have seen.

use super::*;
use subline_terminal_proto::Presence as Told;

pub(super) struct Presence {
    /// The last key, pointer or touch.
    last: Instant,
    /// What the daemon was told.
    told: Told,
    /// The system says that nothing of the window can be seen.
    hidden: bool,
}

impl Default for Presence {
    fn default() -> Self {
        Self { last: Instant::now(), told: Told::default(), hidden: false }
    }
}

impl View {
    /// The user did something with the window: every key, pointer and touch comes by here, also
    /// one a page over the window takes.
    pub fn used(&mut self) {
        self.presence.last = Instant::now();
        if self.presence.told != Told::Here {
            self.tell_presence();
        }
    }

    /// Looked at at every TICK, which costs no wake of its own.
    pub(super) fn tell_presence(&mut self) {
        let away_after = Duration::from_secs_f32(self.shared.config.push_away_after * 60.0);
        let presence = match self.focused {
            false => Told::Elsewhere,
            true if self.presence.last.elapsed() < away_after => Told::Here,
            true => Told::Unused,
        };
        if presence != self.presence.told {
            self.presence.told = presence;
            self.conns.window.send(&Request::Present(presence));
        }
    }

    /// A daemon newly connected to, which takes nobody to be there until told.
    pub(super) fn presence_again(&mut self) {
        if self.presence.told != Told::Elsewhere {
            self.conns.window.send(&Request::Present(self.presence.told));
        }
    }

    /// The system says whether the window can be seen. Where it does not, it is taken to be.
    pub fn visible(&mut self, on: bool) {
        self.presence.hidden = !on;
        self.tell_visible();
    }

    /// Each pane's daemon is told whether it can be seen, a folded one and one behind a zoomed
    /// one not. Looked at at every TICK too, for what the layout became.
    pub(super) fn tell_visible(&mut self) {
        let tiles = self.arranged();
        for (id, pane) in &mut self.panes.all {
            let visible = !self.presence.hidden && tiles.tiles.iter().any(|(shown, t)| shown == id && !t.folded);
            if visible != pane.told_visible {
                pane.told_visible = visible;
                pane.send(Request::Visible(visible));
            }
        }
    }

    #[cfg(test)]
    pub(super) fn unused_for(&mut self, time: Duration) {
        self.presence.last = Instant::now().checked_sub(time).expect("a machine up for as long");
    }
}
