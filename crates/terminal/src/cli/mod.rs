//! The commands that open no window: they ask the daemon, print, and end.

pub mod beside;
pub mod change;
pub mod config;
pub mod daemon;
pub mod events;
pub mod here;
pub mod hook;
pub mod image;
pub mod list;
pub mod lock;
pub mod logs;
pub mod msg;
pub mod names;
pub mod peers;
pub mod permissions;
pub mod prompt;
pub mod push;
pub mod remote;
pub mod remote_list;
pub mod remote_ports;
pub mod screen;
pub mod serve;
pub mod sessions;
pub mod skill;
pub mod status;
#[cfg(unix)]
pub mod tmux;
pub mod wait;
pub mod windows;
pub mod words;

#[cfg(test)]
mod fixtures;

use std::{path::PathBuf, time::Duration};

use subline_terminal_proto::{self as proto, Notice, Request, SessionId, SessionInfo, Target, env::SessionEnv};

/// What a command ends with: its error is printed.
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Words the command does not take: an unknown or wrong option, a value it cannot read, a word
/// missing. The reason is printed (when there is one) with the command's lines of the usage,
/// and the command ends with 2.
#[derive(Debug)]
pub struct Usage(pub String);

impl std::fmt::Display for Usage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for Usage {}

/// A [`Usage`] error with `reason`.
fn usage<T>(reason: impl Into<String>) -> Result<T> {
    Err(Usage(reason.into()).into())
}

/// The session a word of a command line names: `.` the one the command runs in, `#N` the one
/// numbered N ([`SessionInfo::id`]), any other word the one of that name. A bare number is a
/// name, as names may be digits.
pub fn target(word: &str) -> Result<Target> {
    if word == "." {
        return match proto::env::own_session() {
            Some(id) => Ok(Target::Id(id)),
            None => Err(format!("not run in a subline-terminal session (no ${}): `.` names the session a command runs in", proto::env::ID_VAR).into()),
        };
    }
    match word.strip_prefix('#').filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
        Some(n) => Ok(Target::Id(SessionId(n.parse().map_err(|_| format!("no session {word}"))?))),
        None => Ok(Target::Name(word.to_owned())),
    }
}

/// Whether `s` is the session `target` names.
fn is(s: &SessionInfo, target: &Target) -> bool {
    match target {
        Target::Name(name) => s.name == *name,
        Target::Id(id) => s.id == *id,
    }
}

/// The session of `list` that `word` names ([`target`]); the error says there is none.
pub fn find<'a>(list: &'a [SessionInfo], word: &str) -> Result<&'a SessionInfo> {
    let target = target(word)?;
    list.iter().find(|s| is(s, &target)).ok_or_else(|| format!("no session {word}").into())
}

/// The name, now, of the session `word` names ([`target`]), for what takes a session by name
/// only.
pub fn name_of(word: &str) -> Result<String> {
    match target(word)? {
        Target::Name(name) => Ok(name),
        Target::Id(_) => Ok(find(&sessions(&mut connect()?)?, word)?.name.clone()),
    }
}

/// A connection for a command that starts no session: it tells the daemon no settings of its
/// own.
fn connect() -> std::io::Result<proto::Stream> {
    proto::client::connect(&SessionEnv::default())
}

/// As [`connect`], for a command that lists what there is: `None` when no daemon runs. One
/// that answers and cannot be talked to is an error, not an empty list.
fn connect_to_running() -> std::io::Result<Option<proto::Stream>> {
    match connect() {
        Ok(daemon) => Ok(Some(daemon)),
        Err(e) if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Why a command that needs the daemon has none: one that answers and speaks another protocol is
/// not a missing one.
fn no_daemon() -> Box<dyn std::error::Error> {
    connect_to_running().err().map_or_else(|| "no daemon".into(), Into::into)
}

/// Tells the daemon that this command handed something of session `of` to the program that
/// called it, when that program runs in a session: the windows that show both draw it passing
/// from the one to the other. The daemon has told them when this returns.
fn read(daemon: &mut proto::Stream, of: proto::Target) {
    if let Some(by) = proto::env::own_session()
        && proto::write(daemon, &proto::Request::Session(of, proto::Act::Read { by })).is_ok()
    {
        let _ = sessions(daemon);
    }
}

/// What the sessions a command starts take from the settings.
fn session_env() -> SessionEnv {
    subline_terminal_core::config::Config::load().0.session_env()
}

/// The error of a daemon that went before it answered.
const HUNG_UP: &str = "the daemon hung up";

/// What `pick` takes from the notices that answer `request`. The daemon's refusal is the error,
/// and so is its hanging up before the answer came.
fn ask<T>(daemon: &mut proto::Stream, request: &Request, mut pick: impl FnMut(Notice) -> Option<T>) -> Result<T> {
    proto::write(daemon, request)?;
    while let Some(notice) = proto::read::<Notice>(daemon)? {
        if let Notice::Error(err) = notice {
            return Err(err.into());
        }
        if let Some(t) = pick(notice) {
            return Ok(t);
        }
    }
    Err(HUNG_UP.into())
}

/// The sessions there are.
fn sessions(daemon: &mut proto::Stream) -> Result<Vec<SessionInfo>> {
    ask(daemon, &Request::List, |notice| match notice {
        Notice::Sessions(list) => Some(list),
        _ => None,
    })
}

/// Asks the daemon for `request`, which answers nothing itself, and ends with its refusal when
/// there is one: the list asked for after it is the answer that it was taken.
fn acted(daemon: &mut proto::Stream, request: &Request) -> Result<()> {
    proto::write(daemon, request)?;
    sessions(daemon).map(drop)
}

/// A new session of `command` (a program and its arguments; none: the shell) in `cwd` and the
/// environment the connection was told, by `name` if given, at 80 × 24 until a window shows it.
/// Its name. Nothing shows it, not even this connection: a session the user saw end leaves the
/// list, and one that ends at once is still to be read.
fn new_session(daemon: &mut proto::Stream, name: Option<String>, cwd: Option<PathBuf>, command: Vec<String>) -> Result<String> {
    let size = proto::Size { cols: 80, rows: 24, cell_width: 0, cell_height: 0 };
    ask(daemon, &Request::Make { name, size, cwd, command }, |notice| match notice {
        Notice::Made { name, .. } => Some(name),
        _ => None,
    })
}

/// `20m`, `90s`, `2h`, `500ms`, several units from the largest down (`9m30s`), or seconds alone.
fn duration(text: &str) -> Option<Duration> {
    if let Ok(seconds) = text.parse() {
        return Some(Duration::from_secs(seconds));
    }
    let (mut rest, mut total, mut above) = (text, Duration::ZERO, u64::MAX);
    while !rest.is_empty() {
        let (number, after) = rest.split_at(rest.find(|c: char| !c.is_ascii_digit())?);
        let (unit, after) = after.split_at(after.find(|c: char| c.is_ascii_digit()).unwrap_or(after.len()));
        let ms = match unit {
            "h" => 3_600_000,
            "m" => 60_000,
            "s" => 1000,
            "ms" => 1,
            _ => return None,
        };
        if ms >= above {
            return None;
        }
        total = total.checked_add(Duration::from_millis(number.parse::<u64>().ok()?.checked_mul(ms)?))?;
        (rest, above) = (after, ms);
    }
    (above != u64::MAX).then_some(total)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_seconds_or_units_from_the_largest_down() {
        for (text, ms) in [
            ("90", 90_000),
            ("0", 0),
            ("90s", 90_000),
            ("20m", 1_200_000),
            ("2h", 7_200_000),
            ("500ms", 500),
            ("9m30s", 570_000),
            ("1h30m", 5_400_000),
            ("1h5s", 3_605_000),
            ("1m500ms", 60_500),
            ("1h2m3s4ms", 3_723_004),
        ] {
            assert_eq!(duration(text), Some(Duration::from_millis(ms)), "{text}");
        }
        for text in ["", "soon", "s", "m30s", "9m30", "30s9m", "9m9m", "9m 30s", "1.5h", "-5s", "2d", "5ms1s", "99999999999999999999s", "18446744073709551615h"]
        {
            assert_eq!(duration(text), None, "{text}");
        }
    }
}
