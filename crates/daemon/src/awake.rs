//! Keeping the machine from going to sleep by itself while an agent works in a session. The
//! screen may turn off. What holds it ends with the daemon, however that ends.

#[cfg(windows)]
use std::sync::mpsc;
use std::{thread::JoinHandle, time::Duration};

use crate::program::{Events, Message};

/// How long it is held after the last session at work: the next turn often follows at once.
const LINGER_MS: u64 = 30_000;
/// How often the sessions are looked at while one is at work or the machine is held.
const LOOK: Duration = Duration::from_secs(10);
/// How long after it could not be held it is tried again.
const AGAIN_MS: u64 = 10 * 60_000;

#[derive(Default)]
pub(crate) struct Awake {
    held: Option<Held>,
    /// Counts the holds, so that the end of one is not taken for another's.
    holds: u64,
    /// When a session was last seen at work, milliseconds since the Unix epoch.
    worked_ms: u64,
    /// When holding last failed.
    failed_ms: Option<u64>,
}

struct Held {
    hold: u64,
    /// Let go when this is dropped.
    lets_go: LetsGo,
    waits: JoinHandle<()>,
}

impl Awake {
    /// Holds or lets go at `now`, `wanted` as the settings say and `working` when a session is
    /// at work: how long until it is to be looked at again, when it is.
    pub(crate) fn see_to(&mut self, wanted: bool, working: bool, now: u64, events: &Events) -> Option<Duration> {
        if working {
            self.worked_ms = now;
        }
        let hold = wanted && (working || (self.held.is_some() && now < self.worked_ms.saturating_add(LINGER_MS)));
        if !hold {
            self.let_go();
        } else if self.held.is_none() && self.failed_ms.is_none_or(|at| now >= at.saturating_add(AGAIN_MS)) {
            self.holds += 1;
            let hold = self.holds;
            let ended = events.clone();
            match start(move |why| drop(ended.send(Message::AwakeEnded { hold, why }))) {
                Ok((lets_go, waits)) => self.held = Some(Held { hold, lets_go, waits }),
                Err(why) => drop(events.send(Message::AwakeEnded { hold, why })),
            }
        }
        (working || self.held.is_some()).then_some(LOOK)
    }

    /// What held the machine as `hold` ended by itself at `now`: whether that is news.
    pub(crate) fn ended(&mut self, hold: u64, now: u64) -> bool {
        if hold != self.holds || self.held.as_ref().is_some_and(|h| h.hold != hold) {
            return false;
        }
        self.held = None;
        self.failed_ms = Some(now);
        true
    }

    /// The machine may sleep again. The thread that waits for what held it, when one did.
    pub(crate) fn let_go(&mut self) -> Option<JoinHandle<()>> {
        let Held { lets_go, waits, .. } = self.held.take()?;
        // What ends from now on ends as asked.
        self.holds += 1;
        drop(lets_go);
        Some(waits)
    }
}

/// The input of the program that holds it: at its end the program ends.
#[cfg(unix)]
type LetsGo = std::process::ChildStdin;
#[cfg(windows)]
type LetsGo = mpsc::Sender<()>;

/// The program that keeps the machine awake for as long as the `cat` it runs does. `idle` is
/// the machine's going to sleep by itself: `sleep` would refuse the user's own too, and with it
/// the lid and the keys of a desktop that asks logind to sleep.
#[cfg(target_os = "macos")]
const HOLDS: &[&str] = &["caffeinate", "-i", "cat"];
#[cfg(all(unix, not(target_os = "macos")))]
const HOLDS: &[&str] = &["systemd-inhibit", "--what=idle", "--mode=block", "--who=subline-terminal", "--why=An agent is working in a terminal session", "cat"];

/// Holds the machine awake until the first is dropped; `ended` is told why it ended.
#[cfg(unix)]
fn start(ended: impl FnOnce(String) + Send + 'static) -> Result<(LetsGo, JoinHandle<()>), String> {
    use std::{
        io::Read,
        process::{Command, Stdio},
    };
    let mut command = Command::new(HOLDS[0]);
    command.args(&HOLDS[1..]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|err| format!("{}: {err}", HOLDS[0]))?;
    let (Some(input), Some(errors)) = (child.stdin.take(), child.stderr.take()) else {
        return Err(format!("{} has no input", HOLDS[0]));
    };
    let waits = std::thread::spawn(move || {
        let mut said = Vec::new();
        let _ = errors.take(4096).read_to_end(&mut said);
        let how = child.wait().map_or_else(|err| err.to_string(), |status| status.to_string());
        let said = String::from_utf8_lossy(&said).trim().to_owned();
        ended(format!("{}: {}", HOLDS[0], if said.is_empty() { how } else { said }));
    });
    Ok((input, waits))
}

/// As above, by a thread of its own: the state is the thread's that sets it.
#[cfg(windows)]
fn start(ended: impl FnOnce(String) + Send + 'static) -> Result<(LetsGo, JoinHandle<()>), String> {
    use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
    let (lets_go, waits_for) = mpsc::channel::<()>();
    let waits = std::thread::spawn(move || {
        // Safety: it takes flags alone, and tells 0 when it failed.
        if unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) } == 0 {
            return ended("SetThreadExecutionState failed".into());
        }
        let _ = waits_for.recv();
        // Safety: as above.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    });
    Ok((lets_go, waits))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn it_is_held_a_while_after_the_last_work_and_not_at_all_unwanted() {
        let (events, _ended) = std::sync::mpsc::channel();
        let mut awake = Awake::default();
        assert_eq!(awake.see_to(true, false, 1000, &events), None, "nothing works");
        assert!(awake.held.is_none());
        // Held already, as far as this goes: no program of the system's is run here.
        let mut held = std::process::Command::new("cat").stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).spawn().unwrap();
        let lets_go = held.stdin.take().unwrap();
        awake.held = Some(Held { hold: 0, lets_go, waits: std::thread::spawn(move || drop(held.wait())) });
        assert_eq!(awake.see_to(true, true, 2000, &events), Some(LOOK));
        assert_eq!(awake.see_to(true, false, 2000 + LINGER_MS - 1, &events), Some(LOOK), "a moment more");
        assert_eq!(awake.see_to(true, false, 2000 + LINGER_MS, &events), None);
        assert!(awake.held.is_none());
        assert!(!awake.ended(0, 0), "it was let go: its end is no news");
        assert_eq!(awake.see_to(false, true, 90_000, &events), Some(LOOK), "the setting may be turned on");
        assert!(awake.held.is_none());
    }
}
