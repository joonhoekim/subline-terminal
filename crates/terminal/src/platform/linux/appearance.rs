//! The desktop's light or dark mode, as its portal on the session bus tells it
//! (`org.freedesktop.portal.Settings`). Without a bus or a portal the mode is not known, and
//! `colors.theme` is the theme.

use std::{sync::mpsc, time::Duration};

use smithay_client_toolkit::reexports::calloop::channel::Sender;
use subline_terminal_core::config::Appearance;
use zbus::{
    MatchRule,
    blocking::{Connection, MessageIterator, connection::Builder, fdo::DBusProxy},
    message,
    zvariant::{OwnedValue, Value},
};

const SERVICE: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const NAMESPACE: &str = "org.freedesktop.appearance";
const KEY: &str = "color-scheme";
/// How long the portal has to answer: the bus may have to start it.
const WITHIN: Duration = Duration::from_secs(30);
/// How long the window waits for the mode before it opens without it. A portal that runs answers
/// in a few milliseconds, and the window does not flash in the other mode's colours then.
const FIRST_WITHIN: Duration = Duration::from_millis(100);

/// The mode now, unless it takes long to tell; it and every change go to `changes`, from a
/// thread of its own.
pub fn watch(changes: Sender<Appearance>) -> Appearance {
    let (first, came) = mpsc::channel();
    std::thread::spawn(move || {
        if let Err(err) = follow(&first, &changes) {
            eprintln!("subline-terminal: the desktop's light or dark mode is not known: {err}");
        }
    });
    came.recv_timeout(FIRST_WITHIN).unwrap_or_default()
}

fn follow(first: &mpsc::Sender<Appearance>, changes: &Sender<Appearance>) -> zbus::Result<()> {
    let bus = Builder::session()?.method_timeout(WITHIN).build()?;
    // Before it is read: a change in between is not missed. A portal that starts late, or again,
    // may have another mode than was read.
    let signals = MessageIterator::from(&bus);
    let changed = MatchRule::builder().msg_type(message::Type::Signal).interface(SETTINGS)?.member("SettingChanged")?.path(PATH)?.add_arg(NAMESPACE)?.build();
    let started = MatchRule::builder().msg_type(message::Type::Signal).sender("org.freedesktop.DBus")?.member("NameOwnerChanged")?.add_arg(SERVICE)?.build();
    let rules = DBusProxy::new(&bus)?;
    rules.add_match_rule(changed)?;
    rules.add_match_rule(started)?;
    match now(&bus) {
        Ok(mode) => {
            let _ = first.send(mode);
            let _ = changes.send(mode);
        }
        Err(err) => {
            // The window need not wait for one that is not there.
            let _ = first.send(Appearance::Unknown);
            eprintln!("subline-terminal: the desktop's light or dark mode is not known: {err}");
        }
    }
    for signal in signals {
        let signal = signal?;
        if signal.message_type() == message::Type::Signal
            && let Some(mode) = told(&bus, &signal)
            && changes.send(mode).is_err()
        {
            break;
        }
    }
    Ok(())
}

/// The mode a signal tells of: a change of it, or a portal that has started.
fn told(bus: &Connection, signal: &zbus::Message) -> Option<Appearance> {
    let (header, body) = (signal.header(), signal.body());
    match header.member()?.as_str() {
        "SettingChanged" => {
            let (namespace, key, value) = body.deserialize::<(String, String, Value<'_>)>().ok()?;
            (namespace == NAMESPACE && key == KEY).then(|| mode_of(&value))
        }
        "NameOwnerChanged" => {
            let (name, _, owner) = body.deserialize::<(String, String, String)>().ok()?;
            if name == SERVICE && !owner.is_empty() { now(bus).ok() } else { None }
        }
        _ => None,
    }
}

fn now(bus: &Connection) -> zbus::Result<Appearance> {
    let ask = |method| bus.call_method(Some(SERVICE), PATH, Some(SETTINGS), method, &(NAMESPACE, KEY));
    // Portals before version 2 of the interface have `Read` alone, which wraps the value twice.
    let answer = match ask("ReadOne") {
        Err(zbus::Error::MethodError(name, ..)) if name.as_str() == "org.freedesktop.DBus.Error.UnknownMethod" => ask("Read"),
        answer => answer,
    }?;
    let value: OwnedValue = answer.body().deserialize()?;
    Ok(mode_of(&value))
}

/// The mode a `color-scheme` stands for: 1 dark, 2 light, any other no preference.
fn mode_of(value: &Value<'_>) -> Appearance {
    match value {
        Value::Value(inner) => mode_of(inner),
        Value::U32(1) => Appearance::Dark,
        Value::U32(2) => Appearance::Light,
        _ => Appearance::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_scheme_is_a_mode_however_often_it_is_wrapped() {
        assert_eq!(mode_of(&Value::U32(1)), Appearance::Dark);
        assert_eq!(mode_of(&Value::Value(Box::new(Value::U32(2)))), Appearance::Light);
        assert_eq!(mode_of(&Value::U32(0)), Appearance::Unknown, "no preference");
        assert_eq!(mode_of(&Value::U32(7)), Appearance::Unknown);
        assert_eq!(mode_of(&Value::from("dark")), Appearance::Unknown);
    }
}
