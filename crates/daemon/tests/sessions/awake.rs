//! The machine is kept awake while an agent works in a session, by a program of the test's own
//! in the place of the system's.

use std::path::Path;

use subline_terminal_proto::{Act, Activity, Notice, Request, SessionId, Told};
use subline_terminal_testkit::wait;

use super::helpers::*;

const HOLDS: &str = if cfg!(target_os = "macos") { "caffeinate" } else { "systemd-inhibit" };

/// A daemon whose settings file has `settings`, with `holds` run in the place of what keeps
/// the machine awake.
fn daemon(name: &str, settings: &str, holds: &str) -> Daemon {
    start_with_program(name, settings, HOLDS, holds)
}

#[cfg(target_os = "linux")]
#[test]
fn only_the_machines_own_going_to_sleep_is_held_and_not_the_users() {
    let daemon = daemon("awake-what", "power.keep_awake = true\n", "echo \"$@\" >> \"$HOME/said\"; cat");
    let mut c = attached(&daemon, "a");
    let id = session(&mut c, "a");
    tell(&mut c, id, Activity::Busy);
    let words = wait("held", || said(&daemon.dir).first().cloned());
    assert!(words.split(' ').any(|w| w == "--what=idle") && !words.contains("sleep "), "{words}");
}

/// Says when it holds and when it let go, and holds as the real one does.
const REAL: &str = "echo held >> \"$HOME/said\"; cat; echo free >> \"$HOME/said\"";

fn said(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("said")).unwrap_or_default().lines().map(str::to_owned).collect()
}

fn tell(client: &mut Client, id: SessionId, state: Activity) {
    client.send(Request::numbered(id, Act::SetStatus(Told::status(Some((state, String::new()))))));
}

fn session(client: &mut Client, name: &str) -> SessionId {
    info_of(&client.sessions(), name).id
}

#[test]
fn a_busy_session_holds_the_machine_awake_and_the_daemons_end_lets_it_go() {
    let mut daemon = daemon("awake", "power.keep_awake = true\n", REAL);
    let mut c = attached(&daemon, "a");
    let id = session(&mut c, "a");
    tell(&mut c, id, Activity::Waiting);
    c.sessions();
    assert!(said(&daemon.dir).is_empty(), "nothing works");
    tell(&mut c, id, Activity::Busy);
    wait("held", || (said(&daemon.dir) == ["held"]).then_some(()));
    daemon.child.kill().unwrap();
    daemon.child.wait().unwrap();
    wait("let go with the daemon killed", || (said(&daemon.dir) == ["held", "free"]).then_some(()));
}

#[test]
fn it_is_not_held_unless_the_setting_says_so() {
    let daemon = daemon("awake-off", "", REAL);
    let mut c = attached(&daemon, "a");
    let id = session(&mut c, "a");
    tell(&mut c, id, Activity::Busy);
    // The state told after the busy one was seen to later than it.
    c.send(Request::Notifies);
    tell(&mut c, id, Activity::Waiting);
    c.until("the state told", |n| matches!(n, Notice::State { .. }).then_some(()));
    assert!(said(&daemon.dir).is_empty());
}

#[test]
fn a_hot_restart_leaves_no_program_behind_and_the_new_daemon_holds_it_again() {
    let daemon = daemon("awake-restart", "power.keep_awake = true\n", REAL);
    let mut c = attached(&daemon, "a");
    let id = session(&mut c, "a");
    tell(&mut c, id, Activity::Busy);
    wait("held", || (said(&daemon.dir) == ["held"]).then_some(()));
    hot_restart(&daemon, &mut c);
    wait("held again", || (said(&daemon.dir) == ["held", "free", "held"]).then_some(()));
    #[cfg(target_os = "linux")]
    assert_eq!(unwaited(daemon.child.id()), 0, "no child left unwaited for");
}

#[test]
fn a_machine_that_cannot_be_held_is_told_to_a_window_once() {
    let daemon = daemon("awake-fails", "power.keep_awake = true\n", "echo Access denied >&2; exit 1");
    let mut c = attached(&daemon, "a");
    let id = session(&mut c, "a");
    tell(&mut c, id, Activity::Busy);
    let mut window = daemon.client();
    window.send(Request::Notifies);
    window.send(Request::Subscribe);
    let why = window.until("why", |n| if let Notice::Trouble(why) = n { Some(why.clone()) } else { None });
    assert!(why.contains("power.keep_awake") && why.contains("Access denied"), "{why}");
    for state in [Activity::Waiting, Activity::Busy] {
        tell(&mut c, id, state);
    }
    c.sessions();
    window.send(Request::Locks);
    window.until("the locks", |n| matches!(n, Notice::Locks(_)).then_some(()));
    assert_eq!(window.notices.iter().filter(|n| matches!(n, Notice::Trouble(_))).count(), 1);
}

/// How many children of `pid` ended and were not waited for.
#[cfg(target_os = "linux")]
fn unwaited(pid: u32) -> usize {
    let stats = std::fs::read_dir("/proc").unwrap().flatten().filter_map(|p| std::fs::read_to_string(p.path().join("stat")).ok());
    let of_it = stats.filter(|stat| {
        let mut fields = stat[stat.rfind(')').map_or(0, |i| i + 1)..].split_whitespace();
        fields.next() == Some("Z") && fields.next().and_then(|p| p.parse().ok()) == Some(pid)
    });
    of_it.count()
}
