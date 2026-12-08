//! Where the daemon's socket is, and what is kept beside it.

use std::{io, path::PathBuf};

/// `$SUBLINE_TERMINAL_SOCKET`, else `$XDG_STATE_HOME/subline-terminal/sock`: not under
/// `/run/user`, which goes when the last login session ends. On Windows under `%LOCALAPPDATA%`.
pub fn socket_path() -> PathBuf {
    if let Some(path) = std::env::var_os("SUBLINE_TERMINAL_SOCKET") {
        return path.into();
    }
    #[cfg(windows)]
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("subline-terminal").join("sock");
    }
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state"));
    state.join("subline-terminal/sock")
}

/// The socket's folder, made if missing, readable by its owner only.
pub fn socket_dir() -> io::Result<PathBuf> {
    let path = socket_path();
    let dir = path.parent().ok_or_else(|| io::Error::other("socket path has no folder"))?.to_owned();
    std::fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    std::fs::set_permissions(&dir, <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o700))?;
    Ok(dir)
}

/// `terminal.log` beside the socket, to append to: where a client says what no terminal shows
/// it saying. Moved to `terminal.log.old` once it passed a megabyte.
pub fn terminal_log() -> io::Result<std::fs::File> {
    let dir = socket_dir()?;
    let path = dir.join("terminal.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 1 << 20) {
        let _ = std::fs::rename(&path, dir.join("terminal.log.old"));
    }
    std::fs::OpenOptions::new().create(true).append(true).open(path)
}
