//! `daemon restart`: the daemon running becomes the one on disk and keeps its sessions (a hot
//! restart). `daemon status` tells what `daemon restart` would meet without changing it, for an
//! install to ask before it replaces anything; `daemon restart --end-sessions` ends a daemon that
//! cannot hand its sessions over, and starts this version's.

use subline_terminal_proto::{
    self as proto,
    client::{self, Running},
    env::SessionEnv,
};

use super::Result;

/// How `daemon status` ends, by what runs: the build `daemon restart` would leave as it is.
pub const SAME: i32 = 0;
/// No daemon runs.
pub const NONE: i32 = 10;
/// A daemon `daemon restart` hot restarts.
pub const RESTARTABLE: i32 = 11;
/// A daemon that cannot hand its sessions over: `daemon restart` fails, and ends it with
/// `--end-sessions`.
pub const INCOMPATIBLE: i32 = 12;
/// A daemon newer than this command: `daemon restart` fails and the daemon stays.
pub const NEWER: i32 = 13;

/// The daemon running becomes the one on disk; one is started when none runs. One that became a
/// build of another protocol was restarted too, which stderr says.
pub fn restart() -> Result<()> {
    match client::connect_or_start(&SessionEnv::default()) {
        Ok(_) => Ok(()),
        Err(err) => match client::Became::just_now(&err) {
            Some(became) => {
                eprintln!("subline-terminal: {became}");
                Ok(())
            }
            None => Err(err.into()),
        },
    }
}

/// Prints what runs on the daemon's socket in one line (its first word the kind, then the
/// daemon's protocol and process as far as they are known) and returns the code to end with.
/// The daemon is sent a hello and nothing else.
pub fn status() -> Result<i32> {
    let (line, code) = describe(&client::running()?);
    println!("{line}");
    Ok(code)
}

fn describe(running: &Running) -> (String, i32) {
    let known = |n: &Option<u32>| n.map_or_else(|| "unknown".to_owned(), |n| n.to_string());
    match running {
        Running::None => ("none".to_owned(), NONE),
        Running::Same { build, pid } => (format!("same protocol={} pid={} build={build}", proto::VERSION, known(pid)), SAME),
        Running::Restartable { version, pid } => (format!("restartable protocol={version} pid={}", known(pid)), RESTARTABLE),
        Running::Newer { version, pid } => (format!("newer protocol={version} pid={}", known(pid)), NEWER),
        Running::Incompatible { version, pid } => (format!("incompatible protocol={} pid={}", known(version), known(pid)), INCOMPATIBLE),
    }
}

/// As [`restart`], and a daemon from before the first published protocol is ended first,
/// its sessions with it: said on stdout when it was.
pub fn end_sessions() -> Result<()> {
    if let Some(pid) = client::end_unpublished()? {
        println!("ended the subline-terminald running (pid {pid}) and its sessions");
    }
    restart()
}

/// `--version`: this program's version, the day it was released, its protocol, and the build of
/// the daemon it starts, which `daemon restart` compares with the one running.
pub fn version() -> String {
    let daemon = proto::program::which(&client::daemon_program(), std::env::var_os("PATH").as_deref());
    let build = daemon.as_deref().map(proto::program::stamp).filter(|b| !b.is_empty());
    let daemon = build.map_or_else(|| "no subline-terminald found".to_owned(), |b| format!("subline-terminald build {b}"));
    version_line(env!("CARGO_PKG_VERSION"), env!("SUBLINE_TERMINAL_RELEASE_DATE"), &daemon)
}

/// A release has the day it was made first in the brackets after its version; a version
/// between releases (`-dev`) has none.
fn version_line(version: &str, date: &str, daemon: &str) -> String {
    let date = if date.is_empty() { String::new() } else { format!("{date}, ") };
    format!("subline-terminal {version} ({date}protocol {}, {daemon})", proto::VERSION)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_daemon_is_a_line_and_a_code_of_its_own() {
        let kinds = [
            (Running::None, "none", NONE),
            (Running::Same { build: "7-1.2".into(), pid: Some(4) }, &format!("same protocol={} pid=4 build=7-1.2", proto::VERSION), SAME),
            (Running::Restartable { version: 32, pid: None }, "restartable protocol=32 pid=unknown", RESTARTABLE),
            (Running::Newer { version: 99, pid: Some(5) }, "newer protocol=99 pid=5", NEWER),
            (Running::Incompatible { version: Some(31), pid: Some(4) }, "incompatible protocol=31 pid=4", INCOMPATIBLE),
            (Running::Incompatible { version: None, pid: None }, "incompatible protocol=unknown pid=unknown", INCOMPATIBLE),
        ];
        let mut codes: Vec<i32> = kinds.iter().map(|k| k.2).collect();
        for (running, line, code) in &kinds {
            assert_eq!(describe(running), (line.to_string(), *code));
        }
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), 5, "one code a kind");
        assert!(codes.iter().all(|c| ![1, 2].contains(c)), "1 and 2 are a failure and a usage error");
    }

    #[test]
    fn a_release_says_its_day_and_a_version_between_releases_says_none() {
        let protocol = proto::VERSION;
        assert_eq!(
            version_line("0.1.0", "2026-12-20", "no subline-terminald found"),
            format!("subline-terminal 0.1.0 (2026-12-20, protocol {protocol}, no subline-terminald found)")
        );
        assert_eq!(
            version_line("0.2.0-dev", "", "subline-terminald build 7-1.2"),
            format!("subline-terminal 0.2.0-dev (protocol {protocol}, subline-terminald build 7-1.2)")
        );
    }
}
