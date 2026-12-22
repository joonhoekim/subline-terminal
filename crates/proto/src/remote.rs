//! Another machine's daemon, reached through ssh. On this machine a relay listens on a socket of
//! its own for that machine and joins each connection to an `ssh HOST subline-terminal proxy`; on
//! the other machine `proxy` joins its standard input and output to the daemon's socket. The
//! daemons open no network: ssh does the authentication and the encryption.

use std::{
    io::{self, Read, Write},
    net::Shutdown,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use crate::{Listener, Stream, env::SessionEnv};

mod again;
pub mod ask;
pub mod files;
pub mod hosts;
pub mod ports;
pub mod upload;

pub use again::{Again, Refusal, Signs, attach, uptime};

/// The variable that names the machine (an ssh destination) whose daemon a process's clients
/// attach to.
pub const VAR: &str = "SUBLINE_TERMINAL_REMOTE";

/// How long the relay stays with no connection: a window opened soon after another, or a
/// command after it, finds it and the ssh connection up.
const IDLE: Duration = Duration::from_secs(60);

/// The machine whose daemon this process's clients attach to, when it is another.
pub fn host() -> Option<String> {
    std::env::var(VAR).ok().filter(|h| !h.is_empty())
}

/// The relay's folder for `host`, beside this machine's socket `local`: one for each
/// destination, its name made of what a file name can hold.
pub fn dir(local: &Path, host: &str) -> PathBuf {
    let name: String = host.chars().map(|c| if c.is_ascii_alphanumeric() || "._@-".contains(c) { c } else { '_' }).collect();
    local.parent().unwrap_or(Path::new(".")).join("remote").join(name)
}

/// The folder new sessions start in when the client gives none of its own: this process's,
/// unless the daemon is another machine's, which starts them where it starts them.
pub fn here() -> Option<PathBuf> {
    if host().is_some() { None } else { std::env::current_dir().ok() }
}

/// `ssh` to `host` with what every ssh of the relay is given: one connection to the machine for
/// all, its master socket in the relay's folder `dir` and kept a while after the last, a
/// connection that dropped silently noticed, and a machine that does not answer given up on.
pub fn ssh(dir: &Path, host: &str) -> Command {
    ssh_with(dir, host, &[])
}

/// As [`ssh`], but it fails where it would ask the user for a password or about a host key.
fn quiet_ssh(dir: &Path, host: &str) -> Command {
    ssh_with(dir, host, &["BatchMode=yes"])
}

fn ssh_with(dir: &Path, host: &str, more: &[&str]) -> Command {
    let mut ssh = Command::new("ssh");
    for option in more {
        ssh.arg("-o").arg(option);
    }
    for option in [
        "ControlMaster=auto".to_owned(),
        format!("ControlPath={}", dir.join("ssh").display()),
        "ControlPersist=60".to_owned(),
        "ServerAliveInterval=15".to_owned(),
        "ServerAliveCountMax=2".to_owned(),
        "ConnectTimeout=10".to_owned(),
    ] {
        ssh.arg("-o").arg(option);
    }
    ssh.arg("--").arg(host);
    ssh
}

/// The program run on the other machine: `subline-terminal` on the PATH an ssh command gets.
// TODO(미결): a machine whose ssh commands do not find it on that PATH.
pub const PROGRAM: &str = "subline-terminal";

/// Reaches `host` once with ssh, in the terminal this runs in, where ssh can ask for a password
/// or a host key; that connection stays up a while for the relay's ssh to share. Fails, saying
/// why, when ssh cannot reach the machine or finds no [`PROGRAM`] there.
pub fn reach(host: &str) -> io::Result<()> {
    reached(host, None).map_err(io::Error::other)
}

/// As [`reach`], from a window with no terminal: what ssh asks is asked through `talk`, and the
/// error is the last line ssh said, else why it failed.
pub fn reach_from_window(host: &str, talk: &ask::Talk) -> Result<(), String> {
    reached(host, Some(talk))
}

fn reached(host: &str, talk: Option<&ask::Talk>) -> Result<(), String> {
    let path = dir(&crate::paths::local_socket_path(), host).join("sock");
    let dir = crate::paths::made(&path).map_err(|e| e.to_string())?;
    let mut ssh = ssh(&dir, host);
    ssh.arg(format!("{PROGRAM} --version")).stdout(Stdio::piped());
    let (code, out, said) = match talk {
        None => {
            let mut child = ssh.stdin(Stdio::inherit()).stderr(Stdio::inherit()).spawn().map_err(|e| format!("ssh: {e}"))?;
            let mut out = Vec::new();
            if let Some(from) = child.stdout.take() {
                // A machine may write without end.
                let _ = from.take(64 * 1024).read_to_end(&mut out);
            }
            let status = child.wait().map_err(|e| format!("ssh: {e}"))?;
            (status.code(), String::from_utf8_lossy(&out).into_owned(), String::new())
        }
        Some(talk) => {
            ssh.stdin(Stdio::null()).stderr(Stdio::piped());
            let Some((status, out, said)) = again::run_asking(&mut ssh, talk).map_err(|e| format!("ssh: {e}"))? else {
                return Err(format!("{host} was not reached in {} seconds", again::ANSWERED_WITHIN.as_secs()));
            };
            (status.code(), out, said)
        }
    };
    if code != Some(0) {
        return Err(why_not(host, code, &said));
    }
    // Remembered among the machines reached ([`recent`]), the newest first.
    let _ = std::fs::write(dir.join("host"), host);
    hosts::keep(&dir, &out);
    Ok(())
}

/// Why `host` did not say its version, from the code ssh ended with and what it `said`.
fn why_not(host: &str, code: Option<i32>, said: &str) -> String {
    if let Some(why) = again::changed_key(host, said) {
        return why;
    }
    let said = again::last_line(said);
    let why = match code {
        Some(127) => format!("{host} has no {PROGRAM} on the PATH an ssh command gets"),
        Some(255) | None => format!("ssh could not reach {host}"),
        Some(code) => format!("`{PROGRAM} --version` on {host} ended with {code}"),
    };
    // What ssh said names the machine and the reason already, but a shell's "not found" says
    // less than `why`.
    if code == Some(127) { why } else { said.unwrap_or(why) }
}

/// The machines reached before ([`reach`]), the one reached last first.
pub fn recent() -> Vec<String> {
    let base = dir(&crate::paths::local_socket_path(), "_");
    let Some(remote) = base.parent() else { return Vec::new() };
    let mut found: Vec<(std::time::SystemTime, String)> = std::fs::read_dir(remote)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let file = e.path().join("host");
            let when = std::fs::metadata(&file).and_then(|m| m.modified()).ok()?;
            Some((when, std::fs::read_to_string(file).ok()?.trim().to_owned()))
        })
        .filter(|(_, host)| !host.is_empty())
        .collect();
    found.sort_by_key(|(when, _)| std::cmp::Reverse(*when));
    found.into_iter().map(|(_, host)| host).collect()
}

/// The file in a relay's folder that has it end as soon as it has no connection ([`let_go`]).
const LET_GO: &str = "let-go";

/// The connection to `host` let go: its relay ends, and with it the ssh connection to the
/// machine, as soon as no window or command uses it (at once, when none does), not after
/// [`IDLE`]. The sessions there go on.
pub fn let_go(host: &str) -> io::Result<()> {
    let dir = crate::paths::made(&dir(&crate::paths::local_socket_path(), host).join("sock"))?;
    std::fs::write(dir.join(LET_GO), "")
}

/// The ssh connection to `host` that the relay's ssh share ended.
fn end_master(dir: &Path, host: &str) {
    let control = format!("ControlPath={}", dir.join("ssh").display());
    let _ = Command::new("ssh").args(["-o", &control, "-O", "exit", "--", host]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

/// The relay for `host`, on the socket its clients look for, until no connection has come and
/// gone for [`IDLE`], or none is left once it was let go ([`let_go`]); then the ssh connection to
/// the machine ends too. A relay already answering there is left to do it. What the ssh it
/// starts say goes to `relay.log` beside the socket.
pub fn relay(host: &str) -> io::Result<()> {
    let path = dir(&crate::paths::local_socket_path(), host).join("sock");
    let dir = crate::paths::made(&path)?;
    let listener = match Listener::bind(&path) {
        Ok(listener) => listener,
        Err(_) if Stream::connect(&path).is_ok() => return Ok(()),
        Err(_) => {
            let _ = std::fs::remove_file(&path);
            Listener::bind(&path)?
        }
    };
    let log = std::fs::File::create(dir.join("relay.log"))?;
    let _ = std::fs::remove_file(dir.join(LET_GO));
    let live = Arc::new(AtomicUsize::new(0));
    let ports = ports::Keeper::start(&dir, host, live.clone())?;
    let last = Arc::new(Mutex::new(Instant::now()));
    {
        let (live, last, path, dir, host) = (live.clone(), last.clone(), path.clone(), dir.clone(), host.to_owned());
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(200));
                let let_go = dir.join(LET_GO).exists();
                if live.load(Ordering::SeqCst) == 0 && (let_go || last.lock().is_ok_and(|t| t.elapsed() > IDLE)) {
                    // Before the socket: once that is gone another relay may start here, whose
                    // files have the same names.
                    ports.end();
                    let _ = std::fs::remove_file(dir.join(LET_GO));
                    let _ = std::fs::remove_file(&path);
                    end_master(&dir, &host);
                    std::process::exit(0);
                }
            }
        });
    }
    for client in listener.incoming() {
        let Ok(client) = client else { continue };
        let mut ssh = ssh(&dir, host);
        ssh.arg(format!("{PROGRAM} proxy")).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(log.try_clone()?);
        let Ok(mut child) = ssh.spawn() else { continue };
        let (Some(mut to), Some(mut from)) = (child.stdin.take(), child.stdout.take()) else { continue };
        let Ok(mut reader) = client.try_clone() else { continue };
        live.fetch_add(1, Ordering::SeqCst);
        let (live, last) = (live.clone(), last.clone());
        std::thread::spawn(move || {
            let _ = copy_flushed(&mut reader, &mut to);
            // Its end closed: the other machine's proxy reads the end too, and ends.
            drop(to);
        });
        std::thread::spawn(move || {
            let mut client = client;
            let _ = copy_flushed(&mut from, &mut client);
            let _ = client.shutdown(Shutdown::Both);
            let _ = child.kill();
            let _ = child.wait();
            *last.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
            live.fetch_sub(1, Ordering::SeqCst);
        });
    }
    Ok(())
}

/// The other machine's end of a connection: its daemon, started or hot restarted into this
/// machine's own program as a window would, and then this process's standard input and output
/// joined to the daemon's socket until either ends. A daemon of another protocol is left for
/// the client's hello to find.
pub fn proxy() -> io::Result<()> {
    if let Err(err) = crate::client::connect_or_start(&SessionEnv { given: Some(Vec::new()), ..SessionEnv::default() }) {
        eprintln!("subline-terminal proxy: {err}");
    }
    let daemon = Stream::connect(crate::paths::socket_path())?;
    let mut to = daemon.try_clone()?;
    std::thread::spawn(move || {
        let _ = copy_flushed(&mut io::stdin().lock(), &mut to);
        let _ = to.shutdown(Shutdown::Write);
    });
    let mut daemon = daemon;
    copy_flushed(&mut daemon, &mut io::stdout().lock())?;
    Ok(())
}

/// What a client asks of the other machine before it attaches again ([`attach`]): how long the
/// machine has been up. It touches no daemon.
pub fn check() {
    if let Some(up) = uptime() {
        println!("up {}", up.as_secs());
    }
}

/// What `from` gives, written to `to` piece by piece as it comes, until `from` ends. Not
/// `io::copy`: on Linux it splices a socket into a pipe, which passed nothing on until the
/// socket's end.
fn copy_flushed(from: &mut impl Read, to: &mut impl Write) -> io::Result<()> {
    let mut buf = vec![0; 64 * 1024];
    loop {
        match from.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => {
                to.write_all(&buf[..n])?;
                to.flush()?;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_destination_has_a_folder_of_its_own_beside_the_socket() {
        let local = Path::new("/s/subline-terminal/sock");
        assert_eq!(dir(local, "me@box.lan"), Path::new("/s/subline-terminal/remote/me@box.lan"));
        assert_eq!(dir(local, "ssh://h:22/x"), Path::new("/s/subline-terminal/remote/ssh___h_22_x"));
    }
}
