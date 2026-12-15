//! `lock NAME [--timeout DUR] -- COMMAND...`: COMMAND run while this holds the lock NAME, which
//! the daemon keeps; and `locks`, the locks held and waited for.

use std::{
    io::ErrorKind,
    process::{Command, ExitStatus},
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use subline_terminal_proto::{self as proto, LockInfo, Locker, Notice, Request, SessionId, SessionInfo, SessionLock};

use super::{
    Result, duration, now_ms,
    peers::ago,
    words::{Opt, options},
};

/// What ends `lock` when the lock was not taken in time, as `timeout` ends.
const TIMED_OUT: i32 = 124;

/// What ends `lock` when COMMAND could not be started, as a shell ends.
const NOT_RUN: i32 = 127;

/// A `lock` asked for.
pub struct Asked<'a> {
    name: &'a str,
    timeout: Option<Duration>,
    command: &'a [&'a str],
}

/// The words after `lock`, when they are its: a name, `--timeout` before `--`, and a command
/// after it.
pub fn words<'a>(words: &'a [&'a str]) -> Option<Asked<'a>> {
    let dash = words.iter().position(|w| *w == "--")?;
    const SPEC: &[Opt] = &[Opt::value(&["--timeout"])];
    // The name before the options or after them.
    let (name, o) = match &words[..dash] {
        [name, rest @ ..] if !name.starts_with('-') => (*name, options(rest, SPEC).filter(|o| o.rest.is_empty())?),
        before => {
            let o = options(before, SPEC)?;
            let [name] = o.rest else { return None };
            (*name, o)
        }
    };
    let command = &words[dash + 1..];
    if name.is_empty() || command.is_empty() {
        return None;
    }
    let timeout = match o.value("--timeout") {
        Some(t) => Some(duration(t)?),
        None => None,
    };
    Some(Asked { name, timeout, command })
}

/// How this process asks the daemon for the lock, on a connection each time it connects.
struct Asking {
    name: String,
    token: u64,
    session: Option<SessionId>,
    command: String,
}

impl Asking {
    /// A new connection that asked: whether it holds the lock, and who does. The daemon's
    /// refusal is the error.
    fn ask(&self) -> Result<(proto::Stream, bool, Locker)> {
        let mut daemon = super::connect()?;
        let request =
            Request::Lock { name: self.name.clone(), token: self.token, session: self.session, pid: std::process::id(), command: self.command.clone() };
        let (held, holder) = super::ask(&mut daemon, &request, |notice| match notice {
            Notice::Lock { name, held, holder } if name == self.name => Some((held, holder)),
            _ => None,
        })?;
        Ok((daemon, held, holder))
    }

    /// As [`Asking::ask`] once the connection closed (a hot restart): the daemon is tried
    /// again for up to 5 s, and gives back the place this had by its token.
    fn ask_again(&self) -> Result<(proto::Stream, bool, Locker)> {
        let by = Instant::now() + Duration::from_secs(5);
        loop {
            match self.ask() {
                Ok(asked) => return Ok(asked),
                Err(_) if Instant::now() < by => thread::sleep(Duration::from_millis(100)),
                Err(err) => return Err(err),
            }
        }
    }
}

/// Waits for the lock, runs the command holding it, and ends as the command ended.
pub fn lock(asked: Asked) -> Result<i32> {
    let asking = Asking { name: asked.name.to_owned(), token: token(), session: proto::env::own_session(), command: asked.command.join(" ") };
    let by = asked.timeout.map(|t| Instant::now() + t);
    let (mut daemon, mut held, holder) = asking.ask()?;
    if !held {
        eprintln!("subline-terminal: waiting for {}, held by {}", asking.name, about(&holder, &sessions(), now_ms()));
    }
    while !held {
        let left = by.map(|by| by.saturating_duration_since(Instant::now()));
        if left == Some(Duration::ZERO) {
            eprintln!("subline-terminal: {} was not taken in time", asking.name);
            return Ok(TIMED_OUT);
        }
        daemon.set_read_timeout(left)?;
        match proto::read::<Notice>(&mut daemon) {
            Ok(Some(Notice::Lock { name, held: true, .. })) if name == asking.name => held = true,
            Ok(Some(Notice::Error(err))) => return Err(err.into()),
            Ok(Some(_)) => {}
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Ok(None) | Err(_) => (daemon, held, _) = asking.ask_again()?,
        }
    }
    daemon.set_read_timeout(None)?;
    #[cfg(unix)]
    ending::pass_on();
    let mut child = match Command::new(asked.command[0]).args(&asked.command[1..]).spawn() {
        Ok(child) => child,
        Err(err) => {
            eprintln!("subline-terminal: cannot run {}: {err}", asked.command[0]);
            return Ok(NOT_RUN);
        }
    };
    #[cfg(unix)]
    ending::to(&child);
    ignore_interrupts();
    thread::spawn(move || hold(daemon, &asking));
    let status = child.wait()?;
    #[cfg(unix)]
    ending::over();
    Ok(code(status))
}

/// Keeps the connection that holds the lock while the command runs, which this process's end
/// closes: through a hot restart it asks again, and says so when the lock was lost.
fn hold(mut daemon: proto::Stream, asking: &Asking) {
    loop {
        match proto::read::<Notice>(&mut daemon) {
            Ok(Some(Notice::Error(err))) => eprintln!("subline-terminal: {err}"),
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => match asking.ask_again() {
                Ok((again, true, _)) => daemon = again,
                Ok((_, false, holder)) => {
                    let lost = about(&holder, &sessions(), now_ms());
                    return eprintln!("subline-terminal: {} was lost when the daemon restarted; {lost} holds it now", asking.name);
                }
                Err(err) => return eprintln!("subline-terminal: {} was lost with the daemon: {err}", asking.name),
            },
        }
    }
}

/// A number this process asks with, which no other asks with.
fn token() -> u64 {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    nanos ^ (u64::from(std::process::id()) << 32)
}

/// Ctrl+C and Ctrl+\ go to the command, which is in the same process group: this waits for it
/// to end, so that the lock is not let go while it still runs.
fn ignore_interrupts() {
    #[cfg(unix)]
    // Safety: SIG_IGN is a valid disposition, set once the command has started.
    unsafe {
        libc::signal(libc::SIGINT, libc::SIG_IGN);
        libc::signal(libc::SIGQUIT, libc::SIG_IGN);
    }
}

/// A SIGTERM sent to this process alone, as by what runs it with a time limit, goes on to the
/// command: this ends once the command has, so that the lock is not let go while it still runs.
#[cfg(unix)]
mod ending {
    use std::{
        process::Child,
        sync::atomic::{AtomicBool, AtomicI32, Ordering},
    };

    /// The command's process while it runs, else 0.
    static COMMAND: AtomicI32 = AtomicI32::new(0);
    static ASKED: AtomicBool = AtomicBool::new(false);

    extern "C" fn on_term(_: libc::c_int) {
        ASKED.store(true, Ordering::SeqCst);
        send();
    }

    fn send() {
        let pid = COMMAND.load(Ordering::SeqCst);
        if pid > 0 {
            // Safety: kill is async-signal-safe and takes no memory.
            unsafe { libc::kill(pid, libc::SIGTERM) };
        }
    }

    /// From before the command starts: one that comes while it starts is kept for it.
    pub fn pass_on() {
        // Safety: the handler only uses atomics and kill; the command starts with the default.
        unsafe { libc::signal(libc::SIGTERM, on_term as *const () as libc::sighandler_t) };
    }

    pub fn to(command: &Child) {
        COMMAND.store(command.id() as i32, Ordering::SeqCst);
        if ASKED.load(Ordering::SeqCst) {
            send();
        }
    }

    /// The command was waited for: its number may be another process's.
    pub fn over() {
        COMMAND.store(0, Ordering::SeqCst);
    }
}

/// The command's exit code; one a signal ended is 128 and the signal's number, as a shell has it.
fn code(status: ExitStatus) -> i32 {
    #[cfg(unix)]
    if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&status) {
        return 128 + signal;
    }
    status.code().unwrap_or(1)
}

/// The sessions there are, for their names; none when the daemon does not answer.
fn sessions() -> Vec<SessionInfo> {
    super::list::all().unwrap_or_default()
}

/// Who `locker` is, for a person: its session, its pid, for how long, and its command.
fn about(locker: &Locker, sessions: &[SessionInfo], now: u64) -> String {
    let session = match locker.session {
        Some(id) => match sessions.iter().find(|s| s.id == id) {
            Some(s) => format!("{} [id {id}]", s.name),
            None => format!("session {id}"),
        },
        None => "a process outside the sessions".into(),
    };
    format!("{session} (pid {}) for {}: {}", locker.pid, ago(locker.since_ms, now), locker.command)
}

/// `locks [--json]`: each lock, who holds it and who waits for it, as lines or as JSON.
pub fn locks(json: bool) -> Result<()> {
    let Some(mut daemon) = super::connect_to_running()? else {
        if json {
            println!("[]");
        }
        return Ok(());
    };
    let locks = super::ask(&mut daemon, &Request::Locks, |notice| match notice {
        Notice::Locks(locks) => Some(locks),
        _ => None,
    })?;
    let sessions = super::sessions(&mut daemon)?;
    if json {
        println!("{}", Value::Array(locks.iter().map(|l| lock_json(l, &sessions)).collect()));
    } else {
        let now = now_ms();
        for lock in &locks {
            println!("{}  held by {}", lock.name, about(&lock.holder, &sessions, now));
            for waiter in &lock.waiters {
                println!("  waiting: {}", about(waiter, &sessions, now));
            }
        }
    }
    Ok(())
}

fn locker_json(l: &Locker, sessions: &[SessionInfo]) -> Value {
    let name = l.session.and_then(|id| sessions.iter().find(|s| s.id == id)).map(|s| s.name.clone());
    json!({ "session": l.session, "session_name": name, "pid": l.pid, "command": l.command, "since_ms": l.since_ms })
}

fn lock_json(l: &LockInfo, sessions: &[SessionInfo]) -> Value {
    json!({
        "name": l.name,
        "holder": locker_json(&l.holder, sessions),
        "waiters": l.waiters.iter().map(|w| locker_json(w, sessions)).collect::<Vec<_>>(),
    })
}

/// A session's locks as `ls --json` has them: each held, or waited for and who holds it.
pub(super) fn session_locks_json(locks: &[SessionLock]) -> Value {
    let each = |l: &SessionLock| {
        let holder = l.holder.as_ref().map(|h| json!({ "session": h.session, "pid": h.pid, "command": h.command, "since_ms": h.since_ms }));
        json!({ "name": l.name, "held": l.holder.is_none(), "since_ms": l.since_ms, "holder": holder })
    };
    Value::Array(locks.iter().map(each).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_are_a_name_a_timeout_and_a_command_after_two_dashes() {
        let asked = words(&["bench", "--timeout", "5m", "--", "cargo", "bench", "--", "x"]).unwrap();
        assert_eq!((asked.name, asked.timeout, asked.command), ("bench", Some(Duration::from_secs(300)), &["cargo", "bench", "--", "x"][..]));
        let asked = words(&["--timeout", "90s", "bench", "--", "make"]).unwrap();
        assert_eq!((asked.name, asked.timeout), ("bench", Some(Duration::from_secs(90))));
        assert!(words(&["bench", "--", "make"]).unwrap().timeout.is_none());
        for wrong in [
            &["bench", "make"][..],
            &["bench", "--"],
            &["--", "make"],
            &["a", "b", "--", "make"],
            &["bench", "--timeout", "soon", "--", "make"],
            &["bench", "--wait", "--", "x"],
        ] {
            assert!(words(wrong).is_none(), "{wrong:?}");
        }
    }

    #[test]
    fn a_locker_is_told_by_its_session_name_else_as_outside() {
        let sessions = vec![crate::cli::fixtures::session(5, std::path::Path::new("/r"), None, None)];
        let name = &sessions[0].name;
        let locker = |session| Locker { session, pid: 40, command: "cargo bench".into(), since_ms: 1000 };
        assert_eq!(about(&locker(Some(SessionId(5))), &sessions, 121_000), format!("{name} [id 5] (pid 40) for 2m: cargo bench"));
        assert_eq!(about(&locker(Some(SessionId(6))), &sessions, 1000), "session 6 (pid 40) for 0s: cargo bench");
        assert_eq!(about(&locker(None), &sessions, 1000), "a process outside the sessions (pid 40) for 0s: cargo bench");
    }
}
