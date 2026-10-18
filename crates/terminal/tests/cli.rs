//! The command line without a window: sessions made, listed and ended from a shell.

use std::{
    path::{Path, PathBuf},
    process::{Child, Command},
    time::{Duration, Instant},
};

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
        let program = Path::new(env!("CARGO_BIN_EXE_subline-terminal")).with_file_name("subline-terminald");
        if !program.is_file() {
            let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
            let built = Command::new(cargo).args(["build", "-p", "subline-terminald"]).status().is_ok_and(|s| s.success());
            assert!(built, "building subline-terminald");
        }
        let child = Command::new(&program).env("SUBLINE_TERMINAL_SOCKET", dir.join("sock")).env("SHELL", "/bin/sh").env("HOME", &dir).spawn().unwrap();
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
            .env("SUBLINE_TERMINAL_SOCKET", self.dir.join("sock"))
            .env("SUBLINE_TERMINALD", &self.program)
            .current_dir(&self.dir)
            .output()
            .unwrap();
        let text = |b: Vec<u8>| String::from_utf8_lossy(&b).into_owned();
        if out.status.success() { Ok(text(out.stdout)) } else { Err(text(out.stderr)) }
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn detached_sessions_are_made_without_a_window() {
    let daemon = Daemon::start("detached");
    assert_eq!(daemon.run(&["new", "-d", "keep"]), Ok("keep\n".into()));
    assert_eq!(daemon.run(&["new", "--detached", "keep"]), Ok("keep-1\n".into()), "names stay unique");
    assert_eq!(daemon.run(&["run", "-d", "--", "sleep", "30"]), Ok("sleep\n".into()));
    let list = daemon.run(&["ls"]).unwrap();
    let states: Vec<(&str, &str)> = list.lines().filter_map(|l| l.split('\t').next().zip(l.split('\t').nth(1))).collect();
    assert_eq!(states, [("keep", "detached"), ("keep-1", "detached"), ("sleep", "detached")]);

    daemon.run(&["send", "keep", "pwd > here\n"]).unwrap();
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
