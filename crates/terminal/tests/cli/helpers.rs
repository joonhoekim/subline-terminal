//! What the CLI tests share: a daemon of their own, the terminal run as its client, and what
//! the terminal lists.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

#[cfg(unix)]
use subline_terminal_testkit::poll;
use subline_terminal_testkit::{bash, daemon::Daemon, output};

/// The daemon built beside the terminal under test, built now when only the terminal was.
pub fn daemon_program() -> PathBuf {
    let program = Path::new(env!("CARGO_BIN_EXE_subline-terminal")).with_file_name(format!("subline-terminald{}", std::env::consts::EXE_SUFFIX));
    if !program.is_file() {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let built = Command::new(cargo).args(["build", "-p", "subline-terminald"]).status().is_ok_and(|s| s.success());
        assert!(built, "building subline-terminald");
    }
    program
}

/// A daemon in a folder of its own, which is its sessions' home: a bash there has the prompt
/// `$ `, whatever the system's bashrc makes it. The tests read rows of the screen, and a prompt
/// with the host's name and the folder in it takes more of a row than they leave for what is
/// typed. Both of the files a bash started by the daemon may read first set it (macOS's reads
/// what a login bash reads).
pub fn start(name: &str) -> Daemon {
    let daemon = Daemon::start(&format!("cli-{name}"), &daemon_program()).of_this_protocol();
    for rc in [".bashrc", ".bash_profile"] {
        std::fs::write(daemon.dir.join(rc), "PS1='$ '\n").unwrap();
    }
    daemon
}

/// The terminal under test run as a client of a daemon.
pub trait Cli {
    /// `subline-terminal ARGS` on this daemon.
    fn cli(&self, args: &[&str]) -> Command;

    /// `subline-terminal ARGS` run in the daemon's folder: its output, or its error when it failed.
    fn run(&self, args: &[&str]) -> Result<String, String>;

    /// A session `name` with no window, its shell bash with the prompt [`start`] gives it, made
    /// from `cwd` when given.
    fn bash_session(&self, name: &str, cwd: Option<&Path>);
}

impl Cli for Daemon {
    fn cli(&self, args: &[&str]) -> Command {
        self.command(env!("CARGO_BIN_EXE_subline-terminal"), args)
    }

    fn run(&self, args: &[&str]) -> Result<String, String> {
        let out = output(self.cli(args).current_dir(&self.dir));
        let text = |b: Vec<u8>| String::from_utf8_lossy(&b).into_owned();
        if out.status.success() { Ok(text(out.stdout)) } else { Err(text(out.stderr)) }
    }

    fn bash_session(&self, name: &str, cwd: Option<&Path>) {
        let mut command = self.cli(&["new", "-d", name]);
        if let Some(cwd) = cwd {
            command.current_dir(cwd);
        }
        let made = output(command.env("SHELL", bash()).env("HOME", &self.dir));
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    }
}

/// The terminal under test, with no daemon of a test's own.
pub fn terminal() -> Command {
    Command::new(env!("CARGO_BIN_EXE_subline-terminal"))
}

/// `ls --json`'s session `name`.
pub fn listed(daemon: &Daemon, name: &str) -> serde_json::Value {
    let list: serde_json::Value = serde_json::from_str(&daemon.run(&["ls", "--json"]).unwrap()).unwrap();
    list.as_array().unwrap().iter().find(|s| s["name"] == name).cloned().unwrap_or_else(|| panic!("no {name} in {list}"))
}

/// The error of `subline-terminal ARGS` once it says `what`, tried for up to 10 s.
#[cfg(unix)]
pub fn wait_err(daemon: &Daemon, args: &[&str], what: &str) -> String {
    poll(what, || {
        let err = daemon.run(args).err().unwrap_or_default();
        if err.contains(what) { Ok(err) } else { Err(err) }
    })
}

/// What a program run as `tmux` in Claude Code's process said: its output, or its error.
#[cfg(unix)]
pub struct Tmux<'a> {
    pub daemon: &'a Daemon,
    pub link: PathBuf,
    /// What `subline-terminal claude` gave Claude Code alone.
    pub env: Vec<(String, String)>,
    /// The session Claude Code runs in.
    pub lead: u64,
}

#[cfg(unix)]
impl Tmux<'_> {
    pub fn command(&self, args: &[&str]) -> Command {
        let mut command = self.daemon.command(&self.link, args);
        command.envs(self.env.iter().map(|(k, v)| (k, v))).env("SUBLINE_TERMINAL_ID", self.lead.to_string()).current_dir(&self.daemon.dir);
        command
    }

    /// `tmux -S X ARGS`, as Claude Code calls it.
    pub fn run(&self, args: &[&str]) -> Result<String, String> {
        let out = output(&mut self.command(&[&["-S", "X"], args].concat()));
        let text = |b: Vec<u8>| String::from_utf8_lossy(&b).into_owned();
        if out.status.success() { Ok(text(out.stdout)) } else { Err(text(out.stderr)) }
    }
}
