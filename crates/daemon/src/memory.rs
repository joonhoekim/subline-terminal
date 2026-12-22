//! Whether the kernel killed a program for lack of memory. It leaves the same signal behind as
//! anybody who kills with SIGKILL does, so the kernel's own count of such kills is asked: the
//! one of the control group the daemon and the programs it starts are in.

#[cfg(target_os = "linux")]
pub(crate) use linux::Watch;

/// Where there is no count to ask nothing is claimed.
#[cfg(not(target_os = "linux"))]
#[derive(Clone, Default)]
pub(crate) struct Watch;

#[cfg(not(target_os = "linux"))]
impl Watch {
    pub(crate) fn start() -> Self {
        Self
    }

    pub(crate) fn claim(&self) -> bool {
        false
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::{
        fs::File,
        io::{Read, Seek},
        os::fd::AsRawFd,
        path::{Path, PathBuf},
        sync::{Arc, Mutex},
        thread,
        time::{Duration, Instant},
    };

    use crate::sync::locked;

    /// How long before a program is seen to end the kill may have been: one with much memory
    /// takes a while to be gone.
    const BEFORE: Duration = Duration::from_secs(5);

    /// The kills counted so far, when the count last went up, and by how many that no program
    /// seen to end was held to be.
    #[derive(Clone, Default)]
    pub(crate) struct Watch(Option<Arc<Mutex<Counted>>>);

    struct Counted {
        file: PathBuf,
        kills: u64,
        at: Option<Instant>,
        unclaimed: u64,
    }

    impl Counted {
        fn look(&mut self) {
            if let Some(kills) = std::fs::read_to_string(&self.file).ok().as_deref().and_then(kills) {
                if self.at.is_none_or(|at| at.elapsed() >= BEFORE) {
                    self.unclaimed = 0;
                }
                if kills > self.kills {
                    self.at = Some(Instant::now());
                    self.unclaimed += kills - self.kills;
                }
                self.kills = kills;
            }
        }
    }

    impl Watch {
        /// Counts from now on, on a thread the kernel wakes when the count changes. Without
        /// the unified control groups there is none to watch.
        pub(crate) fn start() -> Self {
            let Some(file) = std::fs::read_to_string("/proc/self/cgroup").ok().as_deref().and_then(events_file) else { return Self::default() };
            let watch = Self::of(file.clone());
            if let (Some(counted), Ok(file)) = (watch.0.clone(), File::open(file)) {
                thread::spawn(move || follow(file, &counted));
            }
            watch
        }

        /// Those counted in `file`, which is none when it tells no count.
        fn of(file: PathBuf) -> Self {
            let read = std::fs::read_to_string(&file).ok();
            Self(read.as_deref().and_then(kills).map(|kills| Arc::new(Mutex::new(Counted { file, kills, at: None, unclaimed: 0 }))))
        }

        /// Whether a program seen to end by SIGKILL is one the kernel killed: it killed one of the
        /// group a moment ago that is not taken for another. Each kill is one process.
        pub(crate) fn claim(&self) -> bool {
            self.0.as_ref().is_some_and(|counted| {
                let mut counted = locked(counted);
                counted.look();
                let recent = counted.at.is_some_and(|at| at.elapsed() < BEFORE) && counted.unclaimed > 0;
                counted.unclaimed -= u64::from(recent);
                recent
            })
        }
    }

    fn follow(mut file: File, counted: &Mutex<Counted>) {
        let mut read = String::new();
        loop {
            // Read to the end, the file tells its next change.
            read.clear();
            if file.rewind().and_then(|()| file.read_to_string(&mut read)).is_err() {
                return;
            }
            locked(counted).look();
            let mut wait = libc::pollfd { fd: file.as_raw_fd(), events: libc::POLLPRI, revents: 0 };
            // Safety: one pollfd, of a file held open.
            let woken = unsafe { libc::poll(&mut wait, 1, -1) };
            let gone = woken > 0 && wait.revents & libc::POLLPRI == 0;
            if gone || (woken < 0 && std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted) {
                return;
            }
        }
    }

    /// The file with the counts of the group `/proc/self/cgroup` tells in `text`.
    fn events_file(text: &str) -> Option<PathBuf> {
        let group = text.lines().find_map(|l| l.strip_prefix("0::/"))?;
        Some(Path::new("/sys/fs/cgroup").join(group).join("memory.events"))
    }

    fn kills(events: &str) -> Option<u64> {
        events.lines().find_map(|l| l.strip_prefix("oom_kill ")?.trim().parse().ok())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_kill_is_known_from_the_count_going_up_and_not_from_one_before() {
            let dir = subline_terminal_testkit::Scratch::new("memory");
            let file = dir.join("memory.events");
            let count = |n: u32| std::fs::write(&file, format!("low 0\noom 9\noom_kill {n}\noom_group_kill 0\n")).unwrap();
            count(3);
            let watch = Watch::of(file.clone());
            assert!(!watch.claim(), "those from before the daemon");
            count(4);
            assert!(watch.claim());
            assert!(!watch.claim(), "another that somebody killed at that time");
            count(6);
            assert!(watch.claim() && watch.claim() && !watch.claim(), "two killed together");
            assert!(!Watch::of(dir.join("none")).claim());
        }

        #[test]
        fn the_file_is_the_unified_groups() {
            let file = events_file("12:memory:/old\n0::/user.slice/a b.scope\n");
            assert_eq!(file, Some("/sys/fs/cgroup/user.slice/a b.scope/memory.events".into()));
            assert_eq!(events_file("4:memory:/old\n"), None);
        }
    }
}
