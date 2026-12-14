//! The commands that open no window: they ask the daemon, print, and end.

pub mod beside;
pub mod config;
pub mod daemon;
pub mod events;
pub mod here;
pub mod hook;
pub mod list;
pub mod names;
pub mod peers;
pub mod prompt;
pub mod sessions;
pub mod skill;
pub mod status;
#[cfg(unix)]
pub mod tmux;
pub mod wait;
pub mod words;

#[cfg(test)]
mod fixtures;

use std::{path::PathBuf, time::Duration};

use subline_terminal_proto::{self as proto, Notice, Request, SessionInfo, env::SessionEnv};

/// What a command ends with: its error is printed.
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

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

/// As [`read`], of the session named `name`.
fn read_named(daemon: &mut proto::Stream, name: &str) {
    read(daemon, proto::Target::Name(name.to_owned()));
}

/// What the sessions a command starts take from the settings.
fn session_env() -> SessionEnv {
    subline_terminal_core::config::Config::load().0.session_env()
}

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
    Err("the daemon hung up".into())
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
/// Its name. The connection is attached to it when this returns.
fn new_session(daemon: &mut proto::Stream, name: Option<String>, cwd: Option<PathBuf>, command: Vec<String>) -> Result<String> {
    let size = proto::Size { cols: 80, rows: 24, cell_width: 0, cell_height: 0 };
    ask(daemon, &Request::New { name, size, cwd, command }, |notice| match notice {
        Notice::Attached { name } => Some(name),
        _ => None,
    })
}

/// `20m`, `90s`, `2h`, or seconds alone.
fn duration(text: &str) -> Option<Duration> {
    if let Some(ms) = text.strip_suffix("ms") {
        return ms.parse().ok().map(Duration::from_millis);
    }
    let (number, unit) = match text.strip_suffix(['s', 'm', 'h']) {
        Some(number) => (number, text.chars().last()?),
        None => (text, 's'),
    };
    let seconds = number.parse::<u64>().ok()?.checked_mul(match unit {
        'm' => 60,
        'h' => 3600,
        _ => 1,
    })?;
    Some(Duration::from_secs(seconds))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}
