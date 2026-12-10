//! The commands that open no window: they ask the daemon, print, and end.

pub mod beside;
pub mod board;
pub mod config;
pub mod daemon;
pub mod here;
pub mod hook;
pub mod prompt;
pub mod sessions;
pub mod skill;
pub mod status;
#[cfg(unix)]
pub mod tmux;

use subline_terminal_proto::{self as proto, env::SessionEnv};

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
        let _ = status::sessions(daemon);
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
