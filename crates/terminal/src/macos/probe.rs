//! The window's state for tests, on the socket `$SUBLINE_TERMINAL_PROBE` names: each connection
//! is answered with one JSON line about the first window and closed. A connection that first writes `png PATH` gets
//! the frame drawn off screen into that file instead, and `ok` (no screen recording needed). A
//! probed window stays behind the others and does not take the keyboard, so tests leave the
//! desktop alone.

use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixListener,
    sync::mpsc,
    time::Duration,
};

use dispatch2::DispatchQueue;

use super::app;

pub const ENV: &str = "SUBLINE_TERMINAL_PROBE";

pub fn probed() -> bool {
    std::env::var_os(ENV).is_some()
}

/// Listens when the environment asks for it; the state is taken on the main thread.
pub fn listen() {
    let Some(path) = std::env::var_os(ENV) else { return };
    let _ = std::fs::remove_file(&path);
    let Ok(listener) = UnixListener::bind(&path) else {
        eprintln!("subline-terminal: cannot listen on {}", path.to_string_lossy());
        return;
    };
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
            let mut asked = String::new();
            let _ = BufReader::new(&stream).read_line(&mut asked);
            let png = asked.trim().strip_prefix("png ").map(str::to_owned);
            let (send, receive) = mpsc::channel();
            DispatchQueue::main().exec_async(move || {
                app(move |app| {
                    let primary = app.primary.clone();
                    let Some(w) = app.windows.values_mut().next() else {
                        let _ = send.send("no window".to_owned());
                        return;
                    };
                    let answer = match &png {
                        Some(path) => match w.snapshot(path) {
                            Ok(()) => "ok".to_owned(),
                            Err(err) => err.to_string(),
                        },
                        None => {
                            let mut state = w.view.probe_state();
                            state.primary = primary;
                            state.copied = w.copied.clone();
                            state.textures = w.renderer.pictures();
                            serde_json::to_string(&state).unwrap_or_default()
                        }
                    };
                    let _ = send.send(answer);
                })
            });
            if let Ok(mut line) = receive.recv() {
                line.push('\n');
                let _ = stream.write_all(line.as_bytes());
            }
        }
    });
}
