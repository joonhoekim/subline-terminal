//! The daemon's socket, and a client's connection to it: started when none answers, upgraded
//! when an older one does.

use std::{
    io,
    path::PathBuf,
    time::{Duration, Instant},
};

use crate::{
    Notice, Request, Stream, VERSION,
    env::SessionEnv,
    paths::socket_path,
    program::{stamp, which},
    read, write,
};

/// A connection to the daemon, which says hello in the same version and is told `env` for the
/// sessions the connection starts.
pub fn connect(env: &SessionEnv) -> io::Result<Stream> {
    hello(Stream::connect(socket_path())?, env).map(|(stream, _)| stream).map_err(Into::into)
}

/// A connection to the daemon, started when none answers (`$SUBLINE_TERMINALD`, else
/// `subline-terminald` beside this program, else on PATH) and upgraded when its program on disk
/// is not the one running: it becomes the new one and keeps its sessions. It is told `env` as
/// [`connect`] tells it.
pub fn connect_or_start(env: &SessionEnv) -> io::Result<Stream> {
    let stream = match Stream::connect(socket_path()) {
        Ok(stream) => stream,
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused) => {
            start_daemon()?;
            wait_for_daemon()?
        }
        Err(e) => return Err(e),
    };
    let program = which(&daemon_program(), std::env::var_os("PATH").as_deref());
    let wanted = program.as_deref().map(stamp).unwrap_or_default();
    let greeted = hello(stream, env);
    #[cfg(windows)]
    let same_version = greeted.is_ok();
    match greeted {
        Ok((stream, build)) if wanted.is_empty() || build == wanted => Ok(stream),
        Err(Mismatch::Version(theirs, _)) if newer(theirs) => Err(io::Error::other(format!(
            "the daemon speaks version {theirs}, newer than this subline-terminal's {VERSION}: open a new window (the sessions go on)"
        ))),
        Ok((mut stream, _)) | Err(Mismatch::Version(_, mut stream)) => {
            let Some(program) = program else { return Err(io::Error::other("no subline-terminald to upgrade to")) };
            write(&mut stream, &Request::Upgrade { program })?;
            // The daemon closes every connection as it execs (on Windows, as it ends).
            stream.set_read_timeout(Some(Duration::from_secs(5)))?;
            loop {
                let notice = match read::<Notice>(&mut stream) {
                    Ok(Some(notice)) => notice,
                    // Still there: it did not become the new one.
                    Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                        return Err(io::Error::other("the daemon running did not upgrade in time"));
                    }
                    Ok(None) | Err(_) => break,
                };
                if let Notice::Error(err) = notice {
                    // A Windows daemon with sessions running stays: one of this version will do.
                    #[cfg(windows)]
                    if same_version {
                        stream.set_read_timeout(None)?;
                        return Ok(stream);
                    }
                    return Err(io::Error::other(err));
                }
            }
            #[cfg(windows)]
            start_daemon()?;
            hello(wait_for_daemon()?, env).map(|(stream, _)| stream).map_err(Into::into)
        }
        Err(e) => Err(e.into()),
    }
}

/// A daemon of protocol `theirs` is newer than this client: it is not taken back to this
/// client's daemon, which another install (as nix's, each in a folder of its own) left behind.
fn newer(theirs: u32) -> bool {
    theirs > VERSION
}

fn wait_for_daemon() -> io::Result<Stream> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match Stream::connect(socket_path()) {
            Ok(stream) => return Ok(stream),
            Err(e) if Instant::now() > deadline => return Err(e),
            Err(_) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

pub enum Mismatch {
    /// A daemon of another protocol that can still be asked to upgrade (3 and later).
    Version(u32, Stream),
    Other(io::Error),
}

impl From<Mismatch> for io::Error {
    fn from(m: Mismatch) -> Self {
        match m {
            Mismatch::Version(v, _) => io::Error::other(format!("the daemon speaks version {v}, this is {VERSION}")),
            Mismatch::Other(e) => e,
        }
    }
}

impl From<io::Error> for Mismatch {
    fn from(e: io::Error) -> Self {
        Mismatch::Other(e)
    }
}

/// Says hello and, to a daemon that speaks this version, the environment of the sessions the
/// connection starts; the daemon's build.
pub fn hello(stream: Stream, env: &SessionEnv) -> Result<(Stream, String), Mismatch> {
    let (mut stream, build) = greet(stream)?;
    write(&mut stream, &Request::Environment(env.vars()))?;
    Ok((stream, build))
}

/// Says hello; the daemon's build when it speaks this version.
fn greet(mut stream: Stream) -> Result<(Stream, String), Mismatch> {
    write(&mut stream, &Request::Hello { version: VERSION })?;
    match read::<Notice>(&mut stream) {
        Ok(Some(Notice::Hello { version, build })) if version == VERSION => Ok((stream, build)),
        Ok(Some(Notice::Hello { version, .. })) if version >= 3 => Err(Mismatch::Version(version, stream)),
        Ok(other) => Err(Mismatch::Other(io::Error::other(format!(
            "the daemon is too old to upgrade itself ({other:?}): end its sessions (subline-terminal kill) or the daemon"
        )))),
        Err(_) => Err(Mismatch::Other(io::Error::other(
            "the daemon is too old to upgrade itself: end its sessions with the old subline-terminal, or stop subline-terminald",
        ))),
    }
}

/// When the daemon went for a build other than this client's, the client that belongs to it:
/// `subline-terminal` on `path` (PATH), when the daemon beside it is the one running (or, of a newer
/// protocol, any other). An install that puts each build in a folder of its own (nix's) leaves
/// the old client's folder as it was, so the client cannot find the new one beside itself.
pub fn client_of_running_daemon(own: &std::path::Path, path: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    // An upgrade keeps the socket listening across the exec: one try, so a daemon that died
    // costs the window no wait before it starts another.
    let stream = Stream::connect(socket_path()).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let running = match greet(stream) {
        Ok((_, build)) => Some(build),
        Err(Mismatch::Version(theirs, _)) if newer(theirs) => None,
        Err(_) => return None,
    };
    let mine = which(&daemon_program(), path).map(|p| stamp(&p)).unwrap_or_default();
    if running.as_deref() == Some(mine.as_str()) {
        return None;
    }
    let client = which(std::path::Path::new(CLIENT), path)?.canonicalize().ok()?;
    if own.canonicalize().ok().as_deref() == Some(client.as_path()) {
        return None;
    }
    let beside = stamp(&client.parent()?.join(DAEMON));
    match running {
        Some(build) => (beside == build).then_some(client),
        None => (beside != mine).then_some(client),
    }
}

const CLIENT: &str = if cfg!(windows) { "subline-terminal.exe" } else { "subline-terminal" };

const DAEMON: &str = if cfg!(windows) { "subline-terminald.exe" } else { "subline-terminald" };

pub fn daemon_program() -> PathBuf {
    if let Some(program) = std::env::var_os("SUBLINE_TERMINALD") {
        return program.into();
    }
    std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join(DAEMON))).filter(|p| p.is_file()).unwrap_or_else(|| DAEMON.into())
}

/// Started in a session of its own with nothing open, so that the window or the shell that
/// asked can go without it.
#[cfg(all(unix, not(target_os = "macos")))]
fn start_daemon() -> io::Result<()> {
    use std::{
        os::unix::process::CommandExt,
        process::{Command, Stdio},
    };

    let mut command = Command::new(daemon_program());
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // Safety: setsid is async-signal-safe and only changes the child.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = command.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Without a console, out of the job of what started it (a terminal may end its job's
/// processes as it closes) where the job lets it go, and in the home folder: Windows keeps the
/// folder a process is in from being removed. It inherits no handle: std's spawn would hand it
/// every inheritable one, the pipe a shell reads the client's output through among them, and
/// that pipe would not close while the daemon lives.
#[cfg(windows)]
fn start_daemon() -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{
            CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DETACHED_PROCESS, PROCESS_INFORMATION,
            STARTUPINFOW,
        },
    };

    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain([0]).collect::<Vec<u16>>();
    let home = std::env::var_os("USERPROFILE").filter(|h| std::path::Path::new(h).is_dir()).map(|h| wide(&h));
    let mut line = std::ffi::OsString::from("\"");
    line.push(daemon_program());
    line.push("\"");
    let spawn = |flags| {
        let mut line = wide(&line);
        // Safety: the strings are NUL-terminated and outlive the call; the handles it gives are closed.
        unsafe {
            let mut startup: STARTUPINFOW = std::mem::zeroed();
            startup.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
            let mut info: PROCESS_INFORMATION = std::mem::zeroed();
            let made = CreateProcessW(
                std::ptr::null(),
                line.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                flags | CREATE_UNICODE_ENVIRONMENT,
                std::ptr::null(),
                home.as_ref().map_or(std::ptr::null(), |h| h.as_ptr()),
                &startup,
                &mut info,
            );
            if made == 0 {
                return Err(io::Error::last_os_error());
            }
            CloseHandle(info.hThread);
            CloseHandle(info.hProcess);
            Ok(())
        }
    };
    let flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
    spawn(flags | CREATE_BREAKAWAY_FROM_JOB).or_else(|_| spawn(flags))
}

/// As elsewhere, and responsible for itself: macOS asks that process about privacy (the local
/// network), and an app that started it and quit can no longer be asked.
#[cfg(target_os = "macos")]
fn start_daemon() -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};

    const POSIX_SPAWN_SETSID: libc::c_short = 0x0400;
    unsafe extern "C" {
        fn responsibility_spawnattrs_setdisclaim(attrs: *mut libc::posix_spawnattr_t, disclaim: libc::c_int) -> libc::c_int;
        static environ: *const *mut libc::c_char;
    }
    let check = |r: libc::c_int| if r == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(r)) };
    let program = CString::new(daemon_program().as_os_str().as_bytes())?;
    let null = c"/dev/null";
    let argv = [program.as_ptr() as *mut libc::c_char, std::ptr::null_mut()];
    // Safety: the attributes and file actions are initialised before use and destroyed after;
    // the strings outlive the call.
    let pid = unsafe {
        let mut attrs: libc::posix_spawnattr_t = std::ptr::null_mut();
        let mut actions: libc::posix_spawn_file_actions_t = std::ptr::null_mut();
        check(libc::posix_spawnattr_init(&mut attrs))?;
        check(libc::posix_spawn_file_actions_init(&mut actions))?;
        let spawned = (|| {
            check(libc::posix_spawnattr_setflags(&mut attrs, POSIX_SPAWN_SETSID | libc::POSIX_SPAWN_CLOEXEC_DEFAULT as libc::c_short))?;
            check(responsibility_spawnattrs_setdisclaim(&mut attrs, 1))?;
            for (fd, flags) in [(0, libc::O_RDONLY), (1, libc::O_WRONLY), (2, libc::O_WRONLY)] {
                check(libc::posix_spawn_file_actions_addopen(&mut actions, fd, null.as_ptr(), flags, 0))?;
            }
            let mut pid = 0;
            check(libc::posix_spawn(&mut pid, program.as_ptr(), &actions, &attrs, argv.as_ptr(), environ))?;
            Ok::<_, io::Error>(pid)
        })();
        libc::posix_spawn_file_actions_destroy(&mut actions);
        libc::posix_spawnattr_destroy(&mut attrs);
        spawned?
    };
    std::thread::spawn(move || {
        let mut status = 0;
        // Safety: waits for the child spawned above, reaping it.
        unsafe { libc::waitpid(pid, &mut status, 0) };
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_daemon_of_an_older_protocol_is_upgraded_to_this_ones() {
        assert!(newer(VERSION + 1));
        assert!(!newer(VERSION));
        assert!(!newer(VERSION - 1));
    }

    /// The client's end of a connection to a daemon that answers a hello with `answer` and
    /// tells what else it was sent once the client has gone.
    fn daemon_answering(answer: Notice) -> (Stream, std::thread::JoinHandle<Vec<Request>>) {
        let (ours, mut theirs) = Stream::pair().unwrap();
        let daemon = std::thread::spawn(move || {
            assert!(matches!(read::<Request>(&mut theirs), Ok(Some(Request::Hello { version: VERSION }))));
            write(&mut theirs, &answer).unwrap();
            std::iter::from_fn(|| read::<Request>(&mut theirs).ok().flatten()).collect()
        });
        (ours, daemon)
    }

    #[test]
    fn two_connections_of_one_process_each_tell_the_daemon_their_own_settings() {
        let told = |env: &SessionEnv| {
            let (stream, daemon) = daemon_answering(Notice::Hello { version: VERSION, build: "b".into() });
            let (stream, build) = hello(stream, env).ok().expect("the same version");
            assert_eq!(build, "b");
            drop(stream);
            daemon.join().unwrap()
        };
        let given = Some(vec![b"A=1".to_vec()]);
        let zsh = SessionEnv { shell: "zsh".into(), ssh: false, given: given.clone() };
        let fish = SessionEnv { shell: "fish -l".into(), ssh: true, given };
        let var = |name: &str, value: &str| format!("{name}={value}").into_bytes();
        let (first, second, again) = (told(&zsh), told(&fish), told(&zsh));
        assert_eq!(first, [Request::Environment(vec![b"A=1".to_vec(), var(crate::env::SHELL_VAR, "zsh")])]);
        assert_eq!(second, [Request::Environment(vec![b"A=1".to_vec(), var(crate::env::SHELL_VAR, "fish -l"), var(crate::env::SSH_VAR, "1")])]);
        assert_eq!(again, first, "the one opened last does not decide for the others");
    }
}
