//! `wait`: until one of the sessions named comes to a state asked for.

use std::time::Duration;

use subline_terminal_core::activity::activity_waited_for;
use subline_terminal_proto::{self as proto, Activity, Exit, SessionInfo};

use super::list::subscribe;
use super::{
    Result, duration, now_ms,
    words::{Opt, options},
};

/// The word for what a session does, or for that it ended.
pub(super) fn word(activity: Option<(Activity, bool)>) -> &'static str {
    activity.map_or("ended", |(a, _)| a.word())
}

/// A session as `wait` and `status --of` print it: its name, its `state` and its note, tabs
/// between them. A tab or a newline in the note is a space, so that the line has three fields.
pub(super) fn row(s: &SessionInfo, state: &str) -> String {
    let note = s.status.as_ref().map_or("", |told| told.note.as_str());
    let note: String = note.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    format!("{}\t{state}\t{note}", s.name)
}

/// When a wait ends: at one of `states`, and with `since` only at a state the session came to
/// at that time or later (the done of the work before is not the one waited for).
struct Waiter {
    states: Vec<String>,
    since: Option<u64>,
}

impl Waiter {
    /// The state the wait ends at for `s`, when it does. What the session does is taken as
    /// [`activity_waited_for`] has it. A state it said counts from when it said it, a guessed
    /// one from the output, the bell or the notification it is guessed from. That it ended
    /// always counts: nothing comes after.
    fn ends_at(&self, s: &SessionInfo, now: u64) -> Option<&'static str> {
        let came = match (&s.ended, &s.status) {
            (Some(_), _) => 0,
            (None, Some(told)) => told.since_ms,
            (None, None) => s.active_ms.max(s.notified_ms),
        };
        let fresh = s.ended.is_some() || self.since.is_none_or(|since| came >= since);
        let state = word(activity_waited_for(s, now));
        (fresh && self.states.iter().any(|asked| asked == state)).then_some(state)
    }
}

const WAITED_FOR: [&str; 6] = ["busy", "idle", "waiting", "done", "error", "ended"];

struct Wait {
    names: Vec<String>,
    waiter: Waiter,
    timeout: Option<Duration>,
}

fn wait_asked(words: &[&str], now: u64) -> Result<Wait> {
    const USAGE: &str = "wait NAME... [--for STATE[,STATE...]] [--next | --since MARK] [--timeout 20m] (states: busy, idle, waiting, done, error, ended, any)";
    let named = words.iter().take_while(|w| !w.starts_with("--")).count();
    let (names, rest) = words.split_at(named);
    const SPEC: &[Opt] = &[Opt::flag(&["--next"]), Opt::value(&["--since"]), Opt::value(&["--for"]), Opt::value(&["--timeout"])];
    let o = options(rest, SPEC).filter(|o| o.rest.is_empty() && !(o.has("--next") && o.has("--since"))).ok_or(USAGE)?;
    // Without states, all but busy: the session came to a stop, for whatever reason.
    let states: Vec<&str> = match o.value("--for") {
        Some("any") => WAITED_FOR.to_vec(),
        Some(states) => states.split(',').collect(),
        None => WAITED_FOR.into_iter().filter(|s| *s != "busy").collect(),
    };
    if let Some(other) = states.iter().find(|s| !WAITED_FOR.contains(s)) {
        return Err(format!("not a state: {other} ({})", WAITED_FOR.join(", ")).into());
    }
    let since = match o.value("--since") {
        Some(mark) => Some(mark.parse().map_err(|_| format!("not a mark: {mark} (what `send --mark` printed)"))?),
        None => o.has("--next").then_some(now),
    };
    let timeout = o.value("--timeout").map(|t| duration(t).ok_or_else(|| format!("not a time: {t} (20m, 90s, 2h)"))).transpose()?;
    if names.is_empty() {
        return Err(USAGE.into());
    }
    Ok(Wait {
        names: names.iter().map(|n| n.to_string()).collect(),
        waiter: Waiter { states: states.into_iter().map(str::to_owned).collect(), since },
        timeout,
    })
}

/// Waits until one of the sessions named is in one of the states asked for, prints its line
/// ([`row`]) and gives 0; 2 when the time runs out first. Of several that are, the one named
/// first. A guess that only the clock changes is looked at again each second. A session gone
/// from the list has ended.
pub fn wait(words: &[&str]) -> Result<i32> {
    let Wait { names, waiter, timeout } = wait_asked(words, now_ms())?;
    let until = timeout.map(|t| std::time::Instant::now() + t);
    let (lists, heard) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // Until the wait is over and no longer hears.
        if subscribe(|list| lists.send(Some(list)).err()).is_none() {
            let _ = lists.send(None);
        }
    });
    let mut known: Vec<Option<SessionInfo>> = vec![None; names.len()];
    loop {
        match heard.recv_timeout(Duration::from_secs(1)) {
            Ok(Some(list)) => {
                for (name, known) in names.iter().zip(&mut known) {
                    match (list.iter().find(|s| s.name == *name), known.take()) {
                        (Some(s), _) => *known = Some(s.clone()),
                        (None, None) => return Err(format!("no session {name}").into()),
                        (None, Some(s)) => *known = Some(SessionInfo { ended: s.ended.or(Some(Exit { code: None })), ..s }),
                    }
                }
            }
            Ok(None) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Err("no daemon".into()),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        }
        let now = now_ms();
        if let Some((s, state)) = known.iter().flatten().find_map(|s| Some((s, waiter.ends_at(s, now)?))) {
            println!("{}", row(s, state));
            if let Ok(mut daemon) = super::connect() {
                super::read(&mut daemon, proto::Target::Id(s.id));
            }
            return Ok(0);
        }
        if until.is_some_and(|until| std::time::Instant::now() >= until) {
            return Ok(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    use crate::cli::fixtures::*;
    use proto::Status;
    use subline_terminal_core::activity::activity;

    #[test]
    fn a_wait_is_asked_of_several_sessions_for_states_and_from_a_time() {
        let asked =
            |words: &[&str]| wait_asked(words, 7).map(|w| (w.names.join(" "), w.waiter.states.join(" "), w.waiter.since, w.timeout)).map_err(|e| e.to_string());
        assert_eq!(
            asked(&["s", "--for", "done,waiting", "--next", "--timeout", "20m"]),
            Ok(("s".into(), "done waiting".into(), Some(7), Some(Duration::from_secs(1200))))
        );
        assert_eq!(asked(&["a", "b c", "--since", "1234", "--for", "ended"]), Ok(("a b c".into(), "ended".into(), Some(1234), None)));
        assert_eq!(asked(&["s", "--timeout", "90", "--for", "ended"]).map(|a| a.3), Ok(Some(Duration::from_secs(90))));
        assert!(asked(&["s", "--for", "asleep"]).unwrap_err().contains("not a state: asleep"));
        assert!(asked(&["s", "--for", "done", "--timeout", "soon"]).unwrap_err().contains("not a time"));
        assert!(asked(&["s", "--for", "done", "--since", "soon"]).unwrap_err().contains("not a mark: soon"));
        assert!(asked(&["s", "--for", "done", "--next", "--since", "3"]).is_err(), "one time to count from");
        assert!(asked(&["s", "--for", "done", "later"]).is_err(), "the names come first");
        let twice = asked(&["s", "--for", "done", "--timeout", "1s", "--for", "idle", "--timeout", "2s", "--next", "--next"]);
        assert_eq!(twice, Ok(("s".into(), "done".into(), Some(7), Some(Duration::from_secs(1)))), "the first of each kept");
        let states = |words: &[&str]| asked(words).map(|a| a.1);
        assert_eq!(states(&["s"]), Ok("idle waiting done error ended".into()), "without states, whatever it stops at");
        assert_eq!(states(&["s", "--for", "any"]), Ok("busy idle waiting done error ended".into()));
        assert!(asked(&["--for", "done"]).is_err() && asked(&[]).is_err());
    }

    #[test]
    fn a_wait_ends_at_a_state_asked_for_and_from_a_time_only_at_one_come_to_since() {
        let dir = PathBuf::from("/r");
        let told = |state, since_ms| SessionInfo { status: Some(Status { state, note: String::new(), since_ms }), ..session(1, &dir, Some("agent"), None) };
        let wrote = |active_ms, notified_ms| SessionInfo { active_ms, notified_ms, ..session(1, &dir, Some("agent"), None) };
        let ended = SessionInfo { ended: Some(Exit { code: Some(0) }), ..told(Activity::Done, 10) };
        let waits = |states: &[&str], since| Waiter { states: states.iter().map(|s| s.to_string()).collect(), since };
        let now = 100_000;

        let plain = waits(&["done", "idle"], None);
        assert_eq!((plain.ends_at(&told(Activity::Busy, 10), now), plain.ends_at(&told(Activity::Done, 10), now)), (None, Some("done")));
        // A session started with a program has none in front of a shell.
        let alone = |active_ms| SessionInfo { program: None, ..wrote(active_ms, 0) };
        assert_eq!(plain.ends_at(&alone(99_000), now), None, "it has just written: not at rest, though nothing is in front of a shell");
        assert_eq!(plain.ends_at(&alone(90_000), now), Some("idle"), "quiet since");

        let since = waits(&["done", "idle", "waiting", "ended"], Some(50_000));
        assert_eq!(since.ends_at(&told(Activity::Done, 49_999), now), None, "the done of the work before");
        assert_eq!(since.ends_at(&told(Activity::Done, 50_000), now), Some("done"), "one told since, though no busy was seen between");
        assert_eq!(since.ends_at(&told(Activity::Busy, 60_000), now), None, "not a state asked for");
        assert_eq!(since.ends_at(&wrote(40_000, 0), now), None, "at rest since before: it has not taken the text yet");
        assert_eq!(since.ends_at(&alone(40_000), now), None);
        assert_eq!(since.ends_at(&wrote(99_000, 0), now), None, "it writes: busy by its output");
        assert_eq!(since.ends_at(&wrote(60_000, 0), now), Some("idle"), "it wrote since and went quiet");
        assert_eq!(since.ends_at(&alone(60_000), now), Some("idle"));
        assert_eq!(since.ends_at(&wrote(40_000, 60_000), now), Some("waiting"), "it rang since");
        assert_eq!(since.ends_at(&ended, now), Some("ended"), "one that ended does nothing more");
        assert_eq!(waits(&["done"], Some(50_000)).ends_at(&ended, now), None, "ended was not asked for");
    }

    #[test]
    fn a_session_is_printed_as_its_name_its_state_and_its_note() {
        let dir = PathBuf::from("/r");
        let told = SessionInfo {
            status: Some(Status { state: Activity::Done, note: "3 files\tand\nmore".into(), since_ms: 0 }),
            ..session(1, &dir, Some("agent"), None)
        };
        assert_eq!(row(&told, "done"), "s1\tdone\t3 files and more", "three fields, whatever the note has");
        assert_eq!(row(&session(2, &dir, Some("agent"), None), "idle"), "s2\tidle\t", "no note");
        assert_eq!(word(activity(&SessionInfo { ended: Some(Exit { code: None }), ..told }, 100_000)), "ended");
    }
}
