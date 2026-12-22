//! subline-terminald: keeps terminal sessions alive while no window shows them. Each session is
//! a program on a PTY whose output is read and understood here all the time; a client attached
//! to it gets the screen it looks at and sends what is typed.

mod agent;
mod answers;
mod attention;
mod awake;
mod daemon;
mod draft;
mod dump;
mod event_loop;
mod find;
#[cfg(unix)]
mod hot_restart;
mod ids;
mod layouts;
mod locks;
mod memory;
mod output;
mod permissions;
mod pictures;
mod program;
#[cfg_attr(windows, path = "pty_windows.rs")]
mod pty;
mod push;
mod returning;
mod scan;
mod screen;
mod server;
mod session;
mod settings;
mod shell;
mod sync;
mod tap;
mod text;

#[cfg(unix)]
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::{
    sync::{Arc, Mutex, mpsc},
    thread,
};

use subline_terminal_proto::{self as proto, Listener};

use crate::{
    daemon::Daemon,
    server::{listen, pump, serve},
};

#[cfg(unix)]
use crate::sync::locked;

/// What went wrong, on stderr and in the daemon's log: a window starts it with no stderr.
fn error(words: &str) {
    proto::log::error("subline-terminald", words);
}

fn main() {
    proto::log::start(proto::paths::daemon_log());
    #[cfg(unix)]
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(unix)]
    let taken_over = match args.as_slice() {
        [flag, state, listener] if flag == "--resume" => match (state.parse::<RawFd>(), listener.parse::<RawFd>()) {
            (Ok(state), Ok(listener)) => {
                let saved = hot_restart::read_state(state).inspect_err(|err| hot_restart::abandon(err, listener)).ok();
                // Safety: the listening socket was kept open across the exec for this.
                Some((saved, unsafe { Listener::from_raw_fd(listener) }))
            }
            _ => None,
        },
        _ => None,
    };
    #[cfg(unix)]
    if taken_over.is_none() {
        pty::close_inherited();
    }
    #[cfg(windows)]
    let taken_over = None::<(Option<std::convert::Infallible>, Listener)>;
    let (saved, listener) = match taken_over {
        Some(taken_over) => taken_over,
        None => match listen() {
            Ok(Some(l)) => (None, l),
            Ok(None) => return,
            Err(err) => {
                crate::error(&format!("{}: {err}", proto::paths::local_socket_path().display()));
                std::process::exit(1);
            }
        },
    };
    #[cfg(unix)]
    pty::set_cloexec(listener.as_raw_fd(), true);
    let build = std::env::current_exe().map(|exe| proto::program::stamp(&exe)).unwrap_or_default();
    let (events, received) = mpsc::channel();
    #[cfg(unix)]
    let daemon = Daemon::new(events, listener.as_raw_fd(), build);
    #[cfg(windows)]
    let daemon = Daemon::new(events, build);
    let daemon = Arc::new(Mutex::new(daemon));
    #[cfg(unix)]
    if let Some(saved) = saved {
        locked(&daemon).take_over(saved);
    }
    #[cfg(windows)]
    let _ = saved;
    {
        let daemon = daemon.clone();
        thread::spawn(move || pump(daemon, received));
    }
    for (id, stream) in (1..).zip(listener.incoming()) {
        let Ok(stream) = stream else { continue };
        let daemon = daemon.clone();
        thread::spawn(move || serve(daemon, ids::ClientId(id), stream));
    }
}
