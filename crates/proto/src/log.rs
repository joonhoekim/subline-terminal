//! The file a program that no terminal shows writes its errors to: one line each, in a private
//! file that is moved to `NAME.old` past [`LIMIT`], so that two of them are the most there is.
//!
//! What is written is what went wrong and where, never what a session shows or what was typed.
//! A program goes on when its log cannot be written: a full disk is no reason to end.

use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    panic::PanicHookInfo,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// The size past which the file is moved aside.
pub const LIMIT: u64 = 1 << 20;

/// The longest line, in characters.
const LINE: usize = 2000;

/// The same words again within this are counted rather than written.
const AGAIN: Duration = Duration::from_secs(60);

/// The most of a file's end that [`tail`] reads.
const TAIL: u64 = 256 << 10;

static LOG: OnceLock<Log> = OnceLock::new();

struct Log {
    path: PathBuf,
    limit: u64,
    last: Mutex<Option<Last>>,
}

struct Last {
    words: String,
    at: Instant,
    more: u32,
}

/// From here on [`note`] and a panic of any thread write to the file at `path`. Nothing is made
/// before there is something to write.
pub fn start(path: PathBuf) {
    if LOG.set(Log::new(path, LIMIT)).is_err() {
        return;
    }
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        note(&panicked(info));
        before(info);
    }));
}

/// `words` to the log, when [`start`] named one.
pub fn note(words: &str) {
    if let Some(log) = LOG.get() {
        log.note(words);
    }
}

/// `words` on stderr after the name of the program, and to the log.
pub fn error(program: &str, words: &str) {
    // eprintln! panics when nobody reads stderr any more.
    let _ = writeln!(io::stderr(), "{program}: {words}");
    note(words);
}

/// Where a panic was. Its message is told only when it is a fixed one: one put together at run
/// time may quote the text that was worked on.
pub fn panicked(info: &PanicHookInfo) -> String {
    let place = info.location().map_or_else(|| "an unknown place".into(), ToString::to_string);
    let thread = std::thread::current().name().unwrap_or("unnamed").to_owned();
    match info.payload().downcast_ref::<&'static str>() {
        Some(fixed) => format!("panic at {place} in thread {thread}: {fixed}"),
        None => format!("panic at {place} in thread {thread}"),
    }
}

/// Where a log that grew too long is moved.
pub fn older(path: &Path) -> PathBuf {
    let mut old = OsString::from(path);
    old.push(".old");
    old.into()
}

/// The last `count` lines of the log at `path` and of the one before it, control characters
/// taken out. None when neither is there.
pub fn tail(path: &Path, count: usize) -> io::Result<Option<Vec<String>>> {
    let mut found = None;
    let mut lines = Vec::new();
    for path in [older(path), path.to_owned()] {
        let mut file = match open(OpenOptions::new().read(true), &path) {
            Ok(file) => file,
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            Err(err) => return Err(err),
        };
        let from = file.metadata()?.len().saturating_sub(TAIL);
        file.seek(SeekFrom::Start(from))?;
        let mut bytes = Vec::new();
        file.take(TAIL).read_to_end(&mut bytes)?;
        let text = String::from_utf8_lossy(&bytes);
        // The first line of a part is most likely cut.
        lines.extend(text.lines().skip(usize::from(from > 0)).map(plain));
        found = Some(());
    }
    lines.drain(..lines.len().saturating_sub(count));
    Ok(found.map(|()| lines))
}

/// `text` on one line, without control characters.
fn plain(text: &str) -> String {
    text.trim_end().chars().map(|c| if c.is_control() { ' ' } else { c }).take(LINE).collect()
}

/// A plain file and nothing else: neither a link nor a pipe that would be waited for.
fn open(options: &mut OpenOptions, path: &Path) -> io::Result<File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("not a file"));
    }
    Ok(file)
}

impl Log {
    fn new(path: PathBuf, limit: u64) -> Self {
        Self { path, limit, last: Mutex::new(None) }
    }

    fn note(&self, words: &str) {
        let words = plain(words);
        let mut lines = String::new();
        // A panic while this is held writes without counting, rather than waiting for itself.
        if let Ok(mut last) = self.last.try_lock() {
            if let Some(last) = last.as_mut().filter(|l| l.words == words && l.at.elapsed() < AGAIN) {
                last.more += 1;
                return;
            }
            if let Some(Last { more: more @ 1.., .. }) = last.take() {
                lines += &line(&format!("the line above {more} more times"));
            }
            *last = Some(Last { words: words.clone(), at: Instant::now(), more: 0 });
        }
        lines += &line(&words);
        let _ = self.write(lines.as_bytes());
    }

    fn append(&self) -> io::Result<File> {
        open(OpenOptions::new().create(true).append(true), &self.path)
    }

    /// One write of whole lines: other processes append to the same file.
    fn write(&self, lines: &[u8]) -> io::Result<()> {
        let mut file = match self.append() {
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                let mut dir = std::fs::DirBuilder::new();
                dir.recursive(true);
                #[cfg(unix)]
                std::os::unix::fs::DirBuilderExt::mode(&mut dir, 0o700);
                dir.create(self.path.parent().unwrap_or(Path::new(".")))?;
                self.append()?
            }
            opened => opened?,
        };
        // Whoever holds the lock moves the file. The size is that of the path: another process
        // may have moved this file while it was opened here.
        if file.metadata()?.len() >= self.limit && file.try_lock().is_ok() {
            if std::fs::metadata(&self.path).is_ok_and(|m| m.len() >= self.limit) {
                std::fs::rename(&self.path, older(&self.path))?;
            }
            file = self.append()?;
        }
        file.write_all(lines)
    }
}

fn line(words: &str) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    format!("{} {} {words}\n", utc(now), std::process::id())
}

/// Seconds since 1970 as `2026-01-31T12:00:00Z`.
fn utc(seconds: u64) -> String {
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // Years counted from March: the day a leap year adds is then the last.
    let days = days + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let shifted = (5 * day + 2) / 153;
    let (day, month) = (day - (153 * shifted + 2) / 5 + 1, if shifted < 10 { shifted + 3 } else { shifted - 9 });
    let year = era * 400 + year + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest / 60 % 60, rest % 60)
}

#[cfg(test)]
mod tests {
    use subline_terminal_testkit::scratch;

    use super::*;

    #[test]
    fn times_are_written_as_dates() {
        for (seconds, date) in [
            (0, "1970-01-01T00:00:00Z"),
            (951_782_399, "2000-02-28T23:59:59Z"),
            (951_782_400, "2000-02-29T00:00:00Z"),
            (1_709_251_200, "2024-03-01T00:00:00Z"),
            (1_798_761_599, "2026-12-31T23:59:59Z"),
        ] {
            assert_eq!(utc(seconds), date);
        }
    }

    #[test]
    fn two_files_of_the_limit_are_the_most_there_is() {
        let dir = scratch("slt-log");
        let path = dir.join("made/a.log");
        assert_eq!(tail(&path, 5).unwrap(), None);
        // Two processes with the same file.
        let logs = [Log::new(path.clone(), 1000), Log::new(path.clone(), 1000)];
        for n in 0..200 {
            logs[n % 2].note(&format!("error {n}\nof \x1b[31mmany"));
        }
        for file in [path.clone(), older(&path)] {
            assert!((1..1100).contains(&std::fs::metadata(&file).unwrap().len()));
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
            }
        }
        assert_eq!(std::fs::read_dir(dir.join("made")).unwrap().count(), 2);
        // The tail goes on from the file before.
        let lines = tail(&path, 20).unwrap().unwrap();
        assert_eq!(lines.len(), 20);
        assert!(lines[19].ends_with("error 199 of  [31mmany") && lines[0].contains("error 180 "), "{lines:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The hook is the whole process's: this test runs itself again as the program that panics.
    #[test]
    fn a_panic_is_written_with_its_place_and_without_what_it_quotes() {
        const LOG: &str = "SUBLINE_TEST_LOG";
        if let Some(path) = std::env::var_os(LOG) {
            start(path.into());
            let quoted = std::hint::black_box("typed text").to_owned();
            let _ = std::thread::Builder::new().name("worker".into()).spawn(move || panic!("cannot cut {quoted}")).unwrap().join();
            let _ = std::thread::spawn(|| panic!("a fixed message")).join();
            return;
        }
        let dir = scratch("slt-log-panic");
        let path = dir.join("a.log");
        let test = "log::tests::a_panic_is_written_with_its_place_and_without_what_it_quotes";
        let run = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", test, "--nocapture"]).env(LOG, &path).output().unwrap();
        assert!(String::from_utf8_lossy(&run.stderr).contains("typed text"), "stderr has the usual message");
        let lines = tail(&path, 9).unwrap().unwrap().join("\n");
        assert!(lines.contains("panic at ") && lines.contains("log.rs:") && lines.contains("in thread worker"), "{lines}");
        assert!(!lines.contains("typed") && lines.contains("a fixed message"), "{lines}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_same_words_again_are_counted() {
        let dir = scratch("slt-log-again");
        let log = Log::new(dir.join("a.log"), LIMIT);
        for words in ["one", "one", "one", "two"] {
            log.note(words);
        }
        let lines = tail(&dir.join("a.log"), 9).unwrap().unwrap();
        let words: Vec<_> = lines.iter().map(|l| l.splitn(3, ' ').nth(2).unwrap()).collect();
        assert_eq!(words, ["one", "the line above 2 more times", "two"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_place_that_cannot_be_written_is_let_be() {
        let dir = scratch("slt-log-odd");
        let link = dir.join("link");
        std::os::unix::fs::symlink(dir.join("target"), &link).unwrap();
        Log::new(link, LIMIT).note("x");
        assert!(!dir.join("target").exists(), "a link is not followed");
        Log::new("/dev/full".into(), LIMIT).note("x");
        Log::new("/dev/null/no/folder".into(), LIMIT).note("x");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
