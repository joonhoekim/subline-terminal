//! A window's connections to another machine opened again after they were lost: tried on a
//! thread of its own, without asking the user anything unless the user asked for the try, and
//! what kept a try from succeeding told apart.

use std::{
    io::{self, Read},
    net::{IpAddr, UdpSocket},
    path::Path,
    process::{Command, ExitStatus, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

use super::{
    PROGRAM,
    ask::{Door, Talk},
    dir, end_master, quiet_ssh, ssh,
};
use crate::Stream;

/// How long a try waits for the machine: past ssh's `ConnectTimeout` and a slow login.
const WITHIN: Duration = Duration::from_secs(40);
/// How long over an ssh connection that is up already. One left from before the network went
/// does not answer, and `ServerAliveInterval` ends it only after half a minute.
const SHARED_WITHIN: Duration = Duration::from_secs(8);
/// How long the user has to answer what ssh asks.
pub(super) const ANSWERED_WITHIN: Duration = Duration::from_secs(300);
/// How long the daemon has to say hello once the machine was reached.
const HELLO_WITHIN: Duration = Duration::from_secs(20);

/// Why another machine's daemon was not attached to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// ssh did not reach the machine: the last line it said. Trying later may help.
    Unreached(String),
    /// ssh has to ask for a password or about a host key, or was not let in: the last line it
    /// said. Only the user can go on.
    Asks(String),
    /// The daemon there speaks another protocol: why, in words.
    Version(String),
    /// Anything else, in words.
    Failed(String),
}

impl Refusal {
    /// The words of the reason.
    pub fn why(&self) -> &str {
        match self {
            Self::Unreached(why) | Self::Asks(why) | Self::Version(why) | Self::Failed(why) => why,
        }
    }
}

impl From<Refusal> for io::Error {
    fn from(refusal: Refusal) -> Self {
        io::Error::other(refusal.why().to_owned())
    }
}

/// The connections opened again.
#[derive(Debug)]
pub struct Again {
    pub streams: Vec<Stream>,
    /// How long the machine has been up, when it tells.
    pub up: Option<Duration>,
}

/// `count` connections to `host`'s daemon. ssh asks the user nothing, unless there is a `talk`
/// to ask through (the user asked for this try) and it cannot go on without.
pub fn attach(host: &str, count: usize, talk: Option<&Talk>) -> Result<Again, Refusal> {
    let up = reach(host, talk)?;
    let streams = (0..count).map(|_| crate::client::attach_remote(host, Some(HELLO_WITHIN))).collect::<Result<_, _>>()?;
    Ok(Again { streams, up })
}

/// Has the ssh connection to `host` up for the relay's ssh to share, and asks how long the
/// machine has been up.
fn reach(host: &str, talk: Option<&Talk>) -> Result<Option<Duration>, Refusal> {
    let path = dir(&crate::paths::local_socket_path(), host).join("sock");
    let dir = crate::paths::made(&path).map_err(|e| Refusal::Failed(e.to_string()))?;
    // The time of the shared connection's socket: whether it is still the same one.
    let socket = || dir.join("ssh").symlink_metadata().and_then(|m| m.modified()).ok();
    let was = socket();
    let shared = was.is_some();
    let quiet = |within| check(&dir, host, None, within);
    let mut found = quiet(if shared { SHARED_WITHIN } else { WITHIN });
    // Another window may have put a working one in its place meanwhile.
    if shared && socket() == was && matches!(found, Err(Refusal::Unreached(_))) {
        end_master(&dir, host);
        let _ = std::fs::remove_file(dir.join("ssh"));
    }
    if shared && matches!(found, Err(Refusal::Unreached(_))) {
        found = quiet(WITHIN);
    }
    match (found, talk) {
        (Err(Refusal::Asks(_)), Some(talk)) if !talk.cancelled() => check(&dir, host, Some(talk), ANSWERED_WITHIN),
        (found, _) => found,
    }
}

fn check(dir: &Path, host: &str, talk: Option<&Talk>, within: Duration) -> Result<Option<Duration>, Refusal> {
    let mut command = if talk.is_none() { quiet_ssh(dir, host) } else { ssh(dir, host) };
    command.arg(format!("{PROGRAM} proxy --check"));
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let ran = match talk {
        Some(talk) => run_asking(&mut command, talk),
        None => run_apart(&mut command, within, &|| false),
    };
    let Some((status, out, err)) = ran.map_err(|e| Refusal::Failed(format!("ssh: {e}")))? else {
        return Err(Refusal::Unreached(format!("{host} did not answer in {} seconds", within.as_secs())));
    };
    match status.code() {
        // A machine whose program is of before `--check` was reached all the same.
        Some(code) if code != 255 && code != 127 => Ok(out.lines().find_map(|l| l.strip_prefix("up ")?.trim().parse().ok()).map(Duration::from_secs)),
        Some(127) => Err(Refusal::Failed(format!("{host} has no {PROGRAM} on the PATH an ssh command gets"))),
        _ => Err(refused(host, &err)),
    }
}

/// The last line of what ssh or the other machine said, as it can be shown: no control
/// characters, which would reach a terminal the window was started in, and not without end.
pub(super) fn last_line(said: &str) -> Option<String> {
    let last = said.lines().rev().map(str::trim).find(|l| !l.is_empty())?;
    Some(last.chars().filter(|c| !c.is_control()).take(300).collect())
}

/// What ssh said as it gave up: whether the user has to do something about it.
fn refused(host: &str, said: &str) -> Refusal {
    if let Some(why) = changed_key(host, said) {
        return Refusal::Asks(why);
    }
    let last = last_line(said).unwrap_or_else(|| format!("ssh could not reach {host}"));
    let asks = ["Permission denied", "Host key verification failed", "Too many authentication failures", "No more authentication methods"];
    if said.lines().any(|l| asks.iter().any(|a| l.contains(a))) { Refusal::Asks(last) } else { Refusal::Unreached(last) }
}

/// Why ssh went no further, when what it `said` is that a host key is not the one known. Only
/// the user can tell whether that is right, and not from a window.
pub(super) fn changed_key(host: &str, said: &str) -> Option<String> {
    let changed = ["REMOTE HOST IDENTIFICATION HAS CHANGED", "differs from the key for the IP address"];
    changed.iter().any(|c| said.contains(c)).then(|| format!("the host key on the way to {host} has changed, which may be an attack: `ssh {host}` says which"))
}

/// An ssh that may ask the user, through `talk`, run to its end; none when it took longer than
/// the user has, or was given up.
pub(super) fn run_asking(ssh: &mut Command, talk: &Talk) -> io::Result<Ran> {
    let door = Door::open(talk)?;
    door.tell(ssh)?;
    run_apart(ssh, ANSWERED_WITHIN, &|| talk.cancelled())
}

/// As [`run`], in a group of its own, ended whole: ssh killed alone leaves its ProxyCommand and
/// its askpass program running.
pub(super) fn run_apart(command: &mut Command, within: Duration, given_up: &dyn Fn() -> bool) -> io::Result<Ran> {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    run(command, within, true, given_up)
}

/// How a program ended, what it wrote and what it said; none for one that was ended.
pub(super) type Ran = Option<(ExitStatus, String, String)>;

/// `command` run to its end; one that takes longer than `within`, or that is `given_up`, is
/// ended, with its process group when it leads one (`grouped`).
fn run(command: &mut Command, within: Duration, grouped: bool, given_up: &dyn Fn() -> bool) -> io::Result<Ran> {
    let mut child = command.spawn()?;
    let (out, err) = (read_apart(child.stdout.take()), read_apart(child.stderr.take()));
    let until = Instant::now() + within;
    let status = loop {
        match child.try_wait()? {
            Some(status) => break status,
            None if Instant::now() >= until || given_up() => {
                #[cfg(unix)]
                if grouped {
                    // Safety: the group is the child's, which has not been waited for yet.
                    unsafe { libc::killpg(child.id() as libc::pid_t, libc::SIGKILL) };
                }
                #[cfg(not(unix))]
                let _ = grouped;
                let _ = child.kill();
                let _ = child.wait();
                return Ok(None);
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    Ok(Some((status, read_so_far(&out), read_so_far(&err))))
}

/// What a program that ended wrote. An ssh it left behind to share its connection may hold the
/// pipe open: its end is not waited for.
pub(super) fn read_so_far(of: &mpsc::Receiver<Vec<u8>>) -> String {
    let mut bytes = Vec::new();
    while let Ok(more) = of.recv_timeout(Duration::from_millis(300)) {
        bytes.extend(more);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// What `from` gives, read on a thread of its own, its first 64 KiB kept.
pub(super) fn read_apart(from: Option<impl Read + Send + 'static>) -> mpsc::Receiver<Vec<u8>> {
    let (gives, takes) = mpsc::channel();
    if let Some(mut from) = from {
        std::thread::spawn(move || {
            let (mut buf, mut kept) = ([0; 4096], 0);
            while let Ok(n @ 1..) = from.read(&mut buf) {
                if kept < 64 * 1024 && gives.send(buf[..n].to_vec()).is_err() {
                    return;
                }
                kept += n;
            }
        });
    }
    takes
}

/// What tells cheaply that a machine may be reached again: the addresses this machine would
/// send from, and whether an ssh connection to the machine is up, which another window or a
/// command in a terminal opened. Nothing is sent to find out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Signs {
    pub from: Vec<IpAddr>,
    pub shared: bool,
}

impl Signs {
    pub fn of(host: &str) -> Self {
        // Addresses kept for documentation: connecting a UDP socket only looks up the route.
        let from = [("0.0.0.0:0", "192.0.2.1:9"), ("[::]:0", "[2001:db8::1]:9")]
            .into_iter()
            .filter_map(|(ours, theirs)| {
                let socket = UdpSocket::bind(ours).ok()?;
                socket.connect(theirs).ok()?;
                Some(socket.local_addr().ok()?.ip())
            })
            .collect();
        Self { from, shared: dir(&crate::paths::local_socket_path(), host).join("ssh").exists() }
    }

    /// What `now` no longer has taken out, so that it is better once it is back.
    pub fn worsen(&mut self, now: &Self) {
        self.shared &= now.shared;
        if now.from.is_empty() {
            self.from.clear();
        }
    }

    /// Whether these are better than `before`.
    pub fn better_than(&self, before: &Self) -> bool {
        (self.shared && !before.shared) || (!self.from.is_empty() && self.from != before.from)
    }
}

/// How long this machine has been up, its sleep counted.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub fn uptime() -> Option<Duration> {
    let text = std::fs::read_to_string("/proc/uptime").ok()?;
    Duration::try_from_secs_f64(text.split_whitespace().next()?.parse().ok()?).ok()
}

/// How long this machine has been up, its sleep counted.
#[cfg(target_os = "macos")]
pub fn uptime() -> Option<Duration> {
    // Safety: an all-zero timeval is a valid one.
    let mut booted: libc::timeval = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::timeval>();
    // Safety: the name ends in a zero, and the value is written into the timeval, `len` its size.
    let got = unsafe { libc::sysctlbyname(c"kern.boottime".as_ptr(), (&raw mut booted).cast(), &mut len, std::ptr::null_mut(), 0) };
    let since = Duration::from_secs(u64::try_from(booted.tv_sec).ok().filter(|_| got == 0)?);
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.checked_sub(since)
}

/// How long this machine has been up, its sleep counted.
#[cfg(windows)]
pub fn uptime() -> Option<Duration> {
    // Safety: it takes no arguments and has no preconditions.
    Some(Duration::from_millis(unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() }))
}

#[cfg(not(any(target_os = "linux", target_os = "android", target_os = "macos", windows)))]
pub fn uptime() -> Option<Duration> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_ssh_says_tells_a_machine_out_of_reach_from_one_that_asks_the_user() {
        let out = ["ssh: connect to host box port 22: No route to host", "Connection timed out during banner exchange", ""];
        for said in out {
            assert!(matches!(refused("box", said), Refusal::Unreached(_)), "{said}");
        }
        let asks = ["me@box: Permission denied (publickey,password).\r\n", "No ED25519 host key is known for box.\nHost key verification failed.\n"];
        for said in asks {
            assert!(matches!(refused("box", said), Refusal::Asks(_)), "{said}");
        }
        let changed = "@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @\nHost key verification failed.\n";
        assert!(refused("box", changed).why().contains("has changed"), "told apart from a key never seen");
        assert_eq!(refused("box", "a\n\nb \r\n\n").why(), "b", "the last line said");
        assert_eq!(refused("box", "").why(), "ssh could not reach box");
    }

    #[test]
    fn signs_are_better_with_another_address_or_a_connection_to_share() {
        let signs = |from: &[&str], shared| Signs { from: from.iter().map(|a| a.parse().unwrap()).collect(), shared };
        let none = signs(&[], false);
        assert!(!none.better_than(&none) && !none.better_than(&signs(&["10.0.0.2"], true)), "the network went");
        assert!(signs(&["10.0.0.2"], false).better_than(&none));
        assert!(signs(&["10.0.0.3"], false).better_than(&signs(&["10.0.0.2"], false)));
        assert!(!signs(&["10.0.0.2"], false).better_than(&signs(&["10.0.0.2"], false)));
        assert!(signs(&[], true).better_than(&none), "another window is back");
        let (mut kept, home) = (signs(&["10.0.0.2"], true), signs(&["10.0.0.2"], true));
        assert!(!home.better_than(&kept));
        kept.worsen(&none);
        assert!(home.better_than(&kept), "back on the same network");
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_takes_too_long_is_ended_and_what_one_says_is_read() {
        let sh = |line: &str| {
            let mut command = Command::new("sh");
            command.args(["-c", line]).stdout(Stdio::piped()).stderr(Stdio::piped());
            command
        };
        assert!(run(&mut sh("exec sleep 30"), Duration::from_millis(50), false, &|| false).unwrap().is_none());
        let (status, out, err) = run(&mut sh("echo up 5; echo no >&2; exit 3"), Duration::from_secs(10), false, &|| false).unwrap().unwrap();
        assert_eq!((status.code(), out.as_str(), err.as_str()), (Some(3), "up 5\n", "no\n"));
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_takes_too_long_leaves_none_of_its_own_behind() {
        let base = subline_terminal_testkit::Scratch::new("again-group");
        let file = base.join("pid");
        let mut command = Command::new("sh");
        command.args(["-c", "sleep 60 & echo $! > \"$0\"; wait"]).arg(&file);
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        assert!(run(&mut command, Duration::from_secs(3), true, &|| false).unwrap().is_none());
        let pid: libc::pid_t = std::fs::read_to_string(&file).unwrap().trim().parse().unwrap();
        // Safety: signal 0 sends nothing.
        subline_terminal_testkit::wait("its child to end", || (unsafe { libc::kill(pid, 0) } != 0).then_some(()));
    }

    #[test]
    fn what_is_shown_of_what_ssh_said_is_short_and_controls_no_terminal() {
        assert_eq!(last_line("a\n\x1b]0;b\x07c\r\n").as_deref(), Some("]0;bc"));
        assert_eq!(last_line(&"x".repeat(100_000)).unwrap().len(), 300);
        assert_eq!(last_line("\n \n"), None);
    }
}
