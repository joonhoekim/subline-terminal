//! The ports programs of another machine's sessions listen on, and those of them the user has
//! open on this machine too. The relay ([`super::relay`]) holds both, as it holds the machine's
//! ssh connection: it reads what listens there from an `ssh HOST subline-terminal proxy --ports`
//! that says each change, has ssh forward what a window or a command asks for, and has it do so
//! again after the connection was lost. What stands is in the file `ports` of the relay's folder.
//!
//! The other machine only says what listens there. Nothing it says opens a port here.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::{self, BufReader, Read, Write},
    net::{Ipv4Addr, Ipv6Addr, TcpListener},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

use serde::{Deserialize, Serialize};

use super::{PROGRAM, again, dir, quiet_ssh};
use crate::{Listener, Notice, Request, SessionInfo, Stream, env::SessionEnv};

/// The most listeners told of a machine.
const MOST: usize = 200;
/// How often the other machine looks at what listens on it.
const LOOKS: Duration = Duration::from_secs(2);
/// How long ssh has to forward a port or stop.
const WITHIN: Duration = Duration::from_secs(10);

/// A port a session's program listens on, on the other machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listening {
    pub port: u16,
    /// The session's name.
    pub session: String,
    /// Its number is one the system picked: most often no port to go to by hand.
    pub picked: bool,
}

/// A port of the other machine open here on the loopback as `local`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Forward {
    pub port: u16,
    pub local: u16,
    /// Not while the machine is not attached to.
    pub up: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ports {
    /// What listens there is known: the machine said it since it was attached to last.
    pub told: bool,
    pub listening: Vec<Listening>,
    pub forwards: Vec<Forward>,
}

/// What is asked of the relay on its socket `ctl`.
#[derive(Debug, Serialize, Deserialize)]
enum Asked {
    /// Port `port` opened here, as `local` when that is free; until the asker is gone with
    /// `held`, else until it is stopped or the relay ends.
    Forward {
        port: u16,
        local: u16,
        held: bool,
    },
    Stop {
        port: u16,
    },
    /// Nothing but that the relay follows the machine while the asker is there.
    Look,
}

type Answered = Result<u16, String>;

const FILE: &str = "ports";
const CTL: &str = "ctl";

fn folder(host: &str) -> PathBuf {
    dir(&crate::paths::local_socket_path(), host)
}

/// What stands for `host`, when the relay wrote it anew since `seen`, which goes on to now.
/// None when it did not; nothing listens and nothing is forwarded when there is no relay.
pub fn changed(host: &str, seen: &mut Option<(SystemTime, u64)>) -> Option<Ports> {
    let file = folder(host).join(FILE);
    let now = file.metadata().ok().and_then(|m| Some((m.modified().ok()?, m.len())));
    if *seen == now {
        return None;
    }
    *seen = now;
    Some(std::fs::read(file).ok().and_then(|text| crate::read(&mut text.as_slice()).ok().flatten()).unwrap_or_default())
}

/// What stands for `host`.
pub fn now(host: &str) -> Ports {
    changed(host, &mut None).unwrap_or_default()
}

/// As [`now`], once the machine has said what listens there.
pub fn looked(host: &str) -> Result<Ports, String> {
    // A connection has the relay up and following it.
    let (_, _held) = ask(host, &Asked::Look)?;
    let until = Instant::now() + WITHIN * 2;
    loop {
        let ports = now(host);
        if ports.told {
            return Ok(ports);
        }
        if Instant::now() > until {
            return Err(format!("{host} did not say what listens there"));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Port `port` of `host` opened on this machine's loopback, as `local` when that is free, else
/// as another: which. It stays until it is stopped or no window and no command uses the
/// machine; with `held`, until the connection returned is let go.
pub fn forward(host: &str, port: u16, local: u16, held: bool) -> Result<(u16, Stream), String> {
    ask(host, &Asked::Forward { port, local, held })
}

/// Port `port` of `host` is open here no more.
pub fn stop(host: &str, port: u16) -> Result<(), String> {
    if !now(host).forwards.iter().any(|f| f.port == port) {
        return Err(format!("port {port} of {host} is not open here"));
    }
    ask(host, &Asked::Stop { port }).map(drop)
}

fn ask(host: &str, asked: &Asked) -> Result<(u16, Stream), String> {
    let failed = |e: io::Error| format!("{host}: {e}");
    let ctl = folder(host).join(CTL);
    let mut relay = match Stream::connect(&ctl) {
        Ok(relay) => relay,
        // Without a relay nothing is open.
        Err(e) if matches!(asked, Asked::Stop { .. }) => return Err(failed(e)),
        Err(_) => {
            crate::client::start_relay(host).map_err(failed)?;
            let until = Instant::now() + Duration::from_secs(5);
            loop {
                match Stream::connect(&ctl) {
                    Ok(relay) => break relay,
                    // A relay of an earlier build has the machine and knows of no ports.
                    Err(e) if Instant::now() > until => return Err(failed(e)),
                    Err(_) => std::thread::sleep(Duration::from_millis(20)),
                }
            }
        }
    };
    relay.set_read_timeout(Some(WITHIN * 3)).map_err(failed)?;
    say(&mut relay, asked).map_err(failed)?;
    let answer: Answered = crate::read(&mut relay).ok().flatten().ok_or_else(|| format!("{host}: the relay did not answer"))?;
    relay.set_read_timeout(None).map_err(failed)?;
    answer.map(|local| (local, relay))
}

fn say(to: &mut impl Write, what: &impl Serialize) -> io::Result<()> {
    crate::write(to, what)?;
    to.flush()
}

/// The relay's part.
#[derive(Clone)]
pub(super) struct Keeper {
    dir: PathBuf,
    host: String,
    ports: Arc<Mutex<Ports>>,
    /// One ssh that forwards at a time.
    changing: Arc<Mutex<()>>,
    /// Connections of the relay's, an asker that holds a port among them.
    live: Arc<AtomicUsize>,
}

fn locked<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(|e| e.into_inner())
}

impl Keeper {
    /// The ports of `host` held by the relay in `dir`, which stays while `live` is not zero.
    pub(super) fn start(dir: &Path, host: &str, live: Arc<AtomicUsize>) -> io::Result<Self> {
        let keeper = Self { dir: dir.to_owned(), host: host.to_owned(), ports: Arc::default(), changing: Arc::default(), live };
        keeper.write();
        let ctl = dir.join(CTL);
        let _ = std::fs::remove_file(&ctl);
        let listener = Listener::bind(ctl)?;
        let takes = keeper.clone();
        std::thread::spawn(move || {
            for asker in listener.incoming().flatten() {
                let keeper = takes.clone();
                std::thread::spawn(move || keeper.answer(asker));
            }
        });
        let watches = keeper.clone();
        std::thread::spawn(move || watches.watch());
        Ok(keeper)
    }

    /// The relay ends: what stands for the machine is nothing.
    pub(super) fn end(&self) {
        for name in [CTL, FILE] {
            let _ = std::fs::remove_file(self.dir.join(name));
        }
    }

    fn write(&self) {
        let ports = locked(&self.ports);
        let new = self.dir.join("ports.new");
        let mut text = Vec::new();
        let written = crate::write(&mut text, &*ports).and_then(|()| std::fs::write(&new, text));
        if let Err(e) = written.and_then(|()| std::fs::rename(&new, self.dir.join(FILE))) {
            eprintln!("subline-terminal: {FILE}: {e}");
        }
    }

    fn answer(&self, mut asker: Stream) {
        let _ = asker.set_read_timeout(Some(WITHIN));
        match crate::read(&mut asker).ok().flatten() {
            Some(Asked::Forward { port, local, held }) => {
                if held {
                    self.live.fetch_add(1, Ordering::SeqCst);
                }
                // One that was open before is not this asker's to close.
                let before = locked(&self.ports).forwards.iter().any(|f| f.port == port);
                let done = self.open(port, local);
                let stands = done.is_ok();
                let told = say(&mut asker, &done);
                if held {
                    if stands && told.is_ok() && asker.set_read_timeout(Some(Duration::from_secs(1))).is_ok() {
                        // It sends nothing more: what is read is its end. One stopped by another
                        // is let go too.
                        let waits = |e: io::Error| matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted);
                        while asker.read(&mut [0]).is_err_and(waits) && locked(&self.ports).forwards.iter().any(|f| f.port == port) {}
                    }
                    if stands && !before {
                        let _ = self.close(port);
                    }
                    self.live.fetch_sub(1, Ordering::SeqCst);
                }
            }
            Some(Asked::Stop { port }) => {
                let _ = say(&mut asker, &self.close(port).map(|()| port));
            }
            Some(Asked::Look) => {
                self.live.fetch_add(1, Ordering::SeqCst);
                if say(&mut asker, &Answered::Ok(0)).is_ok() && asker.set_read_timeout(None).is_ok() {
                    let _ = asker.read(&mut [0]);
                }
                self.live.fetch_sub(1, Ordering::SeqCst);
            }
            None => {}
        }
    }

    fn open(&self, port: u16, wanted: u16) -> Answered {
        let _changing = locked(&self.changing);
        if let Some(there) = locked(&self.ports).forwards.iter().find(|f| f.port == port && f.up) {
            return Ok(there.local);
        }
        self.cancel(port)?;
        let local = self.forwarded(port, wanted)?;
        {
            let mut ports = locked(&self.ports);
            ports.forwards.retain(|f| f.port != port);
            ports.forwards.push(Forward { port, local, up: true });
            ports.forwards.sort_by_key(|f| f.port);
        }
        self.write();
        Ok(local)
    }

    /// ssh told to forward `port`: the port here, `wanted` when it is free.
    fn forwarded(&self, port: u16, wanted: u16) -> Answered {
        let mut why = "no port of this machine is free".to_owned();
        let picked = || TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).and_then(|l| l.local_addr()).map(|a| a.port()).ok();
        for local in std::iter::once(Some(wanted).filter(|w| free(*w))).chain((0..4).map(|_| picked().filter(|p| free(*p)))).flatten() {
            match self.ssh("forward", port, local) {
                Ok(()) => return Ok(local),
                Err(said) => why = said,
            }
        }
        Err(why)
    }

    fn close(&self, port: u16) -> Result<(), String> {
        let _changing = locked(&self.changing);
        self.cancel(port)?;
        locked(&self.ports).forwards.retain(|f| f.port != port);
        self.write();
        Ok(())
    }

    /// ssh told to forward `port` no more. One that is not up is told as well: only what tells
    /// the ports may have gone, and the connection still listens here.
    fn cancel(&self, port: u16) -> Result<(), String> {
        let there = locked(&self.ports).forwards.iter().find(|f| f.port == port).copied();
        let Some(there) = there else { return Ok(()) };
        match self.ssh("cancel", port, there.local) {
            // Without a connection nothing listens.
            Err(why) if Stream::connect(self.dir.join("ssh")).is_ok() => Err(why),
            _ => Ok(()),
        }
    }

    /// The machine's ssh connection told to forward a port or to stop (`-O`). The address here
    /// is written out, so that no setting of ssh's (`GatewayPorts`) opens the port to others,
    /// and the user's settings are not read, whose own forwardings it would go for too.
    fn ssh(&self, what: &str, port: u16, local: u16) -> Result<(), String> {
        let mut ssh = Command::new("ssh");
        ssh.args(["-F", "none", "-o", &format!("ControlPath={}", self.dir.join("ssh").display()), "-O", what]);
        ssh.args(["-L", &format!("127.0.0.1:{local}:localhost:{port}"), "--", &self.host]);
        ssh.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
        match again::run_apart(&mut ssh, WITHIN, &|| false) {
            Ok(Some((status, ..))) if status.success() => Ok(()),
            Ok(Some((.., said))) => Err(again::last_line(&said).unwrap_or_else(|| "ssh did not forward the port".into())),
            Ok(None) => Err("ssh did not answer".into()),
            Err(e) => Err(format!("ssh: {e}")),
        }
    }

    /// What listens there followed for as long as the relay runs, and the ports opened again
    /// each time the machine is attached to.
    fn watch(&self) {
        let mut pause = Duration::from_secs(1);
        loop {
            // The windows attach again by themselves, asking the user where they must, and are
            // connections once they did. An asker that holds a port has the machine tried.
            if self.live.load(Ordering::SeqCst) == 0 {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }
            let since = Instant::now();
            self.follow();
            self.lost();
            pause = if since.elapsed() > Duration::from_secs(30) { Duration::from_secs(1) } else { (pause * 2).min(Duration::from_secs(60)) };
            std::thread::sleep(pause);
        }
    }

    fn follow(&self) {
        let mut ssh = quiet_ssh(&self.dir, &self.host);
        ssh.arg(format!("{PROGRAM} proxy --ports")).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let Ok(mut child) = ssh.spawn() else { return };
        // Its input stays open: the other machine's end ends with it.
        let input = child.stdin.take();
        if let Some(out) = child.stdout.take() {
            let mut out = BufReader::new(out);
            let mut first = true;
            while let Ok(Some(mut listening)) = crate::read::<Vec<Listening>>(&mut out) {
                listening.truncate(MOST);
                for l in &mut listening {
                    l.session = l.session.chars().filter(|c| !c.is_control()).take(200).collect();
                }
                {
                    let mut ports = locked(&self.ports);
                    (ports.told, ports.listening) = (true, listening);
                }
                if std::mem::take(&mut first) {
                    self.open_again();
                }
                self.write();
            }
        }
        drop(input);
        let _ = child.kill();
        let _ = child.wait();
    }

    fn lost(&self) {
        {
            // The connection may be there yet, when only what told the ports went.
            let _changing = locked(&self.changing);
            let mut ports = locked(&self.ports);
            ports.told = false;
            ports.listening.clear();
            ports.forwards.iter_mut().for_each(|f| f.up = false);
        }
        self.write();
    }

    fn open_again(&self) {
        let _changing = locked(&self.changing);
        let down: Vec<Forward> = locked(&self.ports).forwards.iter().filter(|f| !f.up).copied().collect();
        for forward in down {
            // Of a connection that was there all along, ssh says that it forwards it already.
            let local = self.ssh("forward", forward.port, forward.local).map(|()| forward.local).or_else(|_| self.forwarded(forward.port, forward.local));
            if let (Ok(local), Some(f)) = (local, locked(&self.ports).forwards.iter_mut().find(|f| f.port == forward.port)) {
                (f.local, f.up) = (local, true);
            }
        }
    }
}

/// Whether nothing listens on `port` of this machine's loopback, by either of the addresses
/// `localhost` is.
fn free(port: u16) -> bool {
    let taken = |bound: io::Result<TcpListener>| bound.is_err_and(|e| matches!(e.kind(), io::ErrorKind::AddrInUse | io::ErrorKind::PermissionDenied));
    port != 0 && !taken(TcpListener::bind((Ipv4Addr::LOCALHOST, port))) && !taken(TcpListener::bind((Ipv6Addr::LOCALHOST, port)))
}

/// The other machine's end: what its sessions' programs listen on, said on `to` at once and
/// again with each change, until this process's input ends.
pub fn tell(to: &mut impl Write) -> io::Result<()> {
    std::thread::spawn(|| {
        let _ = io::copy(&mut io::stdin().lock(), &mut io::sink());
        std::process::exit(0);
    });
    let mut daemon = None;
    let mut told: Option<Vec<Listening>> = None;
    let mut seen = HashMap::new();
    let mut looks = 0;
    loop {
        let sockets = system::listeners();
        // A socket is there a moment before its session's tree is as it will be.
        if sockets != seen || told.is_none() {
            (seen, looks) = (sockets, 2);
        }
        if looks > 0 {
            looks -= 1;
            let found = if seen.is_empty() { Vec::new() } else { of_sessions(&sessions(&mut daemon), &seen) };
            if told.as_ref() != Some(&found) {
                say(to, &found)?;
                told = Some(found);
            }
        }
        std::thread::sleep(LOOKS);
    }
}

/// The sessions of this machine's daemon, none when it does not run.
fn sessions(daemon: &mut Option<Stream>) -> Vec<SessionInfo> {
    for _ in 0..2 {
        if daemon.is_none() {
            *daemon = crate::client::connect(&SessionEnv { given: Some(Vec::new()), ..SessionEnv::default() }).ok();
        }
        let Some(stream) = daemon else { return Vec::new() };
        let _ = stream.set_read_timeout(Some(WITHIN));
        if crate::write(stream, &Request::List).is_ok() {
            while let Ok(Some(notice)) = crate::read::<Notice>(stream) {
                if let Notice::Sessions(sessions) = notice {
                    return sessions;
                }
            }
        }
        // It was hot restarted: the new one is asked.
        *daemon = None;
    }
    Vec::new()
}

/// Which of the listening sockets the programs of `sessions` have.
fn of_sessions(sessions: &[SessionInfo], sockets: &HashMap<u64, u16>) -> Vec<Listening> {
    let (low, high) = system::picked();
    let mut found = BTreeMap::new();
    for session in sessions.iter().filter(|s| s.ended.is_none()) {
        let Some(pid) = session.pid else { continue };
        for port in system::tree(pid).into_iter().flat_map(system::sockets).filter_map(|inode| sockets.get(&inode)) {
            found.entry(*port).or_insert_with(|| Listening { port: *port, session: session.name.clone(), picked: (low..=high).contains(port) });
        }
    }
    found.into_values().take(MOST).collect()
}

#[cfg(target_os = "linux")]
mod system {
    use super::*;

    /// The sockets that listen on the loopback or on every address, by their inodes.
    pub(super) fn listeners() -> HashMap<u64, u16> {
        let tables = ["/proc/net/tcp", "/proc/net/tcp6"].map(|table| std::fs::read_to_string(table).unwrap_or_default());
        tables.iter().flat_map(|table| table.lines().filter_map(listener)).collect()
    }

    /// A line of the kernel's table: `N: ADDRESS:PORT ADDRESS:PORT STATE ... INODE`, an address
    /// as words of the machine's order.
    pub(super) fn listener(line: &str) -> Option<(u64, u16)> {
        let words: Vec<&str> = line.split_ascii_whitespace().collect();
        let (address, port) = words.get(1)?.rsplit_once(':')?;
        let every = address.bytes().all(|b| b == b'0');
        let loopback = match address.len() {
            8 => address.ends_with("7F"),
            _ => address == "00000000000000000000000001000000" || (address.starts_with("0000000000000000FFFF0000") && address.ends_with("7F")),
        };
        if *words.get(3)? != "0A" || !(every || loopback) {
            return None;
        }
        Some((words.get(9)?.parse().ok()?, u16::from_str_radix(port, 16).ok()?))
    }

    /// The numbers the system gives to a socket that asks for none.
    pub(super) fn picked() -> (u16, u16) {
        let text = std::fs::read_to_string("/proc/sys/net/ipv4/ip_local_port_range").unwrap_or_default();
        let mut words = text.split_ascii_whitespace().filter_map(|w| w.parse().ok());
        (words.next().unwrap_or(32768), words.next().unwrap_or(60999))
    }

    /// A process and those below it.
    pub(super) fn tree(pid: u32) -> Vec<u32> {
        let (mut tree, mut seen, mut i) = (vec![pid], HashSet::from([pid]), 0);
        while i < tree.len() {
            // Its children are listed under the thread that started each.
            for task in std::fs::read_dir(format!("/proc/{}/task", tree[i])).into_iter().flatten().flatten() {
                let children = std::fs::read_to_string(task.path().join("children")).unwrap_or_default();
                tree.extend(children.split_ascii_whitespace().filter_map(|w| w.parse().ok()).filter(|pid| seen.insert(*pid)));
            }
            i += 1;
        }
        tree
    }

    pub(super) fn sockets(pid: u32) -> Vec<u64> {
        let inode = |link: PathBuf| link.to_str()?.strip_prefix("socket:[")?.strip_suffix(']')?.parse().ok();
        let files = std::fs::read_dir(format!("/proc/{pid}/fd")).into_iter().flatten().flatten();
        files.filter_map(|f| inode(std::fs::read_link(f.path()).ok()?)).collect()
    }
}

/// Elsewhere what listens is not known: a port is forwarded by its number.
#[cfg(not(target_os = "linux"))]
mod system {
    use super::*;

    pub(super) fn listeners() -> HashMap<u64, u16> {
        HashMap::new()
    }

    pub(super) fn picked() -> (u16, u16) {
        (49152, 65535)
    }

    pub(super) fn tree(_: u32) -> HashSet<u32> {
        HashSet::new()
    }

    pub(super) fn sockets(_: u32) -> Vec<u64> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_something_listens_on_is_not_free() {
        let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = taken.local_addr().unwrap().port();
        assert!(!free(port) && !free(0));
        if let Ok(taken) = TcpListener::bind((Ipv6Addr::LOCALHOST, 0)) {
            assert!(!free(taken.local_addr().unwrap().port()), "what `localhost` goes to first");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn listeners_that_only_another_address_reaches_are_left_out() {
        let line =
            |address: &str, state: &str| format!("   0: {address}:1F90 00000000:0000 {state} 00000000:00000000 00:00000000 00000000  1000        0 1234 1 0");
        for address in ["0100007F", "00000000", "00000000000000000000000000000000", "00000000000000000000000001000000", "0000000000000000FFFF00000100007F"] {
            assert_eq!(system::listener(&line(address, "0A")), Some((1234, 8080)), "{address}");
        }
        assert_eq!(system::listener(&line("0200000A", "0A")), None, "10.0.0.2");
        assert_eq!(system::listener(&line("0100007F", "01")), None, "a connection");
        assert_eq!(system::listener("  sl  local_address rem_address   st"), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_program_below_a_sessions_own_is_the_sessions() {
        let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = taken.local_addr().unwrap().port();
        let sockets = system::listeners();
        let me = std::process::id();
        assert!(system::sockets(me).iter().any(|inode| sockets.get(inode) == Some(&port)));
        let mut child = Command::new("sleep").arg("60").spawn().unwrap();
        assert!(system::tree(me).contains(&child.id()));
        let _ = child.kill();
        let _ = child.wait();
    }
}
