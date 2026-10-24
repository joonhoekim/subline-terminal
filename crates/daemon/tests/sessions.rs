//! The daemon run as it is: sessions made, shown, left and taken up again.

use std::{
    os::unix::net::UnixStream,
    path::PathBuf,
    process::{Child, Command},
    time::{Duration, Instant},
};

use subline_terminal_proto::{self as proto, Notice, Request, Screen, SessionInfo, Size};

const SIZE: Size = Size { cols: 80, rows: 24, cell_width: 10, cell_height: 20 };

struct Daemon {
    child: Child,
    dir: PathBuf,
}

impl Daemon {
    fn start(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("subline-terminal-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_subline-terminald"))
            .env("SUBLINE_TERMINAL_SOCKET", dir.join("sock"))
            .env("SHELL", "/bin/sh")
            .env("HOME", &dir)
            .env("PS1", "$ ")
            .env("FROM_DAEMON", "leaked")
            .spawn()
            .unwrap();
        let daemon = Self { child, dir };
        wait("the socket", || daemon.dir.join("sock").exists().then_some(()));
        daemon
    }

    fn client(&self) -> Client {
        let mut stream = UnixStream::connect(self.dir.join("sock")).unwrap();
        stream.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        proto::write(&mut stream, &Request::Hello { version: proto::VERSION }).unwrap();
        let mut client = Client { stream, screen: None, notices: Vec::new() };
        client.until("hello", |n| matches!(n, Notice::Hello { version, .. } if *version == proto::VERSION).then_some(()));
        client
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

struct Client {
    stream: UnixStream,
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

fn wait<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_session_outlives_its_window_and_shows_the_same_screen_again() {
    let daemon = Daemon::start("outlive");
    let mut a = daemon.client();
    a.send(Request::New { name: Some("work".into()), size: SIZE, cwd: None });
    a.until("attached", |n| matches!(n, Notice::Attached { name } if name == "work").then_some(()));
    a.send(Request::Input(b"echo hello-$((6*7))\n".to_vec()));
    a.until_text("hello-42");
    drop(a);

    let mut b = daemon.client();
    let list = b.sessions();
    assert_eq!(list.len(), 1);
    assert_eq!((list[0].name.as_str(), list[0].attached, list[0].ended), ("work", 0, None));
    b.send(Request::Attach { name: "work".into(), size: SIZE });
    b.until_text("hello-42");
    b.send(Request::Input(b"echo again\n".to_vec()));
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

    a.send(Request::Input(b"exit 3\n".to_vec()));
    a.until("the exit", |n| matches!(n, Notice::Exited { code: Some(3) }).then_some(()));
    let ended = a.sessions().into_iter().find(|s| s.name == "1").unwrap().ended;
    assert_eq!(ended, Some(Some(3)), "an ended session stays listed with its code");

    a.send(Request::Kill { name: "x".into() });
    a.send(Request::Rename { from: "x-1".into(), to: "main".into() });
    let names: Vec<String> = a.sessions().into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["main", "1"]);
}

#[test]
fn a_session_runs_a_program_of_its_own_named_after_it() {
    let daemon = Daemon::start("run");
    let mut a = daemon.client();
    let command = ["sh", "-c", "printf 'ran-%s\\n' \"$0\"; exit 4", "here"].map(String::from).to_vec();
    a.send(Request::Run { name: None, size: SIZE, cwd: None, command: command.clone() });
    a.until("attached", |n| matches!(n, Notice::Attached { name } if name == "sh").then_some(()));
    let (mut shown, mut exited) = (false, false);
    a.until("the output and the exit", |n| {
        shown |= matches!(n, Notice::Screen(s) if s.text().iter().any(|l| l == "ran-here"));
        exited |= matches!(n, Notice::Exited { code: Some(4) });
        (shown && exited).then_some(())
    });

    a.send(Request::Run { name: None, size: SIZE, cwd: None, command: vec!["/bin/sh".into(), "-c".into(), "sleep 30".into()] });
    a.until("attached", |n| matches!(n, Notice::Attached { name } if name == "sh-1").then_some(()));
    a.send(Request::Run { name: None, size: SIZE, cwd: None, command: Vec::new() });
    a.until("the error", |n| matches!(n, Notice::Error(_)).then_some(()));
    a.send(Request::Run { name: None, size: SIZE, cwd: None, command: vec!["/nowhere/at-all".into()] });
    a.until("the error", |n| matches!(n, Notice::Error(e) if e.contains("at-all")).then_some(()));
    let names: Vec<String> = a.sessions().into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["sh", "sh-1"], "a program that did not start leaves no session");
}

#[test]
fn a_client_scrolls_through_history_on_its_own() {
    let daemon = Daemon::start("scroll");
    let mut a = daemon.client();
    a.send(Request::New { name: None, size: SIZE, cwd: None });
    a.send(Request::Input(b"for i in $(seq 1 100); do echo line-$i; done\n".to_vec()));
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
    let dir = std::env::temp_dir().join(format!("subline-terminal-start-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let sock = dir.join("sock");
    // SAFETY: this test alone reads these, before any thread of its own starts.
    unsafe {
        std::env::set_var("SUBLINE_TERMINAL_SOCKET", &sock);
        std::env::set_var("SUBLINE_TERMINALD", env!("CARGO_BIN_EXE_subline-terminald"));
    }
    let first = proto::connect_or_start().expect("started and answered");
    drop(first);
    proto::connect().expect("still there after its client went");
    for pid in daemons_on(&sock) {
        let _ = Command::new("kill").arg(pid).status();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(target_os = "linux")]
fn daemons_on(sock: &std::path::Path) -> Vec<String> {
    let wanted = format!("SUBLINE_TERMINAL_SOCKET={}", sock.display());
    let mut found = Vec::new();
    for entry in std::fs::read_dir("/proc").unwrap().flatten() {
        let environ = std::fs::read(entry.path().join("environ")).unwrap_or_default();
        let comm = std::fs::read_to_string(entry.path().join("comm")).unwrap_or_default();
        if comm.starts_with("subline-termin") && environ.split(|b| *b == 0).any(|v| v == wanted.as_bytes()) {
            found.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    found
}

#[cfg(not(target_os = "linux"))]
fn daemons_on(sock: &std::path::Path) -> Vec<String> {
    let out = Command::new("lsof").arg("-t").arg(sock).output().map(|o| o.stdout).unwrap_or_default();
    String::from_utf8_lossy(&out).lines().map(str::to_owned).collect()
}

#[test]
fn a_view_back_in_the_history_stays_while_output_comes() {
    let daemon = Daemon::start("still");
    let mut a = daemon.client();
    a.send(Request::New { name: None, size: SIZE, cwd: None });
    a.send(Request::Input(b"for i in $(seq 1 100); do echo line-$i; done\n".to_vec()));
    a.until_text("line-100");
    a.send(Request::Scroll { offset: 60, above: 1 });
    a.until("history", |n| matches!(n, Notice::Screen(s) if s.offset == 60).then_some(()));
    let before = a.screen.as_ref().unwrap();
    assert_eq!((before.above, before.rows), (1, SIZE.rows + 1), "a line above the view");
    let seen = before.text();
    a.send(Request::Input(b"seq 1 10\n".to_vec()));
    a.until("more output", |n| matches!(n, Notice::Screen(s) if s.offset > 60).then_some(()));
    assert_eq!(a.screen.as_ref().unwrap().text(), seen, "the same lines shown");
}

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
    let program = daemon.dir.join("subline-terminald");
    std::fs::copy(env!("CARGO_BIN_EXE_subline-terminald"), &program).unwrap();
    // macOS's copy keeps the time, and the time tells an install from the one running.
    std::fs::File::options().write(true).open(&program).unwrap().set_modified(std::time::SystemTime::now()).unwrap();
    a.send(Request::Upgrade { program });
    wait("the connection to close", || match proto::read::<Notice>(&mut a.stream) {
        Ok(None) => Some(()),
        Err(e) if !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Some(()),
        _ => None,
    });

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

/// A shell attached as `name`, at its prompt.
fn attached(daemon: &Daemon, name: &str) -> Client {
    let mut c = daemon.client();
    c.send(Request::New { name: Some(name.into()), size: SIZE, cwd: None });
    c.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    c.until_text("$");
    c
}

/// bash reading the terminal's answer to `ask` up to `end`, then printing it visibly.
fn answer(ask: &str, end: &str) -> Vec<u8> {
    format!("bash -c \"printf '{ask}' > /dev/tty; IFS= read -r -s -t 2 -d \\$'{end}' a; printf '<%s>\\n' \\\"\\${{a#?}}\\\"\" | cat -v\n").into_bytes()
}

#[test]
fn programs_asking_for_the_windows_colours_get_them() {
    let daemon = Daemon::start("colours");
    let mut a = attached(&daemon, "c");
    let mut colors = proto::Colors::default();
    colors.background = [0x10, 0x20, 0x30];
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

#[test]
fn osc_52_reaches_the_window_and_notifications_too() {
    let daemon = Daemon::start("osc");
    let mut a = attached(&daemon, "o");
    a.send(Request::Input(b"printf '\\033]52;c;aGVsbG8=\\007'\n".to_vec()));
    a.until("the clipboard", |n| matches!(n, Notice::Clipboard(t) if t == "hello").then_some(()));
    a.send(Request::Input(b"printf '\\033]777;notify;Claude;waiting\\033\\\\'\n".to_vec()));
    a.until("the notification", |n| matches!(n, Notice::Notify { title, body } if title == "Claude" && body == "waiting").then_some(()));
    a.send(Request::Input(b"printf '\\033]9;done\\007'\n".to_vec()));
    a.until("iTerm2's", |n| matches!(n, Notice::Notify { title, body } if title.is_empty() && body == "done").then_some(()));
}

#[test]
fn after_the_first_screen_only_changed_rows_go() {
    let daemon = Daemon::start("rows");
    let mut a = attached(&daemon, "r");
    a.send(Request::Input(b"echo one-line\n".to_vec()));
    a.until_text("one-line");
    // Read off the wire, as `until` turns rows into screens.
    let mut b = daemon.client();
    b.send(Request::Attach { name: "r".into(), size: SIZE });
    b.until_text("one-line");
    b.send(Request::Input(b"echo two\n".to_vec()));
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
    a.send(Request::Input(format!("printf '%s\\n' {long}; seq 1 60\n").into_bytes()));
    a.until_text("60");
    a.send(Request::Scroll { offset: 38, above: 0 });
    let back = a.until("looking back", |n| match n {
        Notice::Screen(s) if s.offset == 38 => Some((s.text(), s.cols)),
        _ => None,
    });
    let (back, cols) = back;
    assert!(back.iter().any(|l| *l == long) && cols >= 200, "the long line whole: {back:?}");
    a.send(Request::Input(b"seq 100 130\n".to_vec()));
    a.until("more output, the view still", |n| match n {
        Notice::Screen(s) if s.offset > 38 => Some(assert_eq!(s.text(), back)),
        _ => None,
    });
}

#[test]
fn a_session_takes_the_environment_of_the_client_that_starts_it() {
    let daemon = Daemon::start("env");
    let mut a = daemon.client();
    let env = [format!("HOME={}", daemon.dir.display()), "SHELL=/bin/sh".into(), "PS1=$ ".into(), "FROM_CLIENT=mine".into()];
    a.send(Request::Environment(env.iter().map(|v| v.clone().into_bytes()).collect()));
    a.send(Request::New { name: Some("told".into()), size: SIZE, cwd: None });
    a.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    a.send(Request::Input(b"echo \"<$FROM_DAEMON|$FROM_CLIENT|$TERM_PROGRAM>\"\n".to_vec()));
    a.until_text("<|mine|subline-terminal>");
    // A client that tells none: the daemon's own.
    let mut b = daemon.client();
    b.send(Request::New { name: Some("untold".into()), size: SIZE, cwd: None });
    b.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    b.send(Request::Input(b"echo \"<$FROM_DAEMON|$FROM_CLIENT>\"\n".to_vec()));
    b.until_text("<leaked|>");
}

/// A client environment for a bash session in the daemon's folder: what `PATH` finds bash with.
#[cfg(target_os = "macos")]
fn bash_env(daemon: &Daemon, more: &[&str]) -> Vec<Vec<u8>> {
    let path = std::env::var("PATH").unwrap_or_default();
    let bash = std::env::split_paths(&path).map(|d| d.join("bash")).find(|p| p.is_file()).expect("a bash");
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

#[test]
fn a_session_is_peeked_at_without_attaching_and_back_up_its_history() {
    let daemon = Daemon::start("peek");
    let mut a = attached(&daemon, "busy");
    a.send(Request::Input(b"for i in $(seq 1 100); do echo line-$i; done\n".to_vec()));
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
    assert_eq!(now.text()[2..], ["line-99", "line-100", "$"], "the last lines, not the blank rows under them");
    assert!(now.cursor.visible && now.cursor.row == 4);
    let back = peek(50);
    assert_eq!((back.offset, back.text()[4].as_str()), (50, "line-51"));
    assert!(!back.cursor.visible);
    let top = peek(10_000);
    assert_eq!((top.offset, top.history), (top.history, top.history), "clamped to the history");
    assert!(top.text()[0].starts_with("for i in") || top.text()[0].starts_with("$"), "{:?}", top.text());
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
    a.send(Request::Send { name: "a".into(), bytes: b"echo out\n".to_vec() });
    watcher.until("output no window saw", |n| matches!(n, Notice::Sessions(s) if s.iter().any(|s| s.name == "a" && s.unseen)).then_some(()));
    a.send(Request::Send { name: "a".into(), bytes: b"printf '\\a'; printf '\\e]9;done\\a'\n".to_vec() });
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

#[test]
fn the_window_that_used_a_session_last_has_its_size() {
    let daemon = Daemon::start("owner");
    let mut wide = attached(&daemon, "s");
    let small = Size { cols: 40, rows: 12, ..SIZE };
    let mut narrow = daemon.client();
    narrow.send(Request::Attach { name: "s".into(), size: small });
    narrow.until("narrow, attached last", |n| matches!(n, Notice::Screen(s) if s.cols == 40).then_some(()));
    wide.send(Request::Resize(SIZE));
    std::thread::sleep(Duration::from_millis(200));
    narrow.send(Request::Input(b"tput cols\n".to_vec()));
    narrow.until("still the narrow window's", |n| match n {
        Notice::Screen(s) => s.text().iter().any(|l| l == "40").then_some(()),
        _ => None,
    });
    wide.send(Request::Focus(true));
    wide.send(Request::Input(b"tput cols\n".to_vec()));
    wide.until("the wide window's once it has the keys", |n| match n {
        Notice::Screen(s) => s.text().iter().any(|l| l == "80").then_some(()),
        _ => None,
    });
    let used = wide.sessions()[0].used_ms;
    assert!(used > 0);
    wide.send(Request::Detach);
    narrow.until("the one left has its size", |n| matches!(n, Notice::Screen(s) if s.cols == 40).then_some(()));
}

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
    a.send(Request::Input(b"for i in $(seq 1 100); do echo line-$i; done\n".to_vec()));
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
