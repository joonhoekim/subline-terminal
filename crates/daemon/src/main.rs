//! subline-terminald: keeps terminal sessions alive while no window shows them. Each session is
//! a program on a PTY whose output is read and understood here all the time; a client attached
//! to it gets the screen it looks at and sends what is typed.

mod answers;
mod daemon;
mod dump;
mod event_loop;
mod ids;
mod layouts;
mod output;
mod pictures;
mod program;
#[cfg_attr(windows, path = "pty_windows.rs")]
mod pty;
mod scan;
mod screen;
mod server;
mod session;
mod shell;
mod sync;
mod tap;
mod text;
#[cfg(unix)]
mod upgrade;

#[cfg(windows)]
use std::io;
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

fn main() {
    #[cfg(unix)]
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(unix)]
    let resumed = match args.as_slice() {
        [flag, state, listener] if flag == "--resume" => match (state.parse::<RawFd>(), listener.parse::<RawFd>()) {
            (Ok(state), Ok(listener)) => {
                // Safety: the listening socket was kept open across the exec for this.
                Some((upgrade::read_state(state), unsafe { Listener::from_raw_fd(listener) }))
            }
            _ => None,
        },
        _ => None,
    };
    #[cfg(windows)]
    let resumed = None::<(io::Result<std::convert::Infallible>, Listener)>;
    let (saved, listener) = match resumed {
        Some((saved, listener)) => (saved.inspect_err(|e| eprintln!("subline-terminald: the older state: {e}")).ok(), listener),
        None => match listen() {
            Ok(Some(l)) => (None, l),
            Ok(None) => return,
            Err(err) => {
                eprintln!("subline-terminald: {}: {err}", proto::socket_path().display());
                std::process::exit(1);
            }
        },
    };
    #[cfg(unix)]
    pty::set_cloexec(listener.as_raw_fd(), true);
    let build = std::env::current_exe().map(|exe| proto::stamp(&exe)).unwrap_or_default();
    let (events, received) = mpsc::channel();
    #[cfg(unix)]
    let daemon = Daemon::new(events, listener.as_raw_fd(), build);
    #[cfg(windows)]
    let daemon = Daemon::new(events, build);
    let daemon = Arc::new(Mutex::new(daemon));
    #[cfg(unix)]
    if let Some(saved) = saved {
        locked(&daemon).resume(saved);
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
