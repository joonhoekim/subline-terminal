//! `wait`: until one of the sessions named, or all of them, come to a state asked for; and
//! `wait NAME --taken`: until its program took what was typed.

use std::{io::Write, time::Duration};

use subline_terminal_core::activity::{activity_waited_for, came_ms};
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
/// between them; of one ended, its program's exit code in place of the note, when it gave one.
/// A tab or a newline in the note is a space, so that the line has three fields.
pub(super) fn row(s: &SessionInfo, state: &str) -> String {
    let note = match (state, s.ended) {
        ("ended", Some(exit)) => exit.code.map(|code| code.to_string()).unwrap_or_default(),
        _ => s.status.as_ref().map_or("", |told| told.note.as_str()).chars().map(|c| if c.is_control() { ' ' } else { c }).collect(),
    };
    format!("{}\t{state}\t{note}", s.name)
}

/// When a wait ends: once one of the sessions is at one of `states`, and with `all` once all
/// are at the same time. With `since` only a state a session came to at that time or later
/// counts (the done of the work before is not the one waited for).
struct Waiter {
    states: Vec<String>,
    since: Option<u64>,
    all: bool,
}

impl Waiter {
    /// The state `s` is at, when it is one asked for that counts.
    fn at(&self, s: &SessionInfo, now: u64) -> Option<&'static str> {
        self.counted(s, now).filter(|state| self.asked(state))
    }

    /// Whether `s` ends a wait for all by itself: it needs the one who waits, or does nothing
    /// more, and no state asked for says so.
    fn stops(&self, s: &SessionInfo, now: u64) -> bool {
        self.counted(s, now).is_some_and(|state| STOPS.contains(&state) && !self.asked(state))
    }

    fn asked(&self, state: &str) -> bool {
        self.states.iter().any(|asked| asked == state)
    }

    /// The state of `s`, when it came to it in time to count ([`came_ms`]). What the session
    /// does is taken as [`activity_waited_for`] has it. That it ended always counts: nothing
    /// comes after.
    fn counted(&self, s: &SessionInfo, now: u64) -> Option<&'static str> {
        let fresh = s.ended.is_some() || self.since.is_none_or(|since| came_ms(s) >= since);
        fresh.then(|| word(activity_waited_for(s, now)))
    }

    /// Whether the wait for `sessions` is over.
    fn over(&self, sessions: &[SessionInfo], now: u64) -> bool {
        match self.all {
            false => sessions.iter().any(|s| self.at(s, now).is_some()),
            true => sessions.iter().all(|s| self.at(s, now).is_some()) || sessions.iter().any(|s| self.stops(s, now)),
        }
    }

    /// What is printed of `sessions` at the end: a line ([`row`]) for each that is at a state
    /// asked for, so that one does not hide another, and with `all` for every one.
    fn rows(&self, sessions: &[SessionInfo], now: u64) -> String {
        let state = |s| if self.all { Some(word(activity_waited_for(s, now))) } else { self.at(s, now) };
        sessions.iter().filter_map(|s| Some(row(s, state(s)?) + "\n")).collect()
    }
}

/// Brings what is `known` of the sessions `names` up to the `list` that came: at the first by
/// their names, after it by their ids, as a session may be renamed. One gone from the list has
/// ended, and so has one whose program was replaced by another ([`SessionInfo::pid`]): it is
/// kept as it was, and what the new program does is not looked at. The error is that there is
/// none of a name.
fn follow(known: &mut Vec<SessionInfo>, names: &[String], list: &[SessionInfo]) -> Result<()> {
    if known.is_empty() {
        let named = |name: &String| super::find(list, name).cloned();
        *known = names.iter().map(named).collect::<std::result::Result<_, _>>()?;
        return Ok(());
    }
    for s in known {
        match list.iter().find(|now| now.id == s.id) {
            Some(now) if now.pid.is_none() || now.pid == s.pid => *s = now.clone(),
            _ => s.ended = s.ended.or(Some(Exit { code: None })),
        }
    }
    Ok(())
}

const WAITED_FOR: [&str; 6] = ["busy", "idle", "waiting", "done", "error", "ended"];
/// The states a wait for all ends at with no states given.
const AT_REST: [&str; 2] = ["idle", "done"];
/// The states of one session that end a wait for all.
const STOPS: [&str; 3] = ["waiting", "error", "ended"];

struct Wait {
    names: Vec<String>,
    waiter: Waiter,
    timeout: Option<Duration>,
    /// It ends as the first program that ended did.
    exit_code: bool,
}

/// What `wait` ends with when the time runs out first, as `timeout` does.
const TIMED_OUT: i32 = 124;

fn wait_asked(words: &[&str], now: u64) -> Result<Wait> {
    let named = words.iter().take_while(|w| !w.starts_with("--")).count();
    let (names, rest) = words.split_at(named);
    const SPEC: &[Opt] = &[
        Opt::flag(&["--all"]),
        Opt::flag(&["--next"]),
        Opt::value(&["--since"]),
        Opt::value(&["--for"]),
        Opt::value(&["--timeout"]),
        Opt::flag(&["--exit-code"]),
    ];
    let o = options(rest, SPEC).filter(|o| o.rest.is_empty() && !(o.has("--next") && o.has("--since"))).ok_or_else(|| super::Usage(String::new()))?;
    let all = o.has("--all");
    // Without states, all but busy: the session came to a stop, for whatever reason.
    let states: Vec<&str> = match o.value("--for") {
        Some("any") => WAITED_FOR.to_vec(),
        Some(states) => states.split(',').collect(),
        None if all => AT_REST.to_vec(),
        None => WAITED_FOR.into_iter().filter(|s| *s != "busy").collect(),
    };
    if let Some(other) = states.iter().find(|s| !WAITED_FOR.contains(s)) {
        return super::usage(format!("not a state: {other} ({})", WAITED_FOR.join(", ")));
    }
    let since = match o.value("--since") {
        Some(mark) => Some(mark.parse().map_err(|_| super::Usage(format!("not a mark: {mark} (what `send --mark` printed)")))?),
        None => o.has("--next").then_some(now),
    };
    let timeout = o.value("--timeout").map(|t| duration(t).ok_or_else(|| super::Usage(format!("not a time: {t} (20m, 90s, 9m30s, 2h)")))).transpose()?;
    if names.is_empty() {
        return super::usage("");
    }
    Ok(Wait {
        names: names.iter().map(|n| n.to_string()).collect(),
        waiter: Waiter { states: states.into_iter().map(str::to_owned).collect(), since, all },
        timeout,
        exit_code: o.has("--exit-code"),
    })
}

/// How long a program no hook has told of yet is given to be told of: Codex starts its hooks
/// only with the first prompt.
const TOLD_WITHIN: Duration = Duration::from_secs(5);

/// `wait NAME --taken --since MARK [--timeout DUR]`.
#[derive(Debug, PartialEq)]
struct Taken<'a> {
    name: &'a str,
    since: u64,
    timeout: Option<Duration>,
}

/// The words of a wait for a prompt taken; none when they ask for a state.
fn taken_asked<'a>(words: &'a [&'a str]) -> Option<Result<Taken<'a>>> {
    let [name, rest @ ..] = words else { return None };
    if name.starts_with("--") || !words.contains(&"--taken") {
        return None;
    }
    const SPEC: &[Opt] = &[Opt::flag(&["--taken"]), Opt::value(&["--since"]), Opt::value(&["--timeout"])];
    const FORM: &str = "wait NAME --taken --since MARK [--timeout 1m], of one session and with nothing else";
    let Some(o) = options(rest, SPEC).filter(|o| o.rest.is_empty() && o.has("--since")) else { return Some(super::usage(FORM)) };
    let since = o.value("--since").unwrap_or_default();
    let Ok(since) = since.parse() else { return Some(super::usage(format!("not a mark: {since} (what `send --mark` printed)"))) };
    let timeout = match o.value("--timeout").map(|t| duration(t).ok_or(t)) {
        Some(Err(t)) => return Some(super::usage(format!("not a time: {t} (20m, 90s, 9m30s, 2h)"))),
        given => given.and_then(std::result::Result::ok),
    };
    Some(Ok(Taken { name, since, timeout }))
}

/// Whether the program of `s` took a prompt at `since` or later: that it cannot is the error,
/// and so is that nothing tells once it is `late` to begin to.
fn taken(s: &SessionInfo, since: u64, late: bool) -> Result<bool> {
    match s.taken_ms {
        Some(at) if at >= since => Ok(true),
        _ if s.ended.is_some() => Err(format!("{} ended, and is not known to have taken it", s.name).into()),
        None if late => {
            let program = s.program.as_deref().unwrap_or("the shell");
            Err(format!("cannot be confirmed: no hook tells what {program} in {} takes (hook NAME --check)", s.name).into())
        }
        _ => Ok(false),
    }
}

/// Waits until the program took what was typed at the mark: its line with `taken`, and 0.
fn wait_taken(asked: &Taken) -> Result<i32> {
    let start = std::time::Instant::now();
    let names = [asked.name.to_owned()];
    let mut known = Vec::new();
    let over = each_list(Duration::from_millis(200), |list| {
        if let Some(list) = list {
            follow(&mut known, &names, &list)?;
        }
        let Some(s) = known.first() else { return Ok(None) };
        let late = asked.timeout.is_some_and(|t| start.elapsed() >= t);
        if taken(s, asked.since, late || start.elapsed() >= TOLD_WITHIN)? {
            let _ = writeln!(std::io::stdout(), "{}\ttaken\t", s.name);
            return Ok(Some(0));
        }
        Ok(late.then_some(TIMED_OUT))
    })?;
    Ok(over)
}

/// Gives `each` every list of the sessions as it comes, and nothing when none came for
/// `apart`, until it returns something.
fn each_list<T>(apart: Duration, mut each: impl FnMut(Option<Vec<SessionInfo>>) -> Result<Option<T>>) -> Result<T> {
    let (lists, heard) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // Until the wait is over and no longer hears.
        if subscribe(|list| lists.send(Some(list)).err()).is_none() {
            let _ = lists.send(None);
        }
    });
    loop {
        let list = match heard.recv_timeout(apart) {
            Ok(Some(list)) => Some(list),
            Ok(None) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Err(super::no_daemon()),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
        };
        if let Some(t) = each(list)? {
            return Ok(t);
        }
    }
}

/// The code `wait --exit-code` ends with: that of the first of `sessions` whose program ended,
/// 1 when it gave none (it was killed or replaced); 0 when none ended.
fn exit_code(sessions: &[&SessionInfo]) -> i32 {
    sessions.iter().find_map(|s| s.ended).map_or(0, |exit| exit.code.unwrap_or(1))
}

/// Waits until one of the sessions named is at one of the states asked for, or with `--all`
/// until all are or one stops, prints their lines ([`Waiter::rows`]) and gives 0, or with
/// `--exit-code` [`exit_code`]; [`TIMED_OUT`] when the time runs out first, for which only
/// `--all` prints them. A guess that only the clock changes is looked at again each second.
pub fn wait(words: &[&str]) -> Result<i32> {
    if let Some(asked) = taken_asked(words) {
        return wait_taken(&asked?);
    }
    let Wait { names, waiter, timeout, exit_code: exits } = wait_asked(words, now_ms())?;
    let until = timeout.map(|t| std::time::Instant::now() + t);
    let mut known = Vec::new();
    each_list(Duration::from_secs(1), |list| {
        if let Some(list) = list {
            follow(&mut known, &names, &list)?;
        }
        let now = now_ms();
        let over = !known.is_empty() && waiter.over(&known, now);
        let late = !over && until.is_some_and(|until| std::time::Instant::now() >= until);
        let told: Vec<&SessionInfo> = known.iter().filter(|s| waiter.at(s, now).is_some() || waiter.stops(s, now)).collect();
        if over || (late && waiter.all) {
            // One that reads the first line only may have closed the pipe: that is no failure.
            let _ = std::io::stdout().write_all(waiter.rows(&known, now).as_bytes());
            if !told.is_empty()
                && let Ok(mut daemon) = super::connect()
            {
                told.iter().for_each(|s| super::read(&mut daemon, proto::Target::Id(s.id)));
            }
        }
        Ok(match () {
            () if over => Some(if exits { exit_code(&told) } else { 0 }),
            () if late => Some(TIMED_OUT),
            () => None,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    use crate::cli::fixtures::*;
    use proto::Status;
    use subline_terminal_core::activity::activity;

    #[test]
    fn a_wait_for_a_prompt_taken_is_asked_of_one_session_from_a_mark() {
        let asked = |words: &[&str]| taken_asked(words).map(|t| t.map(|t| (t.name.to_owned(), t.since, t.timeout)).map_err(|e| e.to_string()));
        assert_eq!(asked(&["w", "--taken", "--since", "12", "--timeout", "1m"]), Some(Ok(("w".into(), 12, Some(Duration::from_secs(60))))));
        assert_eq!(asked(&["w", "--since", "12"]), None, "a wait for a state");
        for wrong in [&["w", "--taken"][..], &["w", "x", "--taken", "--since", "1"], &["w", "--taken", "--since", "1", "--for", "done"]] {
            assert!(asked(wrong).unwrap().is_err(), "{wrong:?}");
        }
        assert!(asked(&["w", "--taken", "--since", "soon"]).unwrap().unwrap_err().contains("not a mark"));
    }

    #[test]
    fn a_prompt_is_taken_when_a_hook_told_of_one_since_and_not_guessed_without_a_hook() {
        let at = |taken_ms| SessionInfo { taken_ms, ..session(1, Path::new("/"), Some("claude"), None) };
        assert!(taken(&at(Some(10)), 10, true).unwrap());
        assert!(!taken(&at(Some(9)), 10, true).unwrap(), "the prompt before");
        assert!(!taken(&at(None), 10, false).unwrap(), "its hook may yet tell");
        assert!(taken(&at(None), 10, true).unwrap_err().to_string().starts_with("cannot be confirmed"));
        let ended = |taken_ms| SessionInfo { ended: Some(Exit { code: Some(0) }), ..at(taken_ms) };
        assert!(taken(&ended(Some(9)), 10, false).unwrap_err().to_string().contains("ended"));
        assert!(taken(&ended(Some(11)), 10, false).unwrap(), "it took it first");
    }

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
        assert_eq!(states(&["s", "--all"]), Ok("idle done".into()), "at rest");
        assert_eq!(states(&["s", "--all", "--for", "any"]), Ok("busy idle waiting done error ended".into()));
        assert!(wait_asked(&["s", "--all"], 7).unwrap().waiter.all && !wait_asked(&["s"], 7).unwrap().waiter.all);
        assert!(asked(&["--all", "s"]).is_err(), "the names come first");
    }

    #[test]
    fn a_wait_ends_at_a_state_asked_for_and_from_a_time_only_at_one_come_to_since() {
        let dir = PathBuf::from("/r");
        let told = |state, since_ms| SessionInfo { status: Some(Status { state, note: String::new(), since_ms }), ..session(1, &dir, Some("agent"), None) };
        let wrote = |active_ms, notified_ms| SessionInfo { active_ms, notified_ms, ..session(1, &dir, Some("agent"), None) };
        let ended = SessionInfo { ended: Some(Exit { code: Some(0) }), ..told(Activity::Done, 10) };
        let waits = |states: &[&str], since| Waiter { states: states.iter().map(|s| s.to_string()).collect(), since, all: false };
        let now = 100_000;

        let plain = waits(&["done", "idle"], None);
        assert_eq!((plain.at(&told(Activity::Busy, 10), now), plain.at(&told(Activity::Done, 10), now)), (None, Some("done")));
        // A session started with a program has none in front of a shell.
        let alone = |active_ms| SessionInfo { program: None, ..wrote(active_ms, 0) };
        assert_eq!(plain.at(&alone(99_000), now), None, "it has just written: not at rest, though nothing is in front of a shell");
        assert_eq!(plain.at(&alone(90_000), now), Some("idle"), "quiet since");

        let since = waits(&["done", "idle", "waiting", "ended"], Some(50_000));
        assert_eq!(since.at(&told(Activity::Done, 49_999), now), None, "the done of the work before");
        assert_eq!(since.at(&told(Activity::Done, 50_000), now), Some("done"), "one told since, though no busy was seen between");
        assert_eq!(since.at(&told(Activity::Busy, 60_000), now), None, "not a state asked for");
        assert_eq!(since.at(&wrote(40_000, 0), now), None, "at rest since before: it has not taken the text yet");
        assert_eq!(since.at(&alone(40_000), now), None);
        assert_eq!(since.at(&wrote(99_000, 0), now), None, "it writes: busy by its output");
        assert_eq!(since.at(&wrote(60_000, 0), now), Some("idle"), "it wrote since and went quiet");
        assert_eq!(since.at(&alone(60_000), now), Some("idle"));
        assert_eq!(since.at(&wrote(40_000, 60_000), now), Some("waiting"), "it rang since");
        assert_eq!(since.at(&ended, now), Some("ended"), "one that ended does nothing more");
        assert_eq!(waits(&["done"], Some(50_000)).at(&ended, now), None, "ended was not asked for");
    }

    /// Sessions that told these states, each with the time it told it, and the words of a state
    /// that is none of these for one that ended.
    fn told(sessions: &[(&str, u64)]) -> Vec<SessionInfo> {
        let dir = PathBuf::from("/r");
        let one = |(i, (state, since_ms)): (usize, &(&str, u64))| {
            let s = session(i as u64 + 1, &dir, Some("agent"), None);
            match Activity::from_word(state) {
                Some(state) => SessionInfo { status: Some(Status { state, note: String::new(), since_ms: *since_ms }), ..s },
                None => SessionInfo { ended: Some(Exit { code: Some(0) }), ..s },
            }
        };
        sessions.iter().enumerate().map(one).collect()
    }

    #[test]
    fn a_wait_prints_every_session_that_is_at_a_state_asked_for() {
        let waiter = wait_asked(&["x", "--since", "50"], 0).unwrap().waiter;
        let sessions = told(&[("done", 60), ("busy", 60), ("waiting", 60), ("done", 40)]);
        assert!(waiter.over(&sessions, 100));
        assert_eq!(waiter.rows(&sessions, 100), "s1\tdone\t\ns3\twaiting\t\n", "the done one does not hide the one that waits");
        let busy = told(&[("busy", 60), ("done", 40)]);
        assert!(!waiter.over(&busy, 100));
        assert_eq!(waiter.rows(&busy, 100), "");
    }

    #[test]
    fn a_wait_for_all_ends_when_all_are_at_rest_or_one_stops() {
        let over = |words: &[&str], sessions: &[(&str, u64)]| {
            let words = [&["x", "--all"], words].concat();
            wait_asked(&words, 50).unwrap().waiter.over(&told(sessions), 100)
        };
        assert!(over(&[], &[("done", 0), ("idle", 0)]), "both at rest");
        assert!(!over(&[], &[("done", 0), ("busy", 0)]), "one works");
        for state in ["waiting", "error", "ended"] {
            assert!(over(&[], &[("busy", 0), (state, 0)]), "{state}: the others are not waited for");
        }
        let since = &["--since", "50"];
        assert!(over(since, &[("done", 50), ("idle", 60)]));
        assert!(!over(since, &[("done", 60), ("done", 49)]), "the done of the work before");
        assert!(!over(since, &[("busy", 60), ("waiting", 49)]), "its question was answered before");
        assert!(!over(since, &[("busy", 60), ("error", 49)]));
        assert!(over(since, &[("busy", 60), ("ended", 0)]), "one that ended does nothing more");
        assert!(over(&["--next"], &[("done", 50)]) && !over(&["--next"], &[("done", 49)]), "since the wait began");

        let done = &["--for", "done"];
        assert!(!over(done, &[("done", 0), ("idle", 0)]), "idle was not asked for");
        assert!(over(done, &[("busy", 0), ("error", 0)]), "nor was error, which ends it all the same");
        let ends = &["--for", "done,waiting"];
        assert!(!over(ends, &[("busy", 0), ("waiting", 0)]), "waiting was asked for: of all");
        assert!(over(ends, &[("done", 0), ("waiting", 0)]));
    }

    #[test]
    fn a_wait_for_all_prints_every_session_with_what_it_does() {
        let waiter = wait_asked(&["x", "--all", "--since", "50"], 0).unwrap().waiter;
        let sessions = told(&[("busy", 60), ("done", 40), ("ended", 0)]);
        assert_eq!(waiter.rows(&sessions, 100), "s1\tbusy\t\ns2\tdone\t\ns3\tended\t0\n");
    }

    #[test]
    fn a_session_is_followed_by_its_id_after_the_first_list() {
        let names = ["s2".to_owned(), "s1".to_owned()];
        let list = told(&[("busy", 1), ("busy", 1)]);
        let mut known = Vec::new();
        assert_eq!(follow(&mut Vec::new(), &["s3".to_owned()], &list).unwrap_err().to_string(), "no session s3");
        follow(&mut known, &names, &list).unwrap();
        let now = |known: &[SessionInfo]| known.iter().map(|s| format!("{} {}", s.name, word(activity(s, 100)))).collect::<Vec<_>>();
        assert_eq!(now(&known), ["s2 busy", "s1 busy"], "in the order named");

        // The second is renamed, and the first takes the name it had.
        let mut list = told(&[("busy", 1), ("done", 2)]);
        list[1].name = "new".into();
        list[0].name = "s2".into();
        follow(&mut known, &names, &list).unwrap();
        assert_eq!(now(&known), ["new done", "s2 busy"]);

        follow(&mut known, &names, &list[..1]).unwrap();
        assert_eq!(now(&known), ["new ended", "s2 busy"], "gone from the list");
    }

    #[test]
    fn a_session_whose_program_was_replaced_has_ended_for_the_wait() {
        let names = ["s1".to_owned()];
        let with = |pid, state| SessionInfo { pid, ..told(&[(state, 1)]).remove(0) };
        let mut known = Vec::new();
        follow(&mut known, &names, &[with(Some(10), "busy")]).unwrap();
        follow(&mut known, &names, &[with(Some(10), "done")]).unwrap();
        assert_eq!(word(activity(&known[0], 100)), "done", "the same program");
        follow(&mut known, &names, &[with(Some(11), "busy")]).unwrap();
        follow(&mut known, &names, &[with(Some(11), "done")]).unwrap();
        assert_eq!((word(activity(&known[0], 100)), known[0].ended), ("ended", Some(Exit { code: None })), "not what the new one does");

        let mut known = Vec::new();
        let ended = SessionInfo { ended: Some(Exit { code: Some(3) }), ..with(None, "busy") };
        follow(&mut known, &names, &[ended]).unwrap();
        follow(&mut known, &names, &[with(Some(12), "busy")]).unwrap();
        assert_eq!(known[0].ended, Some(Exit { code: Some(3) }), "one that ended before it was replaced keeps its code");
    }

    #[test]
    fn a_wait_ends_with_the_exit_code_of_the_first_program_that_ended_when_asked() {
        let asked = |words: &[&str]| wait_asked(words, 0).map(|w| w.exit_code).unwrap();
        assert!(asked(&["s", "--for", "ended", "--exit-code"]) && !asked(&["s", "--for", "ended"]));
        let sessions = told(&[("done", 0), ("ended", 0), ("ended", 0)]);
        let ended = |code| SessionInfo { ended: Some(Exit { code }), ..sessions[1].clone() };
        let (three, none) = (ended(Some(3)), ended(None));
        assert_eq!(exit_code(&[&sessions[0], &three, &none]), 3);
        assert_eq!(exit_code(&[&none, &three]), 1, "killed or replaced: no code of its own");
        assert_eq!(exit_code(&[&sessions[0]]), 0, "none ended");
        assert_eq!(row(&three, "ended"), "s2\tended\t3", "the code in the note's place");
        assert_eq!(row(&none, "ended"), "s2\tended\t");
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
