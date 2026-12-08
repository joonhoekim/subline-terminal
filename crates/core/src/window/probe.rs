//! The window's state for tests, on the socket `$SUBLINE_TERMINAL_PROBE` names. Each connection
//! is answered with one line and closed: the view's state as JSON, or, to a connection that
//! first writes `png PATH`, `ok` once the frame is drawn off screen into that file (no screen
//! recording needed). A connection that writes nothing is answered with the state once a tenth
//! of a second passed, so one that wants it soon writes a line, `state`.

use std::{
    ffi::OsStr,
    io::{self, BufRead, BufReader, Write},
    path::Path,
    sync::mpsc,
    time::Duration,
};

use subline_terminal_proto as proto;

use crate::view::View;

pub const ENV: &str = "SUBLINE_TERMINAL_PROBE";

/// How long a connection's line is waited for.
const LINE: Duration = Duration::from_millis(100);

/// The window is one a test looks at: it stays behind the others and leaves the keyboard alone.
pub fn probed() -> bool {
    std::env::var_os(ENV).is_some()
}

/// A connection's question, to be answered where the view is.
pub struct Asked {
    png: Option<String>,
    answer: mpsc::Sender<String>,
}

/// Listens when the environment asks for it, on a thread of its own. Each question goes to
/// `deliver`, called on that thread, which takes it to where the view is (`Asked::answer`); the
/// next connection waits until it is answered or dropped.
pub fn serve(deliver: impl Fn(Asked) + Send + 'static) {
    if let Some(path) = std::env::var_os(ENV) {
        serve_at(&path, deliver);
    }
}

pub(crate) fn serve_at(path: &OsStr, deliver: impl Fn(Asked) + Send + 'static) {
    let _ = std::fs::remove_file(path);
    let Ok(listener) = proto::Listener::bind(path) else {
        eprintln!("subline-terminal: cannot listen on {}", path.to_string_lossy());
        return;
    };
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(LINE));
            let mut line = String::new();
            if let Ok(reading) = stream.try_clone() {
                let _ = BufReader::new(reading).read_line(&mut line);
            }
            let png = line.trim().strip_prefix("png ").map(str::to_owned);
            let (answer, answered) = mpsc::channel();
            deliver(Asked { png, answer });
            if let Ok(mut line) = answered.recv() {
                line.push('\n');
                let _ = stream.write_all(line.as_bytes());
            }
        }
    });
}

impl Asked {
    /// Answers from the window's view: its state, with the pictures the renderer holds as
    /// textures (id and version), or the frame as a PNG. `pixels` draws the frame off screen
    /// and gives its RGBA rows, `View::buffer_size` of them; a window that cannot says why.
    pub fn answer(self, view: &mut View, textures: Vec<(u32, u32)>, pixels: impl FnOnce(&mut View) -> Result<Vec<u8>, String>) {
        let line = match &self.png {
            Some(path) => {
                let size = view.buffer_size();
                match pixels(view).and_then(|rgba| write_png(Path::new(path), size, &rgba).map_err(|e| e.to_string())) {
                    Ok(()) => "ok".to_owned(),
                    Err(err) => err,
                }
            }
            None => {
                let mut state = view.probe_state();
                state.textures = textures;
                serde_json::to_string(&state).unwrap_or_default()
            }
        };
        self.say(line);
    }

    /// Answers that there is no view to ask, and why.
    pub fn refuse(self, why: &str) {
        self.say(why.to_owned());
    }

    fn say(self, line: String) {
        let _ = self.answer.send(line);
    }
}

fn write_png(path: &Path, size: (i32, i32), rgba: &[u8]) -> io::Result<()> {
    let mut png = png::Encoder::new(io::BufWriter::new(std::fs::File::create(path)?), size.0 as u32, size.1 as u32);
    png.set_color(png::ColorType::Rgba);
    png.write_header()?.write_image_data(rgba)?;
    Ok(())
}
