//! The exec that hands the state over, and the file the state is in across it.

use std::{
    ffi::CString,
    fs::File,
    io::{self, Read, Seek, Write},
    os::fd::{AsRawFd, FromRawFd, RawFd},
    path::Path,
    time::{Duration, Instant},
};

use super::Saved;
use crate::pty::{cstring, set_cloexec};

/// Execs `program` with `saved`; returns only when that fails, with every fd as it was.
pub(crate) fn exec(program: &Path, saved: Saved, listener: RawFd) -> io::Error {
    let ptys = saved.ptys();
    let state = match write_state(&saved) {
        Ok(f) => f,
        Err(e) => return e,
    };
    let kept: Vec<RawFd> = ptys.into_iter().chain([listener, state.as_raw_fd()]).collect();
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
    let path = subline_terminal_proto::paths::local_socket_dir()?.join(format!("state-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let file = std::fs::OpenOptions::new().read(true).write(true).create_new(true).open(&path)?;
    std::fs::remove_file(&path)?;
    Ok(file)
}

fn write_state(saved: &Saved) -> io::Result<File> {
    let mut file = state_file()?;
    file.write_all(&saved.to_bytes()?)?;
    file.rewind()?;
    Ok(file)
}

/// The state an older self left in `fd`.
pub(crate) fn read_state(fd: RawFd) -> io::Result<Saved> {
    // Safety: the fd was handed over by the exec and is owned here from now on.
    let mut file = unsafe { File::from_raw_fd(fd) };
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Saved::read(&bytes)
}

/// The state handed over could not be read (`err`), so its sessions cannot be taken over:
/// their PTYs, which the exec kept open, are closed, which hangs up on their programs, and the
/// programs that end at that are reaped. The daemon then starts with no session.
///
/// Every fd but the standard three and `listener` is taken for one of those PTYs: this is
/// for the start of the program, before it opens any of its own.
pub(crate) fn abandon(err: &io::Error, listener: RawFd) {
    eprintln!("subline-terminald: the state handed over cannot be read, and its sessions end: {err}");
    // Safety: closes fds this process was handed and will not use; waits for its own children.
    unsafe {
        for fd in (3..libc::getdtablesize()).filter(|fd| *fd != listener) {
            libc::close(fd);
        }
        let by = Instant::now() + Duration::from_secs(1);
        loop {
            match libc::waitpid(-1, std::ptr::null_mut(), libc::WNOHANG) {
                -1 => break,
                0 if Instant::now() >= by => break,
                0 => std::thread::sleep(Duration::from_millis(20)),
                _ => {}
            }
        }
    }
}
