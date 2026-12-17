//! Record one session tree as a self-contained report. No shell, history or transcript access.

mod trace;

use std::{
    env,
    error::Error,
    sync::mpsc::{self, RecvTimeoutError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use subline_terminal_core::activity::{BUSY_MS, activity};
use subline_terminal_proto::{self as proto, Activity, MessageKind, Notice, Request, SessionId, SessionInfo, env::SessionEnv};
use trace::{Node, Trace};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Retain only fields needed to draw a lane. An inferred busy state expires even in silence.
fn observe(s: &SessionInfo, now: u64) -> Node {
    let state = activity(s, now);
    Node {
        id: s.id,
        parent: s.parent,
        name: s.name.clone(),
        state,
        quiet_after: (state == Some((Activity::Busy, false))).then(|| s.active_ms.saturating_add(BUSY_MS)),
        holders: s.locks.iter().filter_map(|l| l.holder.as_ref().map(|h| h.session)).collect(),
    }
}

/// The daemon sends full session summaries. Drop their text before queueing anything.
enum Event {
    List(Vec<Node>),
    Passed(SessionId, SessionId, MessageKind),
    Error(String),
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

fn record(name: &str, seconds: u64) -> Result<String> {
    let mut daemon = proto::client::connect(&SessionEnv::default())?;
    proto::write(&mut daemon, &Request::Events)?;
    let (send, receive) = mpsc::sync_channel(8);
    std::thread::spawn(move || {
        while let Ok(Some(notice)) = proto::read::<Notice>(&mut daemon) {
            let event = match notice {
                Notice::Sessions(list) => {
                    let now = now_ms();
                    Event::List(list.into_iter().map(|s| observe(&s, now)).collect())
                }
                Notice::Passed { from, to, kind, .. } => Event::Passed(from, to, kind),
                Notice::Error(reason) => Event::Error(reason),
                _ => continue,
            };
            if send.send((Instant::now(), event)).is_err() {
                break;
            }
        }
    });
    let (start, mut list) = match receive.recv_timeout(Duration::from_secs(5))? {
        (start, Event::List(list)) => (start, list),
        (_, Event::Error(reason)) => return Err(reason.into()),
        _ => return Err("No initial session list".into()),
    };
    let root = list.iter().find(|s| s.name == name).ok_or("No session by that name")?.id;
    let stop = Duration::from_secs(seconds);
    let mut trace = Trace::new(root);
    trace.update(0, &list);
    eprintln!("Recording the session tree for {seconds}s");
    while start.elapsed() < stop {
        let until_tick = list.iter().filter_map(|n| n.quiet_after).min().map(|end| Duration::from_millis(end.saturating_sub(now_ms()))).unwrap_or(stop);
        let (elapsed, event) = match receive.recv_timeout(until_tick.min(stop.saturating_sub(start.elapsed()))) {
            Ok((stamp, event)) => (stamp.duration_since(start), Some(event)),
            Err(RecvTimeoutError::Timeout) => (start.elapsed(), None),
            Err(RecvTimeoutError::Disconnected) => return Err("Event stream ended before the recording finished".into()),
        };
        if elapsed >= stop {
            break;
        }
        let at = elapsed.as_millis() as u64;
        match event {
            Some(Event::List(snapshot)) => list = snapshot,
            Some(Event::Passed(from, to, kind)) => {
                trace.passed(at, from, to, kind);
                continue;
            }
            Some(Event::Error(reason)) => return Err(reason.into()),
            None => {
                let now = now_ms();
                for node in &mut list {
                    if node.quiet_after.is_some_and(|end| end <= now) {
                        node.state = Some((Activity::Idle, false));
                        node.quiet_after = None;
                    }
                }
            }
        }
        trace.update(at, &list);
    }
    Ok(trace.html(seconds * 1000, false))
}

fn main() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let page = match args.as_slice() {
        [demo] if demo == "--demo" => trace::demo().html(60_000, true),
        [root, seconds] if let Ok(n @ 1..=86400) = seconds.parse() => record(root, n)?,
        _ => return Err("Usage: work-map (--demo | SESSION SECONDS) > report.html  (1–86400 seconds)".into()),
    };
    println!("{page}");
    Ok(())
}
