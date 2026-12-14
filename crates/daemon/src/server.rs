//! The threads: one per client reading its requests and one writing its notices, and one
//! showing the sessions' output.

use std::{
    collections::HashSet,
    io,
    sync::{Arc, Mutex, mpsc},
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
    // When the sessions are to be sent again for their last lines, or a lock handed over is
    // to be let go.
    let mut list_due: Option<Instant> = locked(&daemon).locks_due().map(|wait| Instant::now() + wait);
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
                    #[cfg(unix)]
                    Message::HotRestart => {}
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
        list_due = d.list_due().into_iter().chain(d.locks_due()).min().map(|wait| Instant::now() + wait);
        drop(d);
        dirty.clear();
        since = None;
    }
}

/// Sends a client's notices in order; of screens waiting together only the last goes, and of
/// that only the rows changed since the screen it last sent, when that is all that changed.
fn writer(mut stream: Stream, notices: mpsc::Receiver<Notice>) {
    let mut sent: Option<proto::Screen> = None;
    while let Ok(first) = notices.recv() {
        let mut batch = vec![first];
        batch.extend(notices.try_iter());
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
    thread::spawn(move || writer(out, rx));
    locked(&daemon).connect(id, tx);
    while let Ok(Some(request)) = proto::read::<Request>(&mut stream) {
        locked(&daemon).handle(id, request);
    }
    locked(&daemon).disconnect(id);
}

/// The socket, unless another daemon already answers on it.
pub(crate) fn listen() -> io::Result<Option<Listener>> {
    proto::paths::socket_dir()?;
    let path = proto::paths::socket_path();
    if Stream::connect(&path).is_ok() {
        return Ok(None);
    }
    let _ = std::fs::remove_file(&path);
    Listener::bind(&path).map(Some)
}
