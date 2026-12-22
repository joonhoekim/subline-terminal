//! `windows`: the windows on the daemon's sessions, which has the keys, and one brought to the
//! front.

use serde_json::{Value, json};
use subline_terminal_proto::{Notice, Request, SessionInfo, WindowInfo};

use super::{Result, acted, ask, connect, connect_to_running, sessions};

/// The windows in the order of their numbers, on a line each or as JSON. No daemon has none.
pub fn list(as_json: bool) -> Result<()> {
    let (windows, sessions) = match connect_to_running()? {
        Some(mut daemon) => {
            let windows = ask(&mut daemon, &Request::Windows, |notice| if let Notice::Windows(w) = notice { Some(w) } else { None })?;
            (windows, sessions(&mut daemon)?)
        }
        None => (Vec::new(), Vec::new()),
    };
    if as_json {
        println!("{}", windows.iter().map(|w| to_json(w, &sessions)).collect::<Value>());
    } else {
        windows.iter().for_each(|w| println!("{}", line(w, &sessions)));
    }
    Ok(())
}

/// Brings window `number` to the front. The compositor heeds it when the program it is typed in
/// was given an activation token, or gives windows the focus without one.
pub fn front(number: u64) -> Result<()> {
    let token = std::env::var("XDG_ACTIVATION_TOKEN").ok().filter(|t| !t.is_empty());
    acted(&mut connect()?, &Request::RaiseWindow { number, token })
}

/// The names of the sessions `window` shows. One that ended meanwhile has none.
fn names<'a>(window: &'a WindowInfo, sessions: &'a [SessionInfo]) -> impl Iterator<Item = &'a str> {
    window.sessions.iter().filter_map(|id| sessions.iter().find(|s| s.id == *id)).map(|s| s.name.as_str())
}

fn line(window: &WindowInfo, sessions: &[SessionInfo]) -> String {
    let focus = if window.focused { "focused" } else { "-" };
    std::iter::once(window.number.to_string().as_str()).chain([focus]).chain(names(window, sessions)).collect::<Vec<_>>().join("\t")
}

fn to_json(window: &WindowInfo, sessions: &[SessionInfo]) -> Value {
    json!({
        "number": window.number,
        "focused": window.focused,
        "used_ms": window.used_ms,
        "sessions": names(window, sessions).collect::<Vec<_>>(),
    })
}
