//! A session's PTY and its program, held by its master fd and the program's pid only, so that
//! a hot restart can exec a new daemon that takes both over: the program stays this process's
//! child and the fd stays open across the exec.

use std::{
    ffi::CString,
    fs::File,
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
        unix::{net::UnixStream, process::CommandExt},
    },
    path::Path,
    process::{Command, ExitStatus, Stdio},
    sync::Arc,
    thread::JoinHandle,
};

use alacritty_terminal::{
    event::{OnResize, WindowSize},
    tty::{ChildEvent, EventedPty, EventedReadWrite},
};
use polling::{Event, PollMode, Poller};
use signal_hook::{SigId, consts::SIGCHLD, low_level::pipe};

use crate::output::Output;

// The event loop tells the PTY's two sources apart by these keys.
pub const READ_WRITE: usize = 0;
pub const CHILD: usize = 1;

pub struct Pty {
    file: File,
    output: Output<File>,
    pid: i32,
    signals: UnixStream,
    sig_id: SigId,
}

fn winsize(size: WindowSize) -> libc::winsize {
    libc::winsize { ws_row: size.num_lines, ws_col: size.num_cols, ws_xpixel: size.num_cols * size.cell_width, ws_ypixel: size.num_lines * size.cell_height }
}

fn nonblocking(fd: RawFd) {
    // Safety: plain fcntl on an fd this process owns.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
    }
}

/// Whether `fd` closes on exec.
pub fn set_cloexec(fd: RawFd, on: bool) {
    // Safety: plain fcntl on an fd this process owns.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFD);
        let flags = if on { flags | libc::FD_CLOEXEC } else { flags & !libc::FD_CLOEXEC };
        libc::fcntl(fd, libc::F_SETFD, flags);
    }
}

/// Closes what whoever started this process left open in it, but for its standard three: a
/// daemon that kept them would give them to every program it starts, and would hold the far
/// end of a pipe of its starter's for as long as it runs. For the start of a daemon that takes
/// nothing over, before it opens anything of its own.
pub fn close_inherited() {
    let open: Vec<RawFd> = std::fs::read_dir("/dev/fd").into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect();
    for fd in open.into_iter().filter(|&fd| fd > 2) {
        // Safety: nothing of this process's own is open: the folder read above was closed with its reading.
        unsafe { libc::close(fd) };
    }
}

impl Pty {
    /// The shell the client's settings ask for (`proto::env::SHELL_VAR`), else `$SHELL` (else the
    /// login shell, else /bin/sh), on a new PTY, in `cwd` when it is a folder (else `$HOME`), for session
    /// `name` (number `id`), with `env` (the asking client's; none: the daemon's own); bash
    /// given no arguments with the terminal's integration after the user's own start. With
    /// `program` (a program and its arguments), that instead of the shell.
    pub fn spawn(
        size: WindowSize,
        cwd: Option<&Path>,
        name: &str,
        id: u64,
        env: Option<&[(std::ffi::OsString, std::ffi::OsString)]>,
        program: Option<&[String]>,
    ) -> io::Result<Self> {
        let (mut master, mut slave) = (0, 0);
        let mut ws = winsize(size);
        // Safety: openpty writes two fds into the integers given. (The size is `*const` on Linux, `*mut` on macOS.)
        if unsafe { libc::openpty(&mut master, &mut slave, std::ptr::null_mut(), std::ptr::null_mut(), &raw mut ws) } != 0 {
            return Err(io::Error::last_os_error());
        }
        // Safety: both fds were just opened and are owned here.
        let (master, slave) = unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
        set_cloexec(master.as_raw_fd(), true);
        set_cloexec(slave.as_raw_fd(), true);
        // Safety: termios is read and written in place on the master.
        unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(master.as_raw_fd(), &mut t) == 0 {
                t.c_iflag |= libc::IUTF8;
                libc::tcsetattr(master.as_raw_fd(), libc::TCSANOW, &t);
            }
        }
        let var = |key: &str| match env {
            Some(env) => env.iter().find(|(k, _)| k == key).and_then(|(_, v)| v.to_str().map(str::to_owned)),
            None => std::env::var(key).ok(),
        };
        let chosen = subline_terminal_proto::program::command(&var(subline_terminal_proto::env::SHELL_VAR).unwrap_or_default());
        let shell = match (program, chosen.first()) {
            (Some([program, ..]), _) => program.clone(),
            (_, Some(chosen)) => chosen.clone(),
            _ => var("SHELL").filter(|s| !s.is_empty()).or_else(login_shell).unwrap_or_else(|| "/bin/sh".into()),
        };
        let mut command = Command::new(&shell);
        if let Some(env) = env {
            command.env_clear().envs(env.iter().cloned());
        }
        command.env_remove(subline_terminal_proto::env::SHELL_VAR);
        let names: Vec<std::ffi::OsString> = match env {
            Some(env) => env.iter().map(|(k, _)| k.clone()).collect(),
            None => std::env::vars_os().map(|(k, _)| k).collect(),
        };
        for name in names.iter().filter(|k| k.to_str().is_some_and(subline_terminal_proto::env::is_run_var)) {
            command.env_remove(name);
        }
        // The shell the settings chose is the session's $SHELL too: programs that start "the
        // user's shell" (vim's :sh, a subshell) would start the one the client had.
        if let (None, Some(chosen)) = (program, chosen.first()) {
            command.env("SHELL", chosen);
        }
        if let Some([_, args @ ..]) = program {
            command.args(args);
        } else if let [_, args @ ..] = chosen.as_slice()
            && !args.is_empty()
        {
            command.args(args);
        } else if Path::new(&shell).file_name().is_some_and(|n| n == "bash")
            && let Some(rc) = crate::shell::bash_rc()
        {
            command.arg("--rcfile").arg(rc);
        }
        if let Some(bin) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("subline-terminal"))).filter(|b| b.is_file()) {
            command.env("SUBLINE_TERMINAL_BIN", bin);
        }
        command.env(subline_terminal_proto::env::NAME_VAR, name).env(subline_terminal_proto::env::ID_VAR, id.to_string());
        command
            .stdin(Stdio::from(slave.try_clone()?))
            .stdout(Stdio::from(slave.try_clone()?))
            .stderr(Stdio::from(slave))
            .env("TERM", "xterm-256color")
            .env("COLORTERM", "truecolor")
            .env("TERM_PROGRAM", subline_terminal_proto::env::TERM_PROGRAM)
            .env_remove("XDG_ACTIVATION_TOKEN")
            .env_remove("DESKTOP_STARTUP_ID");
        #[cfg(target_os = "macos")]
        {
            // An app opened from the Dock has launchd's environment: no locale, and its own
            // bundle's variables, which programs in the session would take as theirs.
            if ["LC_ALL", "LC_CTYPE", "LANG"].iter().all(|k| var(k).is_none_or(|v| v.is_empty())) {
                command.env("LANG", macos::utf8_locale());
            }
            command.env_remove("__CFBundleIdentifier").env_remove("XPC_SERVICE_NAME").env_remove("XPC_FLAGS");
        }
        // With no folder (a client on another machine gives none), the home folder rather than
        // the one the daemon happened to be started in.
        let home = var("HOME").map(std::path::PathBuf::from);
        if let Some(dir) = cwd.filter(|d| d.is_dir()).or(home.as_deref().filter(|h| h.is_dir())) {
            command.current_dir(dir);
        }
        // Safety: only async-signal-safe calls between fork and exec.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(io::Error::last_os_error());
                }
                if libc::ioctl(0, libc::TIOCSCTTY as _, 0) == -1 {
                    return Err(io::Error::last_os_error());
                }
                for signal in [libc::SIGCHLD, libc::SIGHUP, libc::SIGINT, libc::SIGQUIT, libc::SIGTERM, libc::SIGALRM, libc::SIGPIPE] {
                    libc::signal(signal, libc::SIG_DFL);
                }
                Ok(())
            });
        }
        let child = command.spawn().map_err(|e| io::Error::new(e.kind(), format!("{shell}: {e}")))?;
        Self::adopt(master, child.id() as i32)
    }

    /// A PTY and program this process already has (after a hot restart's exec).
    pub fn adopt(master: OwnedFd, pid: i32) -> io::Result<Self> {
        nonblocking(master.as_raw_fd());
        // The exec kept it open: the programs started from now on do not get it.
        set_cloexec(master.as_raw_fd(), true);
        let (sender, signals) = UnixStream::pair()?;
        // As a SIGCHLD would: the program may have ended while no reader was told.
        (&sender).write_all(b"x")?;
        let sig_id = pipe::register(SIGCHLD, sender)?;
        signals.set_nonblocking(true)?;
        let file = File::from(master);
        let output = Output::new(file.try_clone()?);
        Ok(Self { file, output, pid, signals, sig_id })
    }

    /// Where what the output tells beside the terminal (notifications, the folder) goes.
    pub fn found_to(&mut self, f: impl FnMut(crate::scan::Found) + Send + 'static) {
        self.output.found_to(f);
    }

    pub fn fd(&self) -> Fd {
        self.file.as_raw_fd()
    }

    pub fn pid(&self) -> i32 {
        self.pid
    }

    /// The program's status if it has ended, reaping it.
    fn try_wait(&self) -> Option<ExitStatus> {
        let mut status = 0;
        // Safety: waitpid on our own child, without blocking.
        match unsafe { libc::waitpid(self.pid, &mut status, libc::WNOHANG) } {
            p if p == self.pid => Some(std::os::unix::process::ExitStatusExt::from_raw(status)),
            _ => None,
        }
    }
}

/// The user's shell as the system has it, for when `SHELL` says none.
fn login_shell() -> Option<String> {
    // Safety: getpwuid's record is read at once, before anything else could overwrite it.
    unsafe {
        let entry = libc::getpwuid(libc::getuid());
        if entry.is_null() || (*entry).pw_shell.is_null() {
            return None;
        }
        std::ffi::CStr::from_ptr((*entry).pw_shell).to_str().ok().filter(|s| !s.is_empty()).map(str::to_owned)
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::{CStr, CString, c_char, c_void};

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFLocaleCopyCurrent() -> *const c_void;
        fn CFLocaleGetIdentifier(locale: *const c_void) -> *const c_void;
        fn CFStringGetCString(string: *const c_void, buffer: *mut c_char, size: isize, encoding: u32) -> u8;
        fn CFRelease(object: *const c_void);
    }

    const UTF8: u32 = 0x0800_0100;

    /// The user's locale as a UTF-8 LANG (`ko_KR.UTF-8`), as Terminal sets it; en_US.UTF-8 when
    /// the C library has no such locale.
    pub fn utf8_locale() -> String {
        // Safety: the locale is copied and released here; its identifier is read before that.
        let id = unsafe {
            let locale = CFLocaleCopyCurrent();
            let mut buffer = [0 as c_char; 128];
            let ok = !locale.is_null() && CFStringGetCString(CFLocaleGetIdentifier(locale), buffer.as_mut_ptr(), buffer.len() as isize, UTF8) != 0;
            if !locale.is_null() {
                CFRelease(locale);
            }
            if ok { CStr::from_ptr(buffer.as_ptr()).to_string_lossy().into_owned() } else { String::new() }
        };
        // `en_KR@rg=krzzzz` and the like: the region's preference is not part of a locale name.
        let wanted = format!("{}.UTF-8", id.split('@').next().unwrap_or_default());
        let known = CString::new(wanted.as_str()).is_ok_and(|name| {
            // Safety: newlocale only reads the name; a locale it makes is freed at once.
            unsafe {
                let made = libc::newlocale(libc::LC_CTYPE_MASK, name.as_ptr(), std::ptr::null_mut());
                if !made.is_null() {
                    libc::freelocale(made);
                }
                !made.is_null()
            }
        });
        if known { wanted } else { "en_US.UTF-8".into() }
    }
}

/// The folder a process is in.
#[cfg(target_os = "linux")]
pub fn cwd_of(pid: i32) -> Option<std::path::PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

#[cfg(target_os = "macos")]
pub fn cwd_of(pid: i32) -> Option<std::path::PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    // Safety: proc_pidinfo fills at most the size given of a zeroed struct of plain data.
    let info = unsafe {
        let mut info: libc::proc_vnodepathinfo = std::mem::zeroed();
        let size = std::mem::size_of::<libc::proc_vnodepathinfo>() as libc::c_int;
        if libc::proc_pidinfo(pid, libc::PROC_PIDVNODEPATHINFO, 0, (&raw mut info).cast(), size) != size {
            return None;
        }
        info
    };
    // Safety: vip_path is MAXPATHLEN bytes, NUL-terminated by the kernel.
    let path = unsafe { std::ffi::CStr::from_ptr(info.pvi_cdir.vip_path.as_ptr().cast()) };
    Some(std::path::PathBuf::from(std::ffi::OsStr::from_bytes(path.to_bytes()))).filter(|p| !p.as_os_str().is_empty())
}

/// The process group in front on the PTY.
pub fn front_group(fd: Fd) -> i32 {
    // Safety: tcgetpgrp only reads the terminal's foreground group.
    unsafe { libc::tcgetpgrp(fd) }
}

/// Tells the program in front its size changed, so that it draws again: setting the size it
/// already has tells it nothing.
pub fn size_changed(fd: Fd) {
    // Safety: signalling the terminal's foreground group.
    unsafe {
        let group = libc::tcgetpgrp(fd);
        if group > 0 {
            libc::killpg(group, libc::SIGWINCH);
        }
    }
}

/// The name of the program leading `group`, another than the session's own.
#[cfg(target_os = "linux")]
pub fn front_of(group: i32) -> Option<String> {
    std::fs::read_to_string(format!("/proc/{group}/comm")).ok().map(|n| n.trim_end().to_owned()).filter(|n| !n.is_empty())
}

#[cfg(target_os = "macos")]
pub fn front_of(group: i32) -> Option<String> {
    let mut name = [0u8; 256];
    // Safety: proc_name writes at most the size given.
    let n = unsafe { libc::proc_name(group, name.as_mut_ptr().cast(), name.len() as u32) };
    let name = Some(String::from_utf8_lossy(&name[..n.max(0) as usize]).into_owned()).filter(|n| !n.is_empty());
    let mut path = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // Safety: proc_pidpath writes at most the size given.
    let n = unsafe { libc::proc_pidpath(group, path.as_mut_ptr().cast(), path.len() as u32) };
    let path = String::from_utf8_lossy(&path[..n.max(0) as usize]);
    of_versions(std::path::Path::new(&*path)).or(name)
}

/// The name of a program kept as `NAME/versions/VERSION` and run through a link: macOS names
/// the process after the file, which is its version (Claude Code's).
#[cfg(target_os = "macos")]
fn of_versions(path: &std::path::Path) -> Option<String> {
    let versions = path.parent().filter(|p| p.file_name().is_some_and(|n| n == "versions"))?;
    Some(versions.parent()?.file_name()?.to_string_lossy().into_owned())
}

/// A PTY's master, which tells who is in front.
pub type Fd = RawFd;

/// Whether the shell is in front: at its prompt, or running a builtin of its own.
pub fn in_front(fd: Fd, pid: i32) -> bool {
    // Safety: tcgetpgrp only reads the terminal's foreground group.
    unsafe { libc::tcgetpgrp(fd) == pid }
}

/// Whether the program has ended, reaping it when it has.
pub fn exited(pid: i32) -> bool {
    let mut status = 0;
    // Safety: waitpid on our own child, without blocking.
    let r = unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) };
    r == pid || r == -1
}

/// Whether `pid` is no child of ours to wait for: an older self reaped it and did not say so.
pub fn reaped(pid: i32) -> bool {
    // Safety: only looks, leaving the child to be waited for.
    unsafe {
        let mut info: libc::siginfo_t = std::mem::zeroed();
        libc::waitid(libc::P_PID, pid as libc::id_t, &mut info, libc::WEXITED | libc::WNOHANG | libc::WNOWAIT) == -1
    }
}

/// Ends the program: the hang-up a closed terminal sends, to its process group (the shell leads
/// its session) and the one in front. What is left of either group a second later is killed;
/// the program is reaped.
pub fn hang_up(pid: i32, fd: Fd) -> Option<JoinHandle<()>> {
    let front = front_group(fd);
    let other = front > 0 && front != pid;
    // Safety: signalling our own child's group and the group in front on its terminal.
    unsafe {
        libc::killpg(pid, libc::SIGHUP);
        if other {
            libc::killpg(front, libc::SIGHUP);
        }
    }
    Some(std::thread::spawn(move || {
        let by = std::time::Instant::now() + std::time::Duration::from_secs(1);
        // A group's id is no other's while the group is there, its leader reaped or not; one seen
        // gone is not asked about or signalled again.
        let mut groups = vec![pid];
        if other {
            groups.push(front);
        }
        let mut reaped = false;
        loop {
            reaped = reaped || exited(pid);
            // Safety: signal 0 only asks whether the group is there.
            groups.retain(|&g| unsafe { libc::killpg(g, 0) } == 0 || (g == pid && !reaped));
            if groups.is_empty() {
                return;
            }
            if std::time::Instant::now() >= by {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        // Safety: the groups still there, and our own child.
        unsafe {
            for g in groups {
                libc::killpg(g, libc::SIGKILL);
            }
            if !reaped {
                let mut status = 0;
                libc::waitpid(pid, &mut status, 0);
            }
        }
    }))
}

impl Drop for Pty {
    fn drop(&mut self) {
        signal_hook::low_level::unregister(self.sig_id);
    }
}

impl EventedReadWrite for Pty {
    type Reader = Output<File>;
    type Writer = File;

    unsafe fn register(&mut self, poll: &Arc<Poller>, mut interest: Event, mode: PollMode) -> io::Result<()> {
        interest.key = READ_WRITE;
        // Safety: both sources live as long as this Pty, which deregisters them first.
        unsafe {
            poll.add_with_mode(&self.file, interest, mode)?;
            poll.add_with_mode(&self.signals, Event::readable(CHILD), PollMode::Level)
        }
    }

    fn reregister(&mut self, poll: &Arc<Poller>, mut interest: Event, mode: PollMode) -> io::Result<()> {
        interest.key = READ_WRITE;
        poll.modify_with_mode(&self.file, interest, mode)?;
        poll.modify_with_mode(&self.signals, Event::readable(CHILD), PollMode::Level)
    }

    fn deregister(&mut self, poll: &Arc<Poller>) -> io::Result<()> {
        poll.delete(&self.file)?;
        poll.delete(&self.signals)
    }

    fn reader(&mut self) -> &mut Output<File> {
        &mut self.output
    }

    fn writer(&mut self) -> &mut File {
        &mut self.file
    }
}

impl EventedPty for Pty {
    fn next_child_event(&mut self) -> Option<ChildEvent> {
        let mut buf = [0u8; 64];
        if self.signals.read(&mut buf).is_err() {
            return None;
        }
        self.try_wait().map(|status| ChildEvent::Exited(Some(status)))
    }
}

impl OnResize for Pty {
    fn on_resize(&mut self, size: WindowSize) {
        let ws = winsize(size);
        // Safety: TIOCSWINSZ reads the struct given.
        unsafe {
            libc::ioctl(self.file.as_raw_fd(), libc::TIOCSWINSZ, &ws as *const _);
        }
    }
}

/// A NUL-free C string of `s`, for exec.
pub fn cstring(s: &std::ffi::OsStr) -> CString {
    CString::new(std::os::unix::ffi::OsStrExt::as_bytes(s).to_vec()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_child_is_reaped_once_it_was_waited_for() {
        let mut child = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        let pid = child.id() as i32;
        assert!(!super::reaped(pid), "running");
        child.kill().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(!super::reaped(pid), "its status not taken");
        child.wait().unwrap();
        assert!(super::reaped(pid));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_program_kept_by_its_versions_goes_by_its_own_name() {
        let of = |path: &str| super::of_versions(std::path::Path::new(path));
        assert_eq!(of("/home/.local/share/claude/versions/2.1.345").as_deref(), Some("claude"));
        assert_eq!(of("/home/.pyenv/versions/3.12/bin/python"), None);
        assert_eq!(of("/bin/cat"), None);
    }

    #[test]
    fn a_process_is_found_in_its_folder() {
        let here = std::env::current_dir().unwrap().canonicalize().unwrap();
        assert_eq!(super::cwd_of(std::process::id() as i32).map(|p| p.canonicalize().unwrap()), Some(here));
    }
}
