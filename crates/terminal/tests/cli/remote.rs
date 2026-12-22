//! `remote HOST`: commands on another machine's daemon through ssh. A daemon of the test's own
//! stands for the other machine, and an `ssh` that runs the command it is given there.

use std::{
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
};

use subline_terminal_testkit::{Scratch, daemon::Daemon, output, wait};

use crate::helpers::{Cli, daemon_program, program, said, shows, text};

/// This machine: a folder with no daemon of its own, an `ssh` that reaches `there`, and a
/// destination of the test's alone, and so its relay. The relay is
/// ended with it.
struct Here {
    dir: Scratch,
    host: String,
}

impl Here {
    /// This machine, its ssh running each command as `there`'s daemon's client with what
    /// `ssh_says` adds first (an exit, to stand for a machine ssh cannot reach).
    fn new(there: &Daemon, ssh_says: &str) -> Self {
        static MADE: AtomicU32 = AtomicU32::new(0);
        // Short: the relay's socket is under both, and macOS's temporary folder takes half of the 104 bytes a socket's path may have.
        let dir = Scratch::new("slt-r");
        let host = format!("h{}x{}", std::process::id(), MADE.fetch_add(1, Ordering::Relaxed));
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(dir.join("work")).unwrap();
        let built = Path::new(env!("CARGO_BIN_EXE_subline-terminal")).parent().unwrap();
        let ssh = format!(
            "#!/bin/sh\nwhile [ $# -gt 0 ]; do case $1 in -O) echo \"$2\" >> \"$XDG_CONFIG_HOME/ops\"; exit 0;; -o|-F) shift 2;; --) shift; break;; *) break;; esac; done\nshift\n{ssh_says}\nunset SUBLINE_TERMINAL_REMOTE SUBLINE_TERMINALD LOCAL_ONLY\nexport SUBLINE_TERMINAL_SOCKET='{}' PATH='{}':$PATH\nexec sh -c \"$*\"\n",
            there.socket().display(),
            built.display()
        );
        program(&bin.join("ssh"), &ssh);
        // A daemon this machine's client would hot restart the other machine's into, were it to.
        program(&bin.join("subline-terminald"), "#!/bin/sh\nexit 1\n");
        Self { dir, host }
    }

    /// `subline-terminal remote HOST ARGS` from this machine's folder `work`.
    fn remote(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_subline-terminal"));
        let path =
            std::env::join_paths(std::iter::once(self.dir.join("bin")).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()))).unwrap();
        command
            .arg("remote")
            .arg(&self.host)
            .args(args)
            .current_dir(self.dir.join("work"))
            .env("PATH", path)
            .env("SUBLINE_TERMINAL_SOCKET", self.socket())
            .env("SUBLINE_TERMINALD", self.dir.join("bin/subline-terminald"))
            .env("XDG_CONFIG_HOME", &*self.dir)
            .env("LOCAL_ONLY", "here")
            .env_remove("SUBLINE_TERMINAL_REMOTE");
        command
    }

    /// Where this machine's own daemon would listen.
    fn socket(&self) -> PathBuf {
        self.dir.join("sock")
    }
}

impl Drop for Here {
    fn drop(&mut self) {
        let _ = Command::new("pkill").args(["-f", &format!("remote {} --relay", self.host)]).status();
    }
}

/// The other machine: a daemon whose sessions have `THERE` in their environment.
fn there(name: &str) -> Daemon {
    Daemon::start_with(&format!("cli-{name}"), &daemon_program(), |d| {
        d.env("THERE", "there");
    })
    .of_this_protocol()
}

#[test]
fn a_command_through_remote_is_one_on_the_other_machines_daemon() {
    let there = there("remote-ls");
    let here = Here::new(&there, "");
    assert_eq!(said(&mut here.remote(&["new", "-d", "s"])), Ok("s\n".into()));
    assert!(there.run(&["ls"]).unwrap().starts_with("s\t"), "the session is the other machine's");
    assert!(said(&mut here.remote(&["ls"])).unwrap().starts_with("s\t"));
}

#[test]
fn a_session_made_through_remote_takes_the_other_machines_environment_and_folder() {
    let there = there("remote-env");
    let here = Here::new(&there, "");
    said(&mut here.remote(&["new", "-d", "s"])).unwrap();
    there.run(&["send", "s", "echo \"[$LOCAL_ONLY|$THERE|$(pwd -P)]\"", "--enter"]).unwrap();
    shows(&there, "s", &format!("[|there|{}]", there.dir.canonicalize().unwrap().display()));
}

#[test]
fn remote_starts_no_daemon_here_and_does_not_hot_restart_the_one_there() {
    let there = there("remote-own");
    let here = Here::new(&there, "");
    said(&mut here.remote(&["new", "-d", "s"])).unwrap();
    assert!(there.run(&["ls"]).unwrap().starts_with("s\t"), "the daemon there is the one it was");
    assert!(!here.socket().exists(), "no daemon here");
}

#[test]
fn a_machine_ssh_cannot_reach_is_said_and_nothing_is_started() {
    let there = there("remote-unreached");
    let here = Here::new(&there, "echo 'ssh: no such host' >&2; exit 255");
    let out = output(&mut here.remote(&["ls"]));
    assert_eq!(out.status.code(), Some(1));
    let err = text(&out.stderr);
    assert!(err.contains("ssh: no such host") && err.contains(&format!("ssh could not reach {}", here.host)), "{err}");
    assert!(!here.dir.join("remote").join(&here.host).join("sock").exists(), "no relay");
    assert!(!here.socket().exists(), "no daemon here");
}

#[test]
fn a_relay_let_go_ends_as_soon_as_nothing_uses_it() {
    let there = there("remote-let-go");
    let here = Here::new(&there, "");
    said(&mut here.remote(&["ls"])).unwrap();
    let relay = here.dir.join("remote").join(&here.host);
    assert!(relay.join("sock").exists(), "the relay stays a while for the next");
    std::fs::write(relay.join("let-go"), "").unwrap();
    subline_terminal_testkit::wait("the relay to end", || (!relay.join("sock").exists()).then_some(()));
}

#[test]
fn the_machines_reached_are_listed_with_their_version_and_a_check_says_which_are_not() {
    let there = there("remote-list");
    let here = Here::new(&there, "[ -e \"$XDG_CONFIG_HOME/cut\" ] && { echo 'ssh: no route' >&2; exit 255; }");
    let list = |args: &[&str]| {
        let command = here.remote(&[]);
        let mut words = Command::new(command.get_program());
        words.args(["remote", "--list"]).args(args).current_dir(here.dir.join("work")).env("HOME", &*here.dir);
        for (name, value) in command.get_envs() {
            match value {
                Some(value) => words.env(name, value),
                None => words.env_remove(name),
            };
        }
        words
    };
    let json = |out: &str| serde_json::from_str::<serde_json::Value>(out).unwrap();
    assert_eq!(json(&said(&mut list(&["--json"])).unwrap()), serde_json::json!([]), "none reached yet");
    said(&mut here.remote(&["ls"])).unwrap();
    let told = json(&said(&mut list(&["--json"])).unwrap());
    let one = &told[0];
    assert_eq!((one["host"].as_str(), one["compatible"].as_bool()), (Some(here.host.as_str()), Some(true)), "{told}");
    assert!(one["reached"].is_u64() && one["version"].is_string() && one.get("reachable").is_none(), "{told}");
    let checked = json(&said(&mut list(&["--check", "--json", &here.host])).unwrap());
    assert_eq!((checked[0]["reachable"].as_bool(), checked[0]["error"].is_null()), (Some(true), true), "{checked}");
    std::fs::write(here.dir.join("cut"), "").unwrap();
    let out = output(&mut list(&["--check", "--json", &here.host]));
    let checked = json(&text(&out.stdout));
    assert_eq!((out.status.code(), checked[0]["reachable"].as_bool(), checked[0]["error"].as_str()), (Some(1), Some(false), Some("ssh: no route")));
    assert!(text(&output(&mut list(&["--what"])).stderr).contains("usage"), "a word that is no host");
}

#[test]
fn a_session_starts_in_the_folder_given_which_is_the_other_machines() {
    let there = there("remote-cwd");
    let here = Here::new(&there, "");
    let folder = there.dir.join("a folder");
    std::fs::create_dir(&folder).unwrap();
    said(&mut here.remote(&["new", "-d", "--cwd", folder.to_str().unwrap(), "s"])).unwrap();
    there.run(&["send", "s", "echo \"[$(basename \"$PWD\")]\"", "--enter"]).unwrap();
    shows(&there, "s", "[a folder]");
    let out = output(&mut here.remote(&["new", "-d", "--cwd", "a folder", "t"]));
    assert!(!out.status.success() && text(&out.stderr).contains("no full path"), "{}", text(&out.stderr));
    let gone = there.dir.join("gone");
    let out = output(&mut here.remote(&["new", "-d", "--cwd", gone.to_str().unwrap(), "t"]));
    assert!(!out.status.success() && text(&out.stderr).contains("gone"), "{}", text(&out.stderr));
}

#[test]
fn a_port_there_is_open_here_until_it_is_stopped() {
    let there = there("remote-ports");
    let here = Here::new(&there, "");
    let mut forward = here.remote(&["--forward", "5173"]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(forward.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let local: u16 = line.trim().strip_prefix("localhost:").and_then(|p| p.parse().ok()).unwrap_or_else(|| panic!("{line}"));
    let ports = || serde_json::from_str::<serde_json::Value>(&said(&mut here.remote(&["--ports", "--json"])).unwrap()).unwrap();
    assert_eq!(ports()["forwards"], serde_json::json!([{ "port": 5173, "local": local, "up": true }]));
    assert_eq!(output(&mut here.remote(&["--forward", "0"])).status.code(), Some(2), "no port");
    said(&mut here.remote(&["--stop", "5173"])).unwrap();
    wait("the command to end", || forward.try_wait().unwrap());
    let out = forward.wait_with_output().unwrap();
    assert!(text(&out.stderr).contains("open here no more"), "{}", text(&out.stderr));
    assert_eq!(ports()["forwards"], serde_json::json!([]));
    let again = output(&mut here.remote(&["--stop", "5173"]));
    assert!(!again.status.success() && text(&again.stderr).contains("not open here"), "{}", text(&again.stderr));
}

#[test]
fn a_port_is_closed_also_while_nothing_tells_the_ports() {
    let there = there("remote-untold");
    let here = Here::new(&there, "case \"$*\" in *--ports) exit 1;; esac");
    let mut forward = here.remote(&["--forward", "5173"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(forward.stdout.take().unwrap()).read_line(&mut line).unwrap();
    // The forward, last in the file, is not up: the connection may be there all the same.
    wait("the port to be down", || std::fs::read(here.dir.join("remote").join(&here.host).join("ports")).ok().filter(|p| p.len() > 8 && p.last() == Some(&0)));
    said(&mut here.remote(&["--stop", "5173"])).unwrap();
    let ops = std::fs::read_to_string(here.dir.join("ops")).unwrap();
    assert!(ops.lines().any(|op| op == "cancel"), "ssh is told: {ops}");
    wait("the command to end", || forward.try_wait().unwrap());
}
