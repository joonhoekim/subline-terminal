//! What of a session's state the user is to be told: that it came to wait, finished or failed,
//! and stayed so for a moment.

use std::time::Duration;

use subline_terminal_proto::{Activity, activity::RANG_MS};

/// How long a state lasts before it is told. A question answered at once and a turn that goes
/// on are not told, and a notification the program sends for the same moment has come.
const SETTLE_MS: u64 = RANG_MS;

/// The states a session went through, as far as they decide what is told next.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Attention {
    state: Option<Activity>,
    /// Milliseconds since the Unix epoch the turn it is in began: its first busy since it was
    /// last at rest.
    turn: Option<u64>,
    pending: Option<Moment>,
    /// Told, but for the user's phone while they seemed to be at the machine.
    held: Option<Moment>,
}

/// A state to be told.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Moment {
    pub(crate) state: Activity,
    /// Milliseconds since the Unix epoch it came to it.
    pub(crate) since_ms: u64,
    /// How long the turn that ended was, when its start was told.
    pub(crate) ran_ms: Option<u64>,
}

impl Attention {
    /// Of a session handed over in `state`, which it came to at `since_ms`: that was told by the
    /// daemon before, unless it was still to settle; `held` as [`Self::holds`] was.
    #[cfg(unix)]
    pub(crate) fn resumed(state: Option<Activity>, since_ms: u64, held: bool) -> Self {
        let mut attention = Self::default();
        attention.moved(state, since_ms);
        if crate::session::now_ms() >= since_ms.saturating_add(SETTLE_MS) {
            let told = attention.pending.take();
            attention.held = told.filter(|_| held);
        }
        // How long the turn had gone on is not known: this long at least.
        if state == Some(Activity::Waiting) {
            attention.turn = Some(since_ms);
        }
        attention
    }

    /// The session's state is `state` at `now`: whether that is something to see to, a state to
    /// tell or work begun.
    pub(crate) fn moved(&mut self, state: Option<Activity>, now: u64) -> bool {
        if state == self.state {
            return false;
        }
        self.state = state;
        (self.pending, self.held) = (None, None);
        match state {
            Some(Activity::Busy) => {
                self.turn.get_or_insert(now);
                return true;
            }
            Some(state @ Activity::Waiting) => self.pending = Some(Moment { state, since_ms: now, ran_ms: None }),
            Some(state @ (Activity::Done | Activity::Error)) => {
                let ran_ms = self.turn.take().map(|began| now.saturating_sub(began));
                self.pending = Some(Moment { state, since_ms: now, ran_ms });
            }
            Some(Activity::Idle) | None => self.turn = None,
        }
        self.pending.is_some()
    }

    /// What is to be told by `now`, once.
    pub(crate) fn due(&mut self, now: u64) -> Option<Moment> {
        self.pending.take_if(|p| now >= p.since_ms.saturating_add(SETTLE_MS))
    }

    /// `moment` is to be told to the phone once nobody is at the machine, if it lasts till then.
    pub(crate) fn hold(&mut self, moment: Moment) {
        self.held = Some(moment);
    }

    pub(crate) fn holds(&self) -> bool {
        self.held.is_some()
    }

    pub(crate) fn let_go(&mut self) -> Option<Moment> {
        self.held.take()
    }

    /// How long from `now` until something is to be told, when nothing changes.
    pub(crate) fn wait(&self, now: u64) -> Option<Duration> {
        self.pending.map(|p| Duration::from_millis(p.since_ms.saturating_add(SETTLE_MS).saturating_sub(now)))
    }
}

#[cfg(test)]
mod tests {
    use Activity::*;

    use super::*;

    fn told(attention: &mut Attention, now: u64) -> Option<(Activity, Option<u64>)> {
        attention.due(now).map(|m| (m.state, m.ran_ms))
    }

    #[test]
    fn a_state_that_lasts_is_told_once_and_one_that_passes_is_not() {
        let mut a = Attention::default();
        assert!(a.moved(Some(Busy), 1000));
        assert!(a.moved(Some(Waiting), 5000));
        assert_eq!((told(&mut a, 5000 + SETTLE_MS - 1), a.wait(5000)), (None, Some(Duration::from_millis(SETTLE_MS))));
        assert_eq!(told(&mut a, 5000 + SETTLE_MS), Some((Waiting, None)));
        assert!(!a.moved(Some(Waiting), 9000), "it still waits");
        assert_eq!((told(&mut a, 90_000), a.wait(90_000)), (None, None));
        a.moved(Some(Busy), 10_000);
        a.moved(Some(Waiting), 20_000);
        a.moved(Some(Busy), 20_100);
        assert_eq!(told(&mut a, 90_000), None, "answered at once");
    }

    #[test]
    fn a_turn_is_from_its_first_busy_through_its_questions_to_its_end() {
        let mut a = Attention::default();
        a.moved(Some(Idle), 0);
        a.moved(Some(Busy), 1000);
        a.moved(Some(Waiting), 20_000);
        a.moved(Some(Busy), 30_000);
        a.moved(Some(Done), 41_000);
        assert_eq!(told(&mut a, 50_000), Some((Done, Some(40_000))));
        a.moved(Some(Idle), 60_000);
        a.moved(Some(Busy), 70_000);
        a.moved(Some(Error), 72_000);
        assert_eq!(told(&mut a, 80_000), Some((Error, Some(2000))), "the next turn is another");
        a.moved(None, 90_000);
        a.moved(Some(Done), 91_000);
        assert_eq!(told(&mut a, 99_000), Some((Done, None)), "a start nobody told");
        a.moved(Some(Idle), 100_000);
        assert_eq!(told(&mut a, 200_000), None, "rest is not told");
    }

    #[cfg(unix)]
    #[test]
    fn a_state_told_before_a_hot_restart_is_not_told_again() {
        let now = crate::session::now_ms();
        let mut a = Attention::resumed(Some(Done), now - 60_000, false);
        assert_eq!(told(&mut a, now + 60_000), None);
        let mut a = Attention::resumed(Some(Waiting), now, false);
        assert_eq!(told(&mut a, now + 60_000), Some((Waiting, None)), "still to settle");
        let mut a = Attention::resumed(Some(Busy), now - 60_000, false);
        a.moved(Some(Done), now);
        assert_eq!(told(&mut a, now + 60_000), Some((Done, Some(60_000))), "the turn goes on");
        let mut a = Attention::resumed(Some(Waiting), now - 60_000, false);
        a.moved(Some(Busy), now);
        a.moved(Some(Done), now + 1000);
        assert_eq!(told(&mut a, now + 60_000), Some((Done, Some(61_000))), "nor does a question in it make it short");
    }

    #[cfg(unix)]
    #[test]
    fn a_state_kept_for_the_phone_is_let_go_of_once_and_not_when_it_passed() {
        let now = crate::session::now_ms();
        let mut a = Attention::resumed(Some(Waiting), now - 60_000, true);
        assert_eq!(a.let_go().map(|m| m.state), Some(Waiting), "through a hot restart too");
        assert_eq!(a.let_go(), None);
        a.hold(Moment { state: Waiting, since_ms: now, ran_ms: None });
        a.moved(Some(Busy), now);
        assert!(!a.holds());
    }
}
