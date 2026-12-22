//! Files copied to another machine for its programs to read: each through an ssh of its own
//! (`ssh HOST subline-terminal proxy --receive`), which shares the machine's one connection, so
//! that a large file does not hold up what the panes send. The name goes in the data and not in
//! the command, which that machine's shell reads.

use std::{
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Stdio},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, SystemTime},
};

use super::{
    PROGRAM,
    again::{last_line, read_apart, read_so_far},
    dir, quiet_ssh,
};

/// The longest file name kept, in bytes: file systems take 255.
const NAME: usize = 200;
/// The longest name a sender may announce.
const ANNOUNCED: u32 = 64 * 1024;
/// How the folders of files received are named, in the system's temporary folder.
const FOLDER: &str = "slt-upload-";
/// How long a file put in the temporary folder for a program to read is kept there, on this
/// machine or another. The system may clear it before.
pub const KEPT: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// What is copied.
#[derive(Debug, Clone)]
pub enum Content {
    File(PathBuf),
    /// What is in no file, and the name it is given.
    Bytes(String, Vec<u8>),
}

impl Content {
    /// The name shown and sent.
    pub fn name(&self) -> String {
        match self {
            Self::File(path) => path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned(),
            Self::Bytes(name, _) => name.clone(),
        }
    }
}

/// Why files were not copied; the name is of the file it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    Folder(String),
    /// Neither a file nor a folder: a pipe, a device.
    NoFile(String),
    /// Larger than the settings allow.
    Large(String),
    Unread(String, String),
    /// The machine did not take it: why, as ssh or the machine said it.
    Refused(String, String),
    Cancelled,
}

/// How far a copy is, shared with the window that shows it.
#[derive(Debug, Default)]
pub struct Progress {
    pub(super) sent: AtomicU64,
    pub(super) total: AtomicU64,
    /// Which file is being copied, from 0.
    at: AtomicUsize,
    cancelled: AtomicBool,
    ssh: Mutex<Option<Child>>,
}

impl Progress {
    /// Percent of all the files' bytes sent.
    pub fn percent(&self) -> u64 {
        let total = self.total.load(Ordering::Relaxed);
        if total == 0 { 0 } else { (u128::from(self.sent.load(Ordering::Relaxed)) * 100 / u128::from(total)).min(100) as u64 }
    }

    pub fn at(&self) -> usize {
        self.at.load(Ordering::Relaxed)
    }

    /// Ends the copy: the machine drops what it has of the file.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.end();
    }

    /// Ends its ssh, if that has not ended.
    pub(super) fn end(&self) {
        if let Some(ssh) = &mut *self.ssh.lock().unwrap_or_else(|e| e.into_inner()) {
            let _ = ssh.kill();
        }
    }

    /// The ssh that copies, for `cancel` to end.
    pub(super) fn runs(&self, ssh: Child) {
        *self.ssh.lock().unwrap_or_else(|e| e.into_inner()) = Some(ssh);
        if self.cancelled() {
            self.cancel();
        }
    }

    /// Waits for the ssh to end, which `cancel` can still make it do: whether it ended well.
    pub(super) fn ended(&self) -> bool {
        loop {
            {
                let mut ssh = self.ssh.lock().unwrap_or_else(|e| e.into_inner());
                match ssh.as_mut().map(Child::try_wait) {
                    Some(Ok(None)) => {}
                    ended => {
                        *ssh = None;
                        return matches!(ended, Some(Ok(Some(status))) if status.success());
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub(super) fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

/// `files` copied to `host` one after another, none larger than `limit` bytes: their paths
/// there, in the same order. Every file is looked at before the first is sent.
pub fn send(host: &str, files: &[Content], limit: u64, progress: &Progress) -> Result<Vec<String>, Trouble> {
    let sizes = files.iter().map(|f| size(f, limit)).collect::<Result<Vec<_>, _>>()?;
    progress.total.store(sizes.iter().sum(), Ordering::Relaxed);
    let mut paths = Vec::new();
    for (i, (file, size)) in files.iter().zip(sizes).enumerate() {
        progress.at.store(i, Ordering::Relaxed);
        paths.push(send_one(host, file, size, progress).map_err(|trouble| if progress.cancelled() { Trouble::Cancelled } else { trouble })?);
    }
    Ok(paths)
}

fn size(content: &Content, limit: u64) -> Result<u64, Trouble> {
    let name = content.name();
    let size = match content {
        Content::Bytes(_, bytes) => bytes.len() as u64,
        Content::File(path) => {
            let meta = path.metadata().map_err(|e| Trouble::Unread(name.clone(), e.to_string()))?;
            if meta.is_dir() {
                return Err(Trouble::Folder(name));
            }
            if !meta.is_file() {
                return Err(Trouble::NoFile(name));
            }
            meta.len()
        }
    };
    if size > limit { Err(Trouble::Large(name)) } else { Ok(size) }
}

fn send_one(host: &str, content: &Content, size: u64, progress: &Progress) -> Result<String, Trouble> {
    let name = content.name();
    let mut from: Box<dyn Read> = match content {
        Content::File(path) => Box::new(File::open(path).map_err(|e| Trouble::Unread(name.clone(), e.to_string()))?),
        Content::Bytes(_, bytes) => Box::new(bytes.as_slice()),
    };
    let refused = |why: String| Trouble::Refused(name.clone(), why);
    let folder = dir(&crate::paths::local_socket_path(), host);
    let mut command = quiet_ssh(&folder, host);
    command.arg(format!("{PROGRAM} proxy --receive")).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|e| refused(format!("ssh: {e}")))?;
    let (Some(mut to), Some(out), Some(err)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
        return Err(refused("ssh: no pipes".into()));
    };
    progress.runs(child);
    let (answer, said) = (read_apart(Some(out)), read_apart(Some(err)));
    let sent = write(&mut to, &name, &mut from, size, progress);
    drop(to);
    let ended = progress.ended();
    let answer = read_so_far(&answer);
    match sent {
        Err(Sent::Unread(why)) => return Err(Trouble::Unread(name, why)),
        Ok(()) if ended => {
            if let Some(path) = answer.lines().rev().map(str::trim_end).find(|l| !l.is_empty()) {
                return Ok(path.to_owned());
            }
        }
        // What the machine or ssh said tells more than a pipe that closed.
        Ok(()) | Err(Sent::Closed) => {}
    }
    let said = read_so_far(&said);
    Err(refused(why(&said, host)))
}

/// Why `host` did not do what it was asked for a file, from what ssh or the machine wrote.
pub(super) fn why(said: &str, host: &str) -> String {
    // One that does not know `--receive` tells its usage.
    if said.lines().any(|l| l.starts_with("usage: ")) {
        return format!("the {PROGRAM} of {host} is too old for this");
    }
    last_line(said).unwrap_or_else(|| format!("{host} did not answer"))
}

enum Sent {
    /// The file could not be read, or not as long as it was.
    Unread(String),
    Closed,
}

/// The name's length and the name, the size, then the bytes.
fn write(to: &mut impl Write, name: &str, from: &mut impl Read, size: u64, progress: &Progress) -> Result<(), Sent> {
    let closed = |_| Sent::Closed;
    to.write_all(&(name.len() as u32).to_le_bytes()).map_err(closed)?;
    to.write_all(name.as_bytes()).map_err(closed)?;
    to.write_all(&size.to_le_bytes()).map_err(closed)?;
    let (mut buf, mut left) = (vec![0; 64 * 1024], size);
    while left > 0 {
        let most = usize::try_from(left).unwrap_or(usize::MAX).min(buf.len());
        let n = match from.read(&mut buf[..most]) {
            Ok(0) => return Err(Sent::Unread("it became shorter while it was read".into())),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(Sent::Unread(e.to_string())),
        };
        to.write_all(&buf[..n]).map_err(closed)?;
        left -= n as u64;
        progress.sent.fetch_add(n as u64, Ordering::Relaxed);
    }
    to.flush().map_err(closed)
}

/// The other machine's end: a file as [`send`] writes it, read from `from` into a private
/// folder of its own in the system's temporary folder, and its path. What did not come whole is
/// removed, and so are the files received longer than [`KEPT`] ago.
pub fn receive(from: &mut impl Read) -> io::Result<PathBuf> {
    let base = std::env::temp_dir();
    clean(&base, FOLDER, KEPT);
    receive_in(&base, from)
}

fn receive_in(base: &Path, from: &mut impl Read) -> io::Result<PathBuf> {
    let mut four = [0; 4];
    from.read_exact(&mut four)?;
    let len = u32::from_le_bytes(four);
    if len > ANNOUNCED {
        return Err(io::Error::other("the file's name is too long"));
    }
    let mut name = vec![0; len as usize];
    from.read_exact(&mut name)?;
    let mut eight = [0; 8];
    from.read_exact(&mut eight)?;
    let size = u64::from_le_bytes(eight);
    put(base, &String::from_utf8_lossy(&name), &mut from.take(size), size)
}

/// `bytes` in a private folder of their own in the system's temporary folder, as [`receive`]
/// keeps a file, and the path: for a file that came another way than from a window.
pub fn keep(name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    let base = std::env::temp_dir();
    clean(&base, FOLDER, KEPT);
    put(&base, name, &mut &bytes[..], bytes.len() as u64)
}

fn put(base: &Path, name: &str, from: &mut impl Read, size: u64) -> io::Result<PathBuf> {
    let folder = private_folder(base, FOLDER)?;
    let path = folder.join(plain(name));
    let written = (|| {
        let mut options = File::options();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&path)?;
        if io::copy(from, &mut file)? != size {
            return Err(io::Error::other("the file did not come whole"));
        }
        file.flush()
    })();
    match written {
        Ok(()) => Ok(path),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&folder);
            Err(e)
        }
    }
}

/// A new folder in `base`, its name beginning with `prefix`, that only its owner can look into.
pub(super) fn private_folder(base: &Path, prefix: &str) -> io::Result<PathBuf> {
    #[cfg(unix)]
    let builder = {
        let mut builder = std::fs::DirBuilder::new();
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder
    };
    // The temporary folder of Windows is the user's own.
    #[cfg(not(unix))]
    let builder = std::fs::DirBuilder::new();
    for attempt in 0..100u32 {
        let at = SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let path = base.join(format!("{prefix}{at:x}-{:x}-{attempt}", std::process::id()));
        // One that is there already is another's, whoever made it.
        match builder.create(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(io::Error::new(e.kind(), format!("{}: {e}", base.display()))),
        }
    }
    Err(io::Error::other(format!("no new folder in {}", base.display())))
}

/// `path` as one word of the shell it is typed into: PowerShell's when it is a path of Windows,
/// which may be another machine's.
pub fn quoted(path: &str) -> String {
    if path.bytes().all(|b| b.is_ascii_alphanumeric() || b"/_-.+:".contains(&b)) {
        return path.to_owned();
    }
    format!("'{}'", path.replace('\'', if path.starts_with('/') { "'\\''" } else { "''" }))
}

/// Whether `c` shows nothing or turns the direction of the text around it, so that a name would
/// read as another.
fn misleads(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

/// `name` as one a file can have in the folder it is put in: no way out of the folder, nothing
/// a terminal or a file system takes as anything but a letter, and not too long, its extension
/// kept.
pub(super) fn plain(name: &str) -> String {
    let unfit = |c: char| c.is_control() || misleads(c) || "<>:\"|?*".contains(c);
    let name: String = name.rsplit(['/', '\\']).next().unwrap_or_default().chars().map(|c| if unfit(c) { '_' } else { c }).collect();
    let name = name.trim_end_matches([' ', '.']);
    if name.is_empty() {
        return "file".into();
    }
    if name.len() <= NAME {
        return name.into();
    }
    let ending = name.rfind('.').map_or("", |dot| &name[dot..]);
    let ending = if ending.len() <= 20 { ending } else { "" };
    format!("{}{ending}", &name[..name.floor_char_boundary(NAME - ending.len())])
}

/// What is in `base` under a name that begins with `prefix` and is older than `age` removed,
/// when it is this user's.
pub fn clean(base: &Path, prefix: &str, age: Duration) {
    for entry in std::fs::read_dir(base).into_iter().flatten().flatten() {
        if !entry.file_name().to_string_lossy().starts_with(prefix) {
            continue;
        }
        let Ok(meta) = entry.path().symlink_metadata() else { continue };
        #[cfg(unix)]
        // Safety: geteuid takes no arguments and has no preconditions.
        if std::os::unix::fs::MetadataExt::uid(&meta) != unsafe { libc::geteuid() } {
            continue;
        }
        if !meta.modified().is_ok_and(|at| at.elapsed().is_ok_and(|old| old > age)) {
            continue;
        }
        let _ = if meta.is_dir() { std::fs::remove_dir_all(entry.path()) } else { std::fs::remove_file(entry.path()) };
    }
}

#[cfg(test)]
mod tests {
    use subline_terminal_testkit::Scratch;

    use super::*;

    fn sent(name: &str, bytes: &[u8], size: u64) -> Vec<u8> {
        let mut out = Vec::new();
        let _ = write(&mut out, name, &mut &bytes[..], size, &Progress::default());
        out
    }

    #[test]
    fn why_no_file_was_taken_is_the_last_line_said_or_that_the_machine_is_older() {
        assert_eq!(why("Warning: added\nHost key verification failed.\n\n", "box"), "Host key verification failed.");
        assert_eq!(why("", "box"), "box did not answer");
        assert!(why("usage: subline-terminal proxy ...\n  proxy   the other machine's end\n", "box").contains("too old"));
    }

    #[test]
    fn a_file_received_is_private_and_stays_in_its_folder_whatever_its_name() {
        let base = Scratch::new("receive");
        for (name, kept) in [
            ("a b.png", "a b.png"),
            ("../../etc/passwd", "passwd"),
            ("..", "file"),
            ("C:\\x\\한글.txt", "한글.txt"),
            ("a\x1b[2J\n.png", "a_[2J_.png"),
            ("a\u{202e}gnp.sh", "a_gnp.sh"),
        ] {
            let path = receive_in(&base, &mut sent(name, b"data", 4).as_slice()).unwrap();
            assert_eq!(path.file_name().unwrap(), kept, "{name:?}");
            assert_eq!(path.parent().unwrap().parent().unwrap(), &*base, "{name:?}");
            assert_eq!(std::fs::read(&path).unwrap(), b"data");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = |p: &Path| p.metadata().unwrap().permissions().mode() & 0o777;
                assert_eq!((mode(path.parent().unwrap()), mode(&path)), (0o700, 0o600));
            }
        }
    }

    #[test]
    fn a_long_name_is_cut_between_letters_and_keeps_its_extension() {
        let name = plain(&format!("{}.png", "한".repeat(100)));
        assert!(name.len() <= NAME && name.ends_with("한.png"), "{name}");
    }

    #[test]
    fn a_file_that_does_not_come_whole_leaves_nothing() {
        let base = Scratch::new("receive-cut");
        let whole = sent("a.png", b"data", 4);
        for cut in [2, 6, whole.len() - 1] {
            assert!(receive_in(&base, &mut &whole[..cut]).is_err());
        }
        assert_eq!(std::fs::read_dir(&*base).unwrap().count(), 0);
    }

    #[test]
    fn folders_and_large_files_are_refused_before_anything_is_sent() {
        let base = Scratch::new("upload-refused");
        std::fs::create_dir(base.join("folder")).unwrap();
        std::fs::write(base.join("large"), [0; 11]).unwrap();
        let refused = |name: &str| send("no-such-host", &[Content::File(base.join(name))], 10, &Progress::default()).unwrap_err();
        assert_eq!(refused("folder"), Trouble::Folder("folder".into()));
        assert_eq!(refused("large"), Trouble::Large("large".into()));
        assert!(matches!(refused("missing"), Trouble::Unread(name, _) if name == "missing"));
    }

    #[test]
    fn only_what_is_old_and_named_so_is_cleaned() {
        let base = Scratch::new("clean");
        let old = SystemTime::now() - Duration::from_secs(100);
        for name in ["slt-upload-old", "slt-upload-new", "other-old"] {
            let file = File::create(base.join(name)).unwrap();
            if name.ends_with("old") {
                file.set_modified(old).unwrap();
            }
        }
        clean(&base, "slt-upload-", Duration::from_secs(50));
        assert!(!base.join("slt-upload-old").exists());
        assert!(base.join("slt-upload-new").exists() && base.join("other-old").exists());
    }
}
