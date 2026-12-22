//! A session bus of the test's own, for the desktop services a window talks to.

#![cfg(target_os = "linux")]

use std::{
    path::PathBuf,
    process::{Child, Command, Stdio},
};

use zbus::blocking::connection;

use super::rig::{Rig, wait};

pub struct Bus {
    process: Child,
    pub address: String,
}

impl Bus {
    /// None, with a word, where there is no dbus-daemon.
    pub fn start(rig: &Rig) -> Option<Self> {
        let Some(daemon) = std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join("dbus-daemon")).find(|p: &PathBuf| p.is_file()) else {
            eprintln!("SKIPPED: there is no dbus-daemon on PATH");
            return None;
        };
        let socket = rig.dir.join("test-bus");
        let config = rig.dir.join("bus.conf");
        let allow = "<policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/><allow own=\"*\"/></policy>";
        std::fs::write(&config, format!("<busconfig><type>session</type><listen>unix:path={}</listen>{allow}</busconfig>", socket.display())).unwrap();
        let process = Command::new(daemon).arg("--nofork").arg(format!("--config-file={}", config.display())).stdin(Stdio::null()).spawn().unwrap();
        wait("the bus", || socket.exists().then_some(()));
        Some(Self { process, address: format!("unix:path={}", socket.display()) })
    }

    /// The service `name` that `serve` puts on a connection to the bus.
    pub fn service(&self, name: &str, serve: impl Fn(connection::Builder<'static>) -> connection::Builder<'static>) -> connection::Connection {
        wait("the service on the bus", || {
            let builder = connection::Builder::address(self.address.as_str()).unwrap();
            serve(builder).name(name.to_owned()).unwrap().build().ok()
        })
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}
