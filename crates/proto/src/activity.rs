//! Session list activity. A program reports its own state. The list may also show work
//! still running below it, without changing the report that scripts and waits observe.

use std::collections::HashMap;

use crate::{Activity, SessionId, SessionInfo};

mod motion;
mod text;
pub use motion::{Motion, MotionStyle};
pub use text::{TextEffect, TextTint};

/// Recent output from a recognised agent suggests activity for this long.
pub const BUSY_MS: u64 = 3000;
/// A question may finish drawing after the alert sounds.
pub const RANG_MS: u64 = 1500;

pub fn agent(program: &str) -> bool {
    matches!(program, "claude" | "codex" | "gemini" | "aider" | "opencode")
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    Working,
    Monitoring,
    Waiting,
    Error,
    Done,
    Idle,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            Self::Working => "working",
            Self::Monitoring => "monitoring",
            Self::Waiting => "waiting",
            Self::Error => "error",
            Self::Done => "done",
            Self::Idle => "idle",
        }
    }

    fn priority(self) -> u8 {
        match self {
            Self::Waiting => 4,
            Self::Error => 3,
            Self::Working => 2,
            Self::Monitoring => 1,
            Self::Done | Self::Idle => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Display {
    pub own: Option<State>,
    pub state: Option<State>,
    pub source: SessionId,
    pub inferred: bool,
}

impl Display {
    /// A question counts once, at its source. A finished lead with outstanding
    /// work does not yet count as completed.
    pub fn counted(self) -> Option<State> {
        match self.own {
            Some(State::Done) if self.state != self.own => None,
            own => own,
        }
    }

    pub fn direct(id: SessionId, own: Option<State>) -> Self {
        Self { own, state: own, source: id, inferred: false }
    }

    fn include(&mut self, id: SessionId, child: Self) {
        let rank = child.state.map_or(0, State::priority);
        let current = self.state.map_or(0, State::priority);
        if rank > current || (rank != 0 && rank == current && self.source != id && child.source < self.source) {
            self.state = child.state;
            self.source = child.source;
            self.inferred = child.inferred;
        }
    }
}

fn own(s: &SessionInfo, now_ms: Option<u64>, linked: bool) -> Display {
    if let Some(report) = &s.status {
        return Display::direct(
            s.id,
            Some(match report.state {
                Activity::Busy => State::Working,
                Activity::Waiting => State::Waiting,
                Activity::Error => State::Error,
                Activity::Done | Activity::Idle if s.background.is_some() => State::Monitoring,
                Activity::Done => State::Done,
                Activity::Idle => State::Idle,
            }),
        );
    }
    let state = s.program.as_deref().and_then(|program| {
        if s.notified_ms > 0 && s.notified_ms.saturating_add(RANG_MS) >= s.active_ms {
            Some(State::Waiting)
        } else if agent(program) {
            now_ms.map(|now| if s.active_ms > 0 && now.saturating_sub(s.active_ms) < BUSY_MS { State::Working } else { State::Idle })
        } else if linked && s.attached == 0 {
            Some(State::Monitoring)
        } else {
            None
        }
    });
    Display { inferred: state.is_some(), ..Display::direct(s.id, state) }
}

/// Fold live children into their parents from the leaves up. Only clients that can redraw
/// when recent output expires pass a clock. Equal priorities favour the row itself, then the
/// oldest source, independent of list order.
pub fn project(sessions: &[SessionInfo], now_ms: Option<u64>) -> HashMap<SessionId, Display> {
    let mut links: HashMap<_, _> = sessions.iter().filter(|s| s.ended.is_none()).map(|s| (s.id, (s.parent, 0usize))).collect();
    let mut rows = HashMap::with_capacity(links.len());
    for s in sessions.iter().filter(|s| s.ended.is_none()) {
        let parent = s.parent.and_then(|p| links.get_mut(&p));
        rows.insert(s.id, own(s, now_ms, parent.is_some()));
        if let Some((_, count)) = parent {
            *count += 1;
        }
    }
    let mut ready: Vec<_> = links.iter().filter_map(|(&id, &(_, count))| (count == 0).then_some(id)).collect();
    while let Some(id) = ready.pop() {
        let Some(parent) = links[&id].0 else { continue };
        if let Some((_, count)) = links.get_mut(&parent) {
            let child = rows[&id];
            rows.get_mut(&parent).unwrap().include(parent, child);
            *count -= 1;
            if *count == 0 {
                ready.push(parent);
            }
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Status;

    #[test]
    fn a_program_at_rest_that_left_work_running_monitors_it() {
        let shown = |state, background: Option<&str>| {
            let status = Some(Status { state, note: String::new(), since_ms: 1 });
            let s = SessionInfo { status, background: background.map(str::to_owned), ..SessionInfo::named(SessionId(1), "a") };
            project(&[s], None)[&SessionId(1)]
        };
        for state in [Activity::Done, Activity::Idle] {
            let shown = shown(state, Some("make"));
            assert_eq!((shown.state, shown.counted()), (Some(State::Monitoring), Some(State::Monitoring)), "it has not finished");
        }
        assert_eq!(shown(Activity::Done, None).state, Some(State::Done));
    }
}
