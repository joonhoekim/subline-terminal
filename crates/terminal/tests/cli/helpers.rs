//! What the CLI tests share: a daemon of their own, the terminal run as its client, and what
//! the terminal lists.

use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Output},
    time::{Duration, Instant},
};

use subline_terminal_proto::{Notice, Request, Size};
use subline_terminal_testkit::{
    WITHIN, bash,
    daemon::{Client, Daemon},
    output,
};
#[cfg(unix)]
use subline_terminal_testkit::{poll, reinstall};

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

    /// As [`Cli::run`], by a program in the session numbered `id`.
    fn run_in(&self, id: u64, args: &[&str]) -> Result<String, String>;

    /// `subline-terminal ARGS`: its output and its exit code.
    #[cfg(unix)]
    fn ended(&self, args: &[&str]) -> (String, Option<i32>);

    /// A session `name` with no window, its shell bash with the prompt [`start`] gives it, made
    /// from `cwd` when given.
    fn bash_session(&self, name: &str, cwd: Option<&Path>);
}

impl Cli for Daemon {
    fn cli(&self, args: &[&str]) -> Command {
        self.command(env!("CARGO_BIN_EXE_subline-terminal"), args)
    }

    fn run(&self, args: &[&str]) -> Result<String, String> {
        said(self.cli(args).current_dir(&self.dir))
    }

    fn run_in(&self, id: u64, args: &[&str]) -> Result<String, String> {
        said(self.cli(args).current_dir(&self.dir).env("SUBLINE_TERMINAL_ID", id.to_string()))
    }

    #[cfg(unix)]
    fn ended(&self, args: &[&str]) -> (String, Option<i32>) {
        let out = output(&mut self.cli(args));
        (text(&out.stdout), out.status.code())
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

/// Bytes a program wrote, as text.
pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// What `command` said: its output, or its error when it failed.
pub fn said(command: &mut Command) -> Result<String, String> {
    let out = output(command);
    if out.status.success() { Ok(text(&out.stdout)) } else { Err(text(&out.stderr)) }
}

/// How `child`, which the test started and has done its part for, ended, with what it wrote:
/// killed and failed when that takes longer than [`WITHIN`].
pub fn finish(mut child: Child) -> Output {
    let deadline = Instant::now() + WITHIN;
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("still running after {} s: {:?}", WITHIN.as_secs(), child.wait_with_output());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    child.wait_with_output().unwrap()
}

/// The terminal under test, with no daemon of a test's own.
pub fn terminal() -> Command {
    Command::new(env!("CARGO_BIN_EXE_subline-terminal"))
}

/// `subline-terminal ARGS` with no daemon to talk to: its output, or its error when it failed.
pub fn alone(args: &[&str]) -> Result<String, String> {
    said(terminal().args(args))
}

/// `ls --json`'s session `name`.
pub fn listed(daemon: &Daemon, name: &str) -> serde_json::Value {
    let list: serde_json::Value = serde_json::from_str(&daemon.run(&["ls", "--json"]).unwrap()).unwrap();
    list.as_array().unwrap().iter().find(|s| s["name"] == name).cloned().unwrap_or_else(|| panic!("no {name} in {list}"))
}

/// The number of the session `name`.
pub fn id(daemon: &Daemon, name: &str) -> u64 {
    listed(daemon, name)["id"].as_u64().unwrap()
}

/// The names `ls` lists, in its order.
pub fn names(daemon: &Daemon) -> Vec<String> {
    daemon.run(&["ls"]).unwrap().lines().map(|l| l.split('\t').next().unwrap().trim().to_owned()).collect()
}

/// A program that runs for longer than any test.
pub fn sleeper() -> &'static [&'static str] {
    if cfg!(windows) { &["ping", "-n", "30", "127.0.0.1"] } else { &["sleep", "30"] }
}

/// A folder `name` of the daemon's that is the top of a git work tree, with a folder `src` in it.
pub fn repository(daemon: &Daemon, name: &str) -> PathBuf {
    let repo = daemon.dir.join(name);
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::create_dir_all(repo.join("src")).unwrap();
    repo
}

/// A client that shows session `name`, as a window's pane does.
pub fn window_on(daemon: &Daemon, name: &str) -> Client {
    let mut window = daemon.client();
    window.send(Request::Attach { name: name.into(), size: Size { cols: 80, rows: 24, cell_width: 0, cell_height: 0 } });
    window.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    window
}

/// The file of the daemon's settings, its folder made.
#[cfg(unix)]
pub fn settings(daemon: &Daemon) -> PathBuf {
    let folder = daemon.dir.join("subline-terminal");
    std::fs::create_dir_all(&folder).unwrap();
    folder.join("config.toml")
}

/// `script` as a program at `path`.
#[cfg(unix)]
pub fn program(path: &Path, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, script).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Has the daemon become another install of itself.
#[cfg(unix)]
pub fn hot_restart(daemon: &Daemon) {
    let program = daemon.dir.join("subline-terminald-new");
    reinstall(&daemon.program, &program);
    said(daemon.cli(&["daemon", "restart"]).env("SUBLINE_TERMINALD", &program)).unwrap();
}

/// Waits for session `name` to show `line` on a line of its own.
#[cfg(unix)]
pub fn shows(daemon: &Daemon, name: &str, line: &str) {
    poll(line, || {
        let shown = daemon.run(&["capture", name]).unwrap();
        if shown.lines().any(|l| l == line) { Ok(()) } else { Err(shown) }
    });
}

/// Waits for the last line session `name` shows, blank ones left out, to be `line`.
#[cfg(unix)]
pub fn last_line_is(daemon: &Daemon, name: &str, line: &str) {
    poll(line, || {
        let shown = daemon.run(&["capture", name]).unwrap();
        if shown.trim_end().lines().last() == Some(line) { Ok(()) } else { Err(shown) }
    });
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
impl<'a> Tmux<'a> {
    /// `tmux` run by a program in session `name`, which has no more than the pane it is in.
    pub fn of(daemon: &'a Daemon, name: &str) -> Self {
        let (link, lead) = (daemon.dir.join("tmux"), id(daemon, name));
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_subline-terminal"), &link).unwrap();
        Self { daemon, link, env: vec![("TMUX_PANE".into(), format!("%{lead}"))], lead }
    }

    pub fn command(&self, args: &[&str]) -> Command {
        let mut command = self.daemon.command(&self.link, args);
        command.envs(self.env.iter().map(|(k, v)| (k, v))).env("SUBLINE_TERMINAL_ID", self.lead.to_string()).current_dir(&self.daemon.dir);
        command
    }

    /// `tmux -S X ARGS`, as Claude Code calls it.
    pub fn run(&self, args: &[&str]) -> Result<String, String> {
        said(&mut self.command(&[&["-S", "X"], args].concat()))
    }
}
