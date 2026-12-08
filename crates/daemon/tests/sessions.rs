//! The daemon run as it is: sessions made, shown, left and taken up again. The shell is sh, on
//! Windows cmd (PowerShell where its integration is what is tried), each with the prompt `$ `.

use std::{
    path::PathBuf,
    process::{Child, Command},
    time::{Duration, Instant},
};

use subline_terminal_proto::{self as proto, Act, Notice, Request, Screen, SessionInfo, Size, Stream};
use subline_terminal_testkit::{reinstall, remove, scratch, wait};

const SIZE: Size = Size { cols: 80, rows: 24, cell_width: 10, cell_height: 20 };

#[cfg(unix)]
const SHELL: &str = "/bin/sh";
#[cfg(unix)]
const PROMPT: (&str, &str) = ("PS1", "$ ");

#[cfg(windows)]
fn system(program: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").expect("SystemRoot")).join("System32").join(program)
}
#[cfg(windows)]
const PROMPT: (&str, &str) = ("PROMPT", "$$$S");

/// A line typed into the shell: sh's, or cmd's on Windows.
fn line(unix: &str, windows: &str) -> Vec<u8> {
    if cfg!(windows) { format!("{windows}\r") } else { format!("{unix}\n") }.into_bytes()
}

/// A line that has the shell print `format` (printf's escapes): printf, or on Windows cmd's
/// `type` of a file with those bytes.
fn printf(daemon: &Daemon, format: &str) -> Vec<u8> {
    if !cfg!(windows) {
        return format!("printf '{format}'\n").into_bytes();
    }
    let bytes = format
        .replace("\\033", "\x1b")
        .replace("\\e", "\x1b")
        .replace("\\007", "\x07")
        .replace("\\a", "\x07")
        .replace("\\r", "\r")
        .replace("\\n", "\n")
        .replace("\\\\", "\\");
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let file = daemon.dir.join(format!("printed-{}", NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    std::fs::write(&file, bytes).unwrap();
    format!("type \"{}\"\r", file.display()).into_bytes()
}

struct Daemon {
    child: Child,
    dir: PathBuf,
}

impl Daemon {
    fn start(name: &str) -> Self {
        Self::start_program(name, env!("CARGO_BIN_EXE_subline-terminald").as_ref())
    }

    fn start_program(name: &str, program: &std::path::Path) -> Self {
        let dir = scratch(&format!("subline-terminal-{name}"));
        #[cfg(unix)]
        let shell = PathBuf::from(SHELL);
        #[cfg(windows)]
        let shell = system("cmd.exe");
        let child = Command::new(program)
            .env("SUBLINE_TERMINAL_SOCKET", dir.join("sock"))
            .env("SHELL", shell)
            .env("HOME", &dir)
            .env(PROMPT.0, PROMPT.1)
            .env("FROM_DAEMON", "leaked")
            .spawn()
            .unwrap();
        let daemon = Self { child, dir };
        wait("the socket", || daemon.dir.join("sock").exists().then_some(()));
        daemon
    }

    fn client(&self) -> Client {
        let client = self.client_of_any_version();
        assert!(matches!(client.notices.last(), Some(Notice::Hello { version, .. }) if *version == proto::VERSION), "{:?}", client.notices.last());
        client
    }

    /// A client of a daemon of whatever protocol: of an older one, it says only what that one
    /// knows too.
    fn client_of_any_version(&self) -> Client {
        // The socket file is there between bind and listen.
        let mut stream = wait("the daemon listening", || Stream::connect(self.dir.join("sock")).ok());
        stream.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        proto::write(&mut stream, &Request::Hello { version: proto::VERSION }).unwrap();
        let mut client = Client { stream, screen: None, notices: Vec::new() };
        client.until("hello", |n| matches!(n, Notice::Hello { .. }).then_some(()));
        client
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        // A Windows daemon killed leaves its sessions' programs running: they are ended first.
        #[cfg(windows)]
        if let Ok(mut c) = Stream::connect(self.dir.join("sock")) {
            let _ = c.set_read_timeout(Some(Duration::from_secs(2)));
            let _ = proto::write(&mut c, &Request::List);
            while let Ok(Some(n)) = proto::read::<Notice>(&mut c) {
                if let Notice::Sessions(list) = n {
                    for s in list {
                        let _ = proto::write(&mut c, &Request::Kill { name: s.name });
                    }
                    break;
                }
            }
            // Their consoles close as the readers go.
            std::thread::sleep(Duration::from_millis(300));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        remove(&self.dir);
    }
}

struct Client {
    stream: Stream,
    screen: Option<Screen>,
    notices: Vec<Notice>,
}

impl Client {
    fn send(&mut self, request: Request) {
        proto::write(&mut self.stream, &request).unwrap();
    }

    /// Reads notices until `f` finds what it waits for in one of them.
    fn until<T>(&mut self, what: &str, mut f: impl FnMut(&Notice) -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match proto::read::<Notice>(&mut self.stream) {
                Ok(Some(n)) => {
                    let n = match n {
                        Notice::Rows(rows) => {
                            let mut screen = self.screen.clone().expect("rows of a screen sent before");
                            assert!(screen.apply(rows), "rows that fit");
                            Notice::Screen(screen)
                        }
                        n => n,
                    };
                    if let Notice::Screen(s) = &n {
                        self.screen = Some(s.clone());
                    }
                    let found = f(&n);
                    self.notices.push(n);
                    if let Some(v) = found {
                        return v;
                    }
                }
                Ok(None) => panic!("the daemon hung up waiting for {what}"),
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                Err(e) => panic!("{e} waiting for {what}"),
            }
            assert!(Instant::now() < deadline, "timed out waiting for {what}; last screen {:?}", self.screen.as_ref().map(Screen::text));
        }
    }

    fn until_text(&mut self, text: &str) {
        self.until(text, |n| match n {
            Notice::Screen(s) => s.text().iter().any(|l| l.contains(text)).then_some(()),
            _ => None,
        });
    }

    fn sessions(&mut self) -> Vec<SessionInfo> {
        self.send(Request::List);
        self.until("the list", |n| match n {
            Notice::Sessions(s) => Some(s.clone()),
            _ => None,
        })
    }
}

#[test]
fn a_session_outlives_its_window_and_shows_the_same_screen_again() {
    let daemon = Daemon::start("outlive");
    let mut a = daemon.client();
    a.send(Request::New { name: Some("work".into()), size: SIZE, cwd: None });
    a.until("attached", |n| matches!(n, Notice::Attached { name } if name == "work").then_some(()));
    a.send(Request::Input(line("echo hello-$((6*7))", "echo hello-4^2")));
    a.until_text("hello-42");
    drop(a);

    let mut b = daemon.client();
    let list = b.sessions();
    assert_eq!(list.len(), 1);
    assert_eq!((list[0].name.as_str(), list[0].attached, list[0].ended), ("work", 0, None));
    b.send(Request::Attach { name: "work".into(), size: SIZE });
    b.until_text("hello-42");
    b.send(Request::Input(line("echo again", "echo again")));
    b.until_text("again");
}

#[test]
fn names_stay_unique_and_sessions_end() {
    let daemon = Daemon::start("names");
    let mut a = daemon.client();
    for _ in 0..2 {
        a.send(Request::New { name: Some("x".into()), size: SIZE, cwd: None });
        a.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    }
    a.send(Request::New { name: None, size: SIZE, cwd: None });
    a.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    let names: Vec<String> = a.sessions().into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["x", "x-1", "1"]);

    a.send(Request::Input(line("exit 3", "exit 3")));
    a.until("the exit", |n| matches!(n, Notice::Exited { code: Some(3) }).then_some(()));
    let ended = a.sessions().into_iter().find(|s| s.name == "1").unwrap().ended;
    assert_eq!(ended, Some(Some(3)), "an ended session stays listed with its code");

    a.send(Request::Kill { name: "x".into() });
    a.send(Request::Rename { from: "x-1".into(), to: "main".into() });
    let names: Vec<String> = a.sessions().into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["main", "1"]);
}

#[test]
fn a_window_that_comes_to_a_session_gets_its_title() {
    let daemon = Daemon::start("title");
    let mut a = attached(&daemon, "titled");
    a.send(Request::Input(printf(&daemon, "\\033]2;the-title\\007")));
    a.until("the title", |n| matches!(n, Notice::Title(t) if t == "the-title").then_some(()));
    let mut b = attached(&daemon, "other");
    b.send(Request::Attach { name: "titled".into(), size: SIZE });
    b.until("its title", |n| matches!(n, Notice::Title(t) if t == "the-title").then_some(()));
}

#[cfg(unix)]
#[test]
fn an_ended_program_leaves_the_mouse_to_the_window() {
    let daemon = Daemon::start("ended-mouse");
    let mut a = daemon.client();
    let command = ["sh", "-c", "printf '\\033[?1002h\\033[?1006h\\033[?2004hgone'; exit 0"].map(String::from).to_vec();
    a.send(Request::Run { name: None, size: SIZE, cwd: None, command });
    a.until("the exit", |n| matches!(n, Notice::Exited { code: Some(0) }).then_some(()));
    a.send(Request::Attach { name: "sh".into(), size: SIZE });
    let modes = a.until("the screen", |n| match n {
        Notice::Screen(s) if s.text().iter().any(|l| l.contains("gone")) => Some(s.modes),
        _ => None,
    });
    assert!(!modes.mouse && !modes.bracketed_paste, "{modes:?}");
}

/// Context switches of all of `pid`'s threads, and the CPU it took in clock ticks.
#[cfg(target_os = "linux")]
fn woken(pid: u32) -> (u64, u64) {
    let mut switches = 0;
    for task in std::fs::read_dir(format!("/proc/{pid}/task")).unwrap().flatten() {
        let status = std::fs::read_to_string(task.path().join("status")).unwrap_or_default();
        switches += status
            .lines()
            .filter(|l| l.starts_with("voluntary_ctxt_switches") || l.starts_with("nonvoluntary_ctxt_switches"))
            .filter_map(|l| l.split_whitespace().last()?.parse::<u64>().ok())
            .sum::<u64>();
    }
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let fields: Vec<&str> = stat[stat.rfind(')').unwrap() + 2..].split_whitespace().collect();
    (switches, fields[11].parse::<u64>().unwrap() + fields[12].parse::<u64>().unwrap())
}

#[cfg(target_os = "linux")]
#[test]
fn a_daemon_with_nothing_to_do_sleeps() {
    let daemon = Daemon::start("idle");
    let _a = attached(&daemon, "idle");
    std::thread::sleep(Duration::from_secs(2));
    let before = woken(daemon.child.id());
    std::thread::sleep(Duration::from_secs(3));
    let after = woken(daemon.child.id());
    // A thread that ended takes its switches with it: not below none.
    let (woke, ticks) = (after.0.saturating_sub(before.0), after.1 - before.1);
    assert!(woke <= 10 && ticks <= 5, "woken {woke} times, {ticks} ticks of CPU in 3 s");
}

#[cfg(unix)]
#[test]
fn the_prompt_after_a_killed_program_turns_off_what_it_left_on() {
    let daemon = Daemon::start("left-on");
    let mut a = daemon.client();
    a.send(Request::Environment(bash_env(&daemon, &[])));
    a.send(Request::New { name: Some("b".into()), size: SIZE, cwd: None });
    a.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    a.until_text("$");
    a.send(Request::Input(b"printf '\\033[?1002h\\033[?1006h\\033[>1u'; sleep 30\n".to_vec()));
    a.until("the modes on", |n| matches!(n, Notice::Screen(s) if s.modes.mouse && s.modes.kitty != 0).then_some(()));
    a.send(Request::Input(b"\x03".to_vec()));
    a.until("the modes off at the prompt", |n| matches!(n, Notice::Screen(s) if !s.modes.mouse && s.modes.kitty == 0).then_some(()));
}

#[cfg(unix)]
#[test]
fn ending_a_session_ends_a_program_that_ignores_the_hang_up() {
    let daemon = Daemon::start("kill");
    let mut a = attached(&daemon, "x");
    let pid_file = daemon.dir.join("pid");
    a.send(Request::Input(format!("bash -c 'trap \"\" HUP; echo $$ > {}; exec sleep 30'\n", pid_file.display()).into_bytes()));
    let pid = wait("the program's pid", || std::fs::read_to_string(&pid_file).ok().and_then(|p| p.trim().parse::<i32>().ok()));
    a.send(Request::Kill { name: "x".into() });
    let alive = |pid: i32| Command::new("kill").args(["-0", &pid.to_string()]).stderr(std::process::Stdio::null()).status().unwrap().success();
    wait("the program to end", || (!alive(pid)).then_some(()));
}

#[test]
fn a_session_runs_a_program_of_its_own_named_after_it() {
    let daemon = Daemon::start("run");
    let mut a = daemon.client();
    #[cfg(unix)]
    let (command, sleep, named) =
        (["sh", "-c", "printf 'ran-%s\\n' \"$0\"; exit 4", "here"].map(String::from).to_vec(), vec!["/bin/sh".into(), "-c".into(), "sleep 30".into()], "sh");
    #[cfg(windows)]
    let (command, sleep, named) = (
        ["cmd", "/c", "echo ran-here& exit 4"].map(String::from).to_vec(),
        vec![system("cmd.exe").display().to_string(), "/c".into(), "ping -n 30 127.0.0.1 >nul".into()],
        "cmd",
    );
    a.send(Request::Run { name: None, size: SIZE, cwd: None, command: command.clone() });
    a.until("attached", |n| matches!(n, Notice::Attached { name } if name == named).then_some(()));
    let (mut shown, mut exited) = (false, false);
    a.until("the output and the exit", |n| {
        shown |= matches!(n, Notice::Screen(s) if s.text().iter().any(|l| l == "ran-here"));
        exited |= matches!(n, Notice::Exited { code: Some(4) });
        (shown && exited).then_some(())
    });

    a.send(Request::Run { name: None, size: SIZE, cwd: None, command: sleep });
    a.until("attached", |n| matches!(n, Notice::Attached { name } if *name == format!("{named}-1")).then_some(()));
    a.send(Request::Run { name: None, size: SIZE, cwd: None, command: Vec::new() });
    a.until("the error", |n| matches!(n, Notice::Error(_)).then_some(()));
    a.send(Request::Run { name: None, size: SIZE, cwd: None, command: vec!["/nowhere/at-all".into()] });
    a.until("the error", |n| matches!(n, Notice::Error(e) if e.contains("at-all")).then_some(()));
    let names: Vec<String> = a.sessions().into_iter().map(|s| s.name).collect();
    assert_eq!(names, [named.to_owned(), format!("{named}-1")], "a program that did not start leaves no session");
}

fn hundred() -> Vec<u8> {
    line("for i in $(seq 1 100); do echo line-$i; done", "for /l %i in (1,1,100) do @echo line-%i")
}

#[test]
fn a_client_scrolls_through_history_on_its_own() {
    let daemon = Daemon::start("scroll");
    let mut a = daemon.client();
    a.send(Request::New { name: None, size: SIZE, cwd: None });
    a.send(Request::Input(hundred()));
    a.until_text("line-100");
    a.send(Request::Scroll { offset: 60, above: 0 });
    a.until("history", |n| match n {
        Notice::Screen(s) if s.offset == 60 => Some(()),
        _ => None,
    });
    let text = a.screen.as_ref().unwrap().text();
    assert!(text.iter().any(|l| l == "line-30"), "{text:?}");
    assert!(!a.screen.as_ref().unwrap().cursor.visible, "the cursor is below what is shown");
}

#[test]
fn a_client_starts_the_daemon_which_stays() {
    let dir = scratch("subline-terminal-start");
    let sock = dir.join("sock");
    // SAFETY: this test alone reads these, before any thread of its own starts.
    unsafe {
        std::env::set_var("SUBLINE_TERMINAL_SOCKET", &sock);
        std::env::set_var("SUBLINE_TERMINALD", env!("CARGO_BIN_EXE_subline-terminald"));
    }
    let first = proto::connect_or_start().expect("started and answered");
    drop(first);
    proto::connect().expect("still there after its client went");
    #[cfg(unix)]
    a_window_finds_the_client_of_a_daemon_installed_elsewhere(&dir);
    #[cfg(windows)]
    a_newer_daemon_starts_where_none_runs(&dir);
    end_daemons_on(&sock);
    remove(&dir);
}

/// Upgraded to a build in a folder of its own (as nix installs each), the daemon is another
/// client's: the one on PATH beside it, which an old window becomes.
#[cfg(unix)]
fn a_window_finds_the_client_of_a_daemon_installed_elsewhere(dir: &std::path::Path) {
    let (old, new) = (dir.join("old/subline-terminal"), dir.join("new"));
    std::fs::create_dir_all(&new).unwrap();
    let path = std::ffi::OsString::from(&new);
    let path = Some(path.as_os_str());
    assert_eq!(proto::client_of_running_daemon(&old, path), None, "no client beside it on PATH");
    let daemon = new.join("subline-terminald");
    for name in ["subline-terminal", "subline-terminald"] {
        reinstall(env!("CARGO_BIN_EXE_subline-terminald").as_ref(), &new.join(name));
    }
    assert_eq!(proto::client_of_running_daemon(&old, path), None, "the daemon running is this client's own");
    let mut stream = proto::Stream::connect(proto::socket_path()).unwrap();
    proto::write(&mut stream, &Request::Upgrade { program: daemon.clone() }).unwrap();
    wait("the daemon to become the other", || {
        let build = proto::hello(proto::Stream::connect(proto::socket_path()).ok()?).ok()?.1;
        (build == proto::stamp(&daemon)).then_some(())
    });
    let client = new.join("subline-terminal").canonicalize().unwrap();
    assert_eq!(proto::client_of_running_daemon(&old, path), Some(client.clone()));
    assert_eq!(proto::client_of_running_daemon(&client, path), None, "that client is this one");
}

#[cfg(unix)]
fn end_daemons_on(sock: &std::path::Path) {
    for pid in daemons_on(sock) {
        let _ = Command::new("kill").arg(pid).status();
    }
}

/// Asked to become another program with no session running, a Windows daemon ends.
#[cfg(windows)]
fn end_daemons_on(sock: &std::path::Path) {
    if let Ok(mut daemon) = Stream::connect(sock) {
        let _ = proto::write(&mut daemon, &Request::Upgrade { program: "elsewhere".into() });
        let _ = proto::read::<Notice>(&mut daemon);
    }
}

/// On Windows (no upgrade): a client of a newer daemon ends the one running when no session runs
/// on it and starts its own; when one runs, it keeps the one running.
#[cfg(windows)]
fn a_newer_daemon_starts_where_none_runs(dir: &std::path::Path) {
    let build = || proto::hello(proto::Stream::connect(proto::socket_path()).unwrap()).ok().unwrap().1;
    let newer = dir.join("newer").join("subline-terminald.exe");
    std::fs::create_dir_all(newer.parent().unwrap()).unwrap();
    reinstall(env!("CARGO_BIN_EXE_subline-terminald").as_ref(), &newer);
    assert_ne!(build(), proto::stamp(&newer));
    // SAFETY: as above.
    unsafe { std::env::set_var("SUBLINE_TERMINALD", &newer) };
    let mut a = proto::connect_or_start().expect("the newer one");
    assert_eq!(build(), proto::stamp(&newer), "the older one ended for it");

    proto::write(&mut a, &Request::New { name: Some("busy".into()), size: SIZE, cwd: None }).unwrap();
    while !matches!(proto::read::<Notice>(&mut a).unwrap(), Some(Notice::Attached { .. })) {}
    // SAFETY: as above.
    unsafe { std::env::set_var("SUBLINE_TERMINALD", env!("CARGO_BIN_EXE_subline-terminald")) };
    let b = proto::connect_or_start().expect("the one running, of the same protocol");
    drop(b);
    assert_eq!(build(), proto::stamp(&newer), "kept while a session runs");
    proto::write(&mut a, &Request::Kill { name: "busy".into() }).unwrap();
    while !matches!(proto::read::<Notice>(&mut a).unwrap(), Some(Notice::Exited { .. })) {}
}

#[cfg(target_os = "linux")]
fn daemons_on(sock: &std::path::Path) -> Vec<String> {
    let daemon = |pid: &i32| std::fs::read_to_string(format!("/proc/{pid}/comm")).is_ok_and(|c| c.starts_with("subline-termin"));
    subline_terminal_testkit::processes_with("SUBLINE_TERMINAL_SOCKET", sock).iter().filter(|p| daemon(p)).map(i32::to_string).collect()
}

#[cfg(target_os = "macos")]
fn daemons_on(sock: &std::path::Path) -> Vec<String> {
    let out = Command::new("lsof").arg("-t").arg(sock).output().map(|o| o.stdout).unwrap_or_default();
    String::from_utf8_lossy(&out).lines().map(str::to_owned).collect()
}

#[test]
fn a_view_back_in_the_history_stays_while_output_comes() {
    let daemon = Daemon::start("still");
    let mut a = daemon.client();
    a.send(Request::New { name: None, size: SIZE, cwd: None });
    a.send(Request::Input(hundred()));
    a.until_text("line-100");
    a.send(Request::Scroll { offset: 60, above: 1 });
    a.until("history", |n| matches!(n, Notice::Screen(s) if s.offset == 60).then_some(()));
    let before = a.screen.as_ref().unwrap();
    assert_eq!((before.above, before.rows), (1, SIZE.rows + 1), "a line above the view");
    let seen = before.text();
    a.send(Request::Input(line("seq 1 10", "for /l %i in (1,1,10) do @echo %i")));
    a.until("more output", |n| matches!(n, Notice::Screen(s) if s.offset > 60).then_some(()));
    assert_eq!(a.screen.as_ref().unwrap().text(), seen, "the same lines shown");
}

#[cfg(unix)]
#[test]
fn an_upgrade_keeps_the_sessions_running() {
    let daemon = Daemon::start("upgrade");
    let mut a = daemon.client();
    a.send(Request::New { name: Some("keep".into()), size: SIZE, cwd: None });
    a.send(Request::Input(b"echo before-$$\n".to_vec()));
    // The output's line, not the command's.
    let pid_line = a.until("the echo", |n| match n {
        Notice::Screen(s) => s.text().into_iter().find(|l| l.starts_with("before-")),
        _ => None,
    });
    // Asked to become the program it is, it stays; another install of it, it becomes.
    a.send(Request::Upgrade { program: env!("CARGO_BIN_EXE_subline-terminald").into() });
    a.until("the refusal", |n| matches!(n, Notice::Error(e) if e.starts_with("already running")).then_some(()));
    upgrade(&daemon, &mut a);

    let mut b = daemon.client();
    let list = b.sessions();
    assert_eq!((list.len(), list[0].name.as_str(), list[0].ended), (1, "keep", None));
    b.send(Request::Attach { name: "keep".into(), size: SIZE });
    b.until_text(&pid_line);
    b.send(Request::Input(b"echo after-$$\n".to_vec()));
    b.until_text(&pid_line.replace("before", "after"));
    b.send(Request::Input(b"exit 4\n".to_vec()));
    b.until("the exit", |n| matches!(n, Notice::Exited { code: Some(4) }).then_some(()));
}

/// Has the daemon become another install of itself, which takes the sessions over; `a` asked.
#[cfg(unix)]
fn upgrade(daemon: &Daemon, a: &mut Client) {
    let program = daemon.dir.join("subline-terminald");
    reinstall(env!("CARGO_BIN_EXE_subline-terminald").as_ref(), &program);
    a.send(Request::Upgrade { program });
    wait("the connection to close", || match proto::read::<Notice>(&mut a.stream) {
        Ok(None) => Some(()),
        Err(e) if !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Some(()),
        _ => None,
    });
}

#[cfg(unix)]
#[test]
fn an_upgrade_in_the_middle_of_an_escape_or_a_character_keeps_all_of_it() {
    let daemon = Daemon::start("upgrade-midway");
    let fifo = daemon.dir.join("go");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let mut a = attached(&daemon, "keep");
    // Half a title and half of "é"; the rest once the upgrade is asked for.
    a.send(Request::Input(
        format!(
            "printf 'mark%s\\n' ed; printf '\\033]2;ti\\303'; read x < {0}; sleep 0.05; printf '\\251tle\\007'; printf '%s%s\\n' -af ter\n",
            fifo.display()
        )
        .into_bytes(),
    ));
    a.until_text("marked");
    std::thread::sleep(Duration::from_millis(200));
    let program = daemon.dir.join("subline-terminald");
    reinstall(env!("CARGO_BIN_EXE_subline-terminald").as_ref(), &program);
    a.send(Request::Upgrade { program });
    std::fs::write(&fifo, "x\n").unwrap();
    wait("the connection to close", || match proto::read::<Notice>(&mut a.stream) {
        Ok(None) => Some(()),
        Err(e) if !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Some(()),
        _ => None,
    });
    let mut b = daemon.client();
    b.send(Request::Attach { name: "keep".into(), size: SIZE });
    b.until_text("-after");
    let screen = b.screen.as_ref().unwrap().text();
    assert!(screen.iter().any(|l| l.trim_end() == "-after"), "no rest of the escape as text: {screen:?}");
    assert_eq!(b.sessions()[0].title, "ti\u{e9}tle");
}

#[cfg(unix)]
#[test]
fn a_session_made_after_an_upgrade_has_no_other_sessions_terminal() {
    let daemon = Daemon::start("upgrade-fds");
    let mut a = attached(&daemon, "kept");
    upgrade(&daemon, &mut a);
    let mut b = attached(&daemon, "made");
    b.send(Request::Input(b"for f in 3 4 5 6 7 8 9; do if (: <&$f) 2>/dev/null; then printf 'has%s\\n' -$f; fi; done; printf 'all%s\\n' -told\n".to_vec()));
    b.until_text("all-told");
    let screen = b.screen.as_ref().unwrap().text();
    assert!(!screen.iter().any(|l| l.starts_with("has-")), "{screen:?}");
}

#[cfg(unix)]
#[test]
fn an_upgrade_that_fails_leaves_the_sessions_as_they_were() {
    let daemon = Daemon::start("upgrade-fails");
    let mut ended = attached(&daemon, "ended");
    ended.send(Request::Input(b"exit\n".to_vec()));
    ended.until("the exit", |n| matches!(n, Notice::Exited { .. }).then_some(()));
    let mut a = attached(&daemon, "a");
    let mut b = attached(&daemon, "b");
    a.send(Request::Upgrade { program: daemon.dir.join("nothing-here") });
    a.until("the refusal", |n| matches!(n, Notice::Error(e) if e.starts_with("could not become")).then_some(()));
    for (c, word) in [(&mut a, "one"), (&mut b, "two")] {
        c.send(Request::Input(format!("printf 'still-%s\\n' {word}\n").into_bytes()));
        c.until_text(&format!("still-{word}"));
    }
}

/// A session in the middle of an escape: its reader waits for the rest when told to stop.
#[cfg(unix)]
fn mid_escape(daemon: &Daemon) -> Client {
    let mut c = attached(daemon, "mid");
    c.send(Request::Input(b"printf 'mar%s\\033]2;half' ked; sleep 60\n".to_vec()));
    c.until_text("marked");
    std::thread::sleep(Duration::from_millis(200));
    c
}

/// `program` ends with 3 while the upgrade to `to` waits for another session's escape.
#[cfg(unix)]
fn ends_as_the_readers_stop(daemon: &Daemon, to: PathBuf) {
    let mut a = mid_escape(daemon);
    let fifo = daemon.dir.join("go");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let mut b = daemon.client();
    let command = ["sh".into(), "-c".into(), format!("read x < {}; exit 3", fifo.display())].to_vec();
    b.send(Request::Run { name: Some("b".into()), size: SIZE, cwd: None, command });
    b.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    std::thread::sleep(Duration::from_millis(300));
    a.send(Request::Upgrade { program: to });
    std::thread::sleep(Duration::from_millis(60));
    std::fs::write(&fifo, "x\n").unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let mut c = daemon.client();
    wait("its status", || c.sessions().iter().any(|s| s.name == "b" && s.ended == Some(Some(3))).then_some(()));
}

#[cfg(unix)]
#[test]
fn a_program_that_ends_as_the_readers_stop_ends_with_its_status() {
    let daemon = Daemon::start("upgrade-end");
    let program = daemon.dir.join("subline-terminald");
    reinstall(env!("CARGO_BIN_EXE_subline-terminald").as_ref(), &program);
    ends_as_the_readers_stop(&daemon, program);
    let daemon = Daemon::start("upgrade-end-fails");
    ends_as_the_readers_stop(&daemon, daemon.dir.join("nothing-here"));
}

#[cfg(unix)]
#[test]
fn each_client_that_asks_for_an_upgrade_that_fails_is_told() {
    let daemon = Daemon::start("upgrade-two");
    let mut a = mid_escape(&daemon);
    let mut b = daemon.client();
    for c in [&mut a, &mut b] {
        c.send(Request::Upgrade { program: daemon.dir.join("nothing-here") });
    }
    for c in [&mut a, &mut b] {
        c.until("the refusal", |n| matches!(n, Notice::Error(_)).then_some(()));
    }
}

#[cfg(unix)]
#[test]
fn an_upgrade_does_not_wait_behind_a_flood_of_events() {
    let daemon = Daemon::start("upgrade-flood");
    let mut a = attached(&daemon, "calm");
    let mut f = daemon.client();
    f.send(Request::Run {
        name: Some("flood".into()),
        size: SIZE,
        cwd: None,
        command: ["sh", "-c", "exec yes \"$(printf '\\007\\007\\007\\007\\007\\007\\007\\007')\""].map(String::from).to_vec(),
    });
    f.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    f.send(Request::Detach);
    std::thread::sleep(Duration::from_millis(1500));
    let started = Instant::now();
    upgrade(&daemon, &mut a);
    assert!(started.elapsed() < Duration::from_secs(4), "{:?}", started.elapsed());
    let mut c = daemon.client();
    c.send(Request::Kill { name: "flood".into() });
    assert_eq!(c.sessions().len(), 1);
}

#[cfg(unix)]
#[test]
fn a_program_that_ends_with_input_unread_is_seen_to_end() {
    let daemon = Daemon::start("unread");
    let mut a = daemon.client();
    let command = ["sh", "-c", "stty raw -echo; echo rdy; sleep 0.6; exit 3"].map(String::from).to_vec();
    a.send(Request::Run { name: None, size: SIZE, cwd: None, command });
    a.until_text("rdy");
    a.send(Request::Input(vec![b'q'; 60000]));
    a.until("the exit", |n| matches!(n, Notice::Exited { code: Some(3) }).then_some(()));
}

/// All of what was typed comes to a program that reads it only after the upgrade to `to`.
#[cfg(unix)]
fn typed_is_read_after(daemon: &Daemon, to: PathBuf) {
    let mut a = attached(daemon, "x");
    let out = daemon.dir.join("out");
    a.send(Request::Input(format!("stty raw -echo; echo rdy-$((1+1)); sleep 1.5; exec cat > {}\n", out.display()).into_bytes()));
    a.until_text("rdy-2");
    a.send(Request::Input(vec![b'q'; 60000]));
    std::thread::sleep(Duration::from_millis(200));
    a.send(Request::Upgrade { program: to });
    wait("all that was typed", || std::fs::metadata(&out).is_ok_and(|m| m.len() == 60000).then_some(()));
    assert!(std::fs::read(&out).unwrap().iter().all(|b| *b == b'q'));
}

#[cfg(unix)]
#[test]
fn what_was_typed_and_not_read_yet_goes_through_an_upgrade() {
    let daemon = Daemon::start("upgrade-typed");
    let program = daemon.dir.join("subline-terminald");
    reinstall(env!("CARGO_BIN_EXE_subline-terminald").as_ref(), &program);
    typed_is_read_after(&daemon, program);
    let daemon = Daemon::start("upgrade-typed-fails");
    typed_is_read_after(&daemon, daemon.dir.join("nothing-here"));
}

#[cfg(unix)]
#[test]
fn a_session_ended_just_before_an_upgrade_is_ended_all_the_same() {
    let daemon = Daemon::start("upgrade-kill");
    let (mut a, mut z) = (attached(&daemon, "x"), attached(&daemon, "z"));
    let pid_file = daemon.dir.join("pid");
    a.send(Request::Input(format!("bash -c 'trap \"\" HUP; echo $$ > {}; exec sleep 30'\n", pid_file.display()).into_bytes()));
    let pid = wait("the program's pid", || std::fs::read_to_string(&pid_file).ok().and_then(|p| p.trim().parse::<i32>().ok()));
    z.send(Request::Kill { name: "x".into() });
    upgrade(&daemon, &mut z);
    let alive = || Command::new("kill").args(["-0", &pid.to_string()]).stderr(std::process::Stdio::null()).status().unwrap().success();
    wait("the program to end", || (!alive()).then_some(()));
}

#[cfg(unix)]
#[test]
fn a_program_in_the_shells_own_group_that_ignores_the_hang_up_ends_too() {
    let daemon = Daemon::start("kill-group");
    let mut a = daemon.client();
    let pid_file = daemon.dir.join("pid");
    let script = format!("(trap '' HUP; exec sleep 30) & echo $! > {}; wait", pid_file.display());
    a.send(Request::Run { name: Some("r".into()), size: SIZE, cwd: None, command: ["sh".into(), "-c".into(), script].to_vec() });
    let pid = wait("the program's pid", || std::fs::read_to_string(&pid_file).ok().and_then(|p| p.trim().parse::<i32>().ok()));
    std::thread::sleep(Duration::from_millis(300));
    a.send(Request::Kill { name: "r".into() });
    let alive = || Command::new("kill").args(["-0", &pid.to_string()]).stderr(std::process::Stdio::null()).status().unwrap().success();
    wait("the program to end", || (!alive()).then_some(()));
}

#[cfg(unix)]
#[test]
fn failed_upgrades_leave_no_fds_behind() {
    let daemon = Daemon::start("upgrade-fd-count");
    let mut a = attached(&daemon, "a");
    let mut b = attached(&daemon, "b");
    let count = || {
        let out = Command::new("lsof").args(["-n", "-P", "-p", &daemon.child.id().to_string()]).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).lines().count())
    };
    let Some(before) = count() else {
        eprintln!("skipped: no lsof");
        return;
    };
    for _ in 0..3 {
        a.send(Request::Upgrade { program: daemon.dir.join("nothing-here") });
        a.until("the refusal", |n| matches!(n, Notice::Error(e) if e.starts_with("could not become")).then_some(()));
    }
    b.send(Request::Input(b"echo go-$((1+1))\n".to_vec()));
    b.until_text("go-2");
    assert!(count().unwrap() <= before + 2, "{before} then {:?}", count());
}

/// Where the first wait for the rest runs out: a picture's command cut in two.
#[cfg(unix)]
#[test]
fn an_upgrade_in_the_middle_of_a_picture_keeps_it() {
    let daemon = Daemon::start("upgrade-picture-cut");
    let fifo = daemon.dir.join("go");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let mut a = attached(&daemon, "keep");
    let (head, tail) = RED_GREEN.split_at(4);
    a.send(Request::Input(
        format!(
            "printf 'mark%s\\n' ed; printf '\\033_Ga=T,f=32,s=2,v=1,i=5,c=2,q=2;{head}'; read x < {}; sleep 0.05; printf '{tail}\\033\\\\\\n'\n",
            fifo.display()
        )
        .into_bytes(),
    ));
    a.until_text("marked");
    std::thread::sleep(Duration::from_millis(200));
    let program = daemon.dir.join("subline-terminald");
    reinstall(env!("CARGO_BIN_EXE_subline-terminald").as_ref(), &program);
    a.send(Request::Upgrade { program });
    std::fs::write(&fifo, "x\n").unwrap();
    wait("the connection to close", || match proto::read::<Notice>(&mut a.stream) {
        Ok(None) => Some(()),
        Err(e) if !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Some(()),
        _ => None,
    });
    let mut b = daemon.client();
    b.send(Request::Attach { name: "keep".into(), size: SIZE });
    pictures(&mut b, "the picture", |i| !i.is_empty());
}

#[cfg(unix)]
#[test]
fn after_an_upgrade_the_program_in_front_draws_again() {
    let daemon = Daemon::start("upgrade-redraw");
    let mut a = attached(&daemon, "keep");
    a.send(Request::Input(b"bash -c \"trap 'printf w%sd\\\\\\\\n inche' WINCH; printf 'tr%s\\\\\\\\n' apped; while :; do sleep 0.1; done\"\n".to_vec()));
    a.until_text("trapped");
    upgrade(&daemon, &mut a);
    let mut b = daemon.client();
    b.send(Request::Attach { name: "keep".into(), size: SIZE });
    b.until_text("winched");
}

#[cfg(unix)]
#[test]
fn an_upgrade_draws_what_a_synchronized_update_holds() {
    let daemon = Daemon::start("upgrade-sync");
    let fifo = daemon.dir.join("go");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let mut a = attached(&daemon, "keep");
    a.send(Request::Input(format!("read x < {0}; printf '\\033[?2026hin-%s' sync; sleep 5\n", fifo.display()).into_bytes()));
    std::thread::sleep(Duration::from_millis(200));
    std::fs::write(&fifo, "x\n").unwrap();
    // Before the update's own time runs out.
    std::thread::sleep(Duration::from_millis(30));
    upgrade(&daemon, &mut a);
    let mut b = daemon.client();
    b.send(Request::Attach { name: "keep".into(), size: SIZE });
    b.until_text("in-sync");
}

#[cfg(unix)]
#[test]
fn a_spinner_turning_in_a_title_does_not_send_the_list_again() {
    let daemon = Daemon::start("title-spinner");
    let fifo = daemon.dir.join("never");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let mut a = attached(&daemon, "s");
    let mut watcher = daemon.client();
    watcher.send(Request::Subscribe);
    // The shell waits by itself: a sleep would be another program in front each time, and the
    // list goes again for that.
    let wait = "read -t 0.02 -u 3";
    let spin = format!(
        "exec 3<>{}; for i in 1 2 3 4 5 6 7 8 9 10; do printf '\\033]2;\\342\\227\\220 work\\007'; {wait}; printf '\\033]2;\\342\\227\\221 work\\007'; {wait}; done; printf '\\033]2;over\\007'\n",
        fifo.display()
    );
    a.send(Request::Input(spin.into_bytes()));
    let mut lists = 0;
    watcher.until("the last title", |n| match n {
        Notice::Sessions(list) => {
            lists += usize::from(list[0].title == "work");
            (list[0].title == "over").then_some(())
        }
        _ => None,
    });
    assert!(lists < 8, "{lists} lists for one title");
}

fn layout(names: &[&str], focus: u32) -> proto::Layout {
    use proto::layout::{Dir, Mode, Node};
    let children = names.iter().map(|n| (1000 / names.len() as u16, Node::Pane(n.to_string()))).collect();
    proto::Layout { mode: Mode::MasterStack, root: Node::Split { dir: Dir::Row, children }, focus, zoom: false }
}

impl Client {
    fn take_layouts(&mut self) -> Vec<proto::Layout> {
        self.send(Request::TakeLayouts);
        self.until("the layouts", |n| match n {
            Notice::Layouts(batch) => Some(batch.clone()),
            _ => None,
        })
    }
}

/// Sessions `names` made by `c`, the last attached.
fn made(c: &mut Client, names: &[&str]) {
    for name in names {
        c.send(Request::New { name: Some(name.to_string()), size: SIZE, cwd: None });
        c.until("attached", |n| matches!(n, Notice::Attached { name: made } if made == name).then_some(()));
    }
}

#[test]
fn layouts_kept_are_taken_once_by_one_window_the_newest_first() {
    let daemon = Daemon::start("layouts");
    let mut a = daemon.client();
    made(&mut a, &["a", "b", "c"]);
    a.send(Request::KeepLayouts(vec![layout(&["a", "b"], 1)]));
    a.send(Request::KeepLayouts(vec![layout(&["c", "a"], 0), layout(&["b", "c"], 0)]));
    // Kept by the time the list comes.
    a.sessions();
    let mut b = daemon.client();
    assert_eq!(b.take_layouts(), [layout(&["c", "a"], 0), layout(&["b", "c"], 0)], "the newest batch, as it was kept");
    assert_eq!(a.take_layouts(), [layout(&["a", "b"], 1)], "the one before, to another window");
    assert!(b.take_layouts().is_empty(), "each taken once");
}

#[test]
fn kept_layouts_follow_sessions_renamed_and_removed() {
    let daemon = Daemon::start("layouts-follow");
    let mut a = daemon.client();
    made(&mut a, &["a", "b", "c"]);
    a.send(Request::KeepLayouts(vec![layout(&["a", "b", "c"], 2), layout(&["b", "gone"], 0)]));
    a.send(Request::KeepLayouts(vec![layout(&["c", "b"], 0)]));
    a.send(Request::Rename { from: "a".into(), to: "renamed".into() });
    a.send(Request::Kill { name: "c".into() });
    let batch = a.take_layouts();
    assert_eq!(batch.iter().map(proto::Layout::names).collect::<Vec<_>>(), [["b"]], "c's pane gone");
    let batch = a.take_layouts();
    assert_eq!(
        batch.iter().map(proto::Layout::names).collect::<Vec<_>>(),
        [vec!["renamed", "b"], vec!["b"]],
        "renamed; of a session never there, kept without"
    );
    assert_eq!(batch[0].focus, 1, "the focused pane gone: the nearest");
    a.send(Request::KeepLayouts(vec![layout(&["renamed", "b"], 0)]));
    a.send(Request::Kill { name: "renamed".into() });
    a.send(Request::Kill { name: "b".into() });
    assert!(a.take_layouts().is_empty(), "a batch left without panes goes");
}

#[cfg(unix)]
#[test]
fn kept_layouts_go_over_an_upgrade() {
    let daemon = Daemon::start("layouts-upgrade");
    let mut a = daemon.client();
    made(&mut a, &["a", "b"]);
    a.send(Request::KeepLayouts(vec![layout(&["a", "b"], 1)]));
    a.send(Request::KeepLayouts(vec![layout(&["b", "a"], 0)]));
    upgrade(&daemon, &mut a);
    let mut b = daemon.client();
    assert_eq!(b.take_layouts(), [layout(&["b", "a"], 0)]);
    assert_eq!(b.take_layouts(), [layout(&["a", "b"], 1)]);
    assert!(b.take_layouts().is_empty());
}

/// A daemon of an earlier build (`$OLD_BUILD`: the folder with its subline-terminald) hands its
/// sessions to this one, in the state as that build writes it: one from the first published
/// state on, whose fields this one reads and whose missing ones it takes as their defaults.
#[cfg(unix)]
#[test]
fn an_older_daemon_upgrades_to_this_one_with_no_layouts_kept_and_nothing_beside() {
    let Some(old) = std::env::var_os("OLD_BUILD").map(PathBuf::from) else {
        eprintln!("skipped: no $OLD_BUILD");
        return;
    };
    let daemon = Daemon::start_program("layouts-older", &old.join("subline-terminald"));
    let mut a = daemon.client_of_any_version();
    // Requests every protocol has, in the same places.
    a.send(Request::New { name: Some("kept".into()), size: SIZE, cwd: None });
    a.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    a.send(Request::Input(b"echo from-the-old-$((6*7))\n".to_vec()));
    a.until_text("from-the-old-42");
    upgrade(&daemon, &mut a);
    let mut b = daemon.client();
    let list = b.sessions();
    assert_eq!(list.iter().map(|s| (s.name.as_str(), s.beside)).collect::<Vec<_>>(), [("kept", None)]);
    assert!(b.take_layouts().is_empty());
    b.send(Request::Attach { name: "kept".into(), size: SIZE });
    b.until_text("from-the-old-42");
    b.send(Request::KeepLayouts(vec![layout(&["kept", "kept"], 0)]));
    assert_eq!(b.take_layouts().len(), 1);
}

/// A shell attached as `name`, at its prompt.
fn attached(daemon: &Daemon, name: &str) -> Client {
    let mut c = daemon.client();
    c.send(Request::New { name: Some(name.into()), size: SIZE, cwd: None });
    c.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    c.until_text("$");
    c
}

/// bash reading the terminal's answer to `ask` up to `end`, then printing it visibly.
#[cfg(unix)]
fn answer(ask: &str, end: &str) -> Vec<u8> {
    named("", ask, end)
}

/// As [`answer`], with `name` before what it prints: to tell it from an answer still on the screen.
#[cfg(unix)]
fn named(name: &str, ask: &str, end: &str) -> Vec<u8> {
    format!("bash -c \"printf '{ask}' > /dev/tty; IFS= read -r -s -t 2 -d \\$'{end}' a; printf '{name}<%s>\\n' \\\"\\${{a#?}}\\\"\" | cat -v\n").into_bytes()
}

// On Windows the console answers the questions itself.
#[cfg(unix)]
#[test]
fn programs_asking_for_the_windows_colours_get_them() {
    let daemon = Daemon::start("colours");
    let mut a = attached(&daemon, "c");
    let mut colors = proto::Colors { background: [0x10, 0x20, 0x30], ..proto::Colors::default() };
    colors.named[1] = [0xff, 0, 0];
    a.send(Request::Colors(colors));
    a.send(Request::Input(answer("\\033]11;?\\007", "\\a")));
    a.until_text("<]11;rgb:1010/2020/3030>");
    a.send(Request::Input(answer("\\033]4;1;?\\007", "\\a")));
    a.until_text("<]4;1;rgb:ffff/0000/0000>");
    // A colour the program set itself is the one it hears back.
    a.send(Request::Input(b"printf '\\033]4;1;rgb:00/ff/00\\007'\n".to_vec()));
    a.send(Request::Input(answer("\\033]4;1;?\\007", "\\a")));
    a.until_text("<]4;1;rgb:0000/ffff/0000>");
}

#[cfg(unix)]
#[test]
fn the_cursor_and_the_terminal_answer_when_asked() {
    let daemon = Daemon::start("answers");
    let mut a = attached(&daemon, "q");
    // Put there first: where a shell's echo leaves the cursor differs (dash, or bash as macOS's sh).
    a.send(Request::Input(answer("\\033[2;5H\\033[6n", "R")));
    a.until_text("<[2;5>");
    a.send(Request::Input(answer("\\033[c", "c")));
    a.until_text("<[?6>");
    a.send(Request::Input(answer("\\033[>1u\\033[?u", "u")));
    a.until_text("<[?1>");
}

/// As [`answer`], saying `ready` once it has asked (not so spelt in the line typed, which the
/// screen shows first) and waiting longer for what comes.
#[cfg(unix)]
fn listen(ask: &str, end: &str) -> Vec<u8> {
    format!("bash -c \"printf '{ask}' > /dev/tty; echo rea''dy; IFS= read -r -s -t 10 -d \\$'{end}' a; printf '<%s>\\n' \\\"\\${{a#?}}\\\"\" | cat -v\n")
        .into_bytes()
}

#[cfg(unix)]
#[test]
fn what_the_parser_does_not_know_is_answered_too() {
    let daemon = Daemon::start("asks");
    let mut a = attached(&daemon, "q");
    a.send(Request::Input(answer("\\033[?996n", "n")));
    a.until_text("<[?997;1>");
    a.send(Request::Input(answer("\\033[>q", "\\\\\\\\")));
    a.until_text(&format!("<P>|subline-terminal {}^[>", env!("CARGO_PKG_VERSION")));
    a.send(Request::Input(answer("\\033]7501;?\\033\\\\\\\\", "\\\\\\\\")));
    a.until_text("<]7501;?^[>");
    a.send(Request::Input(answer("\\033[16t", "t")));
    a.until_text(&format!("<[6;{};{}>", SIZE.cell_height, SIZE.cell_width));
    a.send(Request::Input(answer("\\033[4 q\\033P\\$q q\\033\\\\\\\\", "q")));
    a.until_text("<P1$r4 >");
    a.send(Request::Input(answer("\\033P+q524742\\033\\\\\\\\", "\\\\\\\\")));
    a.until_text("<P1+r524742^[>");
}

#[cfg(unix)]
#[test]
fn a_program_that_asked_hears_the_scheme_and_the_size_change() {
    let daemon = Daemon::start("told");
    let mut a = attached(&daemon, "q");
    a.send(Request::Input(listen("\\033[?2031h", "n")));
    a.until_text("ready");
    let light = proto::Colors { background: [0xfa, 0xfa, 0xfa], ..proto::Colors::default() };
    a.send(Request::Colors(light));
    a.until_text("<[?997;2>");
    a.send(Request::Input(named("now", "\\033[?996n", "n")));
    a.until_text("now<[?997;2>");
    // The mode the parser does not know is reported as it is, on or off.
    a.send(Request::Input(answer("\\033[?2031\\$p", "y")));
    a.until_text("<[?2031;1$>");
    a.send(Request::Input(answer("\\033[?2048\\$p", "y")));
    a.until_text("<[?2048;2$>");
    // The size at once when asked for, then whenever it changes.
    a.send(Request::Input(answer("\\033[?2048h", "t")));
    a.until_text(&format!("<[48;{};{};{};{}>", SIZE.rows, SIZE.cols, SIZE.rows * SIZE.cell_height, SIZE.cols * SIZE.cell_width));
    a.send(Request::Input(listen("", "t")));
    a.until_text("ready");
    a.send(Request::Resize(Size { cols: 60, ..SIZE }));
    a.until_text(&format!("<[48;{};60;{};{}>", SIZE.rows, SIZE.rows * SIZE.cell_height, 60 * SIZE.cell_width));
    // A reset takes the modes away.
    a.send(Request::Input(b"printf '\\033[!p'\n".to_vec()));
    a.send(Request::Input(answer("\\033[?2031\\$p", "y")));
    a.until_text("<[?2031;2$>");
}

#[test]
fn a_programs_progress_is_in_the_list_while_it_says() {
    let daemon = Daemon::start("progress");
    let mut watcher = daemon.client();
    watcher.send(Request::Subscribe);
    let mut a = attached(&daemon, "a");
    a.send(Request::Input(printf(&daemon, "\\e]9;4;1;40\\a")));
    let at = proto::Progress { kind: proto::ProgressKind::Normal, percent: 40 };
    watcher.until("the progress", |n| matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.progress == Some(at))).then_some(()));
    a.send(Request::Input(printf(&daemon, "\\e]9;4;0\\a")));
    watcher.until("taken away", |n| matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.name == "a" && s.progress.is_none())).then_some(()));
}

#[test]
fn what_a_program_says_it_is_doing_is_the_sessions_status() {
    let daemon = Daemon::start("said");
    let mut watcher = daemon.client();
    watcher.send(Request::Subscribe);
    let mut a = attached(&daemon, "a");
    let mut says = |a: &mut Client, body: &str, state: Option<proto::Activity>, note: &str| {
        a.send(Request::Input(printf(&daemon, &format!("\\e]7501;{body}\\a"))));
        watcher.until(body, |n| match n {
            Notice::Sessions(s) => {
                s.iter().find(|s| s.name == "a").filter(|s| s.status.as_ref().map(|st| (st.state, st.note.as_str())) == state.map(|st| (st, note))).map(|_| ())
            }
            _ => None,
        });
    };
    says(&mut a, "state=working:msg=YnVpbGRpbmc", Some(proto::Activity::Busy), "building");
    says(&mut a, "state=blocked:kind=permission", Some(proto::Activity::Waiting), "permission");
    says(&mut a, "state=clear", None, "");
    // Finished is told until the session is used again: the typing that says the next thing is that use.
    a.send(Request::Input(printf(&daemon, "\\e]7501;state=done\\a")));
    let mut b = daemon.client();
    b.send(Request::Subscribe);
    b.until("done", |n| {
        matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.status.as_ref().is_some_and(|st| st.state == proto::Activity::Done))).then_some(())
    });
    // Another that says idle (a hook as the turn ends) does not take that away.
    let mut c = daemon.client();
    let id = c.sessions()[0].id;
    c.send(Request::SetStatus { id, status: Some((proto::Activity::Idle, String::new())) });
    assert_eq!(c.sessions()[0].status.as_ref().map(|st| st.state), Some(proto::Activity::Done));
    a.send(Request::Input(b" ".to_vec()));
    b.until("seen", |n| {
        matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.status.as_ref().is_some_and(|st| st.state == proto::Activity::Idle))).then_some(())
    });
}

#[test]
fn the_list_has_a_sessions_last_lines_and_what_its_program_says_they_are() {
    let daemon = Daemon::start("tail");
    let mut a = attached(&daemon, "a");
    let mut b = daemon.client();
    b.send(Request::Subscribe);
    a.send(Request::Input(printf(&daemon, "one\\ntwo\\n")));
    // Told to the subscribers though nothing else about the session changed.
    let shown = |n: &Notice| matches!(n, Notice::Sessions(s) if s[0].tail.iter().any(|l| l == "two")).then_some(());
    b.until("the end of its output", shown);
    let mut c = daemon.client();
    let id = c.sessions()[0].id;
    c.send(Request::Say { id, lines: (1..=6).map(|n| format!("said {n}")).collect() });
    assert_eq!(c.sessions()[0].tail, ["said 3", "said 4", "said 5", "said 6"], "the last of what its program says");
    c.send(Request::Say { id, lines: Vec::new() });
    assert!(c.sessions()[0].tail.iter().any(|l| l == "two"), "its screen's again");
    c.send(Request::Say { id: id + 100, lines: vec!["x".into()] });
    c.until("refused", |n| matches!(n, Notice::Error(_)).then_some(()));
}

#[test]
fn a_session_moves_in_the_list_and_stays_there() {
    let daemon = Daemon::start("move");
    let _held: Vec<_> = ["a", "b", "c"].iter().map(|name| attached(&daemon, name)).collect();
    let mut c = daemon.client();
    let names = |c: &mut Client| c.sessions().iter().map(|s| s.name.clone()).collect::<Vec<_>>();
    let id = |c: &mut Client, name: &str| c.sessions().iter().find(|s| s.name == name).expect("the session").id;
    let (a, b, last) = (id(&mut c, "a"), id(&mut c, "b"), id(&mut c, "c"));
    let mut watching = daemon.client();
    watching.send(Request::Subscribe);
    c.send(Request::Move { id: last, before: Some(a) });
    watching.until("the new order told", |n| matches!(n, Notice::Sessions(s) if s[0].name == "c").then_some(()));
    assert_eq!(names(&mut c), ["c", "a", "b"]);
    c.send(Request::Move { id: last, before: None });
    assert_eq!(names(&mut c), ["a", "b", "c"], "to the end");
    c.send(Request::Move { id: b, before: Some(b) });
    c.until("before itself is refused", |n| matches!(n, Notice::Error(_)).then_some(()));
    c.send(Request::Move { id: b, before: Some(last + 100) });
    c.until("before one not there is refused", |n| matches!(n, Notice::Error(_)).then_some(()));
    assert_eq!(names(&mut c), ["a", "b", "c"]);
    c.send(Request::Move { id: b, before: Some(a) });
    let _late = attached(&daemon, "d");
    assert_eq!(names(&mut c), ["b", "a", "c", "d"], "a new one comes after them all");
}

#[cfg(unix)]
#[test]
fn the_order_sessions_were_moved_to_goes_through_an_upgrade() {
    let daemon = Daemon::start("move-upgrade");
    let _held: Vec<_> = ["a", "b", "c"].iter().map(|name| attached(&daemon, name)).collect();
    let mut c = daemon.client();
    let list = c.sessions();
    c.send(Request::Move { id: list[2].id, before: Some(list[0].id) });
    assert_eq!(c.sessions()[0].name, "c");
    upgrade(&daemon, &mut c);
    let names: Vec<String> = daemon.client().sessions().into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["c", "a", "b"]);
}

#[test]
fn rows_are_read_as_text_with_whether_their_line_goes_on() {
    let daemon = Daemon::start("rows");
    let mut a = attached(&daemon, "a");
    let long = "x".repeat(SIZE.cols as usize + 5);
    a.send(Request::Input(printf(&daemon, &format!("one\\n{long}\\ntwo\\n"))));
    a.until_text("two");
    // The whole screen, from its top row to its bottom one.
    a.send(Request::TextRows { top: SIZE.rows as usize - 1, bottom: 0 });
    let rows = a.until("the rows", |n| if let Notice::TextRows(rows) = n { Some(rows.clone()) } else { None });
    assert_eq!(rows.len(), SIZE.rows as usize);
    let seen: Vec<(&str, bool)> = rows.iter().map(|(text, on)| (text.trim_end(), *on)).collect();
    let one = seen.iter().position(|row| *row == ("one", false)).expect("the row of one");
    assert_eq!(seen[one + 1..one + 4], [(&long[..SIZE.cols as usize], true), ("xxxxx", false), ("two", false)]);
    a.send(Request::TextRows { top: 100_000, bottom: 99_999 });
    assert!(a.until("rows past the history", |n| if let Notice::TextRows(rows) = n { Some(rows.len()) } else { None }) <= 1);
}

#[test]
fn osc_52_reaches_the_window_and_notifications_too() {
    let daemon = Daemon::start("osc");
    let mut a = attached(&daemon, "o");
    a.send(Request::Input(printf(&daemon, "\\033]52;c;aGVsbG8=\\007")));
    a.until("the clipboard", |n| matches!(n, Notice::Clipboard(t) if t == "hello").then_some(()));
    a.send(Request::Input(printf(&daemon, "\\033]777;notify;Claude;waiting\\033\\\\")));
    a.until("the notification", |n| matches!(n, Notice::Notify { title, body } if title == "Claude" && body == "waiting").then_some(()));
    a.send(Request::Input(printf(&daemon, "\\033]9;done\\007")));
    a.until("iTerm2's", |n| matches!(n, Notice::Notify { title, body } if title.is_empty() && body == "done").then_some(()));
}

#[test]
fn after_the_first_screen_only_changed_rows_go() {
    let daemon = Daemon::start("rows");
    let mut a = attached(&daemon, "r");
    a.send(Request::Input(line("echo one-line", "echo one-line")));
    a.until_text("one-line");
    // Read off the wire, as `until` turns rows into screens.
    let mut b = daemon.client();
    b.send(Request::Attach { name: "r".into(), size: SIZE });
    b.until_text("one-line");
    b.send(Request::Input(line("echo two", "echo two")));
    let mut whole = 0;
    let mut parts = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline && !b.screen.as_ref().is_some_and(|s| s.text().iter().any(|l| l == "two")) {
        match proto::read::<Notice>(&mut b.stream) {
            Ok(Some(Notice::Screen(s))) => {
                whole += 1;
                b.screen = Some(s);
            }
            Ok(Some(Notice::Rows(r))) => {
                parts.push(r.rows.len());
                let mut s = b.screen.clone().unwrap();
                assert!(s.apply(r));
                b.screen = Some(s);
            }
            _ => {}
        }
    }
    assert_eq!(whole, 0, "no whole screens once one was sent");
    assert!(!parts.is_empty() && parts.iter().all(|&n| n <= 4), "a few rows each time: {parts:?}");
}

#[test]
fn unwrapped_lines_are_joined_and_a_view_back_stays_still() {
    let daemon = Daemon::start("unwrap");
    let mut a = attached(&daemon, "u");
    a.send(Request::Unwrap(true));
    let long = "x".repeat(200);
    a.send(Request::Input(line(&format!("printf '%s\\n' {long}; seq 1 60"), &format!("echo {long}& for /l %i in (1,1,60) do @echo %i"))));
    a.until_text("60");
    // cmd leaves a line out before its prompt.
    let offset = if cfg!(windows) { 39 } else { 38 };
    a.send(Request::Scroll { offset, above: 0 });
    let back = a.until("looking back", |n| match n {
        Notice::Screen(s) if s.offset == offset => Some((s.text(), s.cols)),
        _ => None,
    });
    let (back, cols) = back;
    assert!(back.contains(&long) && cols >= 200, "the long line whole: {back:?}");
    a.send(Request::Input(line("seq 100 130", "for /l %i in (100,1,130) do @echo %i")));
    a.until("more output, the view still", |n| match n {
        Notice::Screen(s) if s.offset > offset => {
            assert_eq!(s.text(), back);
            Some(())
        }
        _ => None,
    });
}

#[test]
fn a_session_takes_the_environment_of_the_client_that_starts_it() {
    let daemon = Daemon::start("env");
    let mut a = daemon.client();
    #[cfg(unix)]
    let (env, unset) = (vec![format!("HOME={}", daemon.dir.display()), format!("SHELL={SHELL}"), "PS1=$ ".into(), "FROM_CLIENT=mine".into()], ("", ""));
    // cmd shows a variable it has not as it was written.
    #[cfg(windows)]
    let (env, unset) = (
        vec![
            format!("HOME={}", daemon.dir.display()),
            format!("SHELL={}", system("cmd.exe").display()),
            format!("SystemRoot={}", std::env::var("SystemRoot").unwrap()),
            "PROMPT=$$$S".into(),
            "FROM_CLIENT=mine".into(),
        ],
        ("%FROM_DAEMON%", "%FROM_CLIENT%"),
    );
    a.send(Request::Environment(env.iter().map(|v| v.clone().into_bytes()).collect()));
    a.send(Request::New { name: Some("told".into()), size: SIZE, cwd: None });
    a.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    a.send(Request::Input(line("echo \"<$FROM_DAEMON|$FROM_CLIENT|$TERM_PROGRAM>\"", "echo \"<%FROM_DAEMON%|%FROM_CLIENT%|%TERM_PROGRAM%>\"")));
    a.until_text(&format!("<{}|mine|subline-terminal>", unset.0));
    // A client that tells none: the daemon's own.
    let mut b = daemon.client();
    b.send(Request::New { name: Some("untold".into()), size: SIZE, cwd: None });
    b.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    b.send(Request::Input(line("echo \"<$FROM_DAEMON|$FROM_CLIENT>\"", "echo \"<%FROM_DAEMON%|%FROM_CLIENT%>\"")));
    b.until_text(&format!("<leaked|{}>", unset.1));
}

#[test]
fn a_session_runs_the_shell_the_clients_settings_ask_for_and_not_the_variable() {
    let daemon = Daemon::start("chosen-shell");
    let mut a = daemon.client();
    #[cfg(unix)]
    let (env, shell, typed, unset, own) = (
        vec!["PS1=$ ".to_owned()],
        r#"/bin/sh -c "echo chosen-shell; exec /bin/sh""#.to_owned(),
        "echo \"<$SUBLINE_TERMINAL_SHELL|$MARK>\"",
        "",
        vec![SHELL.to_owned(), "-c".into(), "echo own-program; exec /bin/sh".into()],
    );
    #[cfg(windows)]
    let (env, shell, typed, unset, own) = (
        vec![format!("SystemRoot={}", std::env::var("SystemRoot").unwrap()), "PROMPT=$$$S".into()],
        format!("\"{}\" /d /k echo chosen-shell", system("cmd.exe").display()),
        "echo \"<%SUBLINE_TERMINAL_SHELL%|%MARK%>\"",
        "%SUBLINE_TERMINAL_SHELL%",
        vec![system("cmd.exe").display().to_string(), "/d".into(), "/k".into(), "echo".into(), "own-program".into()],
    );
    let mut env: Vec<Vec<u8>> = env.into_iter().map(String::into_bytes).collect();
    env.push(format!("HOME={}", daemon.dir.display()).into_bytes());
    env.push(b"MARK=told".to_vec());
    env.push(format!("{}={shell}", proto::SHELL_VAR).into_bytes());
    a.send(Request::Environment(env));
    a.send(Request::New { name: Some("chosen".into()), size: SIZE, cwd: None });
    a.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    a.until_text("chosen-shell");
    a.send(Request::Input(line(typed, typed)));
    a.until_text(&format!("<{unset}|told>"));
    #[cfg(unix)]
    {
        a.send(Request::Input(b"echo \"<$SHELL>\"\n".to_vec()));
        a.until_text("</bin/sh>");
    }
    // A program of its own comes before it.
    a.send(Request::Run { name: Some("own".into()), size: SIZE, cwd: None, command: own });
    a.until_text("own-program");
}

/// The bash `PATH` finds.
#[cfg(unix)]
fn path_bash() -> PathBuf {
    std::env::split_paths(&std::env::var("PATH").unwrap_or_default()).map(|d| d.join("bash")).find(|p| p.is_file()).expect("a bash")
}

/// A client environment for a bash session in the daemon's folder: what `PATH` finds bash with.
#[cfg(unix)]
fn bash_env(daemon: &Daemon, more: &[&str]) -> Vec<Vec<u8>> {
    let path = std::env::var("PATH").unwrap_or_default();
    let bash = path_bash();
    let mut env = vec![format!("HOME={}", daemon.dir.display()), format!("SHELL={}", bash.display()), format!("PATH={path}")];
    env.extend(more.iter().map(|v| v.to_string()));
    env.into_iter().map(String::into_bytes).collect()
}

#[cfg(target_os = "macos")]
#[test]
fn on_macos_bash_reads_what_a_login_bash_reads() {
    let daemon = Daemon::start("login");
    std::fs::write(daemon.dir.join(".bash_profile"), "export FROM_PROFILE=profile\nPS1='$ '\n").unwrap();
    std::fs::write(daemon.dir.join(".bashrc"), "export FROM_BASHRC=bashrc\n").unwrap();
    let mut a = daemon.client();
    a.send(Request::Environment(bash_env(&daemon, &[])));
    a.send(Request::New { name: Some("login".into()), size: SIZE, cwd: None });
    a.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    // ~/.bash_profile, as Terminal's login bash; ~/.bashrc only when that reads it; then the
    // terminal's part.
    a.send(Request::Input(b"echo \"<$FROM_PROFILE|$FROM_BASHRC|$(type -t __st_prompt)>\"\n".to_vec()));
    a.until_text("<profile||function>");
}

/// A session `name` of `bash` with `rc` as what it reads first (a login bash on macOS, an
/// interactive one elsewhere), at the prompt `prompt`.
#[cfg(unix)]
fn bash_session(daemon: &Daemon, bash: &str, rc: &str, name: &str, prompt: &str) -> Client {
    std::fs::write(daemon.dir.join(".bash_profile"), rc).unwrap();
    std::fs::write(daemon.dir.join(".bashrc"), rc).unwrap();
    let path = std::env::var("PATH").unwrap_or_default();
    let env = [format!("HOME={}", daemon.dir.display()), format!("SHELL={bash}"), format!("PATH={path}")];
    let mut c = daemon.client();
    c.send(Request::Environment(env.into_iter().map(String::into_bytes).collect()));
    c.send(Request::New { name: Some(name.into()), size: SIZE, cwd: None });
    c.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    c.until_text(prompt);
    c
}

#[cfg(target_os = "macos")]
#[test]
fn an_old_bash_has_its_prompts_marked_and_runs_nothing_half_typed() {
    let daemon = Daemon::start("bash3");
    let mut a = bash_session(&daemon, "/bin/bash", "PS1='$ '\n", "old", "$");
    a.send(Request::Input(b"echo half".to_vec()));
    a.until_text("echo half");
    // Its prompt says it cannot draw it again: nothing is sent to it.
    a.send(Request::RedrawPrompts);
    let redrawn = a.until("what was drawn again", |n| match n {
        Notice::Redrawn(r) => Some(r.clone()),
        _ => None,
    });
    assert!(redrawn.next.contains(&"old".to_owned()) && redrawn.now.is_empty(), "{redrawn:?}");
    a.send(Request::Input(b"-$((1+1))\n".to_vec()));
    a.until_text("half-2");
    let screen = a.screen.as_ref().unwrap().text();
    assert!(!screen.iter().any(|l| l.contains("57400") || l.contains("bad substitution")), "{screen:?}");
}

#[cfg(target_os = "macos")]
#[test]
fn an_old_bashs_prompt_hook_may_end_in_a_semicolon_or_a_comment() {
    for (i, hook) in ["hook=$((hook+1));", "hook=$((hook+1)) # a comment", "hook=$((hook+1))\n"].iter().enumerate() {
        let daemon = Daemon::start(&format!("bash3-hook-{i}"));
        let mut a = bash_session(&daemon, "/bin/bash", &format!("PS1='$ '\nPROMPT_COMMAND='{hook}'\n"), "b", "$");
        a.send(Request::Input(b"echo \"ran-$hook-${PS1:0:2}\"\n".to_vec()));
        a.until("the hook run, and the prompt ours", |n| match n {
            Notice::Screen(s) => s.text().iter().any(|l| l.starts_with("ran-") && l.contains("\\[") && !l.starts_with("ran--")).then_some(()),
            _ => None,
        });
        let screen = a.screen.as_ref().unwrap().text();
        assert!(!screen.iter().any(|l| l.contains("syntax error")), "{screen:?}");
    }
}

#[cfg(unix)]
#[test]
fn the_users_prompt_hooks_in_an_array_run_before_the_prompt_is_marked() {
    let version = Command::new(path_bash()).args(["-c", "echo $((BASH_VERSINFO[0] * 100 + BASH_VERSINFO[1]))"]).output().unwrap();
    if String::from_utf8_lossy(&version.stdout).trim().parse::<u32>().unwrap_or(0) < 501 {
        eprintln!("skipped: the bash on PATH has no array of prompt hooks");
        return;
    }
    let daemon = Daemon::start("hooks");
    drop(bash_session(&daemon, &path_bash().to_string_lossy(), "PS1='$ '\nPROMPT_COMMAND=(: 'PS1=\"user> \"')\n", "b", "user>"));
    let mut o = Outside::attach(&daemon, "b", SIZE, None);
    o.client.send(Request::Input(b"\n".to_vec()));
    let deadline = Instant::now() + Duration::from_secs(10);
    let marked = b"\x1b]133;A;redo\x07user> ";
    while !o.bytes.windows(marked.len()).any(|w| w == marked) {
        assert!(Instant::now() < deadline, "the prompt marked around the user's: {:?}", String::from_utf8_lossy(&o.bytes));
        o.take(Duration::from_millis(50));
    }
}

#[cfg(unix)]
#[test]
fn a_session_does_not_take_over_the_run_of_the_claude_code_it_was_started_from() {
    let daemon = Daemon::start("run-vars");
    let mut a = daemon.client();
    let run: Vec<String> = proto::RUN_VARS.iter().map(|v| format!("{v}=1")).collect();
    let mut vars: Vec<&str> = run.iter().map(String::as_str).collect();
    vars.push("CLAUDE_CODE_USE_BEDROCK=1");
    a.send(Request::Environment(bash_env(&daemon, &vars)));
    a.send(Request::New { name: Some("c".into()), size: SIZE, cwd: None });
    a.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    let taken: String = proto::RUN_VARS.iter().map(|v| format!("${{{v}}}")).collect();
    a.send(Request::Input(format!("echo \"<{taken}|$CLAUDE_CODE_USE_BEDROCK>\"\n").into_bytes()));
    a.until_text("<|1>");
}

#[cfg(target_os = "macos")]
#[test]
fn on_macos_a_session_has_a_utf8_locale_and_not_the_apps_variables() {
    let daemon = Daemon::start("locale");
    let mut a = daemon.client();
    a.send(Request::Environment(bash_env(&daemon, &["__CFBundleIdentifier=io.example.app", "XPC_SERVICE_NAME=application.io.example", "XPC_FLAGS=0x0"])));
    a.send(Request::New { name: Some("locale".into()), size: SIZE, cwd: None });
    a.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    a.send(Request::Input(b"echo \"<${LANG##*.}|$__CFBundleIdentifier|$XPC_SERVICE_NAME|$XPC_FLAGS>\"\n".to_vec()));
    a.until_text("<UTF-8|||>");
    // A locale the client has stays.
    let mut b = daemon.client();
    b.send(Request::Environment(bash_env(&daemon, &["LANG=C"])));
    b.send(Request::New { name: Some("c".into()), size: SIZE, cwd: None });
    b.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    b.send(Request::Input(b"echo \"<$LANG>\"\n".to_vec()));
    b.until_text("<C>");
}

#[cfg(unix)]
#[test]
fn a_command_that_ran_a_while_is_told_of_when_it_ends() {
    let daemon = Daemon::start("ended");
    let mut a = daemon.client();
    a.send(Request::Environment(bash_env(&daemon, &[])));
    a.send(Request::New { name: Some("b".into()), size: SIZE, cwd: None });
    a.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    a.send(Request::Input(b"true\nsleep 1.2; false\n".to_vec()));
    let (command, status, ms) = a.until("the end of the long one", |n| match n {
        Notice::CommandEnded { name, command, status, ms } if name == "b" => Some((command.clone(), *status, *ms)),
        _ => None,
    });
    assert_eq!((command.as_str(), status), ("sleep 1.2; false", Some(1)), "not the short one before it");
    assert!((1200..5000).contains(&ms), "{ms}");
    // With no window on the session, whoever listens to the list hears.
    a.send(Request::Detach);
    let mut b = daemon.client();
    b.send(Request::Subscribe);
    b.send(Request::Send { name: "b".into(), bytes: b"sleep 1.1\n".to_vec() });
    b.until("told elsewhere", |n| matches!(n, Notice::CommandEnded { command, .. } if command == "sleep 1.1").then_some(()));
}

#[cfg(unix)]
#[test]
fn a_sessions_commands_and_their_output_are_read_without_attaching() {
    let daemon = Daemon::start("history-of");
    let mut a = daemon.client();
    a.send(Request::Environment(bash_env(&daemon, &[])));
    a.send(Request::New { name: Some("b".into()), size: SIZE, cwd: None });
    a.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    a.send(Request::Detach);
    let mut b = daemon.client();
    b.send(Request::Send { name: "b".into(), bytes: b"echo one; echo two\ntrue\nfalse\n".to_vec() });
    let history = wait("three commands done", || {
        b.send(Request::HistoryOf { name: "b".into() });
        let h = b.until("the history", |n| match n {
            Notice::History(h) => Some(h.clone()),
            _ => None,
        });
        (h.len() == 3 && h.iter().all(|c| c.done)).then_some(h)
    });
    let ended: Vec<_> = history.iter().map(|c| (c.text.as_str(), c.status)).collect();
    assert_eq!(ended, [("false", Some(1)), ("true", Some(0)), ("echo one; echo two", Some(0))], "the newest first");
    let mut output = |below| {
        b.send(Request::CommandOutputOf { name: "b".into(), below });
        b.until("the output", |n| match n {
            Notice::CommandOutput(t) => Some(t.clone()),
            _ => None,
        })
    };
    assert_eq!(output(history[2].line), "one\ntwo");
    assert_eq!(output(history[1].line), "", "true's own");
    assert!(!daemon.client().sessions().iter().any(|s| s.attached > 0), "reading attaches nothing");
    b.send(Request::HistoryOf { name: "nothing".into() });
    b.until("no session", |n| matches!(n, Notice::Error(e) if e.contains("nothing")).then_some(()));
}

#[test]
fn a_session_is_peeked_at_without_attaching_and_back_up_its_history() {
    let daemon = Daemon::start("peek");
    let mut a = attached(&daemon, "busy");
    a.send(Request::Input(hundred()));
    a.until_text("line-100");
    let mut b = daemon.client();
    let mut peek = |offset| {
        b.send(Request::Peek { name: "busy".into(), offset, rows: 5 });
        b.until("a peek", |n| match n {
            Notice::Peek { screen, .. } => Some(screen.clone().expect("the session is there")),
            _ => None,
        })
    };
    let now = peek(0);
    // cmd leaves a line out before its prompt, and starts with its banner under an empty row.
    #[cfg(unix)]
    let (last, back_line, first, top_row) = (["line-99", "line-100", "$"], "line-51", ["for i in", "$"], 0);
    #[cfg(windows)]
    let (last, back_line, first, top_row) = (["line-100", "", "$"], "line-52", ["Microsoft Windows"], 1);
    assert_eq!(now.text()[2..], last, "the last lines, not the blank rows under them");
    assert!(now.cursor.visible && now.cursor.row == 4);
    let back = peek(50);
    assert_eq!((back.offset, back.text()[4].as_str()), (50, back_line));
    assert!(!back.cursor.visible);
    let top = peek(10_000);
    assert_eq!((top.offset, top.history), (top.history, top.history), "clamped to the history");
    assert!(first.iter().any(|f| top.text()[top_row].starts_with(f)), "{:?}", top.text());
    assert!(!daemon.client().sessions().iter().any(|s| s.attached > 1), "peeking attaches nothing");
    b.send(Request::Peek { name: "nothing".into(), offset: 0, rows: 5 });
    b.until("no session", |n| matches!(n, Notice::Peek { screen: None, .. }).then_some(()));
}

#[test]
fn a_subscriber_hears_of_every_change_and_of_sessions_no_window_shows() {
    let daemon = Daemon::start("subscribe");
    let mut watcher = daemon.client();
    watcher.send(Request::Subscribe);
    watcher.until("the sessions at once", |n| matches!(n, Notice::Sessions(s) if s.is_empty()).then_some(()));
    let mut a = attached(&daemon, "a");
    watcher.until("a made", |n| matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.name == "a" && s.attached == 1)).then_some(()));
    a.send(Request::Detach);
    watcher.until("a left", |n| matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.name == "a" && s.attached == 0)).then_some(()));
    a.send(Request::Send { name: "a".into(), bytes: line("echo out", "echo out") });
    watcher.until("output no window saw", |n| matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.name == "a" && s.unseen)).then_some(()));
    a.send(Request::Send { name: "a".into(), bytes: printf(&daemon, "\\a\\e]9;done\\a") });
    let (mut bell, mut told) = (false, false);
    watcher.until("the bell kept and told elsewhere", |n| {
        bell |= matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.name == "a" && s.bell));
        told |= matches!(n, Notice::Elsewhere { name, body, .. } if name == "a" && body == "done");
        (bell && told).then_some(())
    });
    a.send(Request::Attach { name: "a".into(), size: SIZE });
    watcher.until("seen and the bell gone once shown", |n| {
        matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.name == "a" && !s.bell && s.attached == 1)).then_some(())
    });
    a.send(Request::Rename { from: "a".into(), to: "b".into() });
    watcher.until("renamed", |n| matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.name == "b")).then_some(()));
    a.send(Request::Kill { name: "b".into() });
    watcher.until("ended", |n| matches!(n, Notice::Sessions(s) if s.is_empty()).then_some(()));
}

fn cols() -> Vec<u8> {
    line("tput cols", "powershell -NoProfile -Command [Console]::WindowWidth")
}

#[test]
fn the_history_has_the_commands_typed_and_how_each_ended() {
    let daemon = Daemon::start("history");
    let mut a = attached(&daemon, "a");
    a.send(Request::Input(printf(
        &daemon,
        "\\e]133;A\\a$ \\e]133;B\\amake\\r\\n\\e]133;C\\aboom\\r\\n\\e]133;D;2\\a\\e]133;A\\a$ \\e]133;B\\als -l\\r\\n\\e]133;C\\a",
    )));
    let history = wait("the history", || {
        a.send(Request::History);
        let h = a.until("the history", |n| match n {
            Notice::History(h) => Some(h.clone()),
            _ => None,
        });
        (h.len() == 2).then_some(h)
    });
    assert_eq!((history[0].text.as_str(), history[0].done), ("ls -l", false), "running: {history:?}");
    assert_eq!((history[1].text.as_str(), history[1].status, history[1].done), ("make", Some(2), true));
    assert!(history[1].ms.is_some() && history[1].line > history[0].line);
}

#[cfg(unix)]
#[test]
fn the_list_tells_the_shells_folder_and_the_program_in_front() {
    let daemon = Daemon::start("front");
    let mut watcher = daemon.client();
    watcher.send(Request::Subscribe);
    let mut a = attached(&daemon, "a");
    let dir = std::fs::canonicalize(std::env::temp_dir()).unwrap();
    a.send(Request::Input(format!("cd {}\n", dir.display()).into_bytes()));
    a.send(Request::Input(b"sh -c 'echo ready; sleep 1; echo again; sleep 5'\n".to_vec()));
    let in_front = watcher.until("sh in front", |n| match n {
        Notice::Sessions(s) => s.iter().find(|s| s.name == "a" && s.program.is_some()).cloned(),
        _ => None,
    });
    // macOS's /bin/sh execs bash.
    assert!(matches!(in_front.program.as_deref(), Some("sh" | "bash" | "sleep")), "{in_front:?}");
    assert_eq!(in_front.cwd.as_deref(), Some(dir.to_str().unwrap()));
    a.send(Request::Input(vec![3]));
    watcher.until("the shell back in front", |n| matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.name == "a" && s.program.is_none())).then_some(()));
}

#[test]
fn the_window_that_used_a_session_last_has_its_size() {
    let daemon = Daemon::start("owner");
    let mut wide = attached(&daemon, "s");
    let small = Size { cols: 40, rows: 12, ..SIZE };
    let mut narrow = daemon.client();
    narrow.send(Request::Attach { name: "s".into(), size: small });
    narrow.until("narrow, attached last", |n| matches!(n, Notice::Screen(s) if s.cols == 40).then_some(()));
    wide.send(Request::Resize(SIZE));
    // Answered after the resize on the same connection: the daemon has it.
    wide.sessions();
    narrow.send(Request::Input(cols()));
    narrow.until("still the narrow window's", |n| match n {
        Notice::Screen(s) => s.text().iter().any(|l| l == "40").then_some(()),
        _ => None,
    });
    wide.send(Request::Focus(true));
    wide.send(Request::Input(cols()));
    wide.until("the wide window's once it has the keys", |n| match n {
        Notice::Screen(s) => s.text().iter().any(|l| l == "80").then_some(()),
        _ => None,
    });
    let used = wide.sessions()[0].used_ms;
    assert!(used > 0);
    wide.send(Request::Detach);
    narrow.until("the one left has its size", |n| matches!(n, Notice::Screen(s) if s.cols == 40).then_some(()));
}

#[cfg(unix)]
#[test]
fn the_program_hears_when_the_windows_showing_it_have_the_keys_and_losing_them_takes_nothing() {
    let daemon = Daemon::start("focus-out");
    let mut wide = attached(&daemon, "s");
    let small = Size { cols: 40, rows: 12, ..SIZE };
    let mut narrow = daemon.client();
    narrow.send(Request::Attach { name: "s".into(), size: small });
    narrow.until("narrow, attached last", |n| matches!(n, Notice::Screen(s) if s.cols == 40).then_some(()));
    narrow.send(Request::Input(b"printf '\\033[?1004hready\\n'; cat -v\n".to_vec()));
    narrow.until_text("ready");
    wide.send(Request::Focus(true));
    wide.until("told focus came, at the wide size", |n| match n {
        Notice::Screen(s) => (s.cols == 80 && s.text().iter().any(|l| l.contains("^[[I"))).then_some(()),
        _ => None,
    });
    // Each answered on its connection before the next is sent: the daemon has it.
    narrow.send(Request::Focus(true));
    narrow.sessions();
    wide.send(Request::Focus(false));
    wide.sessions();
    narrow.send(Request::Focus(false));
    narrow.until("told focus went once no window has the keys", |n| match n {
        Notice::Screen(s) => s.text().iter().any(|l| l.contains("^[[O")).then_some(()),
        _ => None,
    });
    let screen = narrow.screen.as_ref().unwrap();
    assert!(screen.text().iter().any(|l| l == "^[[I^[[O"), "told only of changes: {:?}", screen.text());
    assert_eq!(screen.cols, 40, "the narrow window's, which had the keys last; losing them took nothing");
}

// Windows' console moves what a program printed past the marks it passes on: see PowerShell's below.
#[cfg(unix)]
#[test]
fn clearing_the_history_keeps_the_prompt_at_the_top() {
    let daemon = Daemon::start("clear");
    let mut a = daemon.client();
    a.send(Request::New { name: None, size: SIZE, cwd: None });
    a.send(Request::Input(b"for i in $(seq 1 100); do echo line-$i; done; printf '\\033]133;A\\007kept\\n'\n".to_vec()));
    a.until("history", |n| match n {
        Notice::Screen(s) if s.history > 0 && s.text().iter().any(|l| l == "kept") => Some(()),
        _ => None,
    });
    a.send(Request::ClearHistory);
    a.until("cleared", |n| match n {
        Notice::Screen(s) if s.history == 0 => Some(()),
        _ => None,
    });
    let text = a.screen.as_ref().unwrap().text();
    assert_eq!(text[0], "kept", "{text:?}");
    assert_eq!(text[1], "$", "{text:?}");
    assert!(text[2..].iter().all(|l| l.is_empty()), "{text:?}");
    a.send(Request::Input(b"echo after\n".to_vec()));
    a.until_text("after");
}

#[test]
fn without_a_prompt_clearing_the_history_keeps_the_cursors_line() {
    let daemon = Daemon::start("clear-plain");
    let mut a = daemon.client();
    a.send(Request::New { name: None, size: SIZE, cwd: None });
    a.send(Request::Input(hundred()));
    a.until_text("line-100");
    a.send(Request::ClearHistory);
    a.until("cleared", |n| match n {
        Notice::Screen(s) if s.history == 0 => Some(()),
        _ => None,
    });
    let text = a.screen.as_ref().unwrap().text();
    assert_eq!(text[0], "$", "{text:?}");
    assert!(text[1..].iter().all(|l| l.is_empty()), "{text:?}");
}

/// A PowerShell session in `cwd` (the user's profile read, as it always is), at its prompt.
#[cfg(windows)]
fn powershell(daemon: &Daemon, name: &str, cwd: &std::path::Path) -> Client {
    let mut c = daemon.client();
    let mut env: Vec<Vec<u8>> =
        std::env::vars_os().filter(|(k, _)| k != "SHELL").map(|(k, v)| [proto::os_bytes(&k), b"=".to_vec(), proto::os_bytes(&v)].concat()).collect();
    env.push(format!("SHELL={}", system(r"WindowsPowerShell\v1.0\powershell.exe").display()).into_bytes());
    c.send(Request::Environment(env));
    c.send(Request::New { name: Some(name.into()), size: SIZE, cwd: Some(cwd.to_owned()) });
    c.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    c.until("the prompt", |n| match n {
        Notice::Screen(s) => s.text().iter().any(|l| l.starts_with("PS ") && l.ends_with('>')).then_some(()),
        _ => None,
    });
    c
}

#[cfg(windows)]
#[test]
fn on_windows_powershell_tells_its_folder_and_marks_its_prompts() {
    let daemon = Daemon::start("powershell");
    let folder = daemon.dir.join("a b");
    std::fs::create_dir_all(&folder).unwrap();
    let mut a = powershell(&daemon, "ps", &daemon.dir);
    let cwd = |a: &mut Client| {
        a.send(Request::Cwd);
        a.until("the folder", |n| match n {
            Notice::Cwd(cwd) => Some(cwd.clone()),
            _ => None,
        })
    };
    assert_eq!(cwd(&mut a), Some(daemon.dir.clone()));
    a.send(Request::Input("cd 'a b'; '한' + '글'\r".as_bytes().to_vec()));
    a.until_text("한글");
    wait("the new folder", || (cwd(&mut a) == Some(folder.clone())).then_some(()));
    a.send(Request::Prompts);
    let prompts = a.until("the prompts", |n| match n {
        Notice::Prompts(p) => Some(p.clone()),
        _ => None,
    });
    assert!(prompts.len() >= 2, "{prompts:?}");
}

#[cfg(windows)]
#[test]
fn on_windows_clearing_the_history_keeps_powershells_prompt_at_the_top() {
    let daemon = Daemon::start("clear-powershell");
    let mut a = powershell(&daemon, "ps", &daemon.dir);
    a.send(Request::Input(b"1..100 | % { \"line-$_\" }\r".to_vec()));
    a.until("history", |n| match n {
        Notice::Screen(s) if s.history > 0 && s.text().iter().any(|l| l == "line-100") => Some(()),
        _ => None,
    });
    wait("the prompt after", || {
        a.send(Request::Prompts);
        a.until("the prompts", |n| match n {
            Notice::Prompts(p) => Some(p.first() == Some(&0)),
            _ => None,
        })
        .then_some(())
    });
    a.send(Request::ClearHistory);
    a.until("cleared", |n| match n {
        Notice::Screen(s) if s.history == 0 => Some(()),
        _ => None,
    });
    let text = a.screen.as_ref().unwrap().text();
    assert!(text[0].starts_with("PS ") && text[1..].iter().all(|l| l.is_empty()), "{text:?}");
}

#[cfg(windows)]
#[test]
fn on_windows_an_upgrade_ends_a_daemon_only_when_no_session_runs() {
    let mut daemon = Daemon::start("no-upgrade");
    let mut a = attached(&daemon, "running");
    a.send(Request::Upgrade { program: env!("CARGO_BIN_EXE_subline-terminald").into() });
    a.until("the refusal", |n| matches!(n, Notice::Error(e) if e.starts_with("already running")).then_some(()));
    a.send(Request::Upgrade { program: "newer".into() });
    a.until("the refusal", |n| matches!(n, Notice::Error(e) if e.contains("running")).then_some(()));
    a.send(Request::Input(line("", "exit")));
    a.until("the exit", |n| matches!(n, Notice::Exited { .. }).then_some(()));
    a.send(Request::Upgrade { program: "newer".into() });
    wait("the connection to close", || match proto::read::<Notice>(&mut a.stream) {
        Ok(None) => Some(()),
        Err(e) if !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Some(()),
        _ => None,
    });
    wait("the daemon to end", || daemon.child.try_wait().unwrap());
    assert!(!daemon.dir.join("sock").exists(), "its socket gone");
    // Its socket left behind (as a daemon killed leaves it), the next one starts all the same.
    let child = Command::new(env!("CARGO_BIN_EXE_subline-terminald")).env("SUBLINE_TERMINAL_SOCKET", daemon.dir.join("sock")).spawn().unwrap();
    daemon.child = child;
    wait("the socket", || daemon.dir.join("sock").exists().then_some(()));
    daemon.child.kill().unwrap();
    daemon.child.wait().unwrap();
    assert!(daemon.dir.join("sock").exists(), "left behind");
    daemon.child = Command::new(env!("CARGO_BIN_EXE_subline-terminald")).env("SUBLINE_TERMINAL_SOCKET", daemon.dir.join("sock")).spawn().unwrap();
    wait("a daemon on it", || Stream::connect(daemon.dir.join("sock")).ok());
}

/// A terminal of the test's own that draws what a client attached as bytes is sent.
struct Outside {
    client: Client,
    term: alacritty_terminal::Term<alacritty_terminal::event::VoidListener>,
    parser: alacritty_terminal::vte::ansi::Processor,
    bytes: Vec<u8>,
}

impl Outside {
    fn attach(daemon: &Daemon, name: &str, size: Size, cwd: Option<PathBuf>) -> Self {
        use alacritty_terminal::term::{Config, test::TermSize};
        let mut client = daemon.client();
        client.send(Request::AttachBytes { name: name.into(), size, cwd });
        client.until("attached as bytes", |n| matches!(n, Notice::Attached { .. }).then_some(()));
        let term =
            alacritty_terminal::Term::new(Config::default(), &TermSize::new(size.cols as usize, size.rows as usize), alacritty_terminal::event::VoidListener);
        Self { client, term, parser: Default::default(), bytes: Vec::new() }
    }

    fn text(&self) -> Vec<String> {
        use alacritty_terminal::{grid::Dimensions, index::Line};
        let grid = self.term.grid();
        (0..grid.screen_lines() as i32).map(|l| grid[Line(l)].into_iter().map(|c| c.c).collect::<String>().trim_end().to_owned()).collect()
    }

    /// Draws what comes until its screen is the window's (`text`, trailing blank rows cut).
    #[cfg(unix)]
    fn until_like(&mut self, what: &str, text: &[String]) {
        let trim = |t: &[String]| {
            let n = t.iter().rposition(|l| !l.is_empty()).map_or(0, |i| i + 1);
            t[..n].to_vec()
        };
        let want = trim(text);
        let deadline = Instant::now() + Duration::from_secs(10);
        while trim(&self.text()) != want {
            assert!(Instant::now() < deadline, "{what}: the outside {:?} and not the window's {want:?}", self.text());
            self.take(Duration::from_millis(50));
        }
    }

    /// Draws what comes in `time`; whether the session ended, and how.
    fn take(&mut self, time: Duration) -> Option<Option<i32>> {
        let until = Instant::now() + time;
        while Instant::now() < until {
            match proto::read::<Notice>(&mut self.client.stream) {
                Ok(Some(Notice::Bytes(b))) => {
                    self.parser.advance(&mut self.term, &b);
                    self.bytes.extend(b);
                }
                Ok(Some(Notice::Exited { code })) => return Some(code),
                Ok(Some(_)) => {}
                Ok(None) => panic!("the daemon hung up"),
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                Err(e) => panic!("{e}"),
            }
        }
        None
    }
}

#[cfg(unix)]
#[test]
fn a_client_attached_as_bytes_draws_the_same_screen_in_a_terminal_of_its_own() {
    let daemon = Daemon::start("bytes");
    let mut w = attached(&daemon, "b");
    w.send(Request::Input(b"printf '\\033]133;A\\007$ \\033]133;B\\007'; echo before\n".to_vec()));
    w.until_text("before");
    let mut out = Outside::attach(&daemon, "b", SIZE, None);
    out.until_like("the dump", &w.screen.clone().unwrap().text());

    w.send(Request::Input(b"printf '\\033]133;A\\007'; echo after; printf '\\033[1;31mred\\033[0m\\n'\n".to_vec()));
    w.until_text("red");
    out.until_like("the output after", &w.screen.clone().unwrap().text());
    let bytes = String::from_utf8_lossy(&out.bytes);
    assert!(!bytes.contains("subline-terminal:prompt"), "no prompt marks of our own: {bytes:?}");
    assert!(bytes.contains("\x1b]133;A\x07"), "the shell's own marks pass");

    // Its size is the session's once it has the keys; at a new size it is all sent again.
    let small = Size { cols: 50, rows: 10, ..SIZE };
    out.client.send(Request::Focus(true));
    out.client.send(Request::Resize(small));
    w.until("the new size", |n| matches!(n, Notice::Screen(s) if s.cols == 50).then_some(()));
    out.term.resize(alacritty_terminal::term::test::TermSize::new(50, 10));
    out.until_like("at the new size", &w.screen.clone().unwrap().text());

    out.client.send(Request::Input(b"printf '\\033[?1049h\\033[Hfull screen'; sleep 1; printf '\\033[?1049l'\n".to_vec()));
    w.until_text("full screen");
    out.until_like("a full-screen program", &w.screen.clone().unwrap().text());
    out.until_like("and back", &{
        w.until("the shell again", |n| matches!(n, Notice::Screen(s) if !s.modes.alt_screen).then_some(()));
        w.screen.clone().unwrap().text()
    });

    out.client.send(Request::Input(b"echo bye; exit 3\n".to_vec()));
    let mut ended = None;
    while ended.is_none() {
        ended = out.take(Duration::from_millis(50));
    }
    assert_eq!(ended, Some(Some(3)));
    assert!(out.text().iter().any(|l| l == "bye"), "the last output before the end: {:?}", out.text());
}

#[cfg(unix)]
#[test]
fn a_client_attached_as_bytes_answers_the_programs_questions_while_it_has_the_session() {
    let daemon = Daemon::start("bytes-answers");
    let mut w = attached(&daemon, "q");
    let mut out = Outside::attach(&daemon, "q", SIZE, None);
    out.client.send(Request::Input(answer("\\033[c", "c")));
    w.until_text("<>");
    w.send(Request::Focus(true));
    w.send(Request::Input(answer("\\033[c", "c")));
    w.until_text("<[?6>");
}

/// Two pixels side by side, red then green, and blue then white, as RGBA in base64.
const RED_GREEN: &str = "/wAA/wD/AP8=";
const BLUE_WHITE: &str = "AAD///////8=";

/// The screen's pictures once `f` finds them so.
fn pictures(c: &mut Client, what: &str, f: impl Fn(&[proto::ImageRef]) -> bool) -> Screen {
    c.until(what, |n| match n {
        Notice::Screen(s) if f(&s.images) => Some(s.clone()),
        _ => None,
    })
}

fn picture(c: &mut Client, id: u32) -> (u32, u32, u32, Vec<u8>) {
    c.send(Request::Image { id });
    c.until("the picture", |n| match n {
        Notice::Image { id: got, version, width, height, rgba } if *got == id => Some((*version, *width, *height, rgba.clone())),
        _ => None,
    })
}

#[test]
fn a_picture_printed_is_cells_of_the_screen_and_its_pixels_are_fetched() {
    let daemon = Daemon::start("pictures");
    let mut a = attached(&daemon, "p");
    a.send(Request::Input(printf(&daemon, &format!("\\033_Ga=T,f=32,s=2,v=1,i=5,c=3,r=2,q=2;{RED_GREEN}\\033\\\\after\\n"))));
    let screen = pictures(&mut a, "the picture's cells", |i| i == [proto::ImageRef { id: 5, version: 1, width: 2, height: 1, cols: 3, rows: 2 }]);
    let cells: Vec<&proto::Cell> = screen.cells.iter().filter(|c| c.c == proto::IMAGE_CELL).collect();
    assert_eq!(cells.len(), 6);
    assert!(cells.iter().all(|c| c.fg == proto::Color::Indexed(5)));
    let marks = |row, col| [row, col].map(|n| proto::image::mark(n).unwrap()).iter().collect::<String>();
    assert_eq!((cells[0].extra.clone(), cells[5].extra.clone()), (Some(marks(0, 0)), Some(marks(1, 2))));
    assert!(screen.text().iter().any(|l| l.ends_with("after")), "text goes on after it: {:?}", screen.text());
    assert_eq!(picture(&mut a, 5), (1, 2, 1, vec![255, 0, 0, 255, 0, 255, 0, 255]));
    assert_eq!(picture(&mut a, 6), (0, 0, 0, Vec::new()));

    // Other pixels under the same id: another version, the cells as they were.
    a.send(Request::Input(printf(&daemon, &format!("\\033_Ga=t,f=32,s=2,v=1,i=5,q=2;{BLUE_WHITE}\\033\\\\"))));
    pictures(&mut a, "the next version", |i| i == [proto::ImageRef { id: 5, version: 2, width: 2, height: 1, cols: 3, rows: 2 }]);
    assert_eq!(picture(&mut a, 5), (2, 2, 1, vec![0, 0, 255, 255, 255, 255, 255, 255]));

    // In pieces and without an id: the daemon gives it one.
    let (first, rest) = RED_GREEN.split_at(4);
    a.send(Request::Input(printf(&daemon, &format!("\\033_Ga=T,f=32,s=2,v=1,m=1;{first}\\033\\\\\\033_Gm=0;{rest}\\033\\\\"))));
    let screen = pictures(&mut a, "two pictures", |i| i.len() == 2);
    let given = screen.images.iter().find(|i| i.id != 5).unwrap().id;
    assert_eq!(picture(&mut a, given), (3, 2, 1, vec![255, 0, 0, 255, 0, 255, 0, 255]));

    // Deleted, its cells are blank and it is in no screen.
    a.send(Request::Input(printf(&daemon, "\\033_Ga=d,d=I,i=5\\033\\\\")));
    let screen = pictures(&mut a, "one picture", |i| i.len() == 1 && i[0].id == given);
    assert_eq!(screen.cells.iter().filter(|c| c.c == proto::IMAGE_CELL).count(), 1);
    assert_eq!(picture(&mut a, 5), (0, 0, 0, Vec::new()));

    // Within a synchronized update too it is put where the text before it left the cursor.
    a.send(Request::Input(printf(&daemon, &format!("\\033[?2026h\\033[2J\\033[Hab\\033_Ga=T,f=32,s=2,v=1,i=9,q=2;{RED_GREEN}\\033\\\\cd\\033[?2026l\\n"))));
    let screen = pictures(&mut a, "the picture between the text", |i| i.len() == 1 && i[0].id == 9);
    assert_eq!(screen.cells[..5].iter().map(|c| c.c).collect::<String>(), format!("ab{}cd", proto::IMAGE_CELL));
}

#[cfg(unix)]
#[test]
fn a_program_asking_about_pictures_is_answered() {
    let daemon = Daemon::start("pictures-asked");
    let mut a = attached(&daemon, "q");
    a.send(Request::Input(answer("\\033_Ga=q,i=31,f=24,s=1,v=1;AAAA\\033\\\\\\\\", "\\\\\\\\")));
    a.until_text("<_Gi=31;OK^[>");
    a.send(Request::Input(answer("\\033_Ga=q,i=31,f=24,s=2,v=1;AAAA\\033\\\\\\\\", "\\\\\\\\")));
    a.until_text("<_Gi=31;ENODATA:fewer pixels than its size^[>");
    a.send(Request::Input(answer("\\033_Ga=q,i=31,f=24,s=2,v=1,q=2;AAAA\\033\\\\\\\\", "\\\\\\\\")));
    a.until_text("<>");
}

#[cfg(unix)]
#[test]
fn a_client_attached_as_bytes_gets_the_graphics_commands_and_blanks_for_pictures_put_before() {
    let daemon = Daemon::start("bytes-pictures");
    let mut w = attached(&daemon, "b");
    w.send(Request::Input(format!("printf '\\033_Ga=T,f=32,s=2,v=1,i=5,c=3,q=2;{RED_GREEN}\\033\\\\'; echo before\n").into_bytes()));
    w.until("the picture and the text after", |n| {
        matches!(n, Notice::Screen(s) if s.images.len() == 1 && s.text().iter().any(|l| l.ends_with("before"))).then_some(())
    });
    let mut out = Outside::attach(&daemon, "b", SIZE, None);
    let blanked: Vec<String> =
        w.screen.clone().unwrap().text().iter().map(|l| l.replace(proto::IMAGE_CELL, " ").replace(|c| proto::image::number(c).is_some(), "")).collect();
    out.until_like("the dump", &blanked);
    assert!(blanked.iter().any(|l| l == "   before"), "{blanked:?}");
    assert!(!String::from_utf8_lossy(&out.bytes).contains(proto::IMAGE_CELL));

    // The terminal outside has the session: it draws the pictures, and it answers.
    out.client.send(Request::Input(format!("printf '\\033_Ga=T,f=32,s=2,v=1,i=6;{BLUE_WHITE}\\033\\\\'; echo after\n").into_bytes()));
    w.until("the second picture", |n| matches!(n, Notice::Screen(s) if s.images.len() == 2 && s.text().iter().any(|l| l.ends_with("after"))).then_some(()));
    out.take(Duration::from_millis(200));
    let bytes = String::from_utf8_lossy(&out.bytes).into_owned();
    assert!(bytes.contains(&format!("\x1b_Ga=T,f=32,s=2,v=1,i=6;{BLUE_WHITE}\x1b\\")), "the command as it came: {bytes:?}");
    assert!(!bytes.contains(proto::IMAGE_CELL));
    out.client.send(Request::Input(answer("\\033_Ga=q,i=31,f=24,s=1,v=1;AAAA\\033\\\\\\\\", "\\\\\\\\")));
    w.until_text("<>");
}

#[cfg(unix)]
#[test]
fn an_upgrade_keeps_the_pictures() {
    let daemon = Daemon::start("upgrade-pictures");
    let mut a = attached(&daemon, "keep");
    a.send(Request::Input(
        format!("printf '\\033_Ga=t,f=32,s=2,v=1,i=5,q=2;{BLUE_WHITE}\\033\\\\\\033_Ga=T,f=32,s=2,v=1,i=5,c=2,q=2;{RED_GREEN}\\033\\\\\\n'\n").into_bytes(),
    ));
    let before = pictures(&mut a, "the picture", |i| i == [proto::ImageRef { id: 5, version: 2, width: 2, height: 1, cols: 2, rows: 1 }]);
    upgrade(&daemon, &mut a);

    let mut b = daemon.client();
    b.send(Request::Attach { name: "keep".into(), size: SIZE });
    let after = pictures(&mut b, "the picture again", |i| !i.is_empty());
    assert_eq!(after.images, before.images);
    let cells = |s: &Screen| s.cells.iter().filter(|c| c.c == proto::IMAGE_CELL).cloned().collect::<Vec<_>>();
    assert_eq!((cells(&after).len(), cells(&after)), (2, cells(&before)));
    assert_eq!(picture(&mut b, 5), (2, 2, 1, vec![255, 0, 0, 255, 0, 255, 0, 255]));
    b.send(Request::Input(format!("printf '\\033_Ga=t,f=32,s=2,v=1,i=5,q=2;{BLUE_WHITE}\\033\\\\'\n").into_bytes()));
    pictures(&mut b, "a version after those before", |i| i == [proto::ImageRef { id: 5, version: 3, width: 2, height: 1, cols: 2, rows: 1 }]);
}

#[test]
fn attaching_as_bytes_makes_the_session_when_asked_and_only_then() {
    let daemon = Daemon::start("bytes-create");
    let mut c = daemon.client();
    c.send(Request::AttachBytes { name: "nope".into(), size: SIZE, cwd: None });
    c.until("no such session", |n| matches!(n, Notice::Error(_)).then_some(()));
    let mut out = Outside::attach(&daemon, "made", SIZE, Some(daemon.dir.clone()));
    out.client.send(Request::Input(line("echo made-$((6*7))", "echo made-4^2")));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !out.text().iter().any(|l| l.contains("made-42")) {
        assert!(Instant::now() < deadline, "{:?}", out.text());
        out.take(Duration::from_millis(50));
    }
    let list = c.sessions();
    assert_eq!((list[0].name.as_str(), list[0].attached), ("made", 1));
}

fn info_of(list: &[SessionInfo], name: &str) -> SessionInfo {
    list.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("no session {name} in {list:?}")).clone()
}

/// What `run --beside --name NAME -- sh` in session `of` asks: the session made and left at once,
/// then shown beside `of`.
fn run_beside(daemon: &Daemon, of: u64, name: &str) -> Client {
    let mut cli = daemon.client();
    cli.send(Request::Run { name: Some(name.into()), size: SIZE, cwd: None, command: vec![shell_program()] });
    cli.until("made", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    cli.send(Request::Detach);
    cli.send(Request::ShowBeside { of, name: name.into(), focus: false });
    cli
}

fn shell_program() -> String {
    #[cfg(unix)]
    return SHELL.into();
    #[cfg(windows)]
    return system("cmd.exe").to_string_lossy().into_owned();
}

fn told_to_show(c: &mut Client) -> (String, bool, u64) {
    c.until("told to show a session beside", |n| match n {
        Notice::ShowBeside { name, focus, ticket } => Some((name.clone(), *focus, *ticket)),
        _ => None,
    })
}

fn shown(c: &mut Client) -> (u64, Result<(), String>) {
    c.until("the answer", |n| match n {
        Notice::Shown { id, result } => Some((*id, result.clone())),
        _ => None,
    })
}

#[test]
fn one_windows_pane_is_told_to_show_a_session_beside_and_its_answer_goes_to_who_asked() {
    let daemon = Daemon::start("beside");
    let mut used = attached(&daemon, "lead");
    let mut other = daemon.client();
    other.send(Request::Attach { name: "lead".into(), size: SIZE });
    other.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    used.send(Request::Input(line("echo typed", "echo typed")));
    // Attached last, it owns the session: but it draws it in a terminal of its own.
    let mut here = daemon.client();
    here.send(Request::AttachBytes { name: "lead".into(), size: SIZE, cwd: None });
    here.until("the bytes", |n| matches!(n, Notice::Bytes(_)).then_some(()));
    let lead = info_of(&used.sessions(), "lead").id;

    let mut cli = run_beside(&daemon, lead, "worker");
    let (name, focus, ticket) = told_to_show(&mut used);
    assert_eq!((name.as_str(), focus), ("worker", false));
    // The pane the window opens.
    let wide = Size { cols: 100, rows: 30, ..SIZE };
    let mut pane = daemon.client();
    pane.send(Request::Attach { name: "worker".into(), size: wide });
    pane.until("the worker at the pane's size", |n| matches!(n, Notice::Screen(s) if s.cols == 100).then_some(()));
    used.send(Request::Shown { ticket, result: Ok(()) });
    let (id, result) = shown(&mut cli);
    assert_eq!(result, Ok(()));

    let list = cli.sessions();
    let worker = info_of(&list, "worker");
    assert_eq!((worker.id, worker.beside, worker.attached), (id, Some(lead), 1), "the connection that asked left it");
    assert_eq!(info_of(&list, "lead").beside, None);
    for c in [&mut other, &mut here] {
        c.sessions();
        assert!(!c.notices.iter().any(|n| matches!(n, Notice::ShowBeside { .. })), "one window told");
    }
    cli.send(Request::Peek { name: "worker".into(), offset: 0, rows: 1 });
    let cols = cli.until("the look", |n| match n {
        Notice::Peek { screen: Some(s), .. } => Some(s.cols),
        _ => None,
    });
    assert_eq!(cols, 100, "the pane's size, not the asking connection's");
}

#[test]
fn with_no_window_showing_the_session_asking_the_answer_is_no_at_once() {
    let daemon = Daemon::start("beside-none");
    let mut lead = attached(&daemon, "lead");
    let id = info_of(&lead.sessions(), "lead").id;
    lead.send(Request::Detach);
    let mut here = daemon.client();
    here.send(Request::AttachBytes { name: "lead".into(), size: SIZE, cwd: None });
    here.until("the bytes", |n| matches!(n, Notice::Bytes(_)).then_some(()));
    let mut cli = run_beside(&daemon, id, "worker");
    let (_, result) = shown(&mut cli);
    assert_eq!(result, Err("no window shows lead".into()));
    assert_eq!(info_of(&cli.sessions(), "worker").beside, Some(id), "beside it all the same");
    cli.send(Request::ShowBeside { of: 999, name: "worker".into(), focus: true });
    assert!(shown(&mut cli).1.is_err(), "asked from no session");
    cli.send(Request::ShowBeside { of: id, name: "nope".into(), focus: true });
    cli.until("no such session", |n| matches!(n, Notice::Error(e) if e == "no session nope").then_some(()));
}

#[test]
fn a_window_gone_before_it_answers_is_an_answer_of_no_and_an_answer_not_the_told_ones_is_dropped() {
    let daemon = Daemon::start("beside-gone");
    let mut window = attached(&daemon, "lead");
    let lead = info_of(&window.sessions(), "lead").id;
    let mut other = daemon.client();
    other.send(Request::Attach { name: "lead".into(), size: SIZE });
    other.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    // The owner, attached last, draws it as bytes: of the windows' panes the one typed into last
    // is told.
    window.send(Request::Input(line("echo typed", "echo typed")));
    window.sessions();
    let mut here = daemon.client();
    here.send(Request::AttachBytes { name: "lead".into(), size: SIZE, cwd: None });
    here.until("the bytes", |n| matches!(n, Notice::Bytes(_)).then_some(()));

    let mut cli = run_beside(&daemon, lead, "worker");
    let (_, _, ticket) = told_to_show(&mut window);
    other.send(Request::Shown { ticket, result: Err("not mine to answer".into()) });
    other.send(Request::Shown { ticket: ticket + 7, result: Ok(()) });
    other.sessions();
    cli.sessions();
    assert!(!cli.notices.iter().any(|n| matches!(n, Notice::Shown { .. })), "answers of a pane not told");
    window.send(Request::Shown { ticket, result: Ok(()) });
    assert_eq!(shown(&mut cli).1, Ok(()), "the told one's");

    cli.send(Request::ShowBeside { of: lead, name: "worker".into(), focus: false });
    let (_, _, again) = told_to_show(&mut window);
    assert!(again > ticket);
    drop(window);
    assert_eq!(shown(&mut cli).1, Err("the window closed before it answered".into()));
}

#[cfg(unix)]
#[test]
fn what_a_session_is_beside_and_the_tickets_go_over_an_upgrade() {
    let daemon = Daemon::start("beside-upgrade");
    let mut a = attached(&daemon, "lead");
    let lead = info_of(&a.sessions(), "lead").id;
    let cli = run_beside(&daemon, lead, "worker");
    let (_, _, before) = told_to_show(&mut a);
    drop(cli);
    upgrade(&daemon, &mut a);
    let mut b = daemon.client();
    assert_eq!(info_of(&b.sessions(), "worker").beside, Some(lead));
    b.send(Request::Attach { name: "lead".into(), size: SIZE });
    b.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    let mut cli = daemon.client();
    cli.send(Request::ShowBeside { of: lead, name: "worker".into(), focus: false });
    let (_, _, after) = told_to_show(&mut b);
    assert!(after > before, "{after} after {before}");
    // The window come back answers what it was told before: no answer to this one.
    b.send(Request::Shown { ticket: before, result: Err("old".into()) });
    b.send(Request::Shown { ticket: after, result: Ok(()) });
    assert_eq!(shown(&mut cli).1, Ok(()));
    b.send(Request::Kill { name: "lead".into() });
    assert_eq!(info_of(&b.sessions(), "worker").beside, None, "the session it was beside gone");
}

#[cfg(unix)]
#[test]
fn a_respawned_session_runs_the_new_program_with_the_same_number_name_and_size() {
    let daemon = Daemon::start("respawn");
    let mut a = attached(&daemon, "lead");
    let small = Size { cols: 60, rows: 20, ..SIZE };
    let mut w = attached(&daemon, "pane");
    w.send(Request::Resize(small));
    w.send(Request::Input(b"echo the-old-one\n".to_vec()));
    w.until_text("the-old-one");
    let lead = info_of(&a.sessions(), "lead").id;
    let mut cli = daemon.client();
    cli.send(Request::ShowBeside { of: lead, name: "pane".into(), focus: false });
    let (_, _, ticket) = told_to_show(&mut a);
    a.send(Request::Shown { ticket, result: Ok(()) });
    assert_eq!(shown(&mut cli).1, Ok(()));
    let before = info_of(&cli.sessions(), "pane");

    let command = ["sh", "-c", "echo new-in-$SUBLINE_TERMINAL_ID-$SUBLINE_TERMINAL_SESSION-$(stty size); exec sh"];
    respawn(&mut cli, "pane", &command);
    let expected = format!("new-in-{}-pane-20 60", before.id);
    w.until("the new program", |n| match n {
        Notice::Screen(s) => {
            let text = s.text();
            text.iter().any(|l| l == &expected).then(|| assert!(!text.iter().any(|l| l.contains("the-old-one")), "{text:?}"))
        }
        _ => None,
    });
    w.send(Request::Input(b"echo still-$((6*7))\n".to_vec()));
    w.until_text("still-42");
    let after = info_of(&w.sessions(), "pane");
    assert_eq!((after.id, after.ended, after.beside), (before.id, None, Some(lead)));
    assert!(!w.notices.iter().any(|n| matches!(n, Notice::Exited { .. })), "the old program's end untold");
    cli.send(Request::OfSession { id: before.id + 100, act: Act::Respawn { command: vec![], cwd: None } });
    cli.until("no such session", |n| matches!(n, Notice::Error(e) if e.starts_with("no session numbered")).then_some(()));
}

#[test]
fn text_for_the_clipboard_goes_to_the_window_that_owns_the_session() {
    let daemon = Daemon::start("clipboard");
    let mut owner = attached(&daemon, "lead");
    let mut other = daemon.client();
    other.send(Request::Attach { name: "lead".into(), size: SIZE });
    other.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    owner.send(Request::Input(line("echo typed", "echo typed")));
    let id = info_of(&owner.sessions(), "lead").id;
    let mut cli = daemon.client();
    cli.send(Request::OfSession { id, act: Act::Clipboard("copied 한글".into()) });
    owner.until("the clipboard", |n| matches!(n, Notice::Clipboard(t) if t == "copied 한글").then_some(()));
    other.sessions();
    assert!(!other.notices.iter().any(|n| matches!(n, Notice::Clipboard(_))), "the owner's alone");
    cli.send(Request::OfSession { id: 999, act: Act::Clipboard(String::new()) });
    cli.until("no such session", |n| matches!(n, Notice::Error(e) if e == "no session numbered 999").then_some(()));
}

/// Sessions done to by number: one renamed and another given its old name in between are not
/// mixed up, and a name taken gets the next free one at once.
#[cfg(unix)]
#[test]
fn a_session_done_to_by_its_number_is_that_one_whatever_names_change_in_between() {
    let daemon = Daemon::start("of-session");
    let mut a = attached(&daemon, "teammate");
    let id = info_of(&a.sessions(), "teammate").id;
    let mut cli = daemon.client();
    // Another client renames it, and a new session takes its old name.
    cli.send(Request::Rename { from: "teammate".into(), to: "moved".into() });
    cli.sessions();
    let _other = attached(&daemon, "teammate");
    cli.send(Request::OfSession { id, act: Act::Send(b"echo sent-$((6*7))\n".to_vec()) });
    a.until_text("sent-42");
    cli.send(Request::OfSession { id, act: Act::Rename { to: "teammate".into() } });
    cli.send(Request::OfSession { id, act: Act::Rename { to: "teammate".into() } });
    let list = cli.sessions();
    assert_eq!(info_of(&list, "teammate-1").id, id, "taken: the next free name, once");
    assert_ne!(info_of(&list, "teammate").id, id);
    let command = ["sh", "-c", "echo in-$(pwd); exec sh"].map(String::from).to_vec();
    cli.send(Request::OfSession { id, act: Act::Respawn { command, cwd: Some("/".into()) } });
    a.until("the new program in the folder given", |n| match n {
        Notice::Screen(s) => s.text().iter().any(|l| l == "in-/").then_some(()),
        _ => None,
    });
    cli.send(Request::OfSession { id, act: Act::Kill });
    let list = cli.sessions();
    assert!(list.iter().all(|s| s.id != id), "{list:?}");
    assert!(list.iter().any(|s| s.name == "teammate"), "the other one stays");
    cli.send(Request::OfSession { id, act: Act::Kill });
    cli.until("gone", |n| matches!(n, Notice::Error(e) if e == &format!("no session numbered {id}")).then_some(()));
}

#[cfg(unix)]
fn respawn(c: &mut Client, name: &str, command: &[&str]) {
    let id = info_of(&c.sessions(), name).id;
    c.send(Request::OfSession { id, act: Act::Respawn { command: command.iter().map(|w| w.to_string()).collect(), cwd: None } });
}

/// What the program set (its title, what it said it does, how far a window was scrolled back
/// in its output) goes with it; who owns the session stays.
#[cfg(unix)]
#[test]
fn a_respawned_session_starts_over_on_what_its_program_set_and_keeps_its_owner() {
    let daemon = Daemon::start("respawn-resets");
    let mut w = attached(&daemon, "pane");
    let mut other = daemon.client();
    other.send(Request::Attach { name: "pane".into(), size: SIZE });
    other.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    w.send(Request::Input(b"printf '\\033]2;the-old-title\\007'\n".to_vec()));
    w.until("the title", |n| matches!(n, Notice::Title(t) if t == "the-old-title").then_some(()));
    w.send(Request::Input(hundred()));
    w.until_text("line-100");
    w.send(Request::Scroll { offset: 60, above: 0 });
    w.until("history", |n| matches!(n, Notice::Screen(s) if s.offset == 60).then_some(()));
    let mut cli = daemon.client();
    let id = info_of(&cli.sessions(), "pane").id;
    cli.send(Request::SetStatus { id, status: Some((proto::Activity::Busy, "building".into())) });
    let before = info_of(&cli.sessions(), "pane");
    assert_eq!((before.title.as_str(), before.status.as_ref().map(|s| s.state)), ("the-old-title", Some(proto::Activity::Busy)));

    let told = w.notices.len();
    respawn(&mut cli, "pane", &["sh", "-c", "echo the-new-one; exec sh"]);
    let offset = w.until("the new program", |n| match n {
        Notice::Screen(s) if s.text().iter().any(|l| l == "the-new-one") => Some(s.offset),
        _ => None,
    });
    assert_eq!(offset, 0, "at the bottom");
    let since: Vec<&Notice> = w.notices[told..].iter().filter(|n| matches!(n, Notice::Attached { .. } | Notice::Title(_))).collect();
    assert!(matches!(since[..], [Notice::Attached { name }, Notice::Title(title)] if name == "pane" && title.is_empty()), "{since:?}");
    let after = info_of(&cli.sessions(), "pane");
    assert_eq!((after.id, after.title.as_str(), after.status, after.ended), (id, "", None, None));

    cli.send(Request::OfSession { id, act: Act::Clipboard("copied".into()) });
    w.until("the clipboard", |n| matches!(n, Notice::Clipboard(t) if t == "copied").then_some(()));
    other.sessions();
    assert!(!other.notices.iter().any(|n| matches!(n, Notice::Clipboard(_))), "the owner's alone");
}

#[cfg(unix)]
#[test]
fn a_session_whose_program_ended_is_respawned_and_the_new_programs_end_is_told() {
    let daemon = Daemon::start("respawn-ended");
    let mut w = attached(&daemon, "pane");
    w.send(Request::Input(b"exit 3\n".to_vec()));
    w.until("the end", |n| matches!(n, Notice::Exited { code: Some(3) }).then_some(()));
    let mut cli = daemon.client();
    assert_eq!(info_of(&cli.sessions(), "pane").ended, Some(Some(3)));
    respawn(&mut cli, "pane", &[]);
    w.until("the shell again", |n| matches!(n, Notice::Screen(s) if s.text().iter().any(|l| l.starts_with('$'))).then_some(()));
    assert_eq!(info_of(&cli.sessions(), "pane").ended, None);
    w.send(Request::Input(b"echo again-$((6*7))\n".to_vec()));
    w.until_text("again-42");
    w.send(Request::Input(b"exit 4\n".to_vec()));
    w.until("the new program's end", |n| matches!(n, Notice::Exited { code: Some(4) }).then_some(()));
    assert_eq!(info_of(&cli.sessions(), "pane").ended, Some(Some(4)));
}

#[cfg(unix)]
#[test]
fn a_respawn_whose_program_does_not_start_leaves_the_session_running() {
    let daemon = Daemon::start("respawn-fails");
    let mut w = attached(&daemon, "pane");
    w.send(Request::Input(b"echo the-old-one\n".to_vec()));
    w.until_text("the-old-one");
    let mut cli = daemon.client();
    let missing = daemon.dir.join("nothing-here");
    respawn(&mut cli, "pane", &[missing.to_str().unwrap()]);
    let start = format!("could not start {} in pane: ", missing.display());
    cli.until("the refusal", |n| matches!(n, Notice::Error(e) if e.starts_with(&start)).then_some(()));
    w.send(Request::Input(b"echo still-$((6*7))\n".to_vec()));
    w.until_text("still-42");
    let text = w.screen.as_ref().unwrap().text();
    assert!(text.iter().any(|l| l == "the-old-one"), "{text:?}");
    assert_eq!(info_of(&cli.sessions(), "pane").ended, None);
    assert!(!w.notices.iter().any(|n| matches!(n, Notice::Exited { .. })));
}

#[cfg(unix)]
#[test]
fn a_client_attached_as_bytes_goes_on_with_the_respawned_program() {
    let daemon = Daemon::start("respawn-bytes");
    let mut w = attached(&daemon, "pane");
    w.send(Request::Input(b"echo the-old-one\n".to_vec()));
    w.until_text("the-old-one");
    let mut out = Outside::attach(&daemon, "pane", SIZE, None);
    out.until_like("the dump", &w.screen.clone().unwrap().text());
    let mut cli = daemon.client();
    respawn(&mut cli, "pane", &["sh", "-c", "echo the-new-one; exec sh"]);
    w.until_text("the-new-one");
    w.send(Request::Input(b"echo typed-$((6*7))\n".to_vec()));
    w.until_text("typed-42");
    out.until_like("the new program's screen", &w.screen.clone().unwrap().text());
    assert!(!out.text().iter().any(|l| l.contains("the-old-one")), "{:?}", out.text());
    assert_eq!(out.take(Duration::from_millis(100)), None, "the old program's end untold");
}

/// The program that said what its last lines are is gone: a silent one after it said nothing.
#[cfg(unix)]
#[test]
fn what_a_program_said_its_last_lines_are_goes_with_it_when_it_is_respawned() {
    let daemon = Daemon::start("respawn-said");
    let _w = attached(&daemon, "pane");
    let mut cli = daemon.client();
    let id = info_of(&cli.sessions(), "pane").id;
    cli.send(Request::Say { id, lines: vec!["said by the old one".into()] });
    assert_eq!(info_of(&cli.sessions(), "pane").tail, ["said by the old one"]);
    respawn(&mut cli, "pane", &["sleep", "60"]);
    assert_ne!(info_of(&cli.sessions(), "pane").tail, ["said by the old one"]);
}

/// A daemon handed a state it cannot read (one of a build from before the state's first
/// published shape) starts with no session, on the same socket, and the programs of the
/// sessions it could not take over are hung up on.
#[cfg(unix)]
#[test]
fn a_daemon_handed_a_state_it_cannot_read_starts_clean_and_ends_the_programs() {
    use std::os::unix::fs::PermissionsExt;

    let daemon = Daemon::start("upgrade-unreadable");
    let mut a = attached(&daemon, "lost");
    a.send(Request::Input(b"echo pid-$$-\n".to_vec()));
    let pid = a.until("the shell's pid", |n| match n {
        Notice::Screen(s) => s.text().iter().find_map(|l| Some(l.strip_prefix("pid-")?.strip_suffix('-')?.to_owned())),
        _ => None,
    });
    let alive = |pid: &str| Command::new("kill").args(["-0", pid]).stderr(std::process::Stdio::null()).status().unwrap().success();
    assert!(alive(&pid));
    // The new daemon as the exec starts it, but with an empty file for the state.
    let (script, empty) = (daemon.dir.join("unreadable"), daemon.dir.join("empty"));
    std::fs::write(&empty, "").unwrap();
    let real = env!("CARGO_BIN_EXE_subline-terminald");
    std::fs::write(&script, format!("#!/bin/sh\nexec '{real}' --resume 9 \"$3\" 9<'{}'\n", empty.display())).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    a.send(Request::Upgrade { program: script });
    wait("the connection to close", || match proto::read::<Notice>(&mut a.stream) {
        Ok(None) => Some(()),
        Err(e) if !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Some(()),
        _ => None,
    });
    let mut b = daemon.client();
    assert!(b.sessions().is_empty(), "no session taken over");
    wait("the program to be hung up on", || (!alive(&pid)).then_some(()));
    let mut c = attached(&daemon, "new");
    c.send(Request::Input(b"echo works-$((6*7))\n".to_vec()));
    c.until_text("works-42");
}
