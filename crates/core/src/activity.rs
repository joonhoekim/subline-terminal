//! What a session does, for the lists that show it and the commands that tell it: what its
//! program said (`subline-terminal status`), else what its terminal shows of it.

use subline_terminal_proto::{Activity, Progress, ProgressKind, SessionInfo};

/// Programs taken as at work when they say nothing themselves (agents) \[잠정\]; not `node`,
/// which most things are.
const AT_WORK: &[&str] = &["claude", "codex", "gemini", "aider", "opencode"];

/// It said what it does, or runs a program known to work on its own.
pub fn at_work(s: &SessionInfo) -> bool {
    s.ended.is_none() && (s.status.is_some() || s.program.as_deref().is_some_and(|p| AT_WORK.contains(&p)))
}

/// Output this recent is a program at work \[잠정\].
pub const BUSY_MS: u64 = 3000;
/// A bell or notification at most this long before the last output is still the last thing it
/// did: a program draws its question, then rings.
pub const RANG_MS: u64 = 1500;

/// What it does, as it said, else as its terminal shows: a program writing is busy, one that
/// rang or asked for a notification since it last wrote waits, any other idle (as is the shell
/// at its prompt). Whether it said; none once ended.
pub fn activity(s: &SessionInfo, now: u64) -> Option<(Activity, bool)> {
    told_or_guessed(s, now, false)
}

/// As [`activity`], for a command that waits for the session to come to rest: the guess is
/// that of a program whatever is in front. A shell is still in front when it has written back
/// a command typed into it and not started it yet, and one that has just started is in front
/// before its prompt: neither rests until it has been quiet.
pub fn activity_waited_for(s: &SessionInfo, now: u64) -> Option<(Activity, bool)> {
    told_or_guessed(s, now, true)
}

fn told_or_guessed(s: &SessionInfo, now: u64, waited_for: bool) -> Option<(Activity, bool)> {
    match rule(s, now, waited_for) {
        Rule::Ended => None,
        Rule::Told => s.status.as_ref().map(|st| (st.state, true)),
        Rule::Shell | Rule::Quiet => Some((Activity::Idle, false)),
        Rule::Rang => Some((Activity::Waiting, false)),
        Rule::Wrote => Some((Activity::Busy, false)),
    }
}

/// The rule by which [`activity`] (`waited_for` false) or [`activity_waited_for`] (true) has
/// what a session does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    Ended,
    /// Its program said it.
    Told,
    /// Guessed idle: no program in front (a shell at its prompt).
    Shell,
    /// Guessed waiting: it rang or asked for a notification at most [`RANG_MS`] before its last
    /// output.
    Rang,
    /// Guessed busy: it wrote less than [`BUSY_MS`] ago.
    Wrote,
    /// Guessed idle: it has been quiet since.
    Quiet,
}

pub fn rule(s: &SessionInfo, now: u64, waited_for: bool) -> Rule {
    match () {
        _ if s.ended.is_some() => Rule::Ended,
        _ if s.status.is_some() => Rule::Told,
        _ if !waited_for && s.program.is_none() => Rule::Shell,
        _ if s.notified_ms > 0 && s.notified_ms + RANG_MS >= s.active_ms => Rule::Rang,
        _ if now.saturating_sub(s.active_ms) < BUSY_MS => Rule::Wrote,
        _ => Rule::Quiet,
    }
}

/// When a session came to what it does, as a wait counts it against a mark: a state its program
/// said from when it said it, a guessed one from the output, the bell or the notification it is
/// guessed from.
pub fn came_ms(s: &SessionInfo) -> u64 {
    s.status.as_ref().map_or(s.active_ms.max(s.notified_ms), |told| told.since_ms)
}

/// What a list of sessions shows of what one does: what its program said unless that is idle,
/// and of what is guessed only waiting, which no clock changes. With its mark, a cell wide.
pub(crate) fn shown(s: &SessionInfo) -> Option<(Activity, &'static str)> {
    let state = match &s.status {
        _ if s.ended.is_some() => return None,
        Some(said) => said.state,
        None if s.program.is_some() && s.notified_ms > 0 && s.notified_ms + RANG_MS >= s.active_ms => Activity::Waiting,
        None => return None,
    };
    let mark = match state {
        Activity::Idle => return None,
        Activity::Busy => "▸",
        Activity::Waiting => "?",
        Activity::Done => "✓",
        Activity::Error => "✕",
    };
    Some((state, mark))
}

/// Its program said its last lines before the state it told last changed: they are of the work
/// before.
pub(crate) fn said_before_change(s: &SessionInfo) -> bool {
    s.said_ms.zip(s.told).is_some_and(|(said, told)| said < told.changed_ms)
}

/// How far a program says it has come, in a few cells: `40%`, `✕ 40%`, `‖ 40%`, `…`.
pub(crate) fn progress_text(p: Progress) -> String {
    match p.kind {
        ProgressKind::Normal => format!("{}%", p.percent),
        ProgressKind::Error if p.percent == 0 => "✕".into(),
        ProgressKind::Error => format!("✕ {}%", p.percent),
        ProgressKind::Indeterminate => "…".into(),
        ProgressKind::Paused => format!("‖ {}%", p.percent),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use subline_terminal_proto::{Exit, SessionId, Status};

    use super::*;

    fn session(id: u64, cwd: &Path, program: Option<&str>, status: Option<Activity>) -> SessionInfo {
        SessionInfo {
            name: format!("s{id}"),
            title: String::new(),
            attached: 0,
            ended: None,
            active_ms: 0,
            used_ms: 0,
            unseen: false,
            bell: false,
            cwd: Some(cwd.to_string_lossy().into_owned()),
            program: program.map(str::to_owned),
            id: SessionId(id),
            status: status.map(|state| Status { state, note: String::new(), since_ms: 0 }),
            notified_ms: 0,
            progress: None,
            parent: None,
            tail: Vec::new(),
            folded: false,
            pid: None,
            dir: None,
            said_ms: None,
            told: None,
            hook_ms: None,
            agents: Vec::new(),
            locks: Vec::new(),
        }
    }

    #[test]
    fn a_list_shows_what_was_said_and_of_guesses_only_waiting() {
        let dir = PathBuf::from("/r");
        let said = |state| shown(&session(1, &dir, Some("claude"), Some(state))).map(|(_, mark)| mark);
        assert_eq!([said(Activity::Busy), said(Activity::Waiting), said(Activity::Done), said(Activity::Error)], [Some("▸"), Some("?"), Some("✓"), Some("✕")]);
        assert_eq!(said(Activity::Idle), None);
        let quiet = session(1, &dir, Some("codex"), None);
        assert_eq!(shown(&SessionInfo { active_ms: 5000, ..quiet.clone() }), None, "writing or quiet is not told apart without a clock");
        assert_eq!(shown(&SessionInfo { active_ms: 5000, notified_ms: 5200, ..quiet.clone() }).map(|(a, _)| a), Some(Activity::Waiting), "it rang last");
        assert_eq!(shown(&SessionInfo { active_ms: 5000, notified_ms: 5200, program: None, ..quiet.clone() }), None, "the shell rang");
        assert_eq!(shown(&SessionInfo { ended: Some(Exit { code: Some(0) }), ..session(1, &dir, Some("claude"), Some(Activity::Busy)) }), None);
    }

    #[test]
    fn what_a_program_does_is_guessed_from_its_terminal_when_it_says_nothing() {
        let dir = PathBuf::from("/r");
        let at = |program: Option<&str>, active_ms, notified_ms| SessionInfo { active_ms, notified_ms, ..session(1, &dir, program, None) };
        let now = 100_000;
        assert_eq!(activity(&at(None, now, 0), now), Some((Activity::Idle, false)), "the shell at its prompt");
        assert_eq!(activity_waited_for(&at(None, now, 0), now), Some((Activity::Busy, false)), "waited for, it rests once it is quiet");
        assert_eq!(activity_waited_for(&at(None, now - 10_000, 0), now), Some((Activity::Idle, false)));
        assert_eq!(activity_waited_for(&session(1, &dir, None, Some(Activity::Done)), now), Some((Activity::Done, true)), "what it said, as it said it");
        assert_eq!(activity(&at(Some("codex"), now - 1000, 0), now), Some((Activity::Busy, false)), "writing");
        assert_eq!(activity(&at(Some("codex"), now - 10_000, 0), now), Some((Activity::Idle, false)), "quiet");
        assert_eq!(activity(&at(Some("codex"), now - 10_000, now - 10_500), now), Some((Activity::Waiting, false)), "rang after its question");
        assert_eq!(activity(&at(Some("codex"), now - 1000, now - 10_000), now), Some((Activity::Busy, false)), "wrote since it rang");
        let told = session(1, &dir, Some("codex"), Some(Activity::Idle));
        assert_eq!(activity(&SessionInfo { active_ms: now, ..told }, now), Some((Activity::Idle, true)), "what it said wins");
    }
}
