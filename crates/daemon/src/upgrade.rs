//! Becoming a newer daemon without losing a session: the sessions' state goes into a memfd,
//! the PTY fds and the listening socket are kept open, and this process execs the new program
//! with `--resume STATE LISTENER`. It keeps the PID, so the programs stay its children.

use std::{
    ffi::CString,
    fs::File,
    io::{self, Read, Seek, Write},
    os::fd::{AsRawFd, FromRawFd, RawFd},
    path::Path,
};

use serde::{Deserialize, Serialize};
use subline_terminal_proto::Size;

use crate::pty::{cstring, set_cloexec};

#[derive(Debug, Serialize, Deserialize)]
pub struct Saved {
    pub next: u64,
    pub sessions: Vec<SavedSession>,
    /// What a session has besides, by id: after the rest, so an older self's state (without
    /// it) still reads.
    pub extras: Vec<SavedExtra>,
    /// What the sessions' programs said they do: after the extras, as they are after the rest.
    pub statuses: Vec<SavedStatus>,
}

/// The state as daemons of protocols 14 to 19 left it.
#[derive(Debug, Deserialize)]
struct SavedBeforeStatuses {
    next: u64,
    sessions: Vec<SavedSession>,
    extras: Vec<SavedExtra>,
}

/// The state as daemons of protocol 13 and before left it.
#[derive(Debug, Deserialize)]
struct SavedBefore {
    next: u64,
    sessions: Vec<SavedSession>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedExtra {
    pub id: u64,
    pub used_ms: u64,
    pub seen_ms: u64,
    pub bell: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedStatus {
    pub id: u64,
    pub status: subline_terminal_proto::Status,
    pub group: i32,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SavedSession {
    pub id: u64,
    pub name: String,
    pub title: String,
    pub size: Size,
    pub ended: Option<Option<i32>>,
    pub active_ms: u64,
    /// The program and its PTY's master, while it runs.
    pub pid: i32,
    pub fd: RawFd,
    pub dump: Vec<u8>,
}

/// Execs `program` with `saved`; returns only when that fails, with every fd as it was.
pub fn exec(program: &Path, saved: &Saved, listener: RawFd) -> io::Error {
    let state = match write_state(saved) {
        Ok(f) => f,
        Err(e) => return e,
    };
    let kept: Vec<RawFd> = saved.sessions.iter().filter(|s| s.fd >= 0).map(|s| s.fd).chain([listener, state.as_raw_fd()]).collect();
    for &fd in &kept {
        set_cloexec(fd, false);
    }
    let args: Vec<CString> = [
        cstring(program.as_os_str()),
        CString::new("--resume").unwrap_or_default(),
        CString::new(state.as_raw_fd().to_string()).unwrap_or_default(),
        CString::new(listener.to_string()).unwrap_or_default(),
    ]
    .into();
    let mut argv: Vec<*const libc::c_char> = args.iter().map(|a| a.as_ptr()).collect();
    argv.push(std::ptr::null());
    // Safety: argv is a NUL-terminated array of C strings that outlive the call.
    unsafe {
        libc::execv(args[0].as_ptr(), argv.as_ptr());
    }
    let err = io::Error::last_os_error();
    for &fd in &kept {
        set_cloexec(fd, true);
    }
    err
}

#[cfg(target_os = "linux")]
fn state_file() -> io::Result<File> {
    let name = CString::new("subline-terminald-state").unwrap_or_default();
    // Safety: memfd_create returns a new fd or -1.
    let fd = unsafe { libc::memfd_create(name.as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // Safety: the fd was just created and is owned here.
    Ok(unsafe { File::from_raw_fd(fd) })
}

/// No memfd here: a file in the socket's own folder, gone from it as soon as it is open.
#[cfg(not(target_os = "linux"))]
fn state_file() -> io::Result<File> {
    let path = subline_terminal_proto::socket_dir()?.join(format!("state-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let file = std::fs::OpenOptions::new().read(true).write(true).create_new(true).open(&path)?;
    std::fs::remove_file(&path)?;
    Ok(file)
}

fn write_state(saved: &Saved) -> io::Result<File> {
    let mut file = state_file()?;
    file.write_all(&postcard::to_stdvec(saved).map_err(io::Error::other)?)?;
    file.rewind()?;
    Ok(file)
}

/// The state an older self left in `fd`.
pub fn read_state(fd: RawFd) -> io::Result<Saved> {
    // Safety: the fd was handed over by the exec and is owned here from now on.
    let mut file = unsafe { File::from_raw_fd(fd) };
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    parse(&bytes)
}

fn parse(bytes: &[u8]) -> io::Result<Saved> {
    if let Ok(saved) = postcard::from_bytes(bytes) {
        return Ok(saved);
    }
    if let Ok(SavedBeforeStatuses { next, sessions, extras }) = postcard::from_bytes(bytes) {
        return Ok(Saved { next, sessions, extras, statuses: Vec::new() });
    }
    let SavedBefore { next, sessions } = postcard::from_bytes(bytes).map_err(io::Error::other)?;
    Ok(Saved { next, sessions, extras: Vec::new(), statuses: Vec::new() })
}

#[cfg(test)]
#[test]
fn an_older_selfs_state_reads_without_the_extras() {
    #[derive(Serialize)]
    struct Before<'a> {
        next: u64,
        sessions: &'a [SavedSession],
    }
    let size = Size { cols: 80, rows: 24, cell_width: 8, cell_height: 16 };
    let session = SavedSession { id: 3, name: "kept".into(), title: String::new(), size, ended: None, active_ms: 7, pid: 1, fd: -1, dump: b"hi".to_vec() };
    let old = postcard::to_stdvec(&Before { next: 4, sessions: std::slice::from_ref(&session) }).unwrap();
    let read = parse(&old).unwrap();
    assert_eq!((read.next, read.sessions[0].name.as_str(), read.extras.len()), (4, "kept", 0));
    let extra = SavedExtra { id: 3, used_ms: 9, seen_ms: 8, bell: true };
    #[derive(Serialize)]
    struct BeforeStatuses<'a> {
        next: u64,
        sessions: &'a [SavedSession],
        extras: &'a [SavedExtra],
    }
    let older = postcard::to_stdvec(&BeforeStatuses { next: 4, sessions: std::slice::from_ref(&session), extras: std::slice::from_ref(&extra) }).unwrap();
    let read = parse(&older).unwrap();
    assert_eq!((read.extras[0].used_ms, read.statuses.len()), (9, 0));
    let status = subline_terminal_proto::Status { state: subline_terminal_proto::Activity::Busy, note: "x".into(), since_ms: 5 };
    let status = SavedStatus { id: 3, status, group: 12 };
    let new = postcard::to_stdvec(&Saved { next: 4, sessions: vec![session], extras: vec![extra], statuses: vec![status] }).unwrap();
    let read = parse(&new).unwrap();
    assert_eq!((read.extras[0].used_ms, read.statuses[0].group), (9, 12));
}
