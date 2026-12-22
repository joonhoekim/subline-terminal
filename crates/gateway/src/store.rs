//! The devices let in and the links that let one in, in a file only the user can read. The
//! server and the commands that list, revoke and pair share it: it is read again for each
//! question, so what a command changes holds for the server that runs.

use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::secret;

/// What stands before the token in a link.
pub const IN_LINK: &str = "#pair=";
/// A link lets one device in, within this time.
pub const LINK_LASTS: Duration = Duration::from_secs(10 * 60);
/// A device is let in this long after it was paired, used or not.
pub const DEVICE_LASTS: Duration = Duration::from_secs(30 * 24 * 3600);
/// The most devices kept: another pairing is refused until one is revoked.
pub const MOST_DEVICES: usize = 32;
/// The most links open at once: the oldest goes.
const MOST_LINKS: usize = 8;
/// How exact the time a device was last here is.
const SEEN_EACH_MS: u64 = 60_000;

/// What a device may do beside reading, and what a server lets any do.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct May {
    /// Type into the sessions.
    pub input: bool,
    /// Answer what agents ask permission for.
    #[serde(default)]
    pub answer: bool,
    /// Start an agent in a project the user allowed.
    #[serde(default)]
    pub start: bool,
}

impl May {
    /// What it may beside reading, as words for the user.
    pub fn words(self) -> Vec<&'static str> {
        [(self.input, "types"), (self.answer, "answers"), (self.start, "starts work")].into_iter().filter(|(may, _)| *may).map(|(_, word)| word).collect()
    }

    /// What both let.
    pub fn and(self, other: Self) -> Self {
        Self { input: self.input && other.input, answer: self.answer && other.answer, start: self.start && other.start }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: u32,
    /// What its browser calls itself, made short.
    pub name: String,
    /// What it may, when the server that runs lets anyone.
    #[serde(flatten)]
    pub may: May,
    pub paired_ms: u64,
    pub seen_ms: u64,
    pub expires_ms: u64,
    cookie: String,
    key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Link {
    token: String,
    #[serde(flatten)]
    may: May,
    expires_ms: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Kept {
    /// In the cookie's name: cookies are shared by the ports of a host, and two servers on one
    /// machine must not take each other's away.
    #[serde(default)]
    instance: String,
    #[serde(default)]
    last_id: u32,
    #[serde(default)]
    devices: Vec<Device>,
    #[serde(default)]
    links: Vec<Link>,
    #[serde(default)]
    server: Option<Server>,
}

/// The server started last, for the command that makes another link to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Server {
    /// Where its page is.
    pub url: String,
    /// What it lets the devices do that may.
    #[serde(flatten)]
    pub may: May,
}

/// What a device is given once, when it is let in.
pub struct Admitted {
    pub device: Device,
    /// Kept by the browser out of the page's reach.
    pub cookie: String,
    /// Kept by the page for its own origin, port included.
    pub key: String,
}

#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn after(ms: u64, time: Duration) -> u64 {
    ms.saturating_add(time.as_millis() as u64)
}

impl Store {
    /// The one that goes with the daemon's socket.
    pub fn open() -> io::Result<Self> {
        let mut dir = subline_terminal_proto::paths::local_socket_path().into_os_string();
        dir.push(".web");
        Self::at(dir.into())
    }

    pub fn at(dir: PathBuf) -> io::Result<Self> {
        let mut make = fs::DirBuilder::new();
        make.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
        make.create(&dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
        }
        Ok(Self { dir })
    }

    fn file(&self) -> PathBuf {
        self.dir.join("devices.json")
    }

    fn read(&self) -> io::Result<Kept> {
        match fs::read(self.file()) {
            Ok(text) => serde_json::from_slice(&text).map_err(|e| io::Error::other(format!("{}: {e}", self.file().display()))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Kept::default()),
            Err(e) => Err(e),
        }
    }

    /// `f` done to what is kept, with nobody else changing it meanwhile.
    fn change<T>(&self, f: impl FnOnce(&mut Kept) -> io::Result<T>) -> io::Result<T> {
        let lock = File::options().create(true).truncate(false).write(true).open(self.dir.join("lock"))?;
        lock.lock()?;
        let mut kept = self.read()?;
        let now = now_ms();
        kept.devices.retain(|d| d.expires_ms > now);
        kept.links.retain(|l| l.expires_ms > now);
        if kept.instance.is_empty() {
            kept.instance = secret::random::<6>()?;
        }
        let done = f(&mut kept)?;
        write_private(&self.dir.join("devices.new"), &serde_json::to_vec_pretty(&kept)?)?;
        fs::rename(self.dir.join("devices.new"), self.file())?;
        Ok(done)
    }

    /// `server` runs with this store until what this returns is dropped; none when another does.
    pub fn serve(&self, server: Server) -> io::Result<Option<File>> {
        let Some(held) = self.serving()? else { return Ok(None) };
        self.change(|kept| {
            kept.server = Some(server);
            Ok(())
        })?;
        Ok(Some(held))
    }

    /// The server that runs with this store.
    pub fn server(&self) -> io::Result<Option<Server>> {
        if self.serving()?.is_some() {
            return Ok(None);
        }
        Ok(self.read()?.server)
    }

    /// The lock a server holds while it runs; none when one does.
    fn serving(&self) -> io::Result<Option<File>> {
        let lock = File::options().create(true).truncate(false).write(true).open(self.dir.join("serving"))?;
        match lock.try_lock() {
            Ok(()) => Ok(Some(lock)),
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(fs::TryLockError::Error(e)) => Err(e),
        }
    }

    /// The name of the cookie of this store's devices.
    pub fn cookie_name(&self) -> io::Result<String> {
        self.change(|kept| Ok(format!("subline_{}", kept.instance)))
    }

    /// A token that lets one device in, which then may do this.
    pub fn link(&self, may: May) -> io::Result<String> {
        let token = secret::random::<16>()?;
        self.change(|kept| {
            if kept.links.len() >= MOST_LINKS {
                kept.links.remove(0);
            }
            kept.links.push(Link { token: secret::hash(&token), may, expires_ms: after(now_ms(), LINK_LASTS) });
            Ok(())
        })?;
        Ok(token)
    }

    /// The device that has `token`, let in; none when no link has it, was used or is too old.
    pub fn admit(&self, token: &str, name: &str) -> io::Result<Option<Admitted>> {
        let (cookie, key) = (secret::random::<32>()?, secret::random::<32>()?);
        self.change(|kept| {
            let Some(at) = kept.links.iter().position(|l| secret::is(token, &l.token)) else { return Ok(None) };
            if kept.devices.len() >= MOST_DEVICES {
                return Err(io::Error::new(io::ErrorKind::QuotaExceeded, "too many devices are paired: revoke one"));
            }
            let link = kept.links.remove(at);
            kept.last_id += 1;
            let now = now_ms();
            let device = Device {
                id: kept.last_id,
                name: name.to_owned(),
                may: link.may,
                paired_ms: now,
                seen_ms: now,
                expires_ms: after(now, DEVICE_LASTS),
                cookie: secret::hash(&cookie),
                key: secret::hash(&key),
            };
            kept.devices.push(device.clone());
            Ok(Some(Admitted { device, cookie, key }))
        })
    }

    /// The device these two secrets are of, while it is let in.
    pub fn device(&self, cookie: &str, key: &str) -> io::Result<Option<Device>> {
        let now = now_ms();
        let mut found = None;
        // Every device is compared, whichever it is.
        for device in self.read()?.devices {
            if secret::is(cookie, &device.cookie) & secret::is(key, &device.key) {
                found = Some(device);
            }
        }
        Ok(found.filter(|d| d.expires_ms > now))
    }

    /// Whether device `id` is still let in.
    pub fn holds(&self, id: u32) -> bool {
        self.read().is_ok_and(|kept| kept.devices.iter().any(|d| d.id == id && d.expires_ms > now_ms()))
    }

    /// Device `id` is here now.
    pub fn seen(&self, id: u32) -> io::Result<()> {
        let now = now_ms();
        if self.read()?.devices.iter().any(|d| d.id == id && now.saturating_sub(d.seen_ms) < SEEN_EACH_MS) {
            return Ok(());
        }
        self.change(|kept| {
            kept.devices.iter_mut().filter(|d| d.id == id).for_each(|d| d.seen_ms = now);
            Ok(())
        })
    }

    pub fn devices(&self) -> io::Result<Vec<Device>> {
        let now = now_ms();
        Ok(self.read()?.devices.into_iter().filter(|d| d.expires_ms > now).collect())
    }

    /// Device `id` no longer let in; whether there was one.
    pub fn revoke(&self, id: u32) -> io::Result<bool> {
        self.change(|kept| {
            let before = kept.devices.len();
            kept.devices.retain(|d| d.id != id);
            Ok(kept.devices.len() < before)
        })
    }

    /// Every device and every link not used yet gone: how many devices there were.
    pub fn revoke_all(&self) -> io::Result<usize> {
        self.change(|kept| {
            kept.links.clear();
            Ok(std::mem::take(&mut kept.devices).len())
        })
    }
}

fn write_private(path: &Path, text: &[u8]) -> io::Result<()> {
    let mut open = File::options();
    open.create(true).truncate(true).write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    let mut file = open.open(path)?;
    file.write_all(text)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use subline_terminal_testkit::Scratch;

    use super::*;

    const TYPES: May = May { input: true, answer: false, start: false };

    fn store() -> (Scratch, Store) {
        let dir = Scratch::new("gateway-store");
        let store = Store::at(dir.join("web")).unwrap();
        (dir, store)
    }

    #[test]
    fn a_link_lets_one_device_in_once() {
        let (_dir, store) = store();
        let token = store.link(TYPES).unwrap();
        assert!(store.admit("another", "x").unwrap().is_none());
        let a = store.admit(&token, "phone").unwrap().unwrap();
        assert!(store.admit(&token, "phone").unwrap().is_none(), "used");
        let found = store.device(&a.cookie, &a.key).unwrap().unwrap();
        assert_eq!((found.id, found.name.as_str(), found.may), (1, "phone", TYPES));
        assert!(store.device(&a.cookie, "").unwrap().is_none(), "the cookie alone is not enough");
        assert!(store.device("", &a.key).unwrap().is_none(), "nor is the page's key");
    }

    #[test]
    fn a_device_kept_before_there_was_a_permission_does_not_have_it() {
        let (_dir, store) = store();
        let token = store.link(May { input: true, answer: true, start: true }).unwrap();
        let a = store.admit(&token, "phone").unwrap().unwrap();
        assert!(a.device.may.answer && a.device.may.start);
        let text = fs::read_to_string(store.file()).unwrap();
        fs::write(store.file(), text.replace(",\n      \"answer\": true", "").replace(",\n      \"start\": true", "")).unwrap();
        assert_eq!(store.device(&a.cookie, &a.key).unwrap().unwrap().may, TYPES);
    }

    #[test]
    fn links_and_devices_end_with_their_time() {
        let (_dir, store) = store();
        let token = store.link(May::default()).unwrap();
        let a = store.admit(&token, "phone").unwrap().unwrap();
        store
            .change(|k| {
                k.devices[0].expires_ms = now_ms() - 1;
                Ok(())
            })
            .unwrap();
        assert!(store.device(&a.cookie, &a.key).unwrap().is_none() && !store.holds(1) && store.devices().unwrap().is_empty());
        let late = store.link(May::default()).unwrap();
        store
            .change(|k| {
                k.links[0].expires_ms = now_ms() - 1;
                Ok(())
            })
            .unwrap();
        assert!(store.admit(&late, "phone").unwrap().is_none());
    }

    #[test]
    fn a_device_revoked_is_out_and_its_number_is_not_given_again() {
        let (_dir, store) = store();
        let admit = || {
            let t = store.link(May::default()).unwrap();
            store.admit(&t, "phone").unwrap().unwrap()
        };
        let (a, b) = (admit(), admit());
        assert!(store.revoke(a.device.id).unwrap() && !store.revoke(a.device.id).unwrap());
        assert!(store.device(&a.cookie, &a.key).unwrap().is_none() && store.device(&b.cookie, &b.key).unwrap().is_some());
        let unused = store.link(TYPES).unwrap();
        assert_eq!(store.revoke_all().unwrap(), 1);
        assert!(store.admit(&unused, "phone").unwrap().is_none(), "links go too");
        assert_eq!(admit().device.id, 3);
    }

    #[test]
    fn the_server_is_known_while_it_runs_and_there_is_one() {
        let (_dir, store) = store();
        let server = Server { url: "http://127.0.0.1:1".into(), may: TYPES };
        assert_eq!(store.server().unwrap(), None);
        let held = store.serve(server.clone()).unwrap().unwrap();
        assert_eq!(store.server().unwrap(), Some(server.clone()));
        assert!(store.serve(server).unwrap().is_none());
        drop(held);
        assert_eq!(store.server().unwrap(), None);
    }

    #[test]
    fn there_is_an_end_to_the_devices() {
        let (_dir, store) = store();
        for _ in 0..MOST_DEVICES {
            let token = store.link(May::default()).unwrap();
            store.admit(&token, "phone").unwrap().unwrap();
        }
        let token = store.link(May::default()).unwrap();
        assert!(store.admit(&token, "phone").is_err());
        store.revoke(1).unwrap();
        assert!(store.admit(&token, "phone").unwrap().is_some(), "the link was not used up");
    }

    #[cfg(unix)]
    #[test]
    fn only_the_user_reads_the_file_and_no_secret_is_in_it() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, store) = store();
        let token = store.link(TYPES).unwrap();
        let a = store.admit(&token, "phone").unwrap().unwrap();
        let waiting = store.link(TYPES).unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&store.dir), mode(&store.file())), (0o700, 0o600));
        let text = fs::read_to_string(store.file()).unwrap();
        for secret in [&token, &a.cookie, &a.key, &waiting] {
            assert!(!text.contains(secret.as_str()));
        }
    }
}
