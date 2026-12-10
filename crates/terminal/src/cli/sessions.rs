//! The commands on sessions that need no window: `ls`, `new -d`, `run -d`, `kill`, `rename`, `send`,
//! `capture`, `history` and `exec`.

use std::io::IsTerminal;
use std::time::{Duration, Instant};

use subline_terminal_core::{keys, tree};
use subline_terminal_proto::{self as proto, Act, Exit, Notice, Request};

use super::status::{duration, now_ms};

pub fn list() -> Result<(), Box<dyn std::error::Error>> {
    let Some(mut daemon) = super::connect_to_running()? else {
        return Ok(());
    };
    proto::write(&mut daemon, &Request::List)?;
    while let Some(notice) = proto::read::<Notice>(&mut daemon)? {
        if let Notice::Sessions(sessions) = notice {
            // As a tree: a session under its parent, two spaces in for each parent above it.
            let rows: Vec<[String; 3]> = tree::rows(&sessions, false)
                .into_iter()
                .map(|tree::Row { index, depth }| {
                    let s = &sessions[index];
                    let state = match (s.ended, s.attached) {
                        (Some(Exit { code: Some(code) }), _) => format!("ended ({code})"),
                        (Some(Exit { code: None }), _) => "ended".to_owned(),
                        (None, 0) => "detached".to_owned(),
                        (None, n) => format!("attached ({n})"),
                    };
                    [format!("{}{}", "  ".repeat(depth), s.name), state, s.title.clone()]
                })
                .collect();
            for line in table(&rows, std::io::stdout().is_terminal()) {
                println!("{line}");
            }
            break;
        }
    }
    Ok(())
}

/// The lines of `ls`: the columns apart by a tab, or on a terminal (`aligned`) apart by spaces
/// up to the widest of each column, as a tab would not line up the names a tree indents.
fn table(rows: &[[String; 3]], aligned: bool) -> Vec<String> {
    use unicode_width::UnicodeWidthStr;
    if !aligned {
        return rows.iter().map(|r| r.join("\t")).collect();
    }
    let wide = |c: usize| rows.iter().map(|r| r[c].width()).max().unwrap_or(0);
    let (names, states) = (wide(0), wide(1));
    let pad = |s: &str, to: usize| format!("{s}{}", " ".repeat(to - s.width()));
    rows.iter().map(|[name, state, title]| format!("{}  {}  {title}", pad(name, names), pad(state, states)).trim_end().to_owned()).collect()
}

/// A new session with no window on it, at 80 × 24 until one shows it, listed under session
/// `parent` if given, which must be running; its name is printed.
pub fn detached(name: Option<String>, command: Option<Vec<String>>, parent: Option<&str>) -> Result<(), Box<dyn std::error::Error>> {
    let mut daemon = proto::client::connect_or_start(&super::session_env())?;
    let parent = match parent {
        Some(parent) => {
            let list = super::status::sessions(&mut daemon)?;
            let session = list.iter().find(|s| s.name == parent).ok_or_else(|| format!("no session {parent}"))?;
            if session.ended.is_some() {
                return Err(format!("{parent} has ended: an ended session is no parent").into());
            }
            Some(session.id)
        }
        None => None,
    };
    let size = proto::Size { cols: 80, rows: 24, cell_width: 0, cell_height: 0 };
    let cwd = std::env::current_dir().ok();
    let request = Request::New { name, size, cwd, command: command.unwrap_or_default() };
    proto::write(&mut daemon, &request)?;
    while let Some(notice) = proto::read::<Notice>(&mut daemon)? {
        match notice {
            Notice::Error(err) => return Err(err.into()),
            Notice::Attached { name } => {
                println!("{name}");
                return match parent {
                    // Set after it is made, as the window's drag does; a refusal is the answer.
                    Some(parent) => {
                        proto::write(&mut daemon, &Request::named(&name, Act::SetParent(Some(parent))))?;
                        super::status::sessions(&mut daemon).map(drop).map_err(|e| format!("{name} is not under its parent: {e}").into())
                    }
                    None => Ok(()),
                };
            }
            _ => {}
        }
    }
    Err("the daemon hung up".into())
}

pub fn kill(name: &str) -> Result<(), Box<dyn std::error::Error>> {
    act(name, Act::Kill)
}

/// Ends every session whose git work tree is the one `path` is in, as `ls --json` gives each
/// its `tree`, and prints the name of each. Sessions are named by number, so one renamed
/// meanwhile is still the one listed.
pub fn kill_tree(path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let real = subline_terminal_core::worktree::real;
    let Some(root) = subline_terminal_core::worktree::tree(&real(std::path::Path::new(path))).map(|t| real(&t.root)) else {
        return Err(format!("{path} is in no git work tree").into());
    };
    let mut daemon = super::connect()?;
    let listed = super::status::sessions(&mut daemon)?;
    let ending: Vec<_> = listed.iter().filter(|s| super::status::tree_of(s).is_some_and(|t| real(&t.root) == root)).collect();
    for s in &ending {
        proto::write(&mut daemon, &Request::numbered(s.id, Act::Kill))?;
    }
    // The list asked for after them is the answer that they were taken.
    super::status::sessions(&mut daemon)?;
    for s in ending {
        println!("{}", s.name);
    }
    Ok(())
}

/// Names session `name` `to`; a name another session has is refused, not numbered.
pub fn rename(name: &str, to: &str) -> Result<(), Box<dyn std::error::Error>> {
    act(name, Act::Rename { to: to.to_owned(), numbered: false })
}

/// Asks the daemon for `act` on session `name`, and ends with its refusal when there is one: the
/// list asked for after it is the answer that it was taken.
fn act(name: &str, act: Act) -> Result<(), Box<dyn std::error::Error>> {
    let mut daemon = super::connect()?;
    proto::write(&mut daemon, &Request::named(name, act))?;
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

/// How long `send --enter` waits for the session to write what was typed before it types the
/// Enter all the same: a program that echoes nothing takes the Enter after this.
const ECHO_WITHIN: Duration = Duration::from_secs(1);

/// What `send` does besides typing the text.
#[derive(Debug, Default, PartialEq, Eq)]
struct Sending {
    /// Enter is typed after the text, apart from it.
    enter: bool,
    /// The time before the text is typed is printed, for `wait --since`.
    mark: bool,
    /// It waits until the session wrote and then wrote nothing for this long.
    quiet: Option<Duration>,
    /// How long it waits for that at most.
    timeout: Option<Duration>,
}

const SEND_USAGE: &str = "send NAME TEXT [--enter] [--mark] [--wait [500ms]] [--timeout 1m]";

fn sending(text: &str, rest: &[&str]) -> Result<Sending, &'static str> {
    // `send NAME --enter` would type the flag.
    if matches!(text, "--enter" | "--mark" | "--wait" | "--timeout") {
        return Err(SEND_USAGE);
    }
    let mut asked = Sending::default();
    let mut words = rest.iter().peekable();
    while let Some(word) = words.next() {
        match *word {
            "--enter" => asked.enter = true,
            "--mark" => asked.mark = true,
            "--wait" => asked.quiet = Some(words.next_if(|w| duration(w).is_some()).and_then(|w| duration(w)).unwrap_or(Duration::from_millis(500))),
            "--timeout" => asked.timeout = Some(words.next().and_then(|t| duration(t)).ok_or(SEND_USAGE)?),
            _ => return Err(SEND_USAGE),
        }
    }
    if asked.timeout.is_some() && asked.quiet.is_none() {
        return Err(SEND_USAGE);
    }
    Ok(asked)
}

/// `send NAME TEXT [--enter] [--mark] [--wait [500ms]] [--timeout 1m]`: TEXT typed into the
/// session as it is.
///
/// With `--enter`, Enter is typed after it in a write of its own, once the session wrote what
/// it got: a line editor that reads in raw mode takes a text and a CR that come in one read as
/// pasted text, and the CR as a newline of it. Where the program asked for bracketed paste the
/// text goes as a paste. With `--mark`, the time before the text is typed is printed. With
/// `--wait`, it ends when the session wrote and then wrote nothing for that long; 2 when the
/// time ran out first.
pub fn send(name: &str, text: &str, rest: &[&str]) -> Result<i32, Box<dyn std::error::Error>> {
    let Sending { enter, mark, quiet, timeout } = sending(text, rest)?;
    let timeout = timeout.unwrap_or(Duration::from_secs(60));
    let mut daemon = super::connect()?;
    // The last output's time, None once the session ended.
    let written = |daemon: &mut proto::Stream| -> Result<Option<u64>, Box<dyn std::error::Error>> {
        let list = ask(daemon, &Request::List, |n| if let Notice::Sessions(list) = n { Some(list) } else { None })?;
        let s = list.into_iter().find(|s| s.name == name).ok_or_else(|| format!("no session {name} (renamed or ended)"))?;
        Ok(s.ended.is_none().then_some(s.active_ms))
    };
    let before = written(&mut daemon)?;
    let bytes = match enter && before.is_some() && peek(&mut daemon, name, 1)?.modes.bracketed_paste {
        true => keys::bracketed(&keys::pasted(text)),
        false => text.as_bytes().to_vec(),
    };
    let since = now_ms();
    proto::write(&mut daemon, &Request::named(name, Act::Send { bytes, from: proto::env::own_session() }))?;
    let mut now = written(&mut daemon)?;
    if enter {
        let typed = Instant::now();
        while now.is_some() && now == before && typed.elapsed() < ECHO_WITHIN {
            std::thread::sleep(Duration::from_millis(10));
            now = written(&mut daemon)?;
        }
        // No sender: the text was the message, and this is its end.
        proto::write(&mut daemon, &Request::named(name, Act::Send { bytes: b"\r".to_vec(), from: None }))?;
        now = written(&mut daemon)?;
    }
    if mark {
        println!("{since}");
    }
    let (Some(quiet), Some(mut seen)) = (quiet, before) else { return Ok(0) };
    // Output came when the time of the last one changed; it settled when it has not for `quiet`.
    let (until, mut came, mut changed) = (Instant::now() + timeout, false, Instant::now());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ls_parts_its_columns_by_a_tab_and_on_a_terminal_lines_them_up() {
        let row = |a: &str, b: &str, c: &str| [a.to_owned(), b.to_owned(), c.to_owned()];
        let rows = [row("lead", "attached (1)", "작업"), row("  worker", "detached", ""), row("한글", "ended", "x")];
        assert_eq!(table(&rows, false), ["lead\tattached (1)\t작업", "  worker\tdetached\t", "한글\tended\tx"]);
        assert_eq!(
            table(&rows, true),
            ["lead      attached (1)  작업", "  worker  detached", "한글      ended         x"],
            "a wide character takes two columns"
        );
    }

    #[test]
    fn send_reads_what_it_does_besides_typing() {
        assert_eq!(sending("text", &[]), Ok(Sending::default()));
        assert_eq!(
            sending("text", &["--enter", "--mark", "--wait", "--timeout", "5s"]),
            Ok(Sending { enter: true, mark: true, quiet: Some(Duration::from_millis(500)), timeout: Some(Duration::from_secs(5)) })
        );
        assert_eq!(sending("text", &["--wait", "2s", "--enter"]).map(|s| (s.quiet, s.enter)), Ok((Some(Duration::from_secs(2)), true)));
        assert_eq!(sending("text", &["--timeout", "5s"]), Err(SEND_USAGE), "a time to wait at most, and no wait");
        assert_eq!(sending("text", &["--bad"]), Err(SEND_USAGE));
        for flag in ["--enter", "--mark", "--wait", "--timeout"] {
            assert_eq!(sending(flag, &[]), Err(SEND_USAGE), "{flag} in the text's place would be typed");
        }
    }
}
