//! The files a graphics command may name for its pixels (`t=f`, `t=t`).

use std::{
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

use super::{Error, LONGEST, keys::Keys};

/// Where a temporary file (`t=t`) may be.
fn temporary() -> Vec<PathBuf> {
    let dirs = [std::env::temp_dir(), "/tmp".into(), "/var/tmp".into(), "/dev/shm".into()];
    dirs.iter().filter_map(|d| std::fs::canonicalize(d).ok()).collect()
}

/// Whether a file's pixels may be read, as kitty has it: nothing the kernel makes up, and of
/// temporary files, which are deleted, only those named as this protocol's in a temporary folder.
fn allowed(path: &Path, temporary_file: bool) -> bool {
    if temporary_file {
        return path.to_string_lossy().contains("tty-graphics-protocol") && temporary().iter().any(|d| path.starts_with(d));
    }
    !["/proc", "/sys", "/dev"].iter().any(|d| path.starts_with(d))
}

/// The file a command names (`t=f`, `t=t`): `size` bytes from `offset`, all of it without.
pub(super) fn file(name: &[u8], keys: &Keys) -> Result<Vec<u8>, Error> {
    const BAD: Error = ("EBADF", "the file cannot be read");
    let name = std::str::from_utf8(name).map_err(|_| ("EINVAL", "not a path"))?;
    if !Path::new(name).is_absolute() {
        return Err(("EINVAL", "not a whole path"));
    }
    let path = std::fs::canonicalize(name).map_err(|_| BAD)?;
    let temporary_file = keys.medium == b't';
    if !allowed(&path, temporary_file) {
        return Err(("EPERM", "not a file pictures are read from"));
    }
    let read = || {
        let mut file = std::fs::File::open(&path).ok().filter(|f| f.metadata().is_ok_and(|m| m.is_file())).ok_or(BAD)?;
        file.seek(SeekFrom::Start(keys.offset as u64)).map_err(|_| BAD)?;
        let most = if keys.size == 0 { LONGEST + 1 } else { (keys.size as usize).min(LONGEST + 1) };
        let mut data = Vec::new();
        file.take(most as u64).read_to_end(&mut data).map_err(|_| BAD)?;
        if data.len() > LONGEST { Err(("EFBIG", "the picture is too large")) } else { Ok(data) }
    };
    let data = read();
    if temporary_file {
        let _ = std::fs::remove_file(&path);
    }
    data
}
