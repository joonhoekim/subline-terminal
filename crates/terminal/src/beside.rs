//! `run --beside` and `attach --beside`: a session shown in a pane beside the session the
//! command runs in, by the window that shows that one. The command's connection never shows a
//! session itself, so it takes no session's size.

use std::time::{Duration, Instant};

use subline_terminal_proto::{self as proto, Notice, Request};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// How long the window's answer is waited for.
const WAIT: Duration = Duration::from_secs(5);

/// A new session of `command`, by `name` if given, shown beside this one; its name is printed.
pub fn run(name: Option<String>, command: Vec<String>, focus: bool) -> Result<()> {
    crate::config::Config::load().0.for_sessions();
    let mut daemon = proto::connect_or_start()?;
    // Its environment is this program's, as a program it starts would have.
    proto::write(&mut daemon, &Request::Environment(proto::environment()))?;
    let size = proto::Size { cols: 80, rows: 24, cell_width: 0, cell_height: 0 };
    let cwd = std::env::current_dir().ok();
    proto::write(&mut daemon, &Request::Run { name, size, cwd, command })?;
    let name = loop {
        match proto::read::<Notice>(&mut daemon)? {
            Some(Notice::Error(err)) => return Err(err.into()),
            Some(Notice::Attached { name }) => break name,
            Some(_) => {}
            None => return Err("the daemon hung up".into()),
        }
    };
    // Left at once: attached, this connection would own it and the window's pane would not.
    proto::write(&mut daemon, &Request::Detach)?;
    show(&mut daemon, &name, focus)
}

/// Session `name` shown beside this one; its name is printed.
pub fn attach(name: &str, focus: bool) -> Result<()> {
    let mut daemon = proto::connect()?;
    show(&mut daemon, name, focus)
}

/// Asks for session `name` beside this one and prints its name once the window answered, why
/// it is not shown on stderr. Not shown, it stays in the list all the same: that is no failure.
fn show(daemon: &mut proto::Stream, name: &str, focus: bool) -> Result<()> {
    let Some(of) = proto::own_session() else {
        // Of a session there is, as the daemon would say.
        let list = crate::status::sessions(daemon)?;
        if !list.iter().any(|s| s.name == name) {
            return Err(format!("no session {name}").into());
        }
        return not_shown(name, &format!("not run in a subline-terminal session (no ${})", proto::ID_VAR));
    };
    proto::write(daemon, &Request::ShowBeside { of, name: name.to_owned(), focus })?;
    let until = Instant::now() + WAIT;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return not_shown(name, "no window answered in time");
        }
        daemon.set_read_timeout(Some(left))?;
        match proto::read::<Notice>(daemon) {
            // A notice cut short by the time out: nothing more is read on this connection.
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                return not_shown(name, "no window answered in time");
            }
            Ok(Some(Notice::Error(err))) => return Err(err.into()),
            Ok(Some(Notice::Shown { result: Ok(()), .. })) => {
                println!("{name}");
                return Ok(());
            }
            Ok(Some(Notice::Shown { result: Err(why), .. })) => return not_shown(name, &why),
            Ok(Some(_)) => {}
            Ok(None) => return not_shown(name, "the daemon restarted before a window answered"),
            Err(e) => return not_shown(name, &format!("the daemon went before a window answered: {e}")),
        }
    }
}

fn not_shown(name: &str, why: &str) -> Result<()> {
    eprintln!("subline-terminal: {name} is not shown beside this session: {why}");
    println!("{name}");
    Ok(())
}
