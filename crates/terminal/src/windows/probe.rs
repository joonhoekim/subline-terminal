//! The window's state for tests, on the socket `$SUBLINE_TERMINAL_PROBE` names: each connection
//! is answered with one JSON line and closed. A connection that first writes `png PATH` gets the
//! frame drawn off screen into that file instead, and `ok`. A probed window shows behind the
//! others and does not take the keyboard, so tests leave the desktop alone.

use std::{
    io::{BufRead, BufReader, Write},
    sync::mpsc,
    time::Duration,
};

use subline_terminal_proto as proto;

pub const ENV: &str = "SUBLINE_TERMINAL_PROBE";

pub fn probed() -> bool {
    std::env::var_os(ENV).is_some()
}

/// A connection's question: the state, or a PNG of the frame into the file named. The window
/// answers on `answer`.
pub struct Asked {
    pub png: Option<String>,
    pub answer: mpsc::Sender<String>,
}

/// Listens when the environment asks for it; each question goes to the window through `asked`,
/// and `wake` tells it one came.
pub fn listen(asked: mpsc::Sender<Asked>, wake: impl Fn() + Send + 'static) {
    let Some(path) = std::env::var_os(ENV) else { return };
    let _ = std::fs::remove_file(&path);
    let Ok(listener) = proto::Listener::bind(&path) else {
        eprintln!("subline-terminal: cannot listen on {}", path.to_string_lossy());
        return;
    };
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
            let mut line = String::new();
            if let Ok(reading) = stream.try_clone() {
                let _ = BufReader::new(reading).read_line(&mut line);
            }
            let png = line.trim().strip_prefix("png ").map(str::to_owned);
            let (answer, answered) = mpsc::channel();
            if asked.send(Asked { png, answer }).is_err() {
                return;
            }
            wake();
            if let Ok(mut line) = answered.recv() {
                line.push('\n');
                let _ = stream.write_all(line.as_bytes());
            }
        }
    });
}
