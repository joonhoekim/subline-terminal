//! Windows in a headless subline of their own (`--gpu`), driven by its input over IPC and read
//! back through the window's probe socket. Without subline (`$SUBLINE`, else
//! `~/git/subline/target/release/subline`) the tests are skipped.

#![allow(dead_code)]

use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};

use serde_json::{Value, json};
pub use subline_terminal_testkit::wait;
use subline_terminal_testkit::{WITHIN, bash, poll, processes_with};

const APP_ID: &str = "io.github.joonhoekim.SublineTerminal";

/// One rig at a time: several GPU compositors at once make timings meaningless.
static ONE: Mutex<()> = Mutex::new(());

/// The windows of most tests show the session alone, at the cells they count on.
const SESSION_ALONE: &str = "sessions.sidebar = false\n";
const NO_TOPBAR: &str = "window.topbar = false\n";

pub struct Rig {
    pub dir: PathBuf,
    subline: Child,
    ipc: PathBuf,
    /// The touch trace's clock, microseconds, going on from one replay to the next.
    touch_us: u64,
    windows: usize,
    /// The display, logical pixels.
    pub display: (f64, f64),
    /// Where the latest window lies on the display, logical pixels.
    pub origin: (f64, f64),
    _one: MutexGuard<'static, ()>,
}

pub struct Win {
    pub probe: PathBuf,
    pub child: Child,
}

/// `$SUBLINE`, else a release build in `~/git/subline`, else subline on PATH, as tools/shot.sh finds it.
fn subline() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("SUBLINE") {
        return Some(PathBuf::from(path)).filter(|p| p.is_file());
    }
    let built = PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("git/subline/target/release/subline");
    let on_path = || std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).map(|d| d.join("subline")).find(|p| p.is_file());
    Some(built).filter(|p| p.is_file()).or_else(on_path)
}

/// Says once in a run that the window tests do not run, and how to make them. Written to
/// stderr itself: the test harness keeps what a passing test prints, and a test that returns
/// early passes.
fn say_skipped() {
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        let why = match std::env::var_os("SUBLINE") {
            Some(path) => format!("$SUBLINE ({}) is not a file", Path::new(&path).display()),
            None => "there is no subline at ~/git/subline/target/release/subline or on PATH".to_owned(),
        };
        let said = format!(
            "\nwindow tests SKIPPED: they open windows in a headless subline compositor, and {why}. \
             Set $SUBLINE to its binary to run them; the tests below are reported ok without having run.\n\n"
        );
        let _ = std::io::stderr().write_all(said.as_bytes());
    });
}

fn bin(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_BIN_EXE_subline-terminal")).parent().unwrap().to_owned();
    let path = dir.join(name);
    if !path.is_file() {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let ok = Command::new(cargo).args(["build", "-p", name, "--bin", name]).status().is_ok_and(|s| s.success());
        assert!(ok, "building {name}");
    }
    path
}

impl Rig {
    /// None, with a word, when there is no subline to run.
    pub fn start(name: &str) -> Option<Self> {
        Self::start_with(name, (1200, 800), 1.0)
    }

    /// Without subline's on-screen keyboard, which would cover the window's bottom.
    pub fn start_without_keyboard(name: &str) -> Option<Self> {
        Self::start_full(name, (1200, 800), 1.0, "[shell]\nosk = false\n")
    }

    /// On a display of `size` pixels at `scale`.
    pub fn start_with(name: &str, size: (u32, u32), scale: f64) -> Option<Self> {
        Self::start_full(name, size, scale, "")
    }

    fn start_full(name: &str, size: (u32, u32), scale: f64, subline_config: &str) -> Option<Self> {
        let Some(subline) = subline() else {
            say_skipped();
            return None;
        };
        let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let dir = PathBuf::from(format!("/tmp/stw-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for d in ["home", "cfg", "state", "data", "bin"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        // Keys as typed: subline's own Hangul composition stays out of it.
        std::fs::create_dir_all(dir.join("cfg/subline")).unwrap();
        std::fs::write(
            dir.join("cfg/subline/config.toml"),
            format!("{subline_config}[keyboard]\ninput_method = \"external\"\nrepeat_delay_ms = 2000\n[tutorial]\noffer = false\n"),
        )
        .unwrap();
        std::fs::write(dir.join("home/.bashrc"), "PS1='$ '\nunset PROMPT_COMMAND\n").unwrap();
        std::fs::copy(bin("subline-terminald"), dir.join("bin/subline-terminald")).unwrap();
        // Beside it, as an install has them: the daemon's bash asks it for the prompt.
        std::fs::copy(env!("CARGO_BIN_EXE_subline-terminal"), dir.join("bin/subline-terminal")).unwrap();
        // What the terminal opens is written down rather than opened.
        for (name, log) in [("xdg-open", "opened"), ("notify-send", "notified")] {
            let fake = dir.join("bin").join(name);
            std::fs::write(&fake, format!("#!/bin/sh\necho \"$@\" >> \"$XDG_RUNTIME_DIR/{log}\"\n")).unwrap();
            std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        }
        std::fs::create_dir_all(dir.join("cfg/subline-terminal")).unwrap();
        std::fs::write(dir.join("cfg/subline-terminal/config.toml"), format!("{SESSION_ALONE}{NO_TOPBAR}language = \"ko\"\n[prompt]\ntheme = \"shell\"\n"))
            .unwrap();
        let mut rig = Rig {
            dir: dir.clone(),
            subline: Command::new("true").spawn().unwrap(),
            ipc: PathBuf::new(),
            touch_us: 1_000_000,
            windows: 0,
            origin: (0.0, 0.0),
            display: (size.0 as f64 / scale, size.1 as f64 / scale),
            _one: one,
        };
        let log = std::fs::File::create(dir.join("subline.log")).unwrap();
        rig.subline = rig
            .command(&subline)
            .arg(format!("--headless={}x{}@{scale}", size.0, size.1))
            .arg("--gpu")
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .spawn()
            .unwrap();
        rig.ipc = wait("subline's socket", || {
            std::fs::read_dir(&dir).ok()?.flatten().map(|e| e.path()).find(|p| {
                let n = p.file_name().unwrap().to_string_lossy();
                n.starts_with("subline.wayland-1.") && n.ends_with(".sock")
            })
        });
        wait("subline's answer", || rig.try_ipc(json!("version")).ok());
        Some(rig)
    }

    /// A command that runs inside the rig, and only sees it.
    pub fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let d = &self.dir;
        let mut c = Command::new(program);
        c.env_clear()
            .env("PATH", format!("{}:{}", d.join("bin").display(), std::env::var("PATH").unwrap_or_default()))
            .env("HOME", d.join("home"))
            .env("XDG_CONFIG_HOME", d.join("cfg"))
            .env("XDG_STATE_HOME", d.join("state"))
            .env("XDG_DATA_HOME", d.join("data"))
            .env("XDG_RUNTIME_DIR", d)
            .env("WAYLAND_DISPLAY", "wayland-1")
            .env("LANG", "C.UTF-8")
            .env("TERM", "xterm-256color")
            .env("SHELL", bash())
            .env("SUBLINE_TERMINAL_SOCKET", d.join("st.sock"))
            .env("SUBLINE_TERMINALD", d.join("bin/subline-terminald"))
            // NixOS's /etc/bashrc otherwise sets PATH anew, and a session's shell would find an
            // installed subline-terminal before the one under test.
            .env("__NIXOS_SET_ENVIRONMENT_DONE", "1")
            .stdin(Stdio::null());
        if let Some(log) = std::env::var_os("RIG_LOG") {
            c.env("RUST_LOG", log);
        }
        // NixOS finds libEGL through it.
        if let Some(path) = std::env::var_os("LD_LIBRARY_PATH") {
            c.env("LD_LIBRARY_PATH", path);
        }
        c
    }

    /// `subline-terminal ARGS`, to its end.
    pub fn cli(&self, args: &[&str]) -> String {
        let (ok, out) = self.try_cli(args);
        assert!(ok, "subline-terminal {args:?}: {out}");
        out
    }

    /// `subline-terminal ARGS`: whether it succeeded, and what it wrote.
    pub fn try_cli(&self, args: &[&str]) -> (bool, String) {
        let out = self.command(env!("CARGO_BIN_EXE_subline-terminal")).args(args).output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
    }

    /// Writes the terminal's settings file, the shell's own prompt (`$ `) kept for the tests
    /// that look for it, and Korean unless it says otherwise.
    pub fn configure(&self, text: &str) {
        let lang = if text.contains("language") { "" } else { "language = \"ko\"\n" };
        self.configure_raw(&format!("{lang}{text}\n[prompt]\ntheme = \"shell\"\n"));
    }

    /// Writes the terminal's settings file as it is given, the session alone in its windows
    /// unless it says so.
    pub fn configure_raw(&self, text: &str) {
        let dir = self.dir.join("cfg/subline-terminal");
        std::fs::create_dir_all(&dir).unwrap();
        let alone = if text.contains("sidebar") { "" } else { SESSION_ALONE };
        let bare = if text.contains("window") { "" } else { NO_TOPBAR };
        std::fs::write(dir.join("config.toml"), format!("{alone}{bare}{text}")).unwrap();
    }

    /// A window: `subline-terminal ARGS`, once it has drawn.
    pub fn open(&mut self, args: &[&str]) -> Win {
        self.open_with(Path::new(env!("CARGO_BIN_EXE_subline-terminal")), args)
    }

    /// A window of another build of the terminal.
    pub fn open_with(&mut self, program: &Path, args: &[&str]) -> Win {
        self.windows += 1;
        let probe = self.dir.join(format!("probe-{}.sock", self.windows));
        let log = std::fs::File::create(self.dir.join(format!("window-{}.log", self.windows))).unwrap();
        let child = self.command(program).args(args).env("SUBLINE_TERMINAL_PROBE", &probe).stdout(log.try_clone().unwrap()).stderr(log).spawn().unwrap();
        let win = Win { probe, child };
        win.until("a frame", |s| s["frames"].as_u64() > Some(0));
        wait("the window focused", || self.window().map(|_| ()));
        self.locate(&win);
        win
    }

    /// Where the window lies now, as the pointer moved onto its middle tells (the compositor
    /// lifts a window whose cursor is behind the on-screen keyboard).
    pub fn locate(&mut self, win: &Win) {
        self.settle();
        let (_, tile) = self.window().expect("a window");
        let target = ((tile[0] + tile[2] / 2.0).round(), (tile[1] + tile[3] / 2.0).round());
        // Off it a little and back, so the window hears a move whatever it heard last.
        let x = |s: &Value| s["pointer"][0].as_f64().unwrap();
        let was = x(&win.state().unwrap());
        self.pointer_to((target.0 + 3.0, target.1));
        let deadline = Instant::now() + Duration::from_millis(500);
        let off = loop {
            let s = win.state().unwrap();
            if x(&s) != was || Instant::now() > deadline {
                break x(&s);
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        self.pointer_to(target);
        let s = win.until("the pointer seen", |s| x(s) == off - 3.0);
        self.origin = (target.0 - s["pointer"][0].as_f64().unwrap(), target.1 - s["pointer"][1].as_f64().unwrap());
    }

    fn try_ipc(&self, request: Value) -> std::io::Result<Value> {
        let mut stream = UnixStream::connect(&self.ipc)?;
        stream.set_read_timeout(Some(WITHIN))?;
        let mut line = request.to_string();
        line.push('\n');
        stream.write_all(line.as_bytes())?;
        let mut reply = String::new();
        BufReader::new(stream).read_line(&mut reply)?;
        Ok(serde_json::from_str(&reply)?)
    }

    pub fn ipc(&self, request: Value) -> Value {
        let reply = self.try_ipc(request.clone()).unwrap();
        match reply.get("Ok") {
            Some(v) => v.clone(),
            None => panic!("subline {request}: {reply}"),
        }
    }

    /// The focused terminal window's id and tile (x, y, width, height).
    pub fn window(&self) -> Option<(u64, [f64; 4])> {
        let state = self.ipc(json!("state"))["state"].clone();
        let focused = state["focused_window"].as_u64()?;
        state["cells"].as_array()?.iter().flat_map(|c| c["tiles"].as_array().into_iter().flatten()).find_map(|t| {
            let w = &t["window"];
            let tile = t["tile"].as_array()?;
            (w["id"].as_u64() == Some(focused) && w["app_id"].as_str() == Some(APP_ID))
                .then(|| (focused, [0, 1, 2, 3].map(|i| tile[i].as_f64().unwrap_or(0.0))))
        })
    }

    /// Display point of a point in the latest window, logical pixels.
    fn on_display(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (self.origin.0 + x, self.origin.1 + y)
    }

    pub fn close(&self) {
        let (id, _) = self.window().expect("a window");
        self.ipc(json!({ "close-window": id }));
    }

    pub fn key(&self, code: u32, pressed: bool) {
        self.ipc(json!({ "key": { "code": code, "pressed": pressed } }));
    }

    /// Presses the keys in order and lets them go the other way round.
    pub fn chord(&self, codes: &[u32]) {
        for &c in codes {
            self.key(c, true);
        }
        for &c in codes.iter().rev() {
            self.key(c, false);
        }
    }

    pub fn type_text(&self, text: &str) {
        for ch in text.chars() {
            let (code, shift) = keycode(ch).unwrap_or_else(|| panic!("no key types {ch:?}"));
            if shift {
                self.chord(&[key::SHIFT, code]);
            } else {
                self.chord(&[code]);
            }
        }
    }

    /// Moves the pointer onto a point of the latest window.
    pub fn point(&self, at: (f64, f64)) {
        self.pointer_to(self.on_display(at));
    }

    fn pointer_to(&self, (x, y): (f64, f64)) {
        let now = &self.ipc(json!("outputs"))["outputs"]["pointer"];
        let (px, py) = (now[0].as_f64().unwrap(), now[1].as_f64().unwrap());
        self.ipc(json!({ "pointer-motion": { "dx": x - px, "dy": y - py } }));
    }

    pub fn button(&self, pressed: bool) {
        self.ipc(json!({ "pointer-button": { "pressed": pressed } }));
    }

    /// The wheel, logical pixels down.
    pub fn wheel(&self, dy: f64) {
        self.ipc(json!({ "pointer-axis": { "dx": 0.0, "dy": dy } }));
    }

    /// Touches played through subline's recognizer: each stroke is a finger's points in the
    /// window, one every `step` ms, all fingers at once; `lift` says whether they leave.
    pub fn touch(&mut self, strokes: &[&[(f64, f64)]], step: u64, lift: bool) {
        let mut lines = vec![json!({ "subline_trace": 1, "device": "synthetic", "size_mm": null, "note": "test" })];
        let points: Vec<Vec<(f64, f64)>> = strokes.iter().map(|s| s.iter().map(|&p| self.on_display(p)).collect()).collect();
        let d = self.display;
        let norm = |(x, y): (f64, f64)| (x / d.0, y / d.1);
        let longest = points.iter().map(Vec::len).max().unwrap_or(0);
        for i in 0..longest {
            let t = self.touch_us;
            for (slot, stroke) in points.iter().enumerate() {
                let Some(&p) = stroke.get(i) else { continue };
                let (x, y) = norm(p);
                let kind = if i == 0 { "down" } else { "motion" };
                lines.push(json!({ "t_us": t, "type": kind, "slot": slot, "x": x, "y": y }));
            }
            lines.push(json!({ "t_us": t, "type": "frame" }));
            self.touch_us += step * 1000;
        }
        if lift {
            for slot in 0..points.len() {
                lines.push(json!({ "t_us": self.touch_us, "type": "up", "slot": slot }));
            }
            lines.push(json!({ "t_us": self.touch_us, "type": "frame" }));
        }
        self.replay(lines);
    }

    /// Fingers that are down move on and maybe leave, as `touch` goes on from where it was.
    pub fn touch_more(&mut self, strokes: &[&[(f64, f64)]], step: u64, lift: bool) {
        let mut lines = vec![json!({ "subline_trace": 1, "device": "synthetic", "size_mm": null })];
        let points: Vec<Vec<(f64, f64)>> = strokes.iter().map(|s| s.iter().map(|&p| self.on_display(p)).collect()).collect();
        let longest = points.iter().map(Vec::len).max().unwrap_or(0);
        for i in 0..longest {
            let t = self.touch_us;
            for (slot, stroke) in points.iter().enumerate() {
                let Some(&(x, y)) = stroke.get(i) else { continue };
                lines.push(json!({ "t_us": t, "type": "motion", "slot": slot, "x": x / self.display.0, "y": y / self.display.1 }));
            }
            lines.push(json!({ "t_us": t, "type": "frame" }));
            self.touch_us += step * 1000;
        }
        if lift {
            for slot in 0..points.len() {
                lines.push(json!({ "t_us": self.touch_us, "type": "up", "slot": slot }));
            }
            lines.push(json!({ "t_us": self.touch_us, "type": "frame" }));
        }
        self.replay(lines);
    }

    fn replay(&mut self, lines: Vec<Value>) {
        let path = self.dir.join("trace.jsonl");
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        std::fs::write(&path, text).unwrap();
        self.ipc(json!({ "replay": { "path": path } }));
        // The trace's clock keeps up with the wall's, so holds and taps far apart read so.
        self.touch_us += 100_000;
    }

    /// A tap on a point of the window.
    pub fn tap(&mut self, at: (f64, f64)) {
        self.touch(&[&[at]], 16, true);
    }

    pub fn screenshot(&self, path: &Path) {
        self.ipc(json!({ "screenshot": { "path": path, "rendition": { "clean": { "cursor": false } } } }));
    }

    /// Waits for subline's animations (a window opening) to end.
    pub fn settle(&self) {
        wait("subline to settle", || (self.ipc(json!("state"))["state"]["animating"] == false).then_some(()));
    }

    /// A screenshot kept in `$RIG_SHOTS`, when it is set, to look at by eye.
    pub fn shot(&self, name: &str) {
        if let Some(dir) = std::env::var_os("RIG_SHOTS") {
            self.settle();
            // A frame or two for what the probe already says to be drawn.
            std::thread::sleep(Duration::from_millis(150));
            self.screenshot(&Path::new(&dir).join(format!("{name}.png")));
        }
    }

    /// The clipboard's text, through wl-paste; None without it.
    pub fn paste_board(&self) -> Option<String> {
        let out = self.command("wl-paste").arg("--no-newline").output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// The primary selection's text, through wl-paste; None without it.
    pub fn paste_primary(&self) -> Option<String> {
        let out = self.command("wl-paste").args(["--primary", "--no-newline"]).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// Puts text on the clipboard with wl-copy; false without it.
    pub fn copy_board(&self, text: &str) -> bool {
        let Ok(mut child) = self.command("wl-copy").stdin(Stdio::piped()).spawn() else { return false };
        child.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
        child.wait().is_ok_and(|s| s.success())
    }

    /// Processes that run inside the rig.
    fn inside(&self) -> Vec<i32> {
        processes_with("XDG_RUNTIME_DIR", &self.dir)
    }

    pub fn daemon_pid(&self) -> Option<i32> {
        self.inside().into_iter().find(|pid| {
            std::fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|c| c.split(|&b| b == 0).next().is_some_and(|a| a.ends_with(b"subline-terminald")))
        })
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        for pid in self.inside() {
            unsafe { libc_kill(pid, 9) };
        }
        let _ = self.subline.kill();
        let _ = self.subline.wait();
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.dir);
        } else {
            eprintln!("rig kept at {}", self.dir.display());
        }
    }
}

unsafe extern "C" {
    #[link_name = "kill"]
    fn libc_kill(pid: i32, sig: i32) -> i32;
}

impl Win {
    pub fn state(&self) -> Option<Value> {
        let mut stream = UnixStream::connect(&self.probe).ok()?;
        stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
        // The window waits a moment for a line before it answers one that wrote none.
        let _ = stream.write_all(b"state\n");
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).ok()?;
        serde_json::from_str(&line).ok()
    }

    /// Waits for the window's state to pass `f`, and gives it.
    pub fn until(&self, what: &str, mut f: impl FnMut(&Value) -> bool) -> Value {
        let mut last = None;
        poll(what, || match self.state() {
            Some(s) if f(&s) => Ok(s),
            s => {
                last = s.or(last.take());
                Err(format!("the window: {}", last.as_ref().map_or("no answer".into(), |s| serde_json::to_string_pretty(s).unwrap())))
            }
        })
    }

    pub fn lines(state: &Value) -> Vec<String> {
        state["lines"].as_array().map(|l| l.iter().map(|v| v.as_str().unwrap_or("").to_owned()).collect()).unwrap_or_default()
    }

    /// The center of cell (row, col) of the screen at the bottom, logical pixels in the window.
    pub fn cell(state: &Value, row: usize, col: usize) -> (f64, f64) {
        let (x, y) = (state["origin"][0].as_f64().unwrap(), state["origin"][1].as_f64().unwrap());
        let (w, h) = (state["cell"][0].as_f64().unwrap(), state["cell"][1].as_f64().unwrap());
        (x + (col as f64 + 0.5) * w, y + (row as f64 + 0.5) * h)
    }

    pub fn has_line(state: &Value, line: &str) -> bool {
        Self::lines(state).iter().any(|l| l == line)
    }

    /// The prompt is the last thing shown.
    pub fn at_prompt(state: &Value) -> bool {
        Self::lines(state).iter().rev().find(|l| !l.is_empty()).is_some_and(|l| l == "$")
    }

    pub fn gone(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(Some(_)))
    }
}

impl Drop for Win {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// evdev key codes.
pub mod key {
    pub const ESC: u32 = 1;
    pub const BACKSPACE: u32 = 14;
    pub const TAB: u32 = 15;
    pub const ENTER: u32 = 28;
    pub const CTRL: u32 = 29;
    pub const SHIFT: u32 = 42;
    pub const ALT: u32 = 56;
    pub const A: u32 = 30;
    pub const B: u32 = 48;
    pub const C: u32 = 46;
    pub const R: u32 = 19;
    pub const W: u32 = 17;
    pub const COMMA: u32 = 51;
    pub const D: u32 = 32;
    pub const F: u32 = 33;
    pub const L: u32 = 38;
    pub const N: u32 = 49;
    pub const X: u32 = 45;
    pub const Y: u32 = 21;
    pub const KEY_A: u32 = 30;
    pub const V: u32 = 47;
    pub const Z: u32 = 44;
    pub const G: u32 = 34;
    pub const O: u32 = 24;
    pub const P: u32 = 25;
    pub const H: u32 = 35;
    pub const MINUS: u32 = 12;
    pub const EQUAL: u32 = 13;
    pub const ZERO: u32 = 11;
    pub const HOME: u32 = 102;
    pub const UP: u32 = 103;
    pub const LEFT: u32 = 105;
    pub const RIGHT: u32 = 106;
    pub const PAGEUP: u32 = 104;
    pub const END: u32 = 107;
    pub const DOWN: u32 = 108;
    pub const PAGEDOWN: u32 = 109;
    pub const INSERT: u32 = 110;
}

/// The key that types `ch` on a US layout, and whether with Shift.
pub fn keycode(ch: char) -> Option<(u32, bool)> {
    const ROWS: [(&str, &str, u32); 4] =
        [("1234567890-=", "!@#$%^&*()_+", 2), ("qwertyuiop[]", "QWERTYUIOP{}", 16), ("asdfghjkl;'`", "ASDFGHJKL:\"~", 30), ("\\zxcvbnm,./", "|ZXCVBNM<>?", 43)];
    match ch {
        ' ' => return Some((57, false)),
        '\n' => return Some((key::ENTER, false)),
        '\t' => return Some((key::TAB, false)),
        _ => {}
    }
    ROWS.iter().find_map(|(plain, shifted, first)| {
        plain
            .chars()
            .position(|c| c == ch)
            .map(|i| (first + i as u32, false))
            .or_else(|| shifted.chars().position(|c| c == ch).map(|i| (first + i as u32, true)))
    })
}
