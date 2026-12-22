//! Whether the daemon still answers while the window is connected to it. One that is stopped or
//! stuck takes what is typed and shows nothing, which looks like a program that hangs: the
//! window's line says which it is. A busy daemon is heard, since it answers each request in
//! turn and sends the screens it works on, so only silence counts.

use super::*;

/// How often the daemon is asked while nothing else is heard of it.
const ASK_EVERY: Duration = Duration::from_secs(5);
/// How long it may be silent after it was asked. A machine short of memory or under a heavy
/// build keeps a daemon that works waiting for seconds.
const SILENT_AFTER: Duration = Duration::from_secs(10);
/// Ticks this far apart: this window or the whole machine stood still, and an answer may lie
/// unread.
const STOOD_STILL: Duration = Duration::from_secs(3);

pub(super) struct Health {
    heard: Instant,
    /// When it was asked what it has not answered.
    asked: Option<Instant>,
    ticked: Instant,
    pub(super) silent: bool,
}

impl Default for Health {
    fn default() -> Self {
        let now = Instant::now();
        Self { heard: now, asked: None, ticked: now, silent: false }
    }
}

impl Health {
    /// Something came from the daemon. Whether it was thought silent.
    fn heard(&mut self, now: Instant) -> bool {
        (self.heard, self.asked) = (now, None);
        std::mem::take(&mut self.silent)
    }

    /// A tick at `now`: whether the daemon is to be asked.
    fn tick(&mut self, now: Instant) -> bool {
        let stood = now.duration_since(std::mem::replace(&mut self.ticked, now)) >= STOOD_STILL;
        match &mut self.asked {
            None if now.duration_since(self.heard) >= ASK_EVERY => {
                self.asked = Some(now);
                return true;
            }
            Some(asked) if stood => *asked = now,
            Some(asked) => self.silent |= now.duration_since(*asked) >= SILENT_AFTER,
            None => {}
        }
        false
    }
}

impl View {
    /// Something was heard on one of the connections to the daemon.
    pub(super) fn daemon_heard(&mut self) {
        if self.health.heard(Instant::now()) {
            self.changed();
        }
    }

    /// Every TICK. A window without the keys does not ask: nobody waits for it, and one that
    /// lies open for days would keep the daemon awake.
    pub(super) fn tick_health(&mut self) {
        // The connection is gone, or its loss is being told of already.
        if self.away() || self.link.answers_by.is_some() || self.conns.reconnecting.is_some() || !self.conns.window.is_open() || !self.focused {
            if std::mem::take(&mut self.health).silent {
                self.changed();
            }
            return;
        }
        let was = self.health.silent;
        if self.health.tick(Instant::now()) {
            self.conns.window.send(&Request::Alive);
        }
        if self.health.silent && !was {
            eprintln!("subline-terminal: the daemon has not answered for {}s", SILENT_AFTER.as_secs());
            self.changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ticks from `from` to `to` milliseconds after `start`; whether it was asked meanwhile.
    fn ticks(h: &mut Health, start: Instant, (from, to): (u64, u64)) -> bool {
        (from..=to).step_by(500).fold(false, |asked, ms| h.tick(start + Duration::from_millis(ms)) | asked)
    }

    fn health() -> (Health, Instant) {
        let start = Instant::now();
        (Health { heard: start, asked: None, ticked: start, silent: false }, start)
    }

    #[test]
    fn a_daemon_that_answers_nothing_is_silent_until_it_is_heard() {
        let (mut h, start) = health();
        assert!(!ticks(&mut h, start, (0, 4500)), "not asked at once");
        assert!(ticks(&mut h, start, (5000, 5000)));
        assert!(!ticks(&mut h, start, (5500, 14_500)) && !h.silent, "asked once, and given time");
        ticks(&mut h, start, (15_000, 15_000));
        assert!(h.silent);
        assert!(h.heard(start + Duration::from_secs(16)) && !h.silent, "whatever is heard ends it");
    }

    #[test]
    fn a_busy_daemon_that_is_heard_now_and_then_is_not_silent() {
        let (mut h, start) = health();
        for turn in 0..10 {
            let from = turn * 9000;
            ticks(&mut h, start, (from, from + 8500));
            h.heard(start + Duration::from_millis(from + 8600));
        }
        assert!(!h.silent);
    }

    #[test]
    fn the_time_this_window_stood_still_does_not_count() {
        let (mut h, start) = health();
        ticks(&mut h, start, (0, 6000));
        ticks(&mut h, start, (3_600_000, 3_609_000));
        assert!(!h.silent, "the answer may lie unread");
        ticks(&mut h, start, (3_609_500, 3_610_000));
        assert!(h.silent);
    }
}
