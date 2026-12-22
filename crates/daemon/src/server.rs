//! The threads: one per client reading its requests and one writing its notices, and one
//! showing the sessions' output.

use std::{
    collections::HashSet,
    io,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use subline_terminal_proto::{self as proto, Listener, Notice, Request, Stream};

use crate::{daemon::Daemon, ids::ClientId, program::Message, sync::locked};

/// Output that comes close together is shown once.
const SETTLE: Duration = Duration::from_millis(4);
const FRAME: Duration = Duration::from_millis(16);

/// Session events, shown to the clients at most once a frame and soon after output settles.
pub(crate) fn pump(daemon: Arc<Mutex<Daemon>>, events: mpsc::Receiver<Message>) {
    let mut dirty = HashSet::new();
    let mut since: Option<Instant> = None;
    // When the sessions are to be sent again for their last lines, a lock handed over or a
    // permission nobody answered is to be let go, the windows from before a hot restart are no
    // longer waited for, a state is to be told, a message to be sent, or the sessions at work
    // are to be looked at.
    let mut list_due: Option<Instant> = due(&mut locked(&daemon));
    loop {
        let wait = match since {
            Some(t) => FRAME.saturating_sub(t.elapsed()).min(SETTLE),
            None => list_due.map_or(Duration::from_secs(3600), |at| at.saturating_duration_since(Instant::now())),
        };
        match events.recv_timeout(wait) {
            Ok(message) => {
                let mut d = locked(&daemon);
                match message {
                    Message::Event(source, event) => d.event(source, event, &mut dirty),
                    Message::Due => list_due = due(&mut d),
                    #[cfg(unix)]
                    Message::HotRestart => {}
                    Message::PushEnded(push) => {
                        d.push_ended(push);
                        list_due = due(&mut d);
                    }
                    Message::AwakeEnded { hold, why } => d.awake_ended(hold, &why),
                }
                #[cfg(unix)]
                if let Some(ending) = d.hot_restart_waits_for() {
                    drop(d);
                    // The exec ends the threads that see to these.
                    let by = Instant::now() + Duration::from_millis(1500);
                    while ending.iter().any(|t| !t.is_finished()) && Instant::now() < by {
                        thread::sleep(Duration::from_millis(10));
                    }
                    d = locked(&daemon);
                    d.hot_restart_asked(&events, &mut dirty);
                    // Still here: what woke this thread meanwhile was not looked at.
                    list_due = due(&mut d);
                }
                drop(d);
                if !dirty.is_empty() {
                    since.get_or_insert_with(Instant::now);
                }
                if since.is_none_or(|t| t.elapsed() < FRAME) {
                    continue;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        let mut d = locked(&daemon);
        d.show_changed(&dirty);
        list_due = due(&mut d);
        drop(d);
        dirty.clear();
        since = None;
    }
}

/// What `daemon` has to do by now is done: when it next has something to do.
fn due(daemon: &mut Daemon) -> Option<Instant> {
    // The states told may be sent: that comes after them.
    let states = daemon.states_due();
    let list = [daemon.list_due(), daemon.locks_due(), daemon.permissions_due(), daemon.windows_due()];
    let told = [states, daemon.away_due(), daemon.push_due(), daemon.awake_due()];
    list.into_iter().chain(told).flatten().min().map(|wait| Instant::now() + wait)
}

/// How many notices may wait for a client that asked for the events ([`Request::Events`]):
/// with more it has fallen behind.
const BEHIND: usize = 4096;

/// Sends a client's notices in order; of screens waiting together only the last goes, and of
/// that only the rows changed since the screen it last sent, when that is all that changed.
/// Once `paced` (the client asked for the events), more than [`BEHIND`] notices waiting at once
/// are dropped, and the client is sent an error and nothing more.
fn writer(mut stream: Stream, notices: mpsc::Receiver<Notice>, paced: Arc<AtomicBool>) {
    let mut sent: Option<proto::Screen> = None;
    while let Ok(first) = notices.recv() {
        let mut batch = vec![first];
        batch.extend(notices.try_iter());
        if batch.len() > BEHIND && paced.load(Ordering::Relaxed) {
            let behind = format!("fell behind: {} notices waited to be read, and those after them are not sent", batch.len());
            let _ = proto::write(&mut stream, &Notice::Error(behind));
            return;
        }
        let last_screen = batch.iter().rposition(|n| matches!(n, Notice::Screen(_)));
        // The lines the screens left out were moved by still move the one sent.
        let mut scrolled = 0;
        for (i, notice) in batch.into_iter().enumerate() {
            let notice = match notice {
                Notice::Screen(s) if Some(i) != last_screen => {
                    scrolled += s.scrolled;
                    continue;
                }
                Notice::Screen(mut screen) => {
                    screen.scrolled += std::mem::take(&mut scrolled);
                    let rows = sent.as_ref().and_then(|s| s.rows_to(&screen));
                    sent = Some(screen.clone());
                    match rows {
                        Some(rows) => Notice::Rows(rows),
                        None => Notice::Screen(screen),
                    }
                }
                // Another session's screen comes next: whole.
                n @ Notice::Attached { .. } => {
                    sent = None;
                    n
                }
                n => n,
            };
            if proto::write(&mut stream, &notice).is_err() {
                return;
            }
        }
    }
}

pub(crate) fn serve(daemon: Arc<Mutex<Daemon>>, id: ClientId, mut stream: Stream) {
    let Ok(out) = stream.try_clone() else { return };
    let (tx, rx) = mpsc::channel();
    let paced = Arc::new(AtomicBool::new(false));
    let pace = paced.clone();
    thread::spawn(move || writer(out, rx, pace));
    locked(&daemon).connect(id, proto::client::peer_pid(&stream), tx, paced);
    while let Ok(Some(request)) = proto::read::<Request>(&mut stream) {
        locked(&daemon).handle(id, request);
    }
    locked(&daemon).disconnect(id);
}

/// The socket, unless another daemon already answers on it.
pub(crate) fn listen() -> io::Result<Option<Listener>> {
    proto::paths::local_socket_dir()?;
    let path = proto::paths::local_socket_path();
    if Stream::connect(&path).is_ok() {
        return Ok(None);
    }
    let _ = std::fs::remove_file(&path);
    Listener::bind(&path).map(Some)
}
