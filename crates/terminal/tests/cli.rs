//! The command line without a window: sessions made, listed and ended from a shell.

use std::{
    path::{Path, PathBuf},
    process::{Child, Command},
    time::{Duration, Instant},
};

/// sh, or cmd on Windows.
fn shell() -> PathBuf {
    #[cfg(unix)]
    return "/bin/sh".into();
    #[cfg(windows)]
    return PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32").join("cmd.exe");
}

/// Removed, again while a program that ended a moment ago still holds it (on Windows).
fn remove(dir: &std::path::Path) {
    for _ in 0..100 {
        if std::fs::remove_dir_all(dir).is_ok() || !dir.exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

struct Daemon {
    child: Child,
    dir: PathBuf,
    program: PathBuf,
}

impl Daemon {
    fn start(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("subline-terminal-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // A prompt of one line, whatever the system's bashrc makes it.
        std::fs::write(dir.join(".bashrc"), "PS1='$ '\n").unwrap();
        let program = Path::new(env!("CARGO_BIN_EXE_subline-terminal")).with_file_name(format!("subline-terminald{}", std::env::consts::EXE_SUFFIX));
        if !program.is_file() {
            let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
            let built = Command::new(cargo).args(["build", "-p", "subline-terminald"]).status().is_ok_and(|s| s.success());
            assert!(built, "building subline-terminald");
        }
        let child = Command::new(&program).env("SUBLINE_TERMINAL_SOCKET", dir.join("sock")).env("XDG_CONFIG_HOME", &dir).env("SHELL", shell()).env("HOME", &dir).spawn().unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !dir.join("sock").exists() {
            assert!(Instant::now() < deadline, "waited 10 s for the socket");
            std::thread::sleep(Duration::from_millis(10));
        }
        Self { child, dir, program }
    }

    /// `subline-terminal ARGS`: its output, or its error when it failed.
    fn run(&self, args: &[&str]) -> Result<String, String> {
        let out = Command::new(env!("CARGO_BIN_EXE_subline-terminal"))
            .args(args)
            .env("SUBLINE_TERMINAL_SOCKET", self.dir.join("sock")).env("XDG_CONFIG_HOME", &self.dir)
            .env("SUBLINE_TERMINALD", &self.program)
            .env("SHELL", shell())
            .current_dir(&self.dir)
            .output()
            .unwrap();
        let text = |b: Vec<u8>| String::from_utf8_lossy(&b).into_owned();
        if out.status.success() { Ok(text(out.stdout)) } else { Err(text(out.stderr)) }
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        // A Windows daemon killed leaves its sessions' programs running: they are ended first.
        #[cfg(windows)]
        for line in self.run(&["ls"]).unwrap_or_default().lines() {
            let _ = self.run(&["kill", line.split('\t').next().unwrap_or_default()]);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        remove(&self.dir);
    }
}

/// bash from `PATH`: the shell with the terminal's integration on Unix.
#[cfg(unix)]
fn bash() -> PathBuf {
    let path = std::env::var("PATH").unwrap_or_default();
    std::env::split_paths(&path).map(|d| d.join("bash")).find(|p| p.is_file()).expect("a bash")
}

#[cfg(unix)]
#[test]
fn exec_runs_a_line_in_a_session_and_ends_as_it_did() {
    let daemon = Daemon::start("exec");
    let made = Command::new(env!("CARGO_BIN_EXE_subline-terminal"))
        .args(["new", "-d", "s"])
        .env("SUBLINE_TERMINAL_SOCKET", daemon.dir.join("sock")).env("XDG_CONFIG_HOME", &daemon.dir)
        .env("SHELL", bash())
        .env("HOME", &daemon.dir)
        .status()
        .unwrap();
    assert!(made.success());
    let exec = |line: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_subline-terminal"))
            .args(["exec", "s", "--", line])
            .env("SUBLINE_TERMINAL_SOCKET", daemon.dir.join("sock")).env("XDG_CONFIG_HOME", &daemon.dir)
            .output()
            .unwrap();
        assert!(out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
        (String::from_utf8_lossy(&out.stdout).into_owned(), out.status.code())
    };
    assert_eq!(exec("echo one; echo two"), ("one\ntwo\n".into(), Some(0)));
    assert_eq!(exec("echo out; false"), ("out\n".into(), Some(1)), "its status, not the last echo's");
    assert_eq!(exec("true"), (String::new(), Some(0)), "no output of its own, not the one before");
    let history = daemon.run(&["history", "s"]).unwrap();
    let lines: Vec<&str> = history.lines().map(|l| l.rsplit('\t').next().unwrap()).collect();
    assert_eq!(lines, ["echo one; echo two", "echo out; false", "true"]);
    assert!(history.lines().nth(1).unwrap().starts_with("1\t"), "{history}");
    let last = daemon.run(&["capture", "s", "-n", "3"]).unwrap();
    assert_eq!(last.lines().count(), 3, "{last}");
    assert!(last.contains("true"), "{last}");
    assert!(daemon.run(&["capture", "s"]).unwrap().contains("one\ntwo"));
    assert!(daemon.run(&["capture", "nothing"]).unwrap_err().contains("no session nothing"));

    // A history full enough that old prompts go as new ones come, and the same line twice.
    let typed = || daemon.run(&["history", "s"]).unwrap().lines().count();
    let before = typed();
    let (out, status) = exec("seq 1 10020");
    assert_eq!((out.lines().last(), status), (Some("10020"), Some(0)));
    assert!(typed() <= before, "the first prompts went with the rows");
    assert_eq!(exec("echo same"), ("same\n".into(), Some(0)));
    assert_eq!(exec("echo same"), ("same\n".into(), Some(0)));
    assert_eq!(exec("printf '\\341\\204\\200\\341\\205\\241\\n'"), ("\u{1100}\u{1161}\n".into(), Some(0)), "a decomposed syllable whole");
    assert!(daemon.run(&["capture", "s", "-n", "2"]).unwrap().contains("\u{1100}\u{1161}"));

    // A prompt of many lines that starts with a line break, as starship's.
    assert_eq!(exec("PS1='\\nrepo on main\\n> '"), (String::new(), Some(0)));
    assert_eq!(exec("echo many; false"), ("many\n".into(), Some(1)));
    assert!(daemon.run(&["history", "s"]).unwrap().lines().last().unwrap().ends_with("\techo many; false"));

    // Not typed into a full-screen program, nor into a session whose shell ended.
    daemon.run(&["send", "s", "printf '\\033[?1049h'; sleep 30\n"]).unwrap();
    let full = wait_err(&daemon, &["exec", "s", "--", "true"], "full-screen");
    assert!(full.contains("full-screen program"), "{full}");
    daemon.run(&["send", "s", "\u{3}exit 3\n"]).unwrap();
    let ended = wait_err(&daemon, &["exec", "s", "--", "true"], "has ended");
    assert!(ended.contains("s has ended"), "{ended}");
}

/// The error of `subline-terminal ARGS` once it says `what`, tried for up to 10 s.
#[cfg(unix)]
fn wait_err(daemon: &Daemon, args: &[&str], what: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let err = daemon.run(args).err().unwrap_or_default();
        if err.contains(what) || Instant::now() > deadline {
            return err;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(unix)]
#[test]
fn exec_tells_a_shell_without_the_integration_apart() {
    let daemon = Daemon::start("exec-sh");
    daemon.run(&["new", "-d", "plain"]).unwrap();
    let err = daemon.run(&["exec", "plain", "--", "true"]).unwrap_err();
    assert!(err.contains("shows no prompts"), "{err}");
}

#[test]
fn detached_sessions_are_made_without_a_window() {
    let daemon = Daemon::start("detached");
    assert_eq!(daemon.run(&["new", "-d", "keep"]), Ok("keep\n".into()));
    assert_eq!(daemon.run(&["new", "--detached", "keep"]), Ok("keep-1\n".into()), "names stay unique");
    #[cfg(unix)]
    let (sleep, pwd) = (["sleep", "30"].as_slice(), "pwd > here\n");
    #[cfg(windows)]
    let (sleep, pwd) = (["ping", "-n", "30", "127.0.0.1"].as_slice(), "cd > here\r");
    assert_eq!(daemon.run(&[["run", "-d", "--"].as_slice(), sleep].concat()), Ok(format!("{}\n", sleep[0])));
    let list = daemon.run(&["ls"]).unwrap();
    let states: Vec<(&str, &str)> = list.lines().filter_map(|l| l.split('\t').next().zip(l.split('\t').nth(1))).collect();
    assert_eq!(states, [("keep", "detached"), ("keep-1", "detached"), (sleep[0], "detached")]);

    daemon.run(&["send", "keep", pwd]).unwrap();
    let here = daemon.dir.join("here");
    let deadline = Instant::now() + Duration::from_secs(10);
    while std::fs::read_to_string(&here).unwrap_or_default().is_empty() {
        assert!(Instant::now() < deadline, "waited 10 s for the shell");
        std::thread::sleep(Duration::from_millis(20));
    }
    let shown = PathBuf::from(std::fs::read_to_string(&here).unwrap().trim());
    assert_eq!(shown.canonicalize().unwrap(), daemon.dir.canonicalize().unwrap(), "in the folder it was made from");

    daemon.run(&["kill", "keep-1"]).unwrap();
    assert!(!daemon.run(&["ls"]).unwrap().contains("keep-1\tdetached"));
}

/// The daemon a client starts holds nothing of the client's: a shell reading the client's output
/// through a pipe sees it end with the client.
#[cfg(windows)]
#[test]
fn a_daemon_started_leaves_the_output_of_its_client_to_end() {
    let dir = std::env::temp_dir().join(format!("subline-terminal-cli-started-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let built = Path::new(env!("CARGO_BIN_EXE_subline-terminal")).with_file_name("subline-terminald.exe");
    let program = dir.join("subline-terminald.exe");
    std::fs::copy(&built, &program).unwrap();
    let mut client = Command::new(env!("CARGO_BIN_EXE_subline-terminal"))
        .args(["new", "-d", "piped"])
        .env("SUBLINE_TERMINAL_SOCKET", dir.join("sock")).env("XDG_CONFIG_HOME", &dir)
        .env("SUBLINE_TERMINALD", &program)
        .env("SHELL", shell())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = client.stdout.take().unwrap();
    let (sent, read) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = std::io::Read::read_to_string(&mut out, &mut text);
        let _ = sent.send(text);
    });
    let text = read.recv_timeout(Duration::from_secs(20));
    let _ = client.wait();
    let _ = Command::new(env!("CARGO_BIN_EXE_subline-terminal")).args(["kill", "piped"]).env("SUBLINE_TERMINAL_SOCKET", dir.join("sock")).env("XDG_CONFIG_HOME", &dir).output();
    let stop = format!(
        "Get-CimInstance Win32_Process | Where-Object ExecutablePath -eq '{}' | ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force }}",
        program.display()
    );
    let _ = Command::new("powershell.exe").args(["-NoProfile", "-Command", &stop]).status();
    remove(&dir);
    assert_eq!(text, Ok("piped\n".into()), "the output ended with the client");
}

/// `subline-terminal ARGS` in a PTY of the test's own, as the program a terminal runs.
#[cfg(unix)]
struct Here {
    child: Child,
    master: std::fs::File,
    out: std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
}

#[cfg(unix)]
impl Here {
    fn start(daemon: &Daemon, args: &[&str], cols: u16, rows: u16) -> Self {
        use std::os::{fd::FromRawFd, unix::process::CommandExt};
        let (mut master, mut slave) = (0, 0);
        let mut ws = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
        // Safety: openpty fills the two fds.
        assert_eq!(unsafe { libc::openpty(&mut master, &mut slave, std::ptr::null_mut(), std::ptr::null_mut(), &mut ws) }, 0);
        // Safety: both were just opened here.
        let (master, slave) = unsafe { (std::fs::File::from_raw_fd(master), std::fs::File::from_raw_fd(slave)) };
        let mut command = Command::new(env!("CARGO_BIN_EXE_subline-terminal"));
        command
            .args(args)
            .env("SUBLINE_TERMINAL_SOCKET", daemon.dir.join("sock")).env("XDG_CONFIG_HOME", &daemon.dir)
            .env("SUBLINE_TERMINALD", &daemon.program)
            .env("SHELL", shell())
            .current_dir(&daemon.dir)
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .stderr(slave);
        // Safety: setsid and TIOCSCTTY only, between fork and exec: the PTY becomes its
        // terminal, which tells it a new size.
        unsafe {
            command.pre_exec(|| {
                libc::setsid();
                libc::ioctl(0, libc::TIOCSCTTY as _, 0);
                Ok(())
            });
        }
        let child = command.spawn().unwrap();
        let out = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut reader = master.try_clone().unwrap();
        let o = out.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = std::io::Read::read(&mut reader, &mut buf) {
                if n == 0 {
                    break;
                }
                o.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        });
        Self { child, master, out }
    }

    fn type_in(&mut self, text: &str) {
        std::io::Write::write_all(&mut self.master, text.as_bytes()).unwrap();
    }

    fn until(&self, text: &str) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !String::from_utf8_lossy(&self.out.lock().unwrap()).contains(text) {
            assert!(Instant::now() < deadline, "waited for {text:?} in {:?}", String::from_utf8_lossy(&self.out.lock().unwrap()));
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn resize(&self, cols: u16, rows: u16) {
        use std::os::fd::AsRawFd;
        let ws = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
        // Safety: TIOCSWINSZ reads the struct given.
        unsafe { libc::ioctl(self.master.as_raw_fd(), libc::TIOCSWINSZ, &ws) };
    }

    fn wait(&mut self) -> Option<i32> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status.code();
            }
            assert!(Instant::now() < deadline, "the command did not end");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

#[cfg(unix)]
#[test]
fn attach_here_draws_a_session_in_the_terminal_it_runs_in_which_outlives_it() {
    let daemon = Daemon::start("here");
    assert!(daemon.run(&["attach", "--here", "nope"]).is_err(), "not in a terminal");
    let mut here = Here::start(&daemon, &["attach", "--here", "nope"], 80, 24);
    assert_ne!(here.wait(), Some(0), "no such session");

    let mut here = Here::start(&daemon, &["attach", "--here", "--create", "h"], 80, 24);
    here.type_in("echo here-$((6*7))\n");
    here.until("here-42");
    assert!(daemon.run(&["ls"]).unwrap().starts_with("h\tattached (1)"));
    here.type_in("stty size\n");
    here.until("24 80");
    here.resize(50, 10);
    std::thread::sleep(Duration::from_millis(200));
    here.type_in("stty size\n");
    here.until("10 50");

    // The terminal closes: the command goes and the session stays.
    unsafe { libc::kill(here.child.id() as i32, libc::SIGHUP) };
    here.wait();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !daemon.run(&["ls"]).unwrap().starts_with("h\tdetached") {
        assert!(Instant::now() < deadline, "{:?}", daemon.run(&["ls"]));
        std::thread::sleep(Duration::from_millis(20));
    }

    let mut again = Here::start(&daemon, &["attach", "--here", "h"], 80, 24);
    again.until("here-42");
    // The daemon becomes another install of itself: the command attaches again.
    let program = daemon.dir.join("subline-terminald-new");
    std::fs::copy(&daemon.program, &program).unwrap();
    std::fs::File::options().write(true).open(&program).unwrap().set_modified(std::time::SystemTime::now()).unwrap();
    let upgraded = Command::new(env!("CARGO_BIN_EXE_subline-terminal"))
        .arg("upgrade")
        .env("SUBLINE_TERMINAL_SOCKET", daemon.dir.join("sock")).env("XDG_CONFIG_HOME", &daemon.dir)
        .env("SUBLINE_TERMINALD", &program)
        .status()
        .unwrap();
    assert!(upgraded.success());
    let deadline = Instant::now() + Duration::from_secs(10);
    while String::from_utf8_lossy(&again.out.lock().unwrap()).matches("\x1b[3J").count() < 2 {
        assert!(Instant::now() < deadline, "attached again");
        std::thread::sleep(Duration::from_millis(20));
    }
    again.type_in("echo up-$((6*7))\n");
    again.until("up-42");
    again.type_in("exit 3\n");
    assert_eq!(again.wait(), Some(3), "ends as the session did");
    again.until("\x1b[?25h\x1b[0 q\x1b[0m");
}
