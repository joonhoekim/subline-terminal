//! What the tests share: the daemon they start, the lines they type into its shells, and what
//! they ask of its clients.

use std::{
    path::PathBuf,
    process::{Child, Command},
    time::{Duration, Instant},
};

#[cfg(unix)]
use subline_terminal_proto::Act;
use subline_terminal_proto::{self as proto, Notice, Request, Screen, SessionInfo, Size, Stream};
#[cfg(unix)]
use subline_terminal_testkit::reinstall;
use subline_terminal_testkit::{remove, scratch, wait};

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

#[cfg(windows)]
pub fn system(program: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").expect("SystemRoot")).join("System32").join(program)
}

pub struct Daemon {
    pub child: Child,
    pub dir: PathBuf,
}

impl Daemon {
    pub fn start(name: &str) -> Self {
        Self::start_program(name, env!("CARGO_BIN_EXE_subline-terminald").as_ref())
    }

    pub fn start_program(name: &str, program: &std::path::Path) -> Self {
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

    pub fn client(&self) -> Client {
        let client = self.client_of_any_version();
        assert!(matches!(client.notices.last(), Some(Notice::Hello { version, .. }) if *version == proto::VERSION), "{:?}", client.notices.last());
        client
    }

    /// A client of a daemon of whatever protocol: of an older one, it says only what that one
    /// knows too.
    pub fn client_of_any_version(&self) -> Client {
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

pub struct Client {
    pub stream: Stream,
    pub screen: Option<Screen>,
    pub notices: Vec<Notice>,
}

impl Client {
    pub fn send(&mut self, request: Request) {
        proto::write(&mut self.stream, &request).unwrap();
    }

    /// Reads notices until `f` finds what it waits for in one of them.
    pub fn until<T>(&mut self, what: &str, mut f: impl FnMut(&Notice) -> Option<T>) -> T {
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

    pub fn until_text(&mut self, text: &str) {
        self.until(text, |n| match n {
            Notice::Screen(s) => s.text().iter().any(|l| l.contains(text)).then_some(()),
            _ => None,
        });
    }

    pub fn sessions(&mut self) -> Vec<SessionInfo> {
        self.send(Request::List);
        self.until("the list", |n| match n {
            Notice::Sessions(s) => Some(s.clone()),
            _ => None,
        })
    }

    pub fn take_layouts(&mut self) -> Vec<proto::Layout> {
        self.send(Request::TakeLayouts);
        self.until("the layouts", |n| match n {
            Notice::Layouts(batch) => Some(batch.clone()),
            _ => None,
        })
    }
}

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

/// A line that has the shell print `line-1` to `line-100`, a line each.
pub fn hundred() -> Vec<u8> {
    line("for i in $(seq 1 100); do echo line-$i; done", "for /l %i in (1,1,100) do @echo line-%i")
}

/// A line that has the shell print how many columns its terminal has.
pub fn cols() -> Vec<u8> {
    line("tput cols", "powershell -NoProfile -Command [Console]::WindowWidth")
}

/// A shell attached as `name`, at its prompt.
pub fn attached(daemon: &Daemon, name: &str) -> Client {
    let mut c = daemon.client();
    c.send(Request::New { name: Some(name.into()), size: SIZE, cwd: None });
    c.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    c.until_text("$");
    c
}

/// Sessions `names` made by `c`, the last attached.
pub fn made(c: &mut Client, names: &[&str]) {
    for name in names {
        c.send(Request::New { name: Some(name.to_string()), size: SIZE, cwd: None });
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
        let _ = proto::write(&mut daemon, &Request::Upgrade { program: "elsewhere".into() });
        let _ = proto::read::<Notice>(&mut daemon);
    }
}

/// The bash `PATH` finds.
#[cfg(unix)]
pub fn path_bash() -> PathBuf {
    std::env::split_paths(&std::env::var("PATH").unwrap_or_default()).map(|d| d.join("bash")).find(|p| p.is_file()).expect("a bash")
}

/// A client environment for a bash session in the daemon's folder: what `PATH` finds bash with.
#[cfg(unix)]
pub fn bash_env(daemon: &Daemon, more: &[&str]) -> Vec<Vec<u8>> {
    let path = std::env::var("PATH").unwrap_or_default();
    let bash = path_bash();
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
    c.send(Request::New { name: Some(name.into()), size: SIZE, cwd: None });
    c.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    c.until_text(prompt);
    c
}

/// A PowerShell session in `cwd` (the user's profile read, as it always is), at its prompt.
#[cfg(windows)]
pub fn powershell(daemon: &Daemon, name: &str, cwd: &std::path::Path) -> Client {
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

/// bash reading the terminal's answer to `ask` up to `end`, then printing it visibly.
#[cfg(unix)]
pub fn answer(ask: &str, end: &str) -> Vec<u8> {
    named("", ask, end)
}

/// As [`answer`], with `name` before what it prints: to tell it from an answer still on the screen.
#[cfg(unix)]
pub fn named(name: &str, ask: &str, end: &str) -> Vec<u8> {
    format!("bash -c \"printf '{ask}' > /dev/tty; IFS= read -r -s -t 2 -d \\$'{end}' a; printf '{name}<%s>\\n' \\\"\\${{a#?}}\\\"\" | cat -v\n").into_bytes()
}

/// As [`answer`], saying `ready` once it has asked (not so spelt in the line typed, which the
/// screen shows first) and waiting longer for what comes.
#[cfg(unix)]
pub fn listen(ask: &str, end: &str) -> Vec<u8> {
    format!("bash -c \"printf '{ask}' > /dev/tty; echo rea''dy; IFS= read -r -s -t 10 -d \\$'{end}' a; printf '<%s>\\n' \\\"\\${{a#?}}\\\"\" | cat -v\n")
        .into_bytes()
}

/// Has the daemon become another install of itself, which takes the sessions over; `a` asked.
#[cfg(unix)]
pub fn upgrade(daemon: &Daemon, a: &mut Client) {
    let program = daemon.dir.join("subline-terminald");
    reinstall(env!("CARGO_BIN_EXE_subline-terminald").as_ref(), &program);
    a.send(Request::Upgrade { program });
    wait("the connection to close", || match proto::read::<Notice>(&mut a.stream) {
        Ok(None) => Some(()),
        Err(e) if !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Some(()),
        _ => None,
    });
}

/// A session in the middle of an escape: its reader waits for the rest when told to stop.
#[cfg(unix)]
pub fn mid_escape(daemon: &Daemon) -> Client {
    let mut c = attached(daemon, "mid");
    c.send(Request::Input(b"printf 'mar%s\\033]2;half' ked; sleep 60\n".to_vec()));
    c.until_text("marked");
    std::thread::sleep(Duration::from_millis(200));
    c
}

/// A window's layout with the sessions `names` in a row, the pane numbered `focus` focused.
pub fn layout(names: &[&str], focus: u32) -> proto::Layout {
    use proto::layout::{Dir, Mode, Node};
    let children = names.iter().map(|n| (1000 / names.len() as u16, Node::Pane(n.to_string()))).collect();
    proto::Layout { mode: Mode::MasterStack, root: Node::Split { dir: Dir::Row, children }, focus, zoom: false }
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

    /// Draws what comes until its screen is the window's (`text`, trailing blank rows cut).
    #[cfg(unix)]
    pub fn until_like(&mut self, what: &str, text: &[String]) {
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
    pub fn take(&mut self, time: Duration) -> Option<Option<i32>> {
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
pub fn run_beside(daemon: &Daemon, of: u64, name: &str) -> Client {
    let mut cli = daemon.client();
    cli.send(Request::Run { name: Some(name.into()), size: SIZE, cwd: None, command: vec![shell_program()] });
    cli.until("made", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    cli.send(Request::Detach);
    cli.send(Request::ShowBeside { of, name: name.into(), focus: false });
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
pub fn told_to_show(c: &mut Client) -> (String, bool, u64) {
    c.until("told to show a session beside", |n| match n {
        Notice::ShowBeside { name, focus, ticket } => Some((name.clone(), *focus, *ticket)),
        _ => None,
    })
}

/// The answer `c` gets to having asked for a session to be shown beside: the session's number and how it went.
pub fn shown(c: &mut Client) -> (u64, Result<(), String>) {
    c.until("the answer", |n| match n {
        Notice::Shown { id, result } => Some((*id, result.clone())),
        _ => None,
    })
}

/// Asks, as `c`, for the session `name` to run `command` in place of its program.
#[cfg(unix)]
pub fn respawn(c: &mut Client, name: &str, command: &[&str]) {
    let id = info_of(&c.sessions(), name).id;
    c.send(Request::OfSession { id, act: Act::Respawn { command: command.iter().map(|w| w.to_string()).collect(), cwd: None } });
}
