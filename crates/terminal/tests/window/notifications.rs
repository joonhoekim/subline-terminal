//! Notifications through a service on a bus of the test's own, and the clicks on them.

#![cfg(target_os = "linux")]

use std::{
    collections::HashMap,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
};

use subline_terminal_testkit::WITHIN;
use zbus::{blocking::connection, object_server::SignalEmitter, zvariant::OwnedValue};

use super::rig::{Rig, Win, wait};

const PATH: &str = "/org/freedesktop/Notifications";

/// What a window asked the service to put up.
#[derive(Debug)]
struct Put {
    id: u32,
    title: String,
    body: String,
    actions: Vec<String>,
}

struct Service {
    puts: Sender<Put>,
    last: u32,
    /// How many times a window connected and asked what the service can do.
    asked: Arc<AtomicUsize>,
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Service {
    fn get_capabilities(&self) -> Vec<String> {
        self.asked.fetch_add(1, Ordering::Relaxed);
        ["actions", "body", "body-markup"].map(str::to_owned).to_vec()
    }

    #[allow(clippy::too_many_arguments)]
    fn notify(
        &mut self,
        _app: String,
        _replaces: u32,
        _icon: String,
        title: String,
        body: String,
        actions: Vec<String>,
        _hints: HashMap<String, OwnedValue>,
        _timeout: i32,
    ) -> zbus::fdo::Result<u32> {
        if body.contains("too many") {
            return Err(zbus::fdo::Error::LimitsExceeded("too many at once".into()));
        }
        self.last += 1;
        self.puts.send(Put { id: self.last, title, body, actions }).unwrap();
        Ok(self.last)
    }

    #[zbus(signal)]
    async fn activation_token(emitter: &SignalEmitter<'_>, id: u32, token: String) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn action_invoked(emitter: &SignalEmitter<'_>, id: u32, action: String) -> zbus::Result<()>;
}

/// A session bus of the test's own with the service on it.
struct Desktop {
    bus: Child,
    address: String,
    service: connection::Connection,
    puts: Receiver<Put>,
    asked: Arc<AtomicUsize>,
}

impl Desktop {
    /// None, with a word, where there is no dbus-daemon.
    fn start(rig: &Rig) -> Option<Self> {
        let Some(daemon) = std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join("dbus-daemon")).find(|p: &PathBuf| p.is_file()) else {
            eprintln!("SKIPPED: there is no dbus-daemon on PATH");
            return None;
        };
        let socket = rig.dir.join("test-bus");
        let config = rig.dir.join("bus.conf");
        let allow = "<policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/><allow own=\"*\"/></policy>";
        std::fs::write(&config, format!("<busconfig><type>session</type><listen>unix:path={}</listen>{allow}</busconfig>", socket.display())).unwrap();
        let bus = Command::new(daemon).arg("--nofork").arg(format!("--config-file={}", config.display())).stdin(Stdio::null()).spawn().unwrap();
        let address = format!("unix:path={}", socket.display());
        let (sent, puts) = channel();
        let asked = Arc::new(AtomicUsize::new(0));
        wait("the bus", || socket.exists().then_some(()));
        let service = wait("the service on the bus", || {
            let service = Service { puts: sent.clone(), last: 0, asked: asked.clone() };
            let built = connection::Builder::address(address.as_str()).unwrap().serve_at(PATH, service).unwrap();
            built.name("org.freedesktop.Notifications").unwrap().build().ok()
        });
        Some(Self { bus, address, service, puts, asked })
    }

    fn put(&self) -> Put {
        self.puts.recv_timeout(WITHIN).expect("a notification")
    }

    /// The user clicks `put`, for which the compositor gave `token`.
    fn click(&self, put: &Put, token: &str) {
        let tell = |signal: &str, with: &str| self.service.emit_signal(None::<&str>, PATH, "org.freedesktop.Notifications", signal, &(put.id, with)).unwrap();
        tell("ActivationToken", token);
        tell("ActionInvoked", "default");
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        let _ = self.bus.kill();
        let _ = self.bus.wait();
    }
}

/// A token that counts: what the compositor gives a program it starts.
fn token(rig: &Rig) -> String {
    let (script, out) = (rig.dir.join("bin/token"), rig.dir.join("token"));
    let _ = std::fs::remove_file(&out);
    std::fs::write(&script, format!("#!/bin/sh\nprintf %s \"$XDG_ACTIVATION_TOKEN\" > {0}.part && mv {0}.part {0}\n", out.display())).unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    rig.ipc(serde_json::json!({ "perform": format!("spawn:{}", script.display()) }));
    wait("a token", || std::fs::read_to_string(&out).ok().filter(|t| !t.is_empty()))
}

fn open(rig: &mut Rig, desktop: &Desktop, name: &str) -> Win {
    let win = rig.open_in(env!("CARGO_BIN_EXE_subline-terminal").as_ref(), &["new", name], &[("DBUS_SESSION_BUS_ADDRESS", &desktop.address)]);
    win.until("the prompt", Win::at_prompt);
    win
}

#[test]
fn a_click_on_a_notification_brings_the_window_of_its_session_to_the_front() {
    let Some(mut rig) = Rig::start("clicked") else { return };
    let Some(desktop) = Desktop::start(&rig) else { return };
    let first = open(&mut rig, &desktop, "first");
    let other = open(&mut rig, &desktop, "other");
    first.until("no longer looked at", |s| s["focused"] == false);
    rig.cli(&["send", "first", "subline-terminal status waiting 'a <b> & c?'; sleep 60\r"]);
    let put = desktop.put();
    assert_eq!((put.title.as_str(), &put.actions[0][..]), ("first", "default"));
    assert!(put.body.ends_with("a &lt;b&gt; &amp; c?"), "{put:?}");
    let token = token(&rig);
    desktop.click(&put, &token);
    first.until("in front", |s| s["focused"] == true);
    other.until("behind", |s| s["focused"] == false);
}

#[test]
fn a_click_on_the_notification_of_a_session_no_window_shows_opens_one_on_it() {
    let Some(mut rig) = Rig::start("clicked-away") else { return };
    let Some(desktop) = Desktop::start(&rig) else { return };
    let _win = open(&mut rig, &desktop, "first");
    rig.cli(&["new", "-d", "away"]);
    rig.cli(&["send", "away", "subline-terminal status error stopped; sleep 60\r"]);
    let put = desktop.put();
    assert_eq!(put.title, "away");
    let token = token(&rig);
    desktop.click(&put, &token);
    wait("a window on it", || rig.cli(&["ls"]).lines().any(|l| l.contains("away") && l.contains("attached")).then_some(()));
}

#[test]
fn a_notification_the_service_refuses_is_put_up_another_way_and_the_next_on_the_same_connection() {
    let Some(mut rig) = Rig::start("refused") else { return };
    let Some(desktop) = Desktop::start(&rig) else { return };
    let win = open(&mut rig, &desktop, "first");
    rig.cli(&["new", "-d", "away"]);
    for i in 0..3 {
        rig.cli(&["send", "away", &format!("printf '\\033]9;too many {i}\\007'\r")]);
        wait("put up with notify-send", || std::fs::read_to_string(rig.dir.join("notified")).ok().filter(|n| n.contains(&format!("too many {i}"))));
    }
    rig.cli(&["send", "away", "printf '\\033]9;taken\\007'\r"]);
    assert_eq!(desktop.put().body, "taken");
    assert_eq!(desktop.asked.load(Ordering::Relaxed), 1, "connected once");
    drop(win);
}
