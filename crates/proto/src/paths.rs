//! Where the daemon's socket is.

use std::{
    io,
    path::{Path, PathBuf},
};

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

/// `path` as a user reads it: `~` for the folder `home`. A name that only begins with a `~`
/// is told apart from it.
pub fn homely(path: &str, home: Option<&Path>) -> String {
    let home = home.and_then(Path::to_str).map(|h| h.trim_end_matches(std::path::is_separator)).filter(|h| !h.is_empty());
    match home.and_then(|h| path.strip_prefix(h)) {
        Some("") => "~".into(),
        Some(rest) if rest.starts_with(std::path::is_separator) => format!("~{rest}"),
        _ if path.starts_with('~') => format!("./{path}"),
        _ => path.into(),
    }
}

/// The end of `text` in at most `most` characters: what is cut is at its beginning, and an
/// ellipsis says so.
pub fn ending(text: &str, most: usize) -> String {
    match text.chars().count() {
        n if n <= most => text.into(),
        n => std::iter::once('…').chain(text.chars().skip(n - most.saturating_sub(1))).collect(),
    }
}

/// The private hand-off between a captured image command and a local window.
/// Include the socket name: different daemons can share the same folder and session numbers.
pub fn picture_dir(id: crate::SessionId, create: bool) -> io::Result<PathBuf> {
    let mut path = local_socket_path().into_os_string();
    path.push(format!(".pictures-{id}"));
    let path = PathBuf::from(path);
    if create {
        #[cfg(unix)]
        let made = {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new().mode(0o700).create(&path)
        };
        #[cfg(not(unix))]
        let made = std::fs::create_dir(&path);
        if let Err(e) = made
            && e.kind() != io::ErrorKind::AlreadyExists
        {
            return Err(e);
        }
    }
    let meta = path.symlink_metadata()?;
    if !meta.is_dir() {
        return Err(io::Error::other("invalid picture folder"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // Safety: geteuid takes no arguments and has no preconditions.
        if meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o077 != 0 {
            return Err(io::Error::other("picture folder must be private"));
        }
    }
    Ok(path)
}

/// A local workbench holds a shared lock on a marker only while attached.
/// The marker names a session number, never a source path.
pub fn picture_child(dir: &Path) -> Option<crate::SessionId> {
    std::fs::read_dir(dir).ok()?.flatten().find_map(|entry| {
        let name = entry.file_name();
        let id = name.to_str()?.strip_prefix("child-")?.split_once('-')?.0.parse().ok()?;
        if !entry.file_type().ok()?.is_file() {
            return None;
        }
        let file = std::fs::File::options().write(true).open(entry.path()).ok()?;
        matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock)).then_some(id)
    })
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

/// Where this machine's daemon writes its errors ([`crate::log`]).
pub fn daemon_log() -> PathBuf {
    local_socket_path().with_file_name("daemon.log")
}

/// Where a window writes its errors, beside the socket it attaches to.
pub fn window_log() -> PathBuf {
    socket_path().with_file_name("terminal.log")
}

/// The folder of the socket at `path`, made if missing, readable by its owner only.
pub(crate) fn made(path: &Path) -> io::Result<PathBuf> {
    let dir = path.parent().ok_or_else(|| io::Error::other("socket path has no folder"))?.to_owned();
    std::fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    std::fs::set_permissions(&dir, <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o700))?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_home_folder_is_a_tilde_and_nothing_else_is() {
        let told = |path, home: &str| homely(path, Some(Path::new(home)));
        assert_eq!((told("/home/me", "/home/me"), told("/home/me/a b", "/home/me/")), ("~".into(), "~/a b".into()));
        assert_eq!(told("/home/me2/a", "/home/me"), "/home/me2/a");
        assert_eq!(told("/a", "/"), "/a");
        assert_eq!(told("~/a", "/home/me"), "./~/a");
        assert_eq!(homely("/home/me", None), "/home/me");
    }

    #[test]
    fn a_long_text_keeps_its_end() {
        assert_eq!(ending("/a/한글/b", 7), "/a/한글/b");
        assert_eq!(ending("/a/한글/b", 5), "…한글/b");
    }
}
