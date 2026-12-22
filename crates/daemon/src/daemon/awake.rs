//! When the machine is kept awake, and telling a window what the daemon could not do.

use std::time::Duration;

use subline_terminal_proto::Notice;

use super::Daemon;
use crate::session::now_ms;

impl Daemon {
    /// The machine held awake or let go, as the sessions are now: how long until they are to be
    /// looked at again.
    pub(crate) fn awake_due(&mut self) -> Option<Duration> {
        let now = now_ms();
        let working = self.sessions.iter().any(|s| s.working(now));
        let wanted = self.settings.now().keep_awake;
        self.awake.see_to(wanted, working, now, &self.events)
    }

    pub(crate) fn awake_ended(&mut self, hold: u64, why: &str) {
        if self.awake.ended(hold, now_ms()) {
            self.trouble(format!("power.keep_awake: the machine is not kept awake: {why}"));
        }
    }

    /// Something the user asked for in the settings could not be done: said in one window, the
    /// next one opened when there is none.
    pub(super) fn trouble(&mut self, why: String) {
        eprintln!("subline-terminald: {why}");
        match self.window() {
            Some(window) => self.reply(window, Notice::Trouble(why)),
            None => self.trouble = Some(why),
        }
    }

    /// A window opened: it says what no window was there for.
    pub(super) fn trouble_told(&mut self) {
        if self.window().is_some()
            && let Some(why) = self.trouble.take()
        {
            self.trouble(why);
        }
    }
}
