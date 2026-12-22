//! The machines as a list tells them (`remote --list`): when each was reached last, whether an
//! ssh connection to it is up, and the version there; and one of them asked anew.

use std::{
    path::Path,
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, SystemTime},
};

use super::{PROGRAM, again, dir, quiet_ssh};

/// How long a machine has to answer [`asked`]; ssh gives up on connecting after 10.
const WITHIN: Duration = Duration::from_secs(15);
/// The most machines asked at a time.
const AT_ONCE: usize = 16;
/// The file in a relay's folder with what `--version` said there.
const VERSION: &str = "version";

/// What is known of a machine, nothing being sent to find out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Host {
    pub name: String,
    /// When it was reached last from a window or by `remote`.
    pub reached: Option<SystemTime>,
    /// An ssh connection of the relay's to it is up.
    pub connected: bool,
    pub version: Option<Version>,
}

/// A program's version and protocol, as its `--version` says them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub version: String,
    pub protocol: u32,
}

impl Version {
    /// Of `subline-terminal 0.2.0 (2026-01-02, protocol 41, ...)`; what the shell there said
    /// before it is passed over.
    fn of(said: &str) -> Option<Self> {
        said.lines().find_map(|line| {
            let (version, rest) = line.strip_prefix(PROGRAM)?.strip_prefix(' ')?.split_once(' ')?;
            let protocol = rest.split_once("protocol ")?.1;
            let digits = protocol.find(|c: char| !c.is_ascii_digit()).unwrap_or(protocol.len());
            let plain = version.len() < 64 && version.bytes().all(|b| b.is_ascii_graphic());
            if plain { Some(Self { version: version.to_owned(), protocol: protocol[..digits].parse().ok()? }) } else { None }
        })
    }

    /// Whether a window here can attach to a daemon there.
    pub fn compatible(&self) -> bool {
        self.protocol == crate::VERSION
    }
}

/// What `said`, the other machine's `--version`, is kept for the list.
pub(super) fn keep(dir: &Path, said: &str) {
    let _ = std::fs::write(dir.join(VERSION), said);
}

/// `name` as it is known here.
pub fn known(name: &str) -> Host {
    let dir = dir(&crate::paths::local_socket_path(), name);
    let file = dir.join("host");
    // Two names can have one folder: it is the one's written in it.
    let its = std::fs::read_to_string(&file).is_ok_and(|n| n.trim() == name);
    Host {
        name: name.to_owned(),
        reached: file.metadata().and_then(|m| m.modified()).ok().filter(|_| its),
        connected: dir.join("ssh").exists() && master_answers(&dir, name),
        version: std::fs::read_to_string(dir.join(VERSION)).ok().filter(|_| its).and_then(|said| Version::of(&said)),
    }
}

/// Whether the ssh connection the relay's ssh share is there: its socket is left behind when
/// this machine went down. Nothing is sent to the other.
fn master_answers(dir: &Path, name: &str) -> bool {
    let control = format!("ControlPath={}", dir.join("ssh").display());
    let mut ssh = Command::new("ssh");
    ssh.args(["-F", "none", "-o", &control, "-O", "check", "--", name]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    matches!(again::run_apart(&mut ssh, Duration::from_secs(2), &|| false), Ok(Some((status, ..))) if status.success())
}

/// `names` as they are known here ([`known`]), in the same order.
pub fn all_known(names: &[String]) -> Vec<Host> {
    each(names, known)
}

/// Each of `names` reached through ssh now, which asks the user nothing: the version there, or
/// why there is none. In the same order.
pub fn asked(names: &[String]) -> Vec<Result<Version, String>> {
    each(names, version_on)
}

/// What `of` gives for each of `names`, worked out side by side.
fn each<T: Send>(names: &[String], of: impl Fn(&str) -> T + Sync) -> Vec<T> {
    let next = Mutex::new(names.iter().enumerate());
    let mut found: Vec<(usize, T)> = std::thread::scope(|scope| {
        let works: Vec<_> = (0..names.len().min(AT_ONCE))
            .map(|_| {
                scope.spawn(|| {
                    let mut found = Vec::new();
                    loop {
                        let one = next.lock().unwrap_or_else(|e| e.into_inner()).next();
                        let Some((i, name)) = one else { return found };
                        found.push((i, of(name)));
                    }
                })
            })
            .collect();
        works.into_iter().flat_map(|w| w.join().unwrap_or_default()).collect()
    });
    found.sort_by_key(|(i, _)| *i);
    found.into_iter().map(|(_, one)| one).collect()
}

fn version_on(name: &str) -> Result<Version, String> {
    let dir = crate::paths::made(&dir(&crate::paths::local_socket_path(), name).join("sock")).map_err(|e| e.to_string())?;
    let mut ssh = quiet_ssh(&dir, name);
    ssh.arg(format!("{PROGRAM} --version")).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let Some((status, out, said)) = again::run_apart(&mut ssh, WITHIN, &|| false).map_err(|e| format!("ssh: {e}"))? else {
        return Err(format!("{name} did not answer in {} seconds", WITHIN.as_secs()));
    };
    if !status.success() {
        return Err(super::why_not(name, status.code(), &said));
    }
    Version::of(&out).ok_or_else(|| format!("{name} did not say the version of its {PROGRAM}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_is_read_whatever_the_shell_there_says_first() {
        let of = |said| Version::of(said).map(|v| (v.version, v.protocol));
        let dev = "subline-terminal 0.2.0-dev (protocol 41, subline-terminald build ab)";
        assert_eq!(of(dev), Some(("0.2.0-dev".into(), 41)));
        assert_eq!(of("Welcome to box\nsubline-terminal 0.2.0 (2026-01-02, protocol 9, x)\n"), Some(("0.2.0".into(), 9)));
        assert_eq!(of("subline-terminal: command not found"), None);
        assert_eq!(of(""), None);
    }

    #[test]
    fn what_is_worked_out_side_by_side_comes_in_the_order_asked() {
        let names: Vec<String> = (0..50).map(|i| i.to_string()).collect();
        assert_eq!(each(&names, str::to_owned), names);
    }
}
