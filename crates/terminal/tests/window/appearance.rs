//! The desktop's light or dark mode, told by a portal on a bus of the test's own.

#![cfg(target_os = "linux")]

use zbus::zvariant::Value;

use super::{
    bus::Bus,
    rig::{Rig, Win},
};

const PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const LIGHT: u32 = 2;

/// A portal of the first version of the interface: it has `Read` alone.
struct Portal(u32);

#[zbus::interface(name = "org.freedesktop.portal.Settings")]
impl Portal {
    fn read(&self, namespace: String, key: String) -> Value<'static> {
        assert_eq!((namespace.as_str(), key.as_str()), ("org.freedesktop.appearance", "color-scheme"));
        Value::Value(Box::new(Value::U32(self.0)))
    }
}

#[test]
fn the_window_takes_the_desktops_mode_and_follows_it() {
    let Some(mut rig) = Rig::start("appearance") else { return };
    let Some(bus) = Bus::start(&rig) else { return };
    let portal = bus.service("org.freedesktop.portal.Desktop", |built| built.serve_at(PATH, Portal(1)).unwrap());
    rig.configure("[colors]\ntheme = \"paper\"\ntheme_dark = \"golden-tree-dark\"\n");
    let win = rig.open_in(env!("CARGO_BIN_EXE_subline-terminal").as_ref(), &["new", "s"], &[("DBUS_SESSION_BUS_ADDRESS", &bus.address)]);
    let background = |win: &Win, what: &str, colour: &str| drop(win.until(what, |s| s["background"] == colour));
    background(&win, "the dark theme", "13271b");
    let told = ("org.freedesktop.appearance", "color-scheme", Value::U32(LIGHT));
    portal.emit_signal(None::<&str>, PATH, SETTINGS, "SettingChanged", &told).unwrap();
    background(&win, "the light theme", "fbfaf7");
}

#[test]
fn a_portal_that_starts_after_the_window_or_again_is_asked() {
    let Some(mut rig) = Rig::start("appearance-late") else { return };
    let Some(bus) = Bus::start(&rig) else { return };
    rig.configure("[colors]\ntheme = \"paper\"\ntheme_dark = \"golden-tree-dark\"\n");
    let win = rig.open_in(env!("CARGO_BIN_EXE_subline-terminal").as_ref(), &["new", "s"], &[("DBUS_SESSION_BUS_ADDRESS", &bus.address)]);
    let background = |what: &str, colour: &str| drop(win.until(what, |s| s["background"] == colour));
    background("no portal yet", "fbfaf7");
    let start = |mode| bus.service("org.freedesktop.portal.Desktop", |built| built.serve_at(PATH, Portal(mode)).unwrap());
    let portal = start(1);
    background("the dark theme", "13271b");
    portal.close().unwrap();
    let _portal = start(LIGHT);
    background("the light theme", "fbfaf7");
}
