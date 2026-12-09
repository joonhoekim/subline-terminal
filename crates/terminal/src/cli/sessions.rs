//! The commands on sessions that need no window: `ls`, `new -d`, `run -d`, `kill`, `send`,
//! `capture`, `history` and `exec`.

use std::time::{Duration, Instant};

use subline_terminal_core::tree;
use subline_terminal_proto::{self as proto, Act, Exit, Notice, Request};

use super::status::duration;

pub fn list() -> Result<(), Box<dyn std::error::Error>> {
    let Some(mut daemon) = super::connect_to_running()? else {
        return Ok(());
    };
    proto::write(&mut daemon, &Request::List)?;
    while let Some(notice) = proto::read::<Notice>(&mut daemon)? {
        if let Notice::Sessions(sessions) = notice {
            // As a tree: a session under its parent, two spaces in for each parent above it.
            for tree::Row { index, depth } in tree::rows(&sessions, false) {
                let s = &sessions[index];
                let state = match (s.ended, s.attached) {
                    (Some(Exit { code: Some(code) }), _) => format!("ended ({code})"),
                    (Some(Exit { code: None }), _) => "ended".to_owned(),
                    (None, 0) => "detached".to_owned(),
                    (None, n) => format!("attached ({n})"),
                };
                println!("{}{}\t{state}\t{}", "  ".repeat(depth), s.name, s.title);
            }
            break;
        }
    }
    Ok(())
}

/// A new session with no window on it, at 80 × 24 until one shows it; its name is printed.
pub fn detached(name: Option<String>, command: Option<Vec<String>>) -> Result<(), Box<dyn std::error::Error>> {
    let mut daemon = proto::client::connect_or_start(&super::session_env())?;
    let size = proto::Size { cols: 80, rows: 24, cell_width: 0, cell_height: 0 };
    let cwd = std::env::current_dir().ok();
    let request = Request::New { name, size, cwd, command: command.unwrap_or_default() };
    proto::write(&mut daemon, &request)?;
    while let Some(notice) = proto::read::<Notice>(&mut daemon)? {
        match notice {
            Notice::Error(err) => return Err(err.into()),
            Notice::Attached { name } => {
                println!("{name}");
                return Ok(());
            }
            _ => {}
        }
    }
    Err("the daemon hung up".into())
}

pub fn kill(name: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mut daemon = super::connect()?;
    proto::write(&mut daemon, &Request::named(name, Act::Kill))?;
    proto::write(&mut daemon, &Request::List)?;
    while let Some(notice) = proto::read::<Notice>(&mut daemon)? {
        match notice {
            Notice::Error(err) => return Err(err.into()),
            Notice::Sessions(_) => break,
            _ => {}
        }
    }
    Ok(())
}

/// `send NAME TEXT [--wait [500ms]] [--timeout 1m]`: with `--wait`, until the session wrote
/// and then wrote nothing for that long; 2 when the time ran out first.
pub fn send(name: &str, text: &str, rest: &[&str]) -> Result<i32, Box<dyn std::error::Error>> {
    const USAGE: &str = "send NAME TEXT [--wait [500ms]] [--timeout 1m]";
    // `send NAME --wait` would type the flag.
    if matches!(text, "--wait" | "--timeout") {
        return Err(USAGE.into());
    }
    let (mut quiet, mut timeout) = (None, None);
    let mut words = rest.iter().peekable();
    while let Some(word) = words.next() {
        match *word {
            "--wait" => quiet = Some(words.next_if(|w| duration(w).is_some()).and_then(|w| duration(w)).unwrap_or(Duration::from_millis(500))),
            "--timeout" => timeout = Some(words.next().and_then(|t| duration(t)).ok_or(USAGE)?),
            _ => return Err(USAGE.into()),
        }
    }
    if timeout.is_some() && quiet.is_none() {
        return Err(USAGE.into());
    }
    let timeout = timeout.unwrap_or(Duration::from_secs(60));
    let mut daemon = super::connect()?;
    // The last output's time, None once the session ended.
    let written = |daemon: &mut proto::Stream| -> Result<Option<u64>, Box<dyn std::error::Error>> {
        let list = ask(daemon, &Request::List, |n| if let Notice::Sessions(list) = n { Some(list) } else { None })?;
        let s = list.into_iter().find(|s| s.name == name).ok_or_else(|| format!("no session {name} (renamed or ended)"))?;
        Ok(s.ended.is_none().then_some(s.active_ms))
    };
    let before = written(&mut daemon)?;
    let typed = Act::Send { bytes: text.as_bytes().to_vec(), from: proto::env::own_session() };
    proto::write(&mut daemon, &Request::named(name, typed))?;
    let after = written(&mut daemon)?;
    let (Some(quiet), Some(mut seen)) = (quiet, before) else { return Ok(0) };
    // Output came when the time of the last one changed; it settled when it has not for `quiet`.
    let (until, mut came, mut changed) = (Instant::now() + timeout, false, Instant::now());
    let mut now = after;
    loop {
        match now {
            None => return Ok(0),
            Some(t) if t != seen => (seen, came, changed) = (t, true, Instant::now()),
            Some(_) if came && changed.elapsed() >= quiet => {
                super::read_named(&mut daemon, name);
                return Ok(0);
            }
            Some(_) => {}
        }
        if Instant::now() >= until {
            return Ok(2);
        }
        std::thread::sleep(Duration::from_millis(50));
        now = written(&mut daemon)?;
    }
}

/// What `pick` takes from the notices that answer `request`, or the daemon's error.
fn ask<T>(daemon: &mut proto::Stream, request: &Request, mut pick: impl FnMut(Notice) -> Option<T>) -> Result<T, Box<dyn std::error::Error>> {
    proto::write(daemon, request)?;
    while let Some(notice) = proto::read::<Notice>(daemon)? {
        if let Notice::Error(err) = notice {
            return Err(err.into());
        }
        if let Some(t) = pick(notice) {
            return Ok(t);
        }
    }
    Err("the daemon hung up".into())
}

fn peek(daemon: &mut proto::Stream, name: &str, rows: u16) -> Result<proto::Screen, Box<dyn std::error::Error>> {
    let request = Request::named(name, Act::Peek { offset: 0, rows });
    ask(daemon, &request, |n| match n {
        Notice::Peek { screen, .. } => Some(screen),
        _ => None,
    })?
    .ok_or_else(|| format!("no session {name}").into())
}

/// `capture NAME [-n LINES] [--rows]`: the session's last LINES lines, its whole history
/// without. A line is what the program printed as one: the rows the terminal wrapped it into
/// are joined back. With `--rows` it is each row of the screen, as wide as the session.
///
/// One look asks for one row first to learn how many there are, as the rows past them would
/// come as blank cells. The last lines are looked for in more rows until there are more of them
/// than asked: the first of the rows read may begin in the middle of its line.
pub fn capture(name: &str, options: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
    const USAGE: &str = "capture NAME [-n LINES] [--rows]";
    let (mut last, mut by_rows) = (None, false);
    let mut words = options.iter();
    while let Some(word) = words.next() {
        match *word {
            "-n" => {
                let n = words.next().ok_or(USAGE)?;
                last = Some(n.parse::<usize>().map_err(|_| format!("not a number of lines: {n}"))?);
            }
            "--rows" => by_rows = true,
            _ => return Err(USAGE.into()),
        }
    }
    if last == Some(0) {
        return Ok(());
    }
    let mut daemon = super::connect()?;
    let all = (peek(&mut daemon, name, 1)?.history + 1).min(u16::MAX as usize);
    let mut rows = last.unwrap_or(all).clamp(1, all);
    let mut printed = loop {
        let screen = peek(&mut daemon, name, rows as u16)?;
        if by_rows {
            break screen.text();
        }
        let lines = screen.lines();
        match last {
            Some(n) if lines.len() <= n && rows < all => rows = rows.saturating_mul(2).min(all),
            _ => break lines[lines.len().saturating_sub(last.unwrap_or(usize::MAX))..].to_vec(),
        }
    };
    while printed.last().is_some_and(String::is_empty) {
        printed.pop();
    }
    for line in printed {
        println!("{line}");
    }
    super::read_named(&mut daemon, name);
    Ok(())
}

fn commands(daemon: &mut proto::Stream, name: &str) -> Result<Vec<proto::Command>, Box<dyn std::error::Error>> {
    ask(daemon, &Request::named(name, Act::History), |n| match n {
        Notice::History(h) => Some(h),
        _ => None,
    })
}

/// The commands typed at the session's prompts, the oldest first: how each ended, how long it
/// ran, what it was.
pub fn history(name: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mut daemon = super::connect()?;
    for c in commands(&mut daemon, name)?.iter().rev() {
        let status = match (c.done, c.status) {
            (false, _) => "…".to_owned(),
            (true, Some(s)) => s.to_string(),
            (true, None) => "-".to_owned(),
        };
        let ms = c.ms.map_or("-".to_owned(), |ms| format!("{ms}ms"));
        println!("{status}\t{ms}\t{}", c.text);
    }
    super::read_named(&mut daemon, name);
    Ok(())
}

/// `line` typed at the session's prompt; once its next prompt comes, its output printed and its
/// status returned. The prompts are the shell integration's (OSC 133), so a shell without it is
/// told apart by the line never showing as a command. Not typed into a full-screen program, nor
/// while the last command runs: the keys would go to it. A line the shell gave no status for (it
/// ran nothing, or the shell took its integration from an older version) is an error, not a
/// success.
pub fn exec(name: &str, line: &str) -> Result<i32, Box<dyn std::error::Error>> {
    if line.contains(['\n', '\r']) {
        return Err("exec takes one line".into());
    }
    let mut daemon = super::connect()?;
    let sessions = ask(&mut daemon, &Request::List, |n| match n {
        Notice::Sessions(s) => Some(s),
        _ => None,
    })?;
    match sessions.iter().find(|s| s.name == name) {
        None => return Err(format!("no session {name}").into()),
        Some(s) if s.ended.is_some() => return Err(format!("{name} has ended").into()),
        Some(_) => {}
    }
    if peek(&mut daemon, name, 1)?.modes.alt_screen {
        return Err(format!("{name} shows a full-screen program").into());
    }
    let before = commands(&mut daemon, name)?;
    if before.first().is_some_and(|c| !c.done) {
        return Err(format!("{name} is still running {}", before[0].text).into());
    }
    // The number, not the count: once the history is full, old prompts go as new ones come.
    let last = before.first().map(|c| c.n);
    let enter = if cfg!(windows) { "\r" } else { "\n" };
    let request = Request::named(name, Act::Send { bytes: format!("{line}{enter}").into_bytes(), from: proto::env::own_session() });
    proto::write(&mut daemon, &request)?;
    let (typed, mut seen) = (Instant::now(), false);
    let command = loop {
        match commands(&mut daemon, name)?.into_iter().next() {
            Some(c) if Some(c.n) != last => {
                if c.done {
                    break c;
                }
                seen = true;
            }
            _ if seen => return Err(format!("{name}: the command's output outgrew the history, so how it ended is lost").into()),
            _ if typed.elapsed() > Duration::from_secs(5) => {
                return Err(
                    format!("{name} shows no prompts: exec needs the shell integration (bash, PowerShell), and output no longer than the history").into()
                );
            }
            _ => {}
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let output = ask(&mut daemon, &Request::named(name, Act::CommandOutput { below: command.line }), |n| match n {
        Notice::CommandOutput(text) => Some(text),
        _ => None,
    })?;
    if !output.is_empty() {
        println!("{output}");
    }
    super::read_named(&mut daemon, name);
    command.status.ok_or_else(|| {
        format!("{name}'s shell did not tell how the line ended: it ran nothing, or the shell has an older integration (a new session has this one)").into()
    })
}
