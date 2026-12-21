//! A captured command cannot draw a button on the session's screen. Its window
//! and any local workbench can look up the same short link while the command lives.

use crate::{SessionId, paths, web_key};
use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

pub struct Pending {
    _guard: File,
    marker: PathBuf,
}

impl Drop for Pending {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.marker);
    }
}

/// A single writer per session. Closing the process also releases the lock,
/// so an interrupted command cannot leave a working button.
pub fn publish(dir: &Path, id: SessionId, link: &str) -> io::Result<Pending> {
    let guard = File::options().create(true).truncate(false).write(true).open(dir.join(format!("wait-{id}.lock")))?;
    guard.try_lock().map_err(|_| io::Error::other("another web request is waiting in this session"))?;
    let pending = Pending { _guard: guard, marker: dir.join(format!("wait-{id}")) };
    fs::write(&pending.marker, link)?;
    Ok(pending)
}

pub fn pending(id: SessionId) -> Option<String> {
    read(&paths::local_socket_path().with_file_name("web"), id)
}

fn read(dir: &Path, id: SessionId) -> Option<String> {
    let marker = dir.join(format!("wait-{id}"));
    if !marker.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let guard = File::options().write(true).open(dir.join(format!("wait-{id}.lock"))).ok()?;
    if !matches!(guard.try_lock(), Err(fs::TryLockError::WouldBlock)) {
        return None;
    }
    let mut link = String::new();
    File::open(marker).ok()?.take(64).read_to_string(&mut link).ok()?;
    web_key(&link)?;
    Some(link)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_live_request_in_the_same_session_has_a_button() {
        let root = std::env::temp_dir().join(format!("slt-wait-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let id = SessionId(41);
        let link = "slt-web:abcdefghijklmnopqrstuvwx.url";
        let guard = publish(&root, id, link).unwrap();
        assert_eq!(read(&root, id).as_deref(), Some(link));
        assert!(read(&root, SessionId(42)).is_none());
        assert!(publish(&root, id, link).is_err());
        drop(guard);
        assert!(read(&root, id).is_none());
        fs::write(root.join("wait-41"), link).unwrap();
        assert!(read(&root, id).is_none());
        let _guard = publish(&root, id, "bad link").unwrap();
        assert!(read(&root, id).is_none());
        drop(_guard);
        fs::remove_dir_all(root).unwrap();
    }
}
