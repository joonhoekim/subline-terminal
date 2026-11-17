//! The window's state for tests, on the socket `$SUBLINE_TERMINAL_PROBE` names: each connection
//! is answered with one JSON line and closed.

use std::{
    io::Write,
    os::unix::net::{UnixListener, UnixStream},
};

use smithay_client_toolkit::reexports::calloop::{Interest, LoopHandle, Mode, PostAction, generic::Generic};

use super::App;

pub const ENV: &str = "SUBLINE_TERMINAL_PROBE";

/// Listens when the environment asks for it.
pub fn listen(handle: &LoopHandle<'static, App>) {
    let Some(path) = std::env::var_os(ENV) else { return };
    let _ = std::fs::remove_file(&path);
    let Ok(listener) = UnixListener::bind(&path) else {
        eprintln!("subline-terminal: cannot listen on {}", path.to_string_lossy());
        return;
    };
    let _ = listener.set_nonblocking(true);
    let _ = handle.insert_source(Generic::new(listener, Interest::READ, Mode::Level), |_, listener, app: &mut App| {
        while let Ok((stream, _)) = listener.accept() {
            answer(stream, app);
        }
        Ok(PostAction::Continue)
    });
}

fn answer(mut stream: UnixStream, app: &App) {
    let _ = stream.set_nonblocking(false);
    let mut state = app.view.probe_state();
    state.copied = app.copied.as_ref().map(|(_, text)| text.clone());
    state.primary = app.primary_text.as_ref().map(|(_, text)| text.clone());
    state.textures = app.gpu.as_ref().map(|(_, renderer)| renderer.pictures()).unwrap_or_default();
    if let Ok(mut line) = serde_json::to_string(&state) {
        line.push('\n');
        let _ = stream.write_all(line.as_bytes());
    }
}
