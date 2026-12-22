//! What the daemon's and the terminal's tests share: waiting for something to happen, a folder
//! of their own, the programs they run, a daemon of their own with its clients ([`daemon`]), and
//! one that only says hello, of whatever protocol ([`stub_daemon`]). What a test starts apart
//! from itself ends with it (`fence`).

pub mod daemon;
#[cfg(target_os = "linux")]
pub mod fence;
pub mod stub_daemon;

use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant, SystemTime},
};

pub const WITHIN: Duration = Duration::from_secs(10);

/// Polls `f` until it gives `Ok`, for up to [`WITHIN`]; the panic shows the last `Err`.
pub fn poll<T>(what: &str, mut f: impl FnMut() -> Result<T, String>) -> T {
    let deadline = Instant::now() + WITHIN;
    loop {
        match f() {
            Ok(v) => return v,
            Err(last) if Instant::now() > deadline => {
                panic!("waited {} s for {what}{}", WITHIN.as_secs(), if last.is_empty() { String::new() } else { format!("; {last}") })
            }
            Err(_) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

/// Polls `f` until it gives something, for up to [`WITHIN`].
pub fn wait<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    poll(what, || f().ok_or_else(String::new))
}

/// The temporary folder. On Windows by its long name: `%TEMP%` may have a short one in it
/// (`C:\Users\RUNNER~1\…`), and a shell that tells its folder tells the long one.
fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir();
    #[cfg(windows)]
    if let Some(long) =
        dir.canonicalize().ok().as_deref().and_then(Path::to_str).and_then(|d| d.strip_prefix(r"\\?\")).filter(|d| d.as_bytes().get(1) == Some(&b':'))
    {
        return long.into();
    }
    dir
}

/// An empty folder of the test's own under the temporary one: another at each call, whatever
/// the name, as the tests of a binary may be processes or threads of one.
pub fn scratch(name: &str) -> PathBuf {
    static MADE: AtomicU32 = AtomicU32::new(0);
    let dir = temp_dir().join(format!("{name}-{}-{}", std::process::id(), MADE.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A folder as [`scratch`] makes, removed when this is dropped: also when the test panics.
pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Self {
        Self(scratch(name))
    }
}

impl std::ops::Deref for Scratch {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        remove(&self.0);
    }
}

/// Removed, again while a program that ended a moment ago still holds it (on Windows).
pub fn remove(dir: &Path) {
    for _ in 0..100 {
        if std::fs::remove_dir_all(dir).is_ok() || !dir.exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// `from` put in place of `to` as an install does: a new file renamed over it, its time now.
/// The time is what tells an install from the program running (macOS's copy keeps the old one).
pub fn reinstall(from: &Path, to: &Path) {
    let new = to.with_extension("installing");
    std::fs::copy(from, &new).unwrap();
    // Read only, as a copy out of the nix store is: its owner sets the time all the same.
    // Windows asks for the right to write attributes, which a read-only file still grants.
    let mut open = std::fs::OpenOptions::new();
    open.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::access_mode(&mut open, 0x100);
    open.open(&new).unwrap().set_modified(SystemTime::now()).unwrap();
    std::fs::rename(&new, to).unwrap();
}

/// The first bash on `PATH`, else `/bin/bash`.
pub fn bash() -> PathBuf {
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).map(|d| d.join("bash")).find(|b| b.is_file()).unwrap_or_else(|| "/bin/bash".into())
}

/// Whether there is a bash to run ([`bash`]): a test that starts one, or types `bash` into a
/// session's shell, returns at once without. Says so once in a run, on stderr itself: the test
/// harness keeps what a passing test prints, and a test that returns early passes.
pub fn has_bash() -> bool {
    let found = bash().is_file();
    if !found {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            let said = "\ntests that run bash SKIPPED: there is no bash on PATH or at /bin/bash. \
                        The tests below that need one are reported ok without having run.\n\n";
            let _ = std::io::stderr().write_all(said.as_bytes());
        });
    }
    found
}

/// Whether [`bash`] tells when a command starts, which its time and the prompt drawn again come
/// with: the shell integration has them from bash 5. A test of those returns at once on an older
/// one (macOS's 3.2), which is said once in a run as [`has_bash`] says it.
pub fn bash_marks_commands() -> bool {
    if !has_bash() {
        return false;
    }
    static VERSION: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let version = VERSION.get_or_init(|| {
        let out = output(Command::new(bash()).args(["-c", "echo $BASH_VERSION"]));
        let version = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if !marks_commands(&version) {
            let said = format!(
                "\ntests of a command's start and time SKIPPED: {} is bash {version}, and the shell integration has them from bash 5. \
                 The tests below that need them are reported ok without having run.\n\n",
                bash().display()
            );
            let _ = std::io::stderr().write_all(said.as_bytes());
        }
        version
    });
    marks_commands(version)
}

fn marks_commands(version: &str) -> bool {
    version.split('.').next().and_then(|major| major.parse::<u32>().ok()).is_some_and(|major| major >= 5)
}

/// The command run to its end, killed and failed when that takes longer than [`WITHIN`] (a
/// command waiting on a daemon that never answers would hang the test).
pub fn output(command: &mut Command) -> Output {
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let read = |mut from: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = from.read_to_end(&mut bytes);
            bytes
        })
    };
    let (stdout, stderr) = (read(Box::new(child.stdout.take().unwrap())), read(Box::new(child.stderr.take().unwrap())));
    let deadline = Instant::now() + WITHIN;
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{command:?} ran for {} s", WITHIN.as_secs());
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    Output { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() }
}

/// Processes but this one whose environment has `name=value` (none where there is no `/proc`).
pub fn processes_with(name: &str, value: &Path) -> Vec<i32> {
    let wanted = format!("{name}={}", value.display());
    let me = std::process::id() as i32;
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<i32>().ok())
        .filter(|&pid| pid != me)
        .filter(|pid| std::fs::read(format!("/proc/{pid}/environ")).is_ok_and(|env| env.split(|&b| b == 0).any(|v| v == wanted.as_bytes())))
        .collect()
}
