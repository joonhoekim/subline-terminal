//! What a test starts ends with the test, whether it passes, panics or is killed: a daemon that
//! a window or a command starts is in a session of its own, which nothing ends otherwise.

use std::{
    io::Write,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use super::{WITHIN, processes_with};

/// Around the processes with `name=value` in their environment: they are killed when this is
/// dropped, and when this process is gone without that. Linux only: they are found in `/proc`.
pub struct Fence {
    name: &'static str,
    value: PathBuf,
    /// Waits for this process to be gone, outside its process group, which the test runner
    /// kills as a whole.
    watch: Child,
}

/// Reads until this process writes a line, which says there is nothing left to do, or is gone.
/// Then kills what has `$1` in its environment, until there has been none for a while: one that
/// is just being executed has no environment to be read for a moment.
const WATCH: &str = r#"
read -r over && exit
none=0
while [ $none -lt 5 ]; do
    none=$((none + 1))
    for at in $(grep -lzxF -e "$1" /proc/[0-9]*/environ 2>/dev/null); do
        none=0
        pid=${at#/proc/}
        kill -9 "${pid%/environ}" 2>/dev/null
    done
    sleep 0.1
done
"#;

impl Fence {
    pub fn around(name: &'static str, value: &Path) -> Self {
        let watch = Command::new("sh")
            .args(["-c", WATCH, "fence"])
            .arg(format!("{name}={}", value.display()))
            .env_remove(name)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        Self { name, value: value.to_owned(), watch }
    }

    /// Kills them all, those started meanwhile too.
    fn end(&self) {
        let until = Instant::now() + WITHIN;
        // Twice none: one looked for before it was forked is there at the second look.
        let mut none = 0;
        while none < 2 && Instant::now() < until {
            let inside = processes_with(self.name, &self.value);
            none = if inside.is_empty() && !starting() { none + 1 } else { 0 };
            for pid in inside {
                // Safety: kill takes a pid and a signal.
                unsafe { libc::kill(pid, libc::SIGKILL) };
            }
            if none == 0 {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

impl Drop for Fence {
    fn drop(&mut self) {
        self.end();
        let _ = self.watch.stdin.take().unwrap().write_all(b"over\n");
        let _ = self.watch.wait();
    }
}

/// From now on a process whose parent ends is this one's child, if this one started any of its
/// ancestors: [`Fence`] then misses none that is just being executed. One that ended stays a
/// zombie until this process ends.
pub fn adopt_orphans() {
    // Safety: it sets an attribute of this process and takes no pointer.
    unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) };
}

/// Whether a child of this process is being executed: its environment cannot be read then, and
/// it may be one to end.
fn starting() -> bool {
    let me = std::process::id().to_string();
    std::fs::read_dir("/proc").into_iter().flatten().flatten().any(|e| {
        let Ok(stat) = std::fs::read_to_string(e.path().join("stat")) else { return false };
        // `PID (NAME) STATE PARENT …`, and the name may have anything in it.
        let mut after = stat.rsplit_once(") ").map_or("", |(_, after)| after).split(' ');
        let state = after.next();
        after.next() == Some(&me) && !matches!(state, Some("Z" | "X")) && std::fs::read(e.path().join("environ")).is_ok_and(|env| env.is_empty())
    })
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};

    use super::*;
    use crate::{Scratch, wait};

    const INSIDE: &str = "SLT_FENCE_TEST";
    const HOW: &str = "SLT_FENCE_TEST_ENDS";

    /// Not a test of its own: the process that the ones below start and see end.
    #[test]
    #[ignore = "run by the tests below"]
    fn one_that_starts_a_process_and_ends() {
        let Some(how) = std::env::var_os(HOW) else { return };
        let dir = PathBuf::from(std::env::var_os("SLT_FENCE_TEST_DIR").unwrap());
        let _fence = Fence::around(INSIDE, &dir);
        // As a daemon is started: apart from this process, by one that is gone.
        let started = Command::new("sh").args(["-c", "setsid sleep 60 >/dev/null 2>&1 &"]).env(INSIDE, &dir).status().unwrap();
        assert!(started.success());
        wait("the process", || processes_with(INSIDE, &dir).first().copied());
        eprintln!("started");
        if how == "panics" {
            panic!("as a test that fails");
        }
        std::thread::sleep(Duration::from_secs(60));
    }

    fn run(name: &str, how: &str, end: impl FnOnce(&mut Child)) {
        let dir = Scratch::new(name);
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "--nocapture", "fence::tests::one_that_starts_a_process_and_ends"])
            .env(HOW, how)
            .env("SLT_FENCE_TEST_DIR", &*dir)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = BufReader::new(child.stderr.take().unwrap()).lines();
        assert!(said.any(|line| line.is_ok_and(|line| line == "started")));
        end(&mut child);
        assert!(!child.wait().unwrap().success());
        wait("what it started to end", || processes_with(INSIDE, &dir).is_empty().then_some(()));
    }

    #[test]
    fn what_a_test_that_panics_started_ends() {
        run("fence-panics", "panics", |_| ());
    }

    #[test]
    fn what_a_test_that_is_killed_started_ends() {
        run("fence-killed", "waits", |child| child.kill().unwrap());
    }
}
