//! A session's ConPTY and its program, through alacritty_terminal's own: with no exec to hand
//! them over, they live and end with this daemon.

use std::{
    ffi::OsString,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use alacritty_terminal::{
    event::{OnResize, WindowSize},
    tty::{self, ChildEvent, EventedPty, EventedReadWrite, Options, Shell},
};
use polling::{Event, PollMode, Poller};

use crate::notes::Output;

pub struct Pty {
    output: Output<Conout>,
    pid: i32,
}

/// alacritty's ConPTY, its output read through.
pub struct Conout(tty::Pty);

impl Read for Conout {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.reader().read(buf)
    }
}

/// Nothing: who is in front is asked of the shell's process.
#[derive(Clone, Copy)]
pub struct Fd;

type Vars = [(OsString, OsString)];

impl Pty {
    /// `$SHELL` when it names a file as Windows does, else PowerShell (`pwsh.exe`, else
    /// `powershell.exe`) on a new ConPTY, in `cwd` when it is a folder, for session `name`, with
    /// `env` (the asking client's; none: the daemon's own); bash and PowerShell with the
    /// terminal's integration after the user's own start. With `program` (a program and its
    /// arguments), that instead of the shell.
    pub fn spawn(size: WindowSize, cwd: Option<&Path>, name: &str, env: Option<&Vars>, program: Option<&[String]>) -> io::Result<Self> {
        let mut vars: Vec<(OsString, OsString)> = env.map_or_else(|| std::env::vars_os().collect(), <[_]>::to_vec);
        let var = |vars: &Vars, key: &str| vars.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.clone());
        let path = var(&vars, "PATH");
        let (program, args) = match program {
            Some([program, args @ ..]) => (program.clone(), args.to_vec()),
            _ => {
                let shell = var(&vars, "SHELL")
                    .map(PathBuf::from)
                    .filter(|s| s.is_absolute() && s.is_file())
                    .or_else(|| which("pwsh.exe", path.as_deref()))
                    .map_or_else(|| "powershell.exe".into(), |s| s.to_string_lossy().into_owned());
                let args = integration(&shell);
                (shell, args)
            }
        };
        let not_found = || io::Error::new(io::ErrorKind::NotFound, format!("{program}: not found"));
        let found = which(&program, path.as_deref()).ok_or_else(not_found)?;
        if let Some(bin) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("subline-terminal.exe"))).filter(|b| b.is_file()) {
            set(&mut vars, "SUBLINE_TERMINAL_BIN", bin.into());
        }
        // The client's own folder as MSYS gave it (`C:/x`), which bash would keep.
        vars.retain(|(k, _)| !k.eq_ignore_ascii_case("PWD"));
        set(&mut vars, "SUBLINE_TERMINAL_SESSION", name.into());
        set(&mut vars, "TERM", "xterm-256color".into());
        set(&mut vars, "COLORTERM", "truecolor".into());
        set(&mut vars, "TERM_PROGRAM", "subline-terminal".into());
        let found = found.to_string_lossy().into_owned();
        // alacritty writes the program into the command line as it is.
        let found = if found.contains(' ') { format!("\"{found}\"") } else { found };
        let options = Options {
            shell: Some(Shell::new(found, args)),
            working_directory: cwd.filter(|d| d.is_dir()).map(Path::to_owned),
            drain_on_exit: true,
            env: Default::default(),
            escape_args: true,
        };
        let pty = with_environment(&vars, || tty::new(&options, size, 0)).map_err(|e| io::Error::new(e.kind(), format!("{program}: {e}")))?;
        let pid = pty.child_watcher().pid().map_or(0, |p| p.get() as i32);
        Ok(Self { output: Output::new(Conout(pty)), pid })
    }

    /// Where what the output tells beside the terminal (notifications, the folder) goes.
    pub fn found_to(&mut self, f: impl FnMut(crate::notes::Found) + Send + 'static) {
        self.output.found_to(f);
    }

    pub fn fd(&self) -> Fd {
        Fd
    }

    pub fn pid(&self) -> i32 {
        self.pid
    }
}

fn set(vars: &mut Vec<(OsString, OsString)>, key: &str, value: OsString) {
    vars.retain(|(k, _)| !k.eq_ignore_ascii_case(key));
    vars.push((key.into(), value));
}

/// The shell's arguments for the terminal's integration.
fn integration(shell: &str) -> Vec<String> {
    let stem = Path::new(shell).file_stem().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    match stem.as_str() {
        // MSYS's bash reads a Windows path with forward slashes.
        "bash" => crate::shell::bash_rc().map(|rc| vec!["--rcfile".into(), rc.to_string_lossy().replace('\\', "/")]).unwrap_or_default(),
        "pwsh" | "powershell" => crate::shell::powershell_args(),
        _ => Vec::new(),
    }
}

/// `program` as a file: itself when it has a folder, else found on `path`; with PATHEXT's
/// endings when it has none.
fn which(program: &str, path: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    let program = Path::new(program);
    let exts = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    let candidates = |p: PathBuf| {
        let more: Vec<PathBuf> = match p.extension() {
            Some(_) => Vec::new(),
            None => exts.split(';').filter(|e| !e.is_empty()).map(|e| PathBuf::from(format!("{}{e}", p.display()))).collect(),
        };
        std::iter::once(p).chain(more)
    };
    if program.components().count() > 1 {
        return candidates(program.to_owned()).find(|p| p.is_file());
    }
    std::env::split_paths(path?).flat_map(|d| candidates(d.join(program))).find(|p| p.is_file())
}

/// alacritty's ConPTY gives its program this process's environment under the one asked for:
/// for the start, this process's own is the session's.
fn with_environment<T>(vars: &Vars, f: impl FnOnce() -> T) -> T {
    let saved: Vec<_> = std::env::vars_os().collect();
    become_environment(vars);
    let made = f();
    become_environment(&saved);
    made
}

fn become_environment(vars: &Vars) {
    let fit = |k: &OsString, v: &OsString| {
        let (k, v) = (k.to_string_lossy(), v.to_string_lossy());
        !k.is_empty() && !k.contains(['=', '\0']) && !v.contains('\0')
    };
    for (k, v) in std::env::vars_os() {
        if fit(&k, &v) {
            // Safety: Windows locks its environment itself, threads or not.
            unsafe { std::env::remove_var(k) };
        }
    }
    for (k, v) in vars.iter().filter(|(k, v)| fit(k, v)) {
        // Safety: as above.
        unsafe { std::env::set_var(k, v) };
    }
}

/// No folder of a process is read: the shell's OSC 7 alone tells it.
pub fn cwd_of(_: i32) -> Option<PathBuf> {
    None
}

/// Whether the shell is in front, as near as Windows tells: it has no program of its own running.
pub fn in_front(_: Fd, pid: i32) -> bool {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
    };
    // Safety: the snapshot is walked with an entry of its own size and closed after.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut alone = true;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            if entry.th32ParentProcessID == pid as u32 {
                alone = false;
                break;
            }
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        alone
    }
}

/// Ends the program: what its console's close would do in a while, now, as a console of another
/// build left behind keeps it (and what else runs in it) alive.
pub fn hang_up(pid: i32) {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess},
    };
    // Safety: a handle of our own to the process, closed after.
    unsafe {
        let process = OpenProcess(PROCESS_TERMINATE, 0, pid as u32);
        if !process.is_null() {
            TerminateProcess(process, 1);
            CloseHandle(process);
        }
    }
}

impl EventedReadWrite for Pty {
    type Reader = Output<Conout>;
    type Writer = <tty::Pty as EventedReadWrite>::Writer;

    unsafe fn register(&mut self, poll: &Arc<Poller>, interest: Event, mode: PollMode) -> io::Result<()> {
        // Safety: the ConPTY lives as long as this Pty.
        unsafe { self.output.source.0.register(poll, interest, mode) }
    }

    fn reregister(&mut self, poll: &Arc<Poller>, interest: Event, mode: PollMode) -> io::Result<()> {
        self.output.source.0.reregister(poll, interest, mode)
    }

    fn deregister(&mut self, poll: &Arc<Poller>) -> io::Result<()> {
        self.output.source.0.deregister(poll)
    }

    fn reader(&mut self) -> &mut Output<Conout> {
        &mut self.output
    }

    fn writer(&mut self) -> &mut Self::Writer {
        self.output.source.0.writer()
    }
}

impl EventedPty for Pty {
    /// The console writes what a program printed last after the program has gone: that is taken
    /// in first (until the output rests), for the terminal to read before it hears of the end.
    fn next_child_event(&mut self) -> Option<ChildEvent> {
        let event = self.output.source.0.next_child_event();
        if matches!(event, Some(ChildEvent::Exited(_))) {
            let deadline = Instant::now() + Duration::from_millis(500);
            let mut resting = 0;
            while resting < 5 && Instant::now() < deadline {
                match self.output.take_in() {
                    Ok(0) => {
                        resting += 1;
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Ok(_) => resting = 0,
                    Err(_) => break,
                }
            }
        }
        event
    }
}

impl OnResize for Pty {
    fn on_resize(&mut self, size: WindowSize) {
        self.output.source.0.on_resize(size);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_process_is_in_front_while_it_has_no_program_of_its_own() {
        let me = std::process::id() as i32;
        assert!(super::in_front(super::Fd, me));
        let mut child = std::process::Command::new("ping").args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        assert!(!super::in_front(super::Fd, me));
        super::hang_up(child.id() as i32);
        child.wait().unwrap();
        assert!(super::in_front(super::Fd, me), "and ended");
    }

    #[test]
    fn programs_are_found_on_the_path_without_their_ending() {
        let system = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let found = super::which("cmd", Some(system.as_os_str())).unwrap();
        assert!(found.to_string_lossy().eq_ignore_ascii_case(&system.join("cmd.exe").to_string_lossy()), "{found:?}");
        assert!(super::which("no-such-program", Some(system.as_os_str())).is_none());
        assert!(super::which(&system.join("cmd").to_string_lossy(), None).is_some(), "a path, without PATH");
    }
}
