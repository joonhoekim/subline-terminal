//! What the tests share: the daemon they start, the lines they type into its shells, and what
//! they ask of its clients.

#[cfg(unix)]
use std::process::Command;
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[cfg(windows)]
use subline_terminal_proto::Stream;
use subline_terminal_proto::{self as proto, Act, Exit, Notice, Request, Screen, SessionId, SessionInfo, Size, Ticket};
#[cfg(windows)]
pub use subline_terminal_testkit::daemon::system;
pub use subline_terminal_testkit::daemon::{Client, Daemon};
#[cfg(unix)]
pub use subline_terminal_testkit::{bash, bash_marks_commands, has_bash};
#[cfg(unix)]
use subline_terminal_testkit::{reinstall, wait};

/// The daemon under test in a folder of its own, its shell's prompt `$ ` and `FROM_DAEMON` in
/// its environment.
pub fn start(name: &str) -> Daemon {
    start_program(name, env!("CARGO_BIN_EXE_subline-terminald").as_ref())
}

/// As [`start`], of another build of the daemon.
pub fn start_program(name: &str, program: &Path) -> Daemon {
    Daemon::start_with(name, program, |daemon| {
        daemon.env(PROMPT.0, PROMPT.1).env("FROM_DAEMON", "leaked");
    })
}

/// As [`start`], with `settings` in its settings file and a shell script `script` as `program`,
/// first on its PATH.
#[cfg(unix)]
pub fn start_with_program(name: &str, settings: &str, program: &str, script: &str) -> Daemon {
    Daemon::start_with(name, env!("CARGO_BIN_EXE_subline-terminald").as_ref(), |daemon| {
        let home = daemon.get_envs().find(|(k, _)| *k == "HOME").and_then(|(_, v)| v);
        let dir = PathBuf::from(home.expect("a home"));
        std::fs::create_dir_all(dir.join("subline-terminal")).unwrap();
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::write(dir.join("subline-terminal/config.toml"), settings).unwrap();
        let program = dir.join("bin").join(program);
        std::fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&program, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let path = format!("{}:{}", dir.join("bin").display(), std::env::var("PATH").unwrap_or_default());
        daemon.env(PROMPT.0, PROMPT.1).env("PATH", path);
    })
}

/// The size the tests' windows have.
pub const SIZE: Size = Size { cols: 80, rows: 24, cell_width: 10, cell_height: 20 };

/// The shell the daemon's sessions run.
#[cfg(unix)]
pub const SHELL: &str = "/bin/sh";

/// The variable that sets the prompt of the daemon's shell, and what makes it `$ `.
#[cfg(unix)]
pub const PROMPT: (&str, &str) = ("PS1", "$ ");

#[cfg(windows)]
pub const PROMPT: (&str, &str) = ("PROMPT", "$$$S");

/// A line typed into the shell: sh's, or cmd's on Windows.
pub fn line(unix: &str, windows: &str) -> Vec<u8> {
    if cfg!(windows) { format!("{windows}\r") } else { format!("{unix}\n") }.into_bytes()
}

/// A line that has the shell print `format` (printf's escapes): printf, or on Windows cmd's
/// `type` of a file with those bytes.
pub fn printf(daemon: &Daemon, format: &str) -> Vec<u8> {
    if !cfg!(windows) {
        return format!("printf '{format}'\n").into_bytes();
    }
    let bytes = unescaped(format);
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let file = daemon.dir.join(format!("printed-{}", NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    std::fs::write(&file, bytes).unwrap();
    format!("type \"{}\"\r", file.display()).into_bytes()
}

/// `format` with the escapes of printf the tests use read from its start, each once: the `a`
/// after `\\` is a letter.
fn unescaped(format: &str) -> String {
    const ESCAPES: [(&str, &str); 7] = [("\\\\", "\\"), ("\\033", "\x1b"), ("\\e", "\x1b"), ("\\007", "\x07"), ("\\a", "\x07"), ("\\r", "\r"), ("\\n", "\n")];
    let (mut out, mut rest) = (String::new(), format);
    while let Some(c) = rest.chars().next() {
        match ESCAPES.iter().find(|(escape, _)| rest.starts_with(escape)) {
            Some((escape, is)) => {
                out.push_str(is);
                rest = &rest[escape.len()..];
            }
            None => {
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    out
}

#[test]
fn the_escapes_printed_on_windows_are_read_as_printf_reads_them() {
    assert_eq!(unescaped("\\033]0;t\\007\\e[m\\a\\r\\n"), "\x1b]0;t\x07\x1b[m\x07\r\n");
    assert_eq!(unescaped("\\033\\\\after\\n"), "\x1b\\after\n", "a backslash, then a word");
}

/// A line that has the session's title be `title` and stay so: the escape printed, or on Windows
/// cmd's own `title`. There the console tells the title it has when it sends the screen, and cmd
/// puts its own back as a command ends: a title a program printed is gone before it is told.
pub fn title(title: &str) -> Vec<u8> {
    line(&format!("printf '\\033]2;{title}\\007'"), &format!("title {title}"))
}

/// Whether the title told is the one [`title`] set: cmd run as an administrator says so before it.
pub fn titled(told: &str, title: &str) -> bool {
    if cfg!(windows) { told.ends_with(title) } else { told == title }
}

/// A line that has the shell print `line-1` to `line-100`, a line each.
pub fn hundred() -> Vec<u8> {
    line("for i in $(seq 1 100); do echo line-$i; done", "for /l %i in (1,1,100) do @echo line-%i")
}

/// A line that has the shell print how many columns its terminal has.
pub fn cols() -> Vec<u8> {
    line("tput cols", "powershell -NoProfile -Command [Console]::WindowWidth")
}

/// A session of [`SIZE`] in the daemon's folder: `name`, else chosen at random, running `command`, else
/// the shell.
pub fn new_session(name: Option<&str>, command: Vec<String>) -> Request {
    Request::New { name: name.map(str::to_owned), size: SIZE, cwd: None, command }
}

/// [`new_session`] made by `c`, which is attached to it once this returns.
pub fn make(c: &mut Client, name: Option<&str>, command: Vec<String>) {
    c.send(new_session(name, command));
    c.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
}

/// A shell attached as `name`, at its prompt.
pub fn attached(daemon: &Daemon, name: &str) -> Client {
    let mut c = daemon.client();
    make(&mut c, Some(name), Vec::new());
    c.until_text("$");
    c
}

/// [`attached`], the shell as the program the session was started with: a session that stays
/// listed when the shell ends with another code than 0.
pub fn attached_to_program(daemon: &Daemon, name: &str) -> Client {
    let mut c = daemon.client();
    make(&mut c, Some(name), vec![shell_program()]);
    c.until_text("$");
    c
}

/// Sessions `names` made by `c`, the last attached.
pub fn made(c: &mut Client, names: &[&str]) {
    for name in names {
        c.send(new_session(Some(name), Vec::new()));
        c.until("attached", |n| matches!(n, Notice::Attached { name: made } if made == name).then_some(()));
    }
}

/// The session `name` of `list`.
pub fn info_of(list: &[SessionInfo], name: &str) -> SessionInfo {
    list.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("no session {name} in {list:?}")).clone()
}

/// Context switches of all of `pid`'s threads, and the CPU it took in clock ticks.
#[cfg(target_os = "linux")]
pub fn woken(pid: u32) -> (u64, u64) {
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

/// Waits until process `pid` has not run for half a second, and gives [`woken`] as it is then.
#[cfg(target_os = "linux")]
pub fn at_rest(pid: u32) -> (u64, u64) {
    let (mut seen, mut since) = (woken(pid), Instant::now());
    wait("the daemon at rest", || {
        let now = woken(pid);
        if now != seen {
            (seen, since) = (now, Instant::now());
        }
        (since.elapsed() >= Duration::from_millis(500)).then_some(seen)
    })
}

/// The daemons, by pid, that have the socket `sock`.
#[cfg(target_os = "linux")]
pub fn daemons_on(sock: &std::path::Path) -> Vec<String> {
    let daemon = |pid: &i32| std::fs::read_to_string(format!("/proc/{pid}/comm")).is_ok_and(|c| c.starts_with("subline-termin"));
    subline_terminal_testkit::processes_with("SUBLINE_TERMINAL_SOCKET", sock).iter().filter(|p| daemon(p)).map(i32::to_string).collect()
}

/// The daemons, by pid, that have the socket `sock` open.
#[cfg(target_os = "macos")]
pub fn daemons_on(sock: &std::path::Path) -> Vec<String> {
    let out = Command::new("lsof").arg("-t").arg(sock).output().map(|o| o.stdout).unwrap_or_default();
    String::from_utf8_lossy(&out).lines().map(str::to_owned).collect()
}

/// Ends the daemons on `sock`: the ones a client started, which no [`Daemon`] holds.
#[cfg(unix)]
pub fn end_daemons_on(sock: &std::path::Path) {
    for pid in daemons_on(sock) {
        let _ = Command::new("kill").arg(pid).status();
    }
}

/// Asked to become another program with no session running, a Windows daemon ends.
#[cfg(windows)]
pub fn end_daemons_on(sock: &std::path::Path) {
    if let Ok(mut daemon) = Stream::connect(sock) {
        let _ = proto::write(&mut daemon, &Request::HotRestart { program: "elsewhere".into() });
        let _ = proto::read::<Notice>(&mut daemon);
    }
}

/// A client environment for a bash session in the daemon's folder: what `PATH` finds bash with.
#[cfg(unix)]
pub fn bash_env(daemon: &Daemon, more: &[&str]) -> Vec<Vec<u8>> {
    let path = std::env::var("PATH").unwrap_or_default();
    let bash = bash();
    let mut env = vec![format!("HOME={}", daemon.dir.display()), format!("SHELL={}", bash.display()), format!("PATH={path}")];
    env.extend(more.iter().map(|v| v.to_string()));
    env.into_iter().map(String::into_bytes).collect()
}

/// A session `name` of `bash` with `rc` as what it reads first (a login bash on macOS, an
/// interactive one elsewhere), at the prompt `prompt`.
#[cfg(unix)]
pub fn bash_session(daemon: &Daemon, bash: &str, rc: &str, name: &str, prompt: &str) -> Client {
    std::fs::write(daemon.dir.join(".bash_profile"), rc).unwrap();
    std::fs::write(daemon.dir.join(".bashrc"), rc).unwrap();
    let path = std::env::var("PATH").unwrap_or_default();
    let env = [format!("HOME={}", daemon.dir.display()), format!("SHELL={bash}"), format!("PATH={path}")];
    let mut c = daemon.client();
    c.send(Request::Environment(env.into_iter().map(String::into_bytes).collect()));
    make(&mut c, Some(name), Vec::new());
    c.until_text(prompt);
    c
}

/// A PowerShell session in `cwd` (the user's profile read, as it always is), at its prompt. Its
/// window is wide: the prompt has the folder's whole path in it, and is read on one row.
#[cfg(windows)]
pub fn powershell(daemon: &Daemon, name: &str, cwd: &std::path::Path) -> Client {
    let mut c = daemon.client();
    let mut env: Vec<Vec<u8>> =
        std::env::vars_os().filter(|(k, _)| k != "SHELL").map(|(k, v)| [proto::env::os_bytes(&k), b"=".to_vec(), proto::env::os_bytes(&v)].concat()).collect();
    env.push(format!("SHELL={}", system(r"WindowsPowerShell\v1.0\powershell.exe").display()).into_bytes());
    c.send(Request::Environment(env));
    c.send(Request::New { name: Some(name.into()), size: Size { cols: 240, ..SIZE }, cwd: Some(cwd.to_owned()), command: Vec::new() });
    c.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    c.until("the prompt", |n| match n {
        Notice::Screen(s) => s.text().iter().any(|l| l.starts_with("PS ") && l.ends_with('>')).then_some(()),
        _ => None,
    });
    c
}

/// A line that has bash ask the terminal `ask`, read its answer up to `end` and print it
/// visibly. `end` is the answer's last byte: what is left unread, the shell reads as typed.
#[cfg(unix)]
pub fn answer(ask: &str, end: &str) -> Vec<u8> {
    named("", ask, end)
}

/// As [`answer`], with `name` before what it prints: to tell it from an answer still on the screen.
#[cfg(unix)]
pub fn named(name: &str, ask: &str, end: &str) -> Vec<u8> {
    asking(name, ask, "", end, 10)
}

/// As [`answer`], of what is not to be answered: bash gives up after a second, and prints `<>`.
#[cfg(unix)]
pub fn unanswered(ask: &str, end: &str) -> Vec<u8> {
    asking("", ask, "", end, 1)
}

/// As [`answer`], saying `ready` once it has asked (not so spelt in the line typed, which the
/// screen shows first).
#[cfg(unix)]
pub fn listen(ask: &str, end: &str) -> Vec<u8> {
    asking("", ask, "echo rea''dy; ", end, 10)
}

/// The line of [`answer`]: bash runs `then` once it has asked, and waits `secs` seconds for the
/// answer. The terminal's echo is off from before it asks: an answer that came before bash
/// read would be echoed onto the line the answer is printed on.
#[cfg(unix)]
fn asking(name: &str, ask: &str, then: &str, end: &str, secs: u32) -> Vec<u8> {
    let read = format!("IFS= read -r -s -t {secs} -d \\$'{end}' a");
    format!("bash -c \"stty -echo; printf '{ask}' > /dev/tty; {then}{read}; stty echo; printf '{name}<%s>\\n' \\\"\\${{a#?}}\\\"\" | cat -v\n").into_bytes()
}

/// Has the daemon become another install of itself, which takes the sessions over; `a` asked.
#[cfg(unix)]
pub fn hot_restart(daemon: &Daemon, a: &mut Client) {
    hot_restart_into(installed(daemon), a);
}

/// As [`hot_restart`], into `program`, installed before.
#[cfg(unix)]
pub fn hot_restart_into(program: PathBuf, a: &mut Client) {
    a.send(Request::HotRestart { program });
    assert_eq!(hot_restart_over(a), None);
}

/// Waits for the hot restart `a` asked for to be over: the daemon became the other program and
/// the connection closed (none), or it stayed and said why.
#[cfg(unix)]
pub fn hot_restart_over(a: &mut Client) -> Option<String> {
    wait("the hot restart to be over", || match proto::read::<Notice>(&mut a.stream) {
        Ok(None) => Some(None),
        Ok(Some(Notice::Error(refusal))) => Some(Some(refusal)),
        Err(e) if !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Some(None),
        _ => None,
    })
}

/// A FIFO `name` in the daemon's folder: what holds a program until the test has it go on.
#[cfg(unix)]
pub fn fifo(daemon: &Daemon, name: &str) -> PathBuf {
    let fifo = daemon.dir.join(name);
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    fifo
}

/// Another install of the daemon under test, to hot restart into.
#[cfg(unix)]
pub fn installed(daemon: &Daemon) -> PathBuf {
    let program = daemon.dir.join("subline-terminald");
    reinstall(env!("CARGO_BIN_EXE_subline-terminald").as_ref(), &program);
    program
}

/// The end to write of the FIFO `fifo`, once a program has it open to read or waits to: the
/// program has come to its read.
#[cfg(unix)]
pub fn reader_of(fifo: &Path) -> std::fs::File {
    use std::os::unix::fs::OpenOptionsExt;
    wait("a program reading the fifo", || std::fs::OpenOptions::new().write(true).custom_flags(libc::O_NONBLOCK).open(fifo).ok())
}

/// A session in the middle of an escape: its reader waits for the rest when told to stop.
/// The mark and the half escape are one write of the shell's, which the reader takes whole: a
/// screen with the mark was made after the escape began.
#[cfg(unix)]
pub fn mid_escape(daemon: &Daemon) -> Client {
    let mut c = attached(daemon, "mid");
    c.send(Request::Input(b"printf 'mar%s\\033]2;half' ked; sleep 60\n".to_vec()));
    c.until_text("marked");
    c
}

/// A window's layout with the sessions `names` in a row, the pane numbered `focus` focused.
pub fn layout(names: &[&str], focus: u32) -> proto::SavedLayout {
    use proto::layout::{Dir, Mode, SavedNode};
    let children = names.iter().map(|n| (1000 / names.len() as u16, SavedNode::Pane(n.to_string()))).collect();
    proto::SavedLayout { mode: Mode::MasterStack, root: SavedNode::Split { dir: Dir::Row, children }, focus, zoom: false }
}

/// The newest batch of layouts the daemon kept and not taken yet, taken by `c`; none when all
/// were taken.
pub fn take_layouts(c: &mut Client) -> Vec<proto::SavedLayout> {
    c.send(Request::TakeLayouts);
    c.until("the layouts", |n| match n {
        Notice::Layouts(batch) => Some(batch.clone()),
        _ => None,
    })
}

/// A terminal of the test's own that draws what a client attached as bytes is sent.
pub struct Outside {
    pub client: Client,
    /// The terminal the bytes are drawn in.
    pub term: alacritty_terminal::Term<alacritty_terminal::event::VoidListener>,
    pub parser: alacritty_terminal::vte::ansi::Processor,
    /// All the bytes it was sent.
    pub bytes: Vec<u8>,
}

impl Outside {
    /// Attached to the session `name` as bytes, at `size`; with `cwd`, the session is made there
    /// when there is none.
    pub fn attach(daemon: &Daemon, name: &str, size: Size, cwd: Option<PathBuf>) -> Self {
        use alacritty_terminal::term::{Config, test::TermSize};
        let mut client = daemon.client();
        client.send(Request::AttachBytes { name: name.into(), size, cwd });
        client.until("attached as bytes", |n| matches!(n, Notice::Attached { .. }).then_some(()));
        let term =
            alacritty_terminal::Term::new(Config::default(), &TermSize::new(size.cols as usize, size.rows as usize), alacritty_terminal::event::VoidListener);
        Self { client, term, parser: Default::default(), bytes: Vec::new() }
    }

    /// The lines of its screen.
    pub fn text(&self) -> Vec<String> {
        use alacritty_terminal::{grid::Dimensions, index::Line};
        let grid = self.term.grid();
        (0..grid.screen_lines() as i32).map(|l| grid[Line(l)].into_iter().map(|c| c.c).collect::<String>().trim_end().to_owned()).collect()
    }

    /// Draws what comes until its screen is the one `window` shows, and `shows` is so of it.
    /// Both are read on: a screen of the window's from before the last output is one the
    /// outside may never show. Trailing blank rows are cut, and pictures are blanks here.
    #[cfg(unix)]
    pub fn until_like(&mut self, what: &str, window: &mut Client, shows: impl Fn(&Screen) -> bool) {
        let trim = |mut t: Vec<String>| {
            t.truncate(t.iter().rposition(|l| !l.is_empty()).map_or(0, |i| i + 1));
            t
        };
        let blanked = |l: &String| l.replace(proto::IMAGE_CELL, " ").replace(|c| proto::image::number(c).is_some(), "").trim_end().to_owned();
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            // Answered after the screens sent before.
            window.sessions();
            self.take(Duration::from_millis(50));
            let screen = window.screen.as_ref().expect("a window's screen");
            let (outside, want) = (trim(self.text()), trim(screen.text().iter().map(blanked).collect()));
            if outside == want && shows(screen) {
                return;
            }
            assert!(Instant::now() < deadline, "{what}: the outside {outside:?}, the window {want:?}");
        }
    }

    /// Draws what comes in `time`; whether the session ended, and how.
    pub fn take(&mut self, time: Duration) -> Option<Exit> {
        let until = Instant::now() + time;
        while Instant::now() < until {
            match proto::read::<Notice>(&mut self.client.stream) {
                Ok(Some(Notice::Bytes(b))) => {
                    self.parser.advance(&mut self.term, &b);
                    self.bytes.extend(b);
                }
                Ok(Some(Notice::Exited(exit))) => return Some(exit),
                Ok(Some(_)) => {}
                Ok(None) => panic!("the daemon hung up"),
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                Err(e) => panic!("{e}"),
            }
        }
        None
    }
}

/// Two pixels side by side, red then green, as RGBA in base64.
pub const RED_GREEN: &str = "/wAA/wD/AP8=";
/// As [`RED_GREEN`], blue then white.
pub const BLUE_WHITE: &str = "AAD///////8=";

/// The screen's pictures once `f` finds them so.
pub fn pictures(c: &mut Client, what: &str, f: impl Fn(&[proto::ImageRef]) -> bool) -> Screen {
    c.until(what, |n| match n {
        Notice::Screen(s) if f(&s.images) => Some(s.clone()),
        _ => None,
    })
}

/// The picture `id` as the daemon has it: its version, width, height and pixels.
pub fn picture(c: &mut Client, id: u32) -> (u32, u32, u32, Vec<u8>) {
    c.send(Request::Image { id });
    c.until("the picture", |n| match n {
        Notice::Image { id: got, version, width, height, rgba } if *got == id => Some((*version, *width, *height, rgba.clone())),
        _ => None,
    })
}

/// What `run --beside --name NAME -- sh` in session `of` asks: the session made and left at once,
/// then shown beside `of`.
pub fn run_beside(daemon: &Daemon, of: SessionId, name: &str) -> Client {
    let mut cli = daemon.client();
    cli.send(new_session(Some(name), vec![shell_program()]));
    cli.until("made", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    cli.send(Request::Detach);
    cli.send(Request::named(name, Act::ShowBeside { of, focus: false, place: None }));
    cli
}

/// The shell as a command of one word: sh, or cmd on Windows.
pub fn shell_program() -> String {
    #[cfg(unix)]
    return SHELL.into();
    #[cfg(windows)]
    return system("cmd.exe").to_string_lossy().into_owned();
}

/// What `c` is told to show beside a session of its window: the name, whether to focus it, the ticket.
pub fn told_to_show(c: &mut Client) -> (String, bool, Ticket) {
    c.until("told to show a session beside", |n| match n {
        Notice::ShowBeside { name, focus, ticket, .. } => Some((name.clone(), *focus, *ticket)),
        _ => None,
    })
}

/// The answer `c` gets to having asked for a session to be shown beside: the session's number and how it went.
pub fn shown(c: &mut Client) -> (SessionId, Result<(), String>) {
    c.until("the answer", |n| match n {
        Notice::Shown { id, result } => Some((*id, result.clone())),
        _ => None,
    })
}

/// Asks, as `c`, for the session `name` to run `command` in place of its program.
#[cfg(unix)]
pub fn respawn(c: &mut Client, name: &str, command: &[&str]) {
    let id = info_of(&c.sessions(), name).id;
    c.send(Request::numbered(id, Act::Respawn { command: command.iter().map(|w| w.to_string()).collect(), cwd: None }));
}
