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
    postcard::from_bytes(&bytes).map_err(io::Error::other)
}
