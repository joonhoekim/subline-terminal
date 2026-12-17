//! Where the daemon's socket is.

use std::{io, path::PathBuf};

/// The socket clients attach to: this machine's daemon's ([`local_socket_path`]), or, when
/// they attach to another machine's ([`crate::remote::VAR`]), its relay's beside it.
pub fn socket_path() -> PathBuf {
    let local = local_socket_path();
    match crate::remote::host() {
        Some(host) => crate::remote::dir(&local, &host).join("sock"),
        None => local,
    }
}

/// `$SUBLINE_TERMINAL_SOCKET`, else `$XDG_STATE_HOME/subline-terminal/sock`: not under
/// `/run/user`, which goes when the last login session ends. On Windows under `%LOCALAPPDATA%`.
pub fn local_socket_path() -> PathBuf {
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

/// The folder of the socket clients attach to ([`socket_path`]), made if missing, readable by
/// its owner only.
pub fn socket_dir() -> io::Result<PathBuf> {
    made(&socket_path())
}

/// The folder of this machine's daemon's socket ([`local_socket_path`]), made if missing,
/// readable by its owner only.
pub fn local_socket_dir() -> io::Result<PathBuf> {
    made(&local_socket_path())
}

/// The folder of the socket at `path`, made if missing, readable by its owner only.
pub(crate) fn made(path: &std::path::Path) -> io::Result<PathBuf> {
    let dir = path.parent().ok_or_else(|| io::Error::other("socket path has no folder"))?.to_owned();
    std::fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    std::fs::set_permissions(&dir, <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o700))?;
    Ok(dir)
}
