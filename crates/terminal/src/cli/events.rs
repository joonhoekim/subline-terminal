//! `events`: what happens to the sessions and between them, a line of JSON each, as it
//! happens.

use std::{
    collections::HashMap,
    io::Write,
    sync::mpsc::{self, RecvTimeoutError},
    time::Duration,
};

use serde_json::{Value, json};
use subline_terminal_core::activity::activity;
use subline_terminal_proto::{self as proto, MessageKind, Notice, Request, SessionId, SessionInfo};

use super::{Result, now_ms};

/// What the daemon sent, as the thread that reads it hands it on.
enum Heard {
    Sessions(Vec<SessionInfo>),
    Passed {
        from: SessionId,
        to: SessionId,
        kind: MessageKind,
        ms: u64,
    },
    /// The daemon stopped sending: this one fell behind.
    Error(String),
}

/// A session as the lines last told it.
struct Known {
    name: String,
    pid: Option<u32>,
    ended: bool,
    /// What it does and whether it said so, with its note when it did; none once it has ended.
    status: Option<(&'static str, bool, Option<String>)>,
}

impl Known {
    fn of(s: &SessionInfo, now: u64) -> Self {
        let status = activity(s, now).map(|(a, told)| (a.word(), told, s.status.as_ref().filter(|_| told).map(|t| t.note.clone())));
        Known { name: s.name.clone(), pid: s.pid, ended: s.ended.is_some(), status }
    }
}

/// The sessions as the lines have told them so far, and what changed since.
#[derive(Default)]
struct Told {
    known: HashMap<SessionId, Known>,
    /// The first list was had: it is what there was, and is not told.
    started: bool,
}

impl Told {
    /// A line for each thing that changed since the last `list` (or since the clock moved on,
    /// for a guess the clock changes), in the list's order. The first list tells nothing.
    fn changes(&mut self, list: &[SessionInfo], now: u64) -> Vec<Value> {
        let mut lines = Vec::new();
        let of = |event, s: &SessionInfo, more| line(event, now, s.id, &s.name, more);
        for s in list {
            let now_known = Known::of(s, now);
            let Some(was) = self.known.get(&s.id) else {
                if self.started {
                    lines.push(of("made", s, json!({ "program": s.program })));
                    lines.extend(status_line(&now_known, s, now));
                }
                self.known.insert(s.id, now_known);
                continue;
            };
            if was.name != s.name {
                lines.push(of("renamed", s, json!({ "from": was.name })));
            }
            if s.pid.is_some() && s.pid != was.pid {
                lines.push(of("respawned", s, json!({ "program": s.program })));
            }
            if now_known.ended && !was.ended {
                lines.push(of("ended", s, json!({ "exit_code": s.ended.and_then(|e| e.code) })));
            } else if now_known.status != was.status {
                lines.extend(status_line(&now_known, s, now));
            }
            self.known.insert(s.id, now_known);
        }
        let gone: Vec<SessionId> = self.known.keys().filter(|id| !list.iter().any(|s| s.id == **id)).copied().collect();
        for id in gone {
            let was = self.known.remove(&id).expect("listed above");
            if !was.ended {
                lines.push(line("ended", now, id, &was.name, json!({ "exit_code": null })));
            }
            lines.push(line("gone", now, id, &was.name, json!({})));
        }
        self.started = true;
        lines
    }

    /// The line of something that passed between two sessions, by their names as last told.
    fn passed(&self, from: SessionId, to: SessionId, kind: MessageKind, ms: u64) -> Value {
        let name = |id| self.known.get(&id).map(|k| k.name.clone());
        let kind = match kind {
            MessageKind::Typed => "typed",
            MessageKind::Read => "read",
        };
        json!({ "event": "message", "ms": ms, "kind": kind, "from_id": from, "from": name(from), "to_id": to, "to": name(to) })
    }
}

/// The line of `event` of session `id` named `name` at `ms`, with the fields of `more`.
fn line(event: &str, ms: u64, id: SessionId, name: &str, more: Value) -> Value {
    let mut v = json!({ "event": event, "ms": ms, "id": id, "name": name });
    if let (Some(v), Value::Object(more)) = (v.as_object_mut(), more) {
        v.extend(more);
    }
    v
}

/// The status line of `s`, as `k` has it, unless it has ended. A status it said is dated from
/// when it said it.
fn status_line(k: &Known, s: &SessionInfo, now: u64) -> Option<Value> {
    let (state, told, note) = k.status.clone()?;
    let ms = s.status.as_ref().filter(|_| told).map_or(now, |t| t.since_ms);
    Some(line("status", ms, s.id, &s.name, json!({ "state": state, "told": told, "note": note })))
}

/// Hands on what the daemon sends a client that asked for the events, through its hot
/// restarts (connecting again for up to 5 s), until `hear` no longer takes it or no daemon
/// answers.
fn listen(hear: &mpsc::Sender<Heard>) {
    while let Some(mut daemon) = (0..50).find_map(|_| super::connect().map_err(|_| std::thread::sleep(Duration::from_millis(100))).ok()) {
        if proto::write(&mut daemon, &Request::Events).is_err() {
            continue;
        }
        while let Ok(Some(notice)) = proto::read::<Notice>(&mut daemon) {
            let heard = match notice {
                Notice::Sessions(list) => Heard::Sessions(list),
                Notice::Passed { from, to, kind, ms } => Heard::Passed { from, to, kind, ms },
                Notice::Error(why) => Heard::Error(why),
                _ => continue,
            };
            if hear.send(heard).is_err() {
                return;
            }
        }
    }
}

/// Prints a line of JSON for each session made, renamed, respawned, ended and gone, each change
/// of what one does, and each thing that passed between two, until stopped. A guess that only
/// the clock changes is looked at again each second. It goes on through the daemon's hot
/// restarts; it ends with an error when there is no daemon, or when it read too slowly and
/// missed some (run it again, and `ls --json` for what is now).
pub fn events() -> Result<i32> {
    let (hear, heard) = mpsc::channel();
    std::thread::spawn(move || listen(&hear));
    let mut told = Told::default();
    let mut list = Vec::new();
    let mut out = std::io::stdout();
    loop {
        let lines = match heard.recv_timeout(Duration::from_secs(1)) {
            Ok(Heard::Sessions(now)) => {
                list = now;
                told.changes(&list, now_ms())
            }
            Ok(Heard::Passed { from, to, kind, ms }) => vec![told.passed(from, to, kind, ms)],
            Ok(Heard::Error(why)) => return Err(format!("{why}; run events again, and ls --json for the sessions as they are").into()),
            Err(RecvTimeoutError::Timeout) if told.started => told.changes(&list, now_ms()),
            Err(RecvTimeoutError::Timeout) => Vec::new(),
            Err(RecvTimeoutError::Disconnected) => return Err("no daemon".into()),
        };
        for line in lines {
            writeln!(out, "{line}")?;
        }
        out.flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    use crate::cli::fixtures::*;
    use proto::{Activity, Exit, Status};

    fn events(told: &mut Told, list: &[SessionInfo], now: u64) -> Vec<String> {
        told.changes(list, now)
            .iter()
            .map(|v| {
                let more = ["from", "state", "exit_code", "program"]
                    .iter()
                    .filter_map(|k| v.get(k).filter(|v| !v.is_null()).map(|v| format!(" {v}")))
                    .collect::<String>();
                format!("{} {}{more}", v["event"].as_str().unwrap(), v["name"].as_str().unwrap())
            })
            .collect()
    }

    #[test]
    fn the_first_list_is_what_there_was_and_after_it_each_change_is_a_line() {
        let dir = PathBuf::from("/r");
        let told_as = |id, state| SessionInfo {
            status: Some(Status { state, note: "n".into(), since_ms: 5 }),
            pid: Some(id as u32 * 10),
            ..session(id, &dir, Some("agent"), None)
        };
        let mut told = Told::default();
        assert!(events(&mut told, &[told_as(1, Activity::Busy)], 100).is_empty());
        assert!(events(&mut told, &[told_as(1, Activity::Busy)], 200).is_empty(), "nothing changed");

        let list = [told_as(1, Activity::Done), told_as(2, Activity::Busy)];
        assert_eq!(events(&mut told, &list, 300), ["status s1 \"done\"", "made s2 \"agent\"", "status s2 \"busy\""]);
        let status = &told.changes(&[told_as(1, Activity::Busy), told_as(2, Activity::Busy)], 400)[0];
        assert_eq!((status["ms"].as_u64(), &status["told"], &status["note"]), (Some(5), &json!(true), &json!("n")), "dated from when it said it");

        let mut renamed = told_as(1, Activity::Busy);
        renamed.name = "new".into();
        assert_eq!(events(&mut told, &[renamed.clone(), told_as(2, Activity::Busy)], 500), ["renamed new \"s1\""]);

        let respawned = SessionInfo { pid: Some(11), status: None, program: Some("sh".into()), ..renamed.clone() };
        let ended = SessionInfo { ended: Some(Exit { code: Some(3) }), pid: None, ..told_as(2, Activity::Busy) };
        assert_eq!(events(&mut told, &[respawned.clone(), ended.clone()], 600), ["respawned new \"sh\"", "status new \"busy\"", "ended s2 3"]);
        assert_eq!(events(&mut told, std::slice::from_ref(&respawned), 700), ["gone s2"], "ended before");
        assert_eq!(events(&mut told, &[], 800), ["ended new", "gone new"], "killed while it ran");
    }

    #[test]
    fn a_guess_the_clock_changes_is_a_line_when_the_clock_moves_on() {
        let dir = PathBuf::from("/r");
        let wrote = SessionInfo { active_ms: 99_000, ..session(1, &dir, Some("make"), None) };
        let mut told = Told::default();
        let list = [wrote];
        told.changes(&list, 99_500);
        assert_eq!(events(&mut told, &list, 110_000), ["status s1 \"idle\""], "quiet since");
    }

    #[test]
    fn a_message_is_told_by_the_names_of_the_sessions() {
        let dir = PathBuf::from("/r");
        let mut told = Told::default();
        told.changes(&[session(1, &dir, None, None), session(2, &dir, None, None)], 0);
        let line = told.passed(SessionId(1), SessionId(2), MessageKind::Typed, 42);
        assert_eq!(line, json!({ "event": "message", "ms": 42, "kind": "typed", "from_id": 1, "from": "s1", "to_id": 2, "to": "s2" }));
        assert_eq!(told.passed(SessionId(2), SessionId(9), MessageKind::Read, 1)["to"], Value::Null, "one not listed yet");
    }
}
