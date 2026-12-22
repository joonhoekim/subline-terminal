//! The processes of the agent whose hook told of a session. The hook is over in a moment and
//! says nothing of its end, and the process group in front does not either when a wrapper goes
//! on in it (`sh -c 'claude; exec bash'`) or the agent never was in front (`claude -p … &`).

/// A process, and when it started: its number is given to another once it ended.
pub(crate) type Process = (i32, u64);

/// The processes that ran the hook `pid`, up to `session`'s own program, but for shells: those
/// run an agent or its hook and are none. Which of the rest is the agent is not known, as a
/// hook may go through a program of the user's, so all of them count. None when the hook does
/// not come from below `session`'s program, or nothing but shells ran it.
#[cfg(unix)]
pub(crate) fn above(pid: u32, session: i32) -> Vec<Process> {
    /// More than this above each other are a mistake.
    const DEEPEST: usize = 64;
    let mut found = Vec::new();
    let Some((mut next, _)) = i32::try_from(pid).ok().and_then(read) else { return found };
    for _ in 0..DEEPEST {
        let Some((parent, started)) = read(next).filter(|_| next > 1) else { break };
        if !is_shell(next) {
            found.push((next, started));
        }
        if next == session {
            return found;
        }
        next = parent;
    }
    Vec::new()
}

/// Windows tells a process's parent only through a debugger's interface.
#[cfg(windows)]
pub(crate) fn above(_: u32, _: i32) -> Vec<Process> {
    Vec::new()
}

/// Whether any of `processes` still runs.
#[cfg(unix)]
pub(crate) fn any_runs(processes: &[Process]) -> bool {
    processes.iter().any(|(pid, started)| read(*pid).is_some_and(|(_, now)| now == *started) && !is_shell(*pid))
}

#[cfg(windows)]
pub(crate) fn any_runs(_: &[Process]) -> bool {
    false
}

/// By the file it runs: a script has the name of its own.
#[cfg(unix)]
fn is_shell(pid: i32) -> bool {
    const SHELLS: [&str; 14] = ["sh", "bash", "dash", "zsh", "fish", "ksh", "mksh", "ash", "busybox", "tcsh", "csh", "nu", "elvish", "pwsh"];
    program(pid).is_some_and(|path| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        // Of a file replaced since, as an update does.
        SHELLS.contains(&name.strip_suffix(" (deleted)").unwrap_or(&name))
    })
}

#[cfg(target_os = "linux")]
fn program(pid: i32) -> Option<std::path::PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/exe")).ok()
}

#[cfg(target_os = "macos")]
fn program(pid: i32) -> Option<std::path::PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let mut path = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // Safety: proc_pidpath writes at most the size given.
    let n = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
    (n > 0).then(|| std::ffi::OsStr::from_bytes(&path[..n as usize]).into())
}

/// The parent of process `pid`, and when it started; none once it ended.
#[cfg(target_os = "linux")]
fn read(pid: i32) -> Option<(i32, u64)> {
    let stat = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    // The name before it may have spaces and brackets in it.
    let after = std::str::from_utf8(&stat[stat.iter().rposition(|b| *b == b')')? + 1..]).ok()?;
    let mut fields = after.split_ascii_whitespace();
    if matches!(fields.next()?, "Z" | "X") {
        return None;
    }
    let parent = fields.next()?.parse().ok()?;
    // Field 22, in ticks since the machine started.
    Some((parent, fields.nth(17)?.parse().ok()?))
}

#[cfg(target_os = "macos")]
fn read(pid: i32) -> Option<(i32, u64)> {
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
    // Safety: proc_pidinfo fills at most the size given of a zeroed struct of plain data.
    let info = unsafe {
        let mut info: libc::proc_bsdinfo = std::mem::zeroed();
        if libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size) != size {
            return None;
        }
        info
    };
    (info.pbi_status != libc::SZOMB).then_some((info.pbi_ppid as i32, info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec))
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::process::{Command, Stdio};

    use super::*;

    #[test]
    fn a_number_given_to_another_process_is_not_the_one_that_ran() {
        let own = std::process::id() as i32;
        let (parent, started) = read(own).unwrap();
        assert!(any_runs(&[(own, started)]));
        assert!(!any_runs(&[(own, started + 1)]));
        assert!(!any_runs(&[]));
        assert_eq!(parent, std::os::unix::process::parent_id() as i32);
    }

    #[test]
    fn a_shell_is_no_agent_and_what_is_not_below_the_session_has_none() {
        let own = std::process::id() as i32;
        // The shell waits for `cat`, so it does not become it.
        let mut shell = Command::new("sh").args(["-c", "cat; true"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        let pid = shell.id();
        let child = subline_terminal_testkit::wait("cat", || {
            let list = std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/children")).ok()?;
            list.split_whitespace().next()?.parse::<u32>().ok().filter(|p| !is_shell(*p as i32))
        });
        let started = read(own).unwrap().1;
        assert_eq!(above(child, own), [(own, started)], "the shell between them does not count");
        assert_eq!(above(child, pid as i32), [], "nothing but a shell");
        assert_eq!(above(std::process::id(), pid as i32), [], "not below it");
        drop(shell.stdin.take());
        shell.wait().unwrap();
    }
}
