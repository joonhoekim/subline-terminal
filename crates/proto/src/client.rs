//! A client's connection to the daemon: started when none answers, hot restarted when another
//! build answers, and what answers told apart by a hello alone.

use std::{
    io,
    path::PathBuf,
    time::{Duration, Instant},
};

use crate::{
    Notice, Request, Stream, VERSION,
    compat::BASELINE,
    env::SessionEnv,
    paths::socket_path,
    program::{stamp, which},
    read,
    remote::Refusal,
    write,
};

/// A connection to the daemon, which says hello in the same version and is told `env` for the
/// sessions the connection starts.
pub fn connect(env: &SessionEnv) -> io::Result<Stream> {
    if let Some(host) = crate::remote::host() {
        return attach_remote(&host, None).map_err(Into::into);
    }
    hello(Stream::connect(socket_path())?, env).map(|(stream, _)| stream).map_err(Into::into)
}

/// A connection to the daemon, started when none answers (`$SUBLINE_TERMINALD`, else
/// `subline-terminald` beside this program, else on PATH) and hot restarted when its program on disk
/// is not the one running: it becomes the new one and keeps its sessions. It is told `env` as
/// [`connect`] tells it.
///
/// The program found may be of another protocol than this client's (`$SUBLINE_TERMINALD` names any
/// build): once the daemon has become it, the error is [`Became`].
pub fn connect_or_start(env: &SessionEnv) -> io::Result<Stream> {
    if let Some(host) = crate::remote::host() {
        return attach_remote(&host, None).map_err(Into::into);
    }
    let stream = match Stream::connect(socket_path()) {
        Ok(stream) => stream,
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused) => {
            start_daemon()?;
            wait_for_daemon()?
        }
        Err(e) => return Err(e),
    };
    let (program, wanted) = own_daemon();
    let greeted = hello(stream, env);
    #[cfg(windows)]
    let same_version = greeted.is_ok();
    match greeted {
        Ok((stream, build)) if wanted.is_empty() || build == wanted => Ok(stream),
        Err(Mismatch::Version { theirs, .. }) if newer(theirs) => Err(io::Error::other(format!(
            "the daemon speaks version {theirs}, newer than this subline-terminal's {VERSION}: open a new window (the sessions go on)"
        ))),
        // It is the one this client starts already: becoming itself would change nothing.
        Err(Mismatch::Version { theirs, build, .. }) if !wanted.is_empty() && build == wanted => {
            Err(io::Error::other(Became { program: program.unwrap_or_default(), theirs, already: true }))
        }
        Ok((mut stream, _)) | Err(Mismatch::Version { mut stream, .. }) => {
            let Some(program) = program else { return Err(io::Error::other("no subline-terminald to hot restart into")) };
            write(&mut stream, &Request::HotRestart { program: program.clone() })?;
            // The daemon closes every connection as it execs (on Windows, as it ends).
            stream.set_read_timeout(Some(Duration::from_secs(5)))?;
            loop {
                let notice = match read::<Notice>(&mut stream) {
                    Ok(Some(notice)) => notice,
                    // Still there: it did not become the new one.
                    Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                        return Err(io::Error::other("the daemon running did not hot restart in time"));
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
            match hello(wait_for_daemon()?, env) {
                Ok((stream, _)) => Ok(stream),
                Err(Mismatch::Version { theirs, .. }) => Err(io::Error::other(Became { program, theirs, already: false })),
                Err(e) => Err(e.into()),
            }
        }
        Err(e) => Err(e.into()),
    }
}

/// The daemon runs the program this client starts, which speaks another protocol than the client:
/// its sessions go on, and this client cannot show them. In the [`io::Error`] of
/// [`connect_or_start`].
#[derive(Debug)]
pub struct Became {
    program: PathBuf,
    theirs: u32,
    /// It ran that program before it was asked.
    already: bool,
}

impl Became {
    /// The one in `err`, when that is what it says and the daemon was replaced just now.
    pub fn just_now(err: &io::Error) -> Option<&Self> {
        err.get_ref()?.downcast_ref::<Self>().filter(|b| !b.already)
    }
}

impl std::fmt::Display for Became {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { program, theirs, already } = self;
        let is = if *already { "is" } else { "was hot restarted into" };
        let program = program.display();
        write!(
            f,
            "the daemon {is} {program}, and its sessions go on; that speaks version {theirs} and this subline-terminal {VERSION}: open them with the subline-terminal installed with it"
        )
    }
}

impl std::error::Error for Became {}

/// A connection to another machine's daemon through this machine's relay for it
/// ([`crate::remote`]), the relay started when none answers. It is told no environment: the
/// sessions it starts take that daemon's. No daemon is started or hot restarted from here. The
/// daemon has `within` to say hello, when given.
pub(crate) fn attach_remote(host: &str, within: Option<Duration>) -> Result<Stream, Refusal> {
    let unattached = |e: io::Error| Refusal::Failed(format!("{host}: {e}"));
    let stream = match Stream::connect(socket_path()) {
        Ok(stream) => stream,
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused) => {
            start_relay(host).map_err(|e| Refusal::Failed(format!("{host}: {e}")))?;
            wait_for_daemon().map_err(unattached)?
        }
        Err(e) => return Err(unattached(e)),
    };
    stream.set_read_timeout(within).map_err(unattached)?;
    match greet(stream) {
        Ok((stream, _)) => stream.set_read_timeout(None).map(|()| stream).map_err(unattached),
        Err(Mismatch::Version { theirs, .. }) => Err(Refusal::Version(format!(
            "the daemon on {host} speaks protocol {theirs} and this subline-terminal {VERSION}: install the same version on both machines"
        ))),
        Err(Mismatch::Unpublished { .. }) => {
            Err(Refusal::Version(format!("the daemon on {host} is from before the first published protocol ({BASELINE}): update it there")))
        }
        Err(Mismatch::Other(e)) => {
            let log = socket_path().with_file_name("relay.log");
            Err(Refusal::Failed(format!("{host}: {e} (what ssh said is in {})", log.display())))
        }
    }
}

/// The relay for `host`, started apart: `subline-terminal remote HOST --relay`, of the
/// `subline-terminal` beside this program, else this program.
pub(crate) fn start_relay(host: &str) -> io::Result<()> {
    use std::process::{Command, Stdio};

    let exe = std::env::current_exe()?;
    let beside = exe.with_file_name(CLIENT);
    let mut command = Command::new(if beside.is_file() { beside } else { exe });
    command.args(["remote", host, "--relay"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Safety: setsid is async-signal-safe and only changes the child.
        unsafe {
            command.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS};
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    let mut child = command.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// A daemon of protocol `theirs` is newer than this client: it is not taken back to this
/// client's daemon, which another install (as nix's, each in a folder of its own) left behind.
fn newer(theirs: u32) -> bool {
    theirs > VERSION
}

/// The daemon this client starts and hot restarts into, where it is found, and its build: empty
/// when it is not found.
fn own_daemon() -> (Option<PathBuf>, String) {
    let program = which(&daemon_program(), std::env::var_os("PATH").as_deref());
    let build = program.as_deref().map(stamp).unwrap_or_default();
    (program, build)
}

/// What answers on the daemon's socket, as this client's hello finds it; `pid` is its process,
/// where the system tells.
#[derive(Debug, PartialEq)]
pub enum Running {
    /// No daemon answers.
    None,
    /// The build this client starts: there is nothing to hot restart.
    Same { build: String, pid: Option<u32> },
    /// Another build of a protocol from [`BASELINE`] to this client's: [`connect_or_start`] hot
    /// restarts it, and its sessions go on.
    Restartable { version: u32, pid: Option<u32> },
    /// A daemon of a newer protocol than this client's, which this client does not take back.
    Newer { version: u32, pid: Option<u32> },
    /// A daemon from before [`BASELINE`], which cannot hand its sessions to this version: the
    /// protocol its hello told, when it told one.
    Incompatible { version: Option<u32>, pid: Option<u32> },
}

/// What [`connect_or_start`] would find, asked with a hello and nothing more: no daemon is
/// started, and the one running is told nothing that changes it.
pub fn running() -> io::Result<Running> {
    if let Some(host) = crate::remote::host() {
        return Err(io::Error::other(format!("the daemon is {host}'s: run this there")));
    }
    let stream = match Stream::connect(socket_path()) {
        Ok(stream) => stream,
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused) => return Ok(Running::None),
        Err(e) => return Err(e),
    };
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let pid = peer_pid(&stream);
    Ok(match greet(stream) {
        Ok((_, build)) => {
            let (_, wanted) = own_daemon();
            if wanted.is_empty() || build == wanted { Running::Same { build, pid } } else { Running::Restartable { version: VERSION, pid } }
        }
        Err(Mismatch::Version { theirs: version, .. }) if newer(version) => Running::Newer { version, pid },
        Err(Mismatch::Version { theirs: version, .. }) => Running::Restartable { version, pid },
        Err(Mismatch::Unpublished { version, pid }) => Running::Incompatible { version, pid },
        Err(Mismatch::Other(e)) => return Err(e),
    })
}

/// Ends the daemon running when it is from before [`BASELINE`], and its sessions with it: the
/// process that answered this client's hello on the daemon's socket, and no other. Its pid, or
/// `None` when what runs is no such daemon. It answers no more when this returns.
pub fn end_unpublished() -> io::Result<Option<u32>> {
    let Running::Incompatible { version, pid } = running()? else { return Ok(None) };
    let Some(pid) = pid else { return Err(io::Error::other(unpublished(version, None))) };
    end_process(pid)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while Stream::connect(socket_path()).is_ok() {
        if Instant::now() > deadline {
            return Err(io::Error::other(format!("the subline-terminald running (pid {pid}) was told to end and still answers")));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(Some(pid))
}

#[cfg(unix)]
fn end_process(pid: u32) -> io::Result<()> {
    let pid = libc::pid_t::try_from(pid).map_err(io::Error::other)?;
    // Safety: signals one process, the one named.
    if unsafe { libc::kill(pid, libc::SIGTERM) } == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

#[cfg(windows)]
fn end_process(pid: u32) -> io::Result<()> {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess},
    };

    // Safety: the handle is checked before use and closed after.
    unsafe {
        let process = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if process.is_null() {
            return Err(io::Error::last_os_error());
        }
        let ended = TerminateProcess(process, 1);
        let err = io::Error::last_os_error();
        CloseHandle(process);
        if ended == 0 { Err(err) } else { Ok(()) }
    }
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

/// Why a daemon that answers is not one this client talks to.
pub enum Mismatch {
    /// A daemon of another protocol, from [`BASELINE`] on: it can be asked to hot restart.
    Version {
        theirs: u32,
        build: String,
        stream: Stream,
    },
    /// A daemon from before [`BASELINE`], which has no message in common with this client: the
    /// protocol its hello told, when it told one, and its process where the system tells.
    Unpublished {
        version: Option<u32>,
        pid: Option<u32>,
    },
    Other(io::Error),
}

impl From<Mismatch> for io::Error {
    fn from(m: Mismatch) -> Self {
        match m {
            Mismatch::Version { theirs, .. } => io::Error::other(other_version(theirs)),
            Mismatch::Unpublished { version, pid } => io::Error::other(unpublished(version, pid)),
            Mismatch::Other(e) => e,
        }
    }
}

/// What a person is told by a command that only connects, of a daemon it cannot talk to.
fn other_version(theirs: u32) -> String {
    let what_to_do = if newer(theirs) {
        "use the subline-terminal installed with it (the sessions go on)"
    } else {
        "`subline-terminal daemon restart` replaces it, and the sessions go on"
    };
    format!("the daemon speaks version {theirs} and this subline-terminal {VERSION}: {what_to_do}")
}

/// What a person is told of a daemon from before [`BASELINE`], and how to end it: nothing this
/// client can send it would. It reads the same whichever command, or an install, met the daemon.
fn unpublished(version: Option<u32>, pid: Option<u32>) -> String {
    let running = pid.map_or_else(|| "the subline-terminald running".to_owned(), |pid| format!("the subline-terminald running (pid {pid})"));
    let speaks = match version {
        Some(v) => format!("speaks protocol {v}, from before the first published one ({BASELINE})"),
        None => format!("is from before the first published protocol ({BASELINE})"),
    };
    let end = match pid {
        Some(_) => "`subline-terminal daemon restart --end-sessions` ends it and starts this version's",
        None if cfg!(windows) => "end subline-terminald.exe in the Task Manager for this version's to start",
        None => "end the subline-terminald process for this version's to start",
    };
    format!("{running} {speaks} and cannot hand its sessions to this version; its sessions end with it: {end}")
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
        Ok(Some(Notice::Hello { version, build })) if version >= BASELINE => Err(Mismatch::Version { theirs: version, build, stream }),
        Ok(Some(Notice::Hello { version, .. })) => Err(Mismatch::Unpublished { version: Some(version), pid: peer_pid(&stream) }),
        Ok(None) => Err(Mismatch::Other(io::Error::other("the daemon closed the connection before it said hello"))),
        // Not a hello, or nothing these messages read: every daemon from the baseline on says one.
        Ok(Some(_)) => Err(Mismatch::Unpublished { version: None, pid: peer_pid(&stream) }),
        Err(e) if e.kind() == io::ErrorKind::InvalidData => Err(Mismatch::Unpublished { version: None, pid: peer_pid(&stream) }),
        Err(e) => Err(Mismatch::Other(e)),
    }
}

/// The process at the other end of a connection, where the system tells: the daemon.
#[cfg(unix)]
pub fn peer_pid(stream: &Stream) -> Option<u32> {
    use std::os::fd::AsRawFd;
    #[cfg(target_os = "macos")]
    {
        let mut pid: libc::pid_t = 0;
        let mut len = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
        // Safety: the option writes a pid_t into the one given, `len` its size.
        let got = unsafe { libc::getsockopt(stream.as_raw_fd(), libc::SOL_LOCAL, libc::LOCAL_PEERPID, (&raw mut pid).cast(), &mut len) };
        (got == 0).then_some(pid as u32)
    }
    #[cfg(target_os = "linux")]
    {
        let mut cred = libc::ucred { pid: 0, uid: 0, gid: 0 };
        let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
        // Safety: the option writes a ucred into the one given, `len` its size.
        let got = unsafe { libc::getsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&raw mut cred).cast(), &mut len) };
        (got == 0).then_some(cred.pid as u32)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = stream.as_raw_fd();
        None
    }
}

/// The process at the other end of a connection, where the system tells: the daemon.
#[cfg(windows)]
pub fn peer_pid(stream: &Stream) -> Option<u32> {
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Networking::WinSock::{SIO_AF_UNIX_GETPEERPID, WSAIoctl};

    let (mut pid, mut len) = (0u32, 0u32);
    // Safety: the control code writes a u32 into the one given, whose size is told.
    let got = unsafe {
        WSAIoctl(
            stream.as_raw_socket() as _,
            SIO_AF_UNIX_GETPEERPID,
            std::ptr::null(),
            0,
            (&raw mut pid).cast(),
            std::mem::size_of::<u32>() as u32,
            &mut len,
            std::ptr::null_mut(),
            None,
        )
    };
    (got == 0 && pid != 0).then_some(pid)
}

/// When the daemon went for a build other than this client's, the client that belongs to it:
/// `subline-terminal` on `path` (PATH), when the daemon beside it is the one running (or, of a newer
/// protocol, any other). An install that puts each build in a folder of its own (nix's) leaves
/// the old client's folder as it was, so the client cannot find the new one beside itself.
pub fn client_of_running_daemon(own: &std::path::Path, path: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    // Another machine's daemon is of that machine's install.
    crate::remote::host().is_none().then_some(())?;
    // A hot restart keeps the socket listening across the exec: one try, so a daemon that died
    // costs the window no wait before it starts another.
    let stream = Stream::connect(socket_path()).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let running = match greet(stream) {
        Ok((_, build)) => Some(build),
        Err(Mismatch::Version { theirs, .. }) if newer(theirs) => None,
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
    fn only_a_daemon_of_an_older_protocol_is_hot_restarted_into_this_ones() {
        assert!(newer(VERSION + 1));
        assert!(!newer(VERSION));
        assert!(!newer(VERSION - 1));
    }

    /// The client's end of a connection to a daemon that answers a hello with `answer` and
    /// tells what else it was sent once the client has gone.
    fn daemon_answering<T: serde::Serialize + Send + 'static>(answer: T) -> (Stream, std::thread::JoinHandle<Vec<Request>>) {
        let (ours, mut theirs) = Stream::pair().unwrap();
        let daemon = std::thread::spawn(move || {
            assert!(matches!(read::<Request>(&mut theirs), Ok(Some(Request::Hello { version: VERSION }))));
            write(&mut theirs, &answer).unwrap();
            std::iter::from_fn(|| read::<Request>(&mut theirs).ok().flatten()).collect()
        });
        (ours, daemon)
    }

    /// A daemon's protocol when it can be asked to hot restart, else the protocol and the
    /// process known of it.
    type Refused = Result<u32, (Option<u32>, Option<u32>)>;

    /// What a client is told of a daemon that answers a hello with `answer`, and what else it
    /// sent that daemon: the daemon's protocol when it can be asked to hot restart, else what
    /// is known of it.
    fn refused<T: serde::Serialize + Send + 'static>(answer: T) -> (Refused, Vec<Request>) {
        let (stream, daemon) = daemon_answering(answer);
        let why = match hello(stream, &SessionEnv::default()) {
            Err(Mismatch::Version { theirs, .. }) => Ok(theirs),
            Err(Mismatch::Unpublished { version, pid }) => Err((version, pid)),
            Err(Mismatch::Other(err)) => panic!("{err}"),
            Ok(_) => panic!("a daemon to talk to"),
        };
        (why, daemon.join().unwrap())
    }

    #[test]
    fn a_daemon_of_another_published_protocol_can_be_asked_to_hot_restart() {
        for theirs in [BASELINE, VERSION + 1] {
            if theirs == VERSION {
                continue;
            }
            let (why, sent) = refused(Notice::Hello { version: theirs, build: "b".into() });
            assert_eq!(why, Ok(theirs));
            assert_eq!(sent, [], "nothing but the hello before the two speak one protocol");
        }
    }

    #[test]
    fn a_command_told_of_another_protocol_says_what_to_do() {
        assert!(other_version(VERSION - 1).contains("`subline-terminal daemon restart`"));
        let newer = other_version(VERSION + 1);
        assert!(newer.contains("the sessions go on") && !newer.contains("restart"), "{newer}");
    }

    #[test]
    fn a_daemon_from_before_the_first_published_protocol_is_told_of_and_not_asked_anything() {
        let before = BASELINE - 1;
        let (why, sent) = refused(Notice::Hello { version: before, build: "b".into() });
        let Err((version, pid)) = why else { panic!("asked to hot restart") };
        assert_eq!(version, Some(before));
        assert_eq!(sent, [], "its messages at this client's indices are others");
        let own = std::process::id();
        assert!(if cfg!(unix) { pid == Some(own) } else { pid.is_none_or(|pid| pid == own) }, "the process at the other end, here this one: {pid:?}");
        let said = io::Error::from(Mismatch::Unpublished { version, pid: Some(41) }).to_string();
        assert_eq!(
            said,
            format!(
                "the subline-terminald running (pid 41) speaks protocol {before}, from before the first published one ({BASELINE}) and cannot hand its sessions to this version; its sessions end with it: `subline-terminal daemon restart --end-sessions` ends it and starts this version's"
            )
        );
        let unknown = unpublished(None, None);
        assert!(unknown.starts_with(&format!("the subline-terminald running is from before the first published protocol ({BASELINE})")), "{unknown}");
        assert!(!unknown.contains("--end-sessions"), "no process to end is known: {unknown}");
    }

    #[test]
    fn an_answer_that_is_no_hello_is_a_daemon_from_before_the_first_published_protocol() {
        // Not a variant of this protocol's, then one that is but no hello.
        let (why, sent) = refused(u32::MAX);
        assert!(matches!(why, Err((None, _))));
        assert_eq!(sent, []);
        let (why, sent) = refused(Notice::Bell);
        assert!(matches!(why, Err((None, _))));
        assert_eq!(sent, []);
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
