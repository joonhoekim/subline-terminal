//! What a session does, for the lists that show it and the commands that tell it: what its
//! program said (`subline-terminal status`), else what its terminal shows of it.

use std::collections::HashMap;

pub use subline_terminal_proto::activity::{BUSY_MS, RANG_MS};
use subline_terminal_proto::activity::{Motion, State, TextTint, agent, project};
use subline_terminal_proto::{Activity, Color, Progress, ProgressKind, SessionId, SessionInfo};

use crate::{
    palette::{Palette, Rgb, contrast},
    tui,
};

/// The same ramps serve the cell grid, the settings samples and shaped labels.
/// Keep a waiting session warm even as its words brighten.
pub(crate) fn text_rgb(tint: TextTint, state: State, base: Rgb, palette: &Palette) -> Rgb {
    let mix = |a: Rgb, b: Rgb, t: f32| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
    let (accent, secondary, peak) = if state == State::Waiting {
        let gold = palette.rgb(tui::YELLOW);
        (mix(gold, palette.rgb(tui::RED), 0.8), mix(gold, palette.foreground, 0.65), palette.foreground)
    } else {
        let peak = if base == palette.foreground { palette.rgb(tui::ACCENT) } else { palette.foreground };
        (palette.rgb(Color::Indexed(14)), palette.rgb(Color::Indexed(13)), peak)
    };
    let c = mix(mix(base, accent, tint.accent), secondary, tint.secondary);
    let c = mix(c, peak, tint.peak);
    let lift = (3.5 - contrast(c, palette.background)).clamp(0.0, 2.5) / 3.0;
    mix(c, palette.foreground, lift)
}

pub(crate) fn text_colour(frame: Motion, state: State, start: usize, width: usize, total: usize, base: Color, palette: &Palette) -> Color {
    let tint = frame.tint(state, start, width, total);
    if tint == TextTint::default() {
        return base;
    }
    let [r, g, b] = subline_terminal_surface::palette::byte(text_rgb(tint, state, palette.rgb(base), palette));
    Color::Rgb(r, g, b)
}

/// Sample once for both halves of a wide character, after fitting the line.
pub(crate) fn tint_cells(cells: &mut [subline_terminal_proto::Cell], frame: Motion, state: State, palette: &Palette) {
    let total = cells.len();
    let mut start = 0;
    while start < total {
        let cell = &cells[start];
        let wide = cell.flags & subline_terminal_proto::flags::WIDE != 0 && start + 1 < total;
        let width = 1 + usize::from(wide);
        let ink = text_colour(frame, state, start, width, total, cell.fg, palette);
        for c in &mut cells[start..start + width] {
            c.fg = ink;
        }
        start += width;
    }
}

/// It said what it does, or runs a program known to work on its own.
pub fn at_work(s: &SessionInfo) -> bool {
    s.ended.is_none() && (s.status.is_some() || s.program.as_deref().is_some_and(agent))
}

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
        _ if s.notified_ms > 0 && s.notified_ms.saturating_add(RANG_MS) >= s.active_ms => Rule::Rang,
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

pub(crate) fn mark(state: State) -> Option<(&'static str, Color)> {
    Some(match state {
        State::Working => ("▸", tui::ACCENT),
        State::Monitoring => ("◉", tui::ACCENT),
        State::Waiting => ("?", tui::YELLOW),
        State::Done => ("✓", tui::GREEN),
        State::Error => ("✕", tui::RED),
        State::Idle => return None,
    })
}

/// The mark on a row or pane and, for an inherited state, the session it comes from.
pub(crate) struct Indicator {
    pub(crate) state: State,
    pub(crate) own: Option<State>,
    pub(crate) mark: &'static str,
    pub(crate) colour: Color,
    pub(crate) source: Option<String>,
}

impl Indicator {
    pub(crate) fn note<'a>(&'a self, session: &'a SessionInfo) -> Option<&'a str> {
        self.source.as_deref().or_else(|| session.status.as_ref().map(|s| s.note.as_str()).filter(|n| !n.is_empty()))
    }
}

/// Project the whole tree before filtering or folding it. Only guesses that need no clock
/// can stay on screen until the next list arrives.
pub(crate) fn indicators(sessions: &[SessionInfo]) -> HashMap<SessionId, Indicator> {
    let names: HashMap<_, _> = sessions.iter().map(|s| (s.id, s.name.as_str())).collect();
    project(sessions, None)
        .into_iter()
        .filter_map(|(id, display)| {
            let state = display.state?;
            let (mark, colour) = mark(state)?;
            let source = (display.source != id).then(|| format!("← {}", names[&display.source]));
            Some((id, Indicator { state, own: display.counted(), mark, colour, source }))
        })
        .collect()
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
            permissions: Vec::new(),
            taken_ms: None,
            background: None,
            muted: false,
            out_of_memory: false,
        }
    }

    #[test]
    fn a_single_row_shows_what_was_said_and_of_guesses_only_waiting() {
        let shown = |s: &SessionInfo| indicators(std::slice::from_ref(s)).get(&s.id).map(|i| (i.state, i.mark));
        let dir = PathBuf::from("/r");
        let said = |state| shown(&session(1, &dir, Some("claude"), Some(state))).map(|(_, mark)| mark);
        assert_eq!([said(Activity::Busy), said(Activity::Waiting), said(Activity::Done), said(Activity::Error)], [Some("▸"), Some("?"), Some("✓"), Some("✕")]);
        assert_eq!(said(Activity::Idle), None);
        let quiet = session(1, &dir, Some("codex"), None);
        assert_eq!(shown(&SessionInfo { active_ms: 5000, ..quiet.clone() }), None, "writing or quiet is not told apart without a clock");
        assert_eq!(shown(&SessionInfo { active_ms: 5000, notified_ms: 5200, ..quiet.clone() }).map(|(a, _)| a), Some(State::Waiting), "it rang last");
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
