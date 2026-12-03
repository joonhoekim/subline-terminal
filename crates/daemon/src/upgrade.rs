//! Becoming a newer daemon without losing a session: the sessions' state goes into a memfd,
//! the PTY fds and the listening socket are kept open, and this process execs the new program
//! with `--resume STATE LISTENER`. It keeps the PID, so the programs stay its children.

use std::{
    ffi::CString,
    fs::File,
    io::{self, Read, Seek, Write},
    os::fd::{AsRawFd, FromRawFd, RawFd},
    path::Path,
};

use serde::{Deserialize, Serialize};
use subline_terminal_proto::Size;

use crate::{
    pictures::{Picture, Pictures},
    pty::{cstring, set_cloexec},
};

#[derive(Debug, Serialize, Deserialize)]
pub struct Saved {
    pub next: u64,
    pub sessions: Vec<SavedSession>,
    /// What a session has besides, by id: after the rest, so an older self's state (without
    /// it) still reads.
    pub extras: Vec<SavedExtra>,
    /// What the sessions' programs said they do: after the extras, as they are after the rest.
    pub statuses: Vec<SavedStatus>,
    /// The sessions' pictures: after the statuses, as they are after the rest.
    pub pictures: Vec<SavedPictures>,
    /// What a session's program was still to be sent, by id: after the pictures, as they are
    /// after the rest.
    pub unsent: Vec<(u64, Vec<u8>)>,
    /// The layouts of windows that closed, batches the newest first: after what was unsent,
    /// as it is after the rest.
    pub layouts: Vec<Vec<subline_terminal_proto::Layout>>,
    /// The session each was shown beside, by id: after the layouts, as they are after the rest.
    pub beside: Vec<(u64, u64)>,
    /// The last ticket a window was given to answer a session shown beside another with, so
    /// that one given before is never taken for one given after.
    pub tickets: u64,
}

/// The state as daemons of protocol 27 left it, before what each session is beside and the
/// tickets.
#[derive(Debug, Deserialize)]
struct SavedBeforeBeside {
    next: u64,
    sessions: Vec<SavedSession>,
    extras: Vec<SavedExtra>,
    statuses: Vec<SavedStatus>,
    pictures: Vec<SavedPictures>,
    unsent: Vec<(u64, Vec<u8>)>,
    layouts: Vec<Vec<subline_terminal_proto::Layout>>,
}

/// The state as daemons of protocol 26 left it, before the layouts.
#[derive(Debug, Deserialize)]
struct SavedBeforeLayouts {
    next: u64,
    sessions: Vec<SavedSession>,
    extras: Vec<SavedExtra>,
    statuses: Vec<SavedStatus>,
    pictures: Vec<SavedPictures>,
    unsent: Vec<(u64, Vec<u8>)>,
}

/// The state as daemons of protocols 23 to 25 left it, before what was unsent.
#[derive(Debug, Deserialize)]
struct SavedBeforeUnsent {
    next: u64,
    sessions: Vec<SavedSession>,
    extras: Vec<SavedExtra>,
    statuses: Vec<SavedStatus>,
    pictures: Vec<SavedPictures>,
}

/// The state as daemons of protocols 20 to 22 left it.
#[derive(Debug, Deserialize)]
struct SavedBeforePictures {
    next: u64,
    sessions: Vec<SavedSession>,
    extras: Vec<SavedExtra>,
    statuses: Vec<SavedStatus>,
}

/// The state as daemons of protocols 14 to 19 left it.
#[derive(Debug, Deserialize)]
struct SavedBeforeStatuses {
    next: u64,
    sessions: Vec<SavedSession>,
    extras: Vec<SavedExtra>,
}

/// The state as daemons of protocol 13 and before left it.
#[derive(Debug, Deserialize)]
struct SavedBefore {
    next: u64,
    sessions: Vec<SavedSession>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedExtra {
    pub id: u64,
    pub used_ms: u64,
    pub seen_ms: u64,
    pub bell: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedStatus {
    pub id: u64,
    pub status: subline_terminal_proto::Status,
    pub group: i32,
}

/// A session's pictures, and where its versions and the ids it gives have come to.
#[derive(Debug, Serialize, Deserialize)]
pub struct SavedPictures {
    pub id: u64,
    pub version: u32,
    pub next: u32,
    pub pictures: Vec<SavedPicture>,
}

#[derive(Serialize, Deserialize)]
pub struct SavedPicture {
    pub id: u32,
    pub version: u32,
    pub width: u32,
    pub height: u32,
    pub natural: (u32, u32),
    pub grid: (u16, u16),
    pub number: u32,
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for SavedPicture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SavedPicture({} v{} {}x{})", self.id, self.version, self.width, self.height)
    }
}

impl SavedPictures {
    /// Session `id`'s, the oldest first.
    pub fn of(id: u64, pictures: &Pictures) -> Self {
        let mut all: Vec<SavedPicture> = pictures
            .iter()
            .map(|(id, p)| SavedPicture {
                id,
                version: p.version,
                width: p.width,
                height: p.height,
                natural: p.natural,
                grid: p.grid,
                number: p.number,
                rgba: p.rgba.clone(),
            })
            .collect();
        all.sort_unstable_by_key(|p| p.version);
        Self { id, version: pictures.version, next: pictures.next, pictures: all }
    }

    pub fn restored(self) -> Pictures {
        let mut pictures = Pictures::default();
        (pictures.version, pictures.next) = (self.version, self.next);
        for p in self.pictures {
            pictures.restore(p.id, Picture::new(p.version, p.width, p.height, p.rgba, p.natural, p.grid, p.number));
        }
        pictures
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SavedSession {
    pub id: u64,
    pub name: String,
    pub title: String,
    pub size: Size,
    pub ended: Option<Option<i32>>,
    pub active_ms: u64,
    /// The program and its PTY's master, while it runs.
    pub pid: i32,
    pub fd: RawFd,
    pub dump: Vec<u8>,
}

/// Execs `program` with `saved`; returns only when that fails, with every fd as it was.
pub fn exec(program: &Path, saved: &Saved, listener: RawFd) -> io::Error {
    let state = match write_state(saved) {
        Ok(f) => f,
        Err(e) => return e,
    };
    let kept: Vec<RawFd> = saved.sessions.iter().filter(|s| s.fd >= 0).map(|s| s.fd).chain([listener, state.as_raw_fd()]).collect();
    for &fd in &kept {
        set_cloexec(fd, false);
    }
    let args: Vec<CString> = [
        cstring(program.as_os_str()),
        CString::new("--resume").unwrap_or_default(),
        CString::new(state.as_raw_fd().to_string()).unwrap_or_default(),
        CString::new(listener.to_string()).unwrap_or_default(),
    ]
    .into();
    let mut argv: Vec<*const libc::c_char> = args.iter().map(|a| a.as_ptr()).collect();
    argv.push(std::ptr::null());
    // Safety: argv is a NUL-terminated array of C strings that outlive the call.
    unsafe {
        libc::execv(args[0].as_ptr(), argv.as_ptr());
    }
    let err = io::Error::last_os_error();
    for &fd in &kept {
        set_cloexec(fd, true);
    }
    err
}

#[cfg(target_os = "linux")]
fn state_file() -> io::Result<File> {
    let name = CString::new("subline-terminald-state").unwrap_or_default();
    // Safety: memfd_create returns a new fd or -1.
    let fd = unsafe { libc::memfd_create(name.as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // Safety: the fd was just created and is owned here.
    Ok(unsafe { File::from_raw_fd(fd) })
}

/// No memfd here: a file in the socket's own folder, gone from it as soon as it is open.
#[cfg(not(target_os = "linux"))]
fn state_file() -> io::Result<File> {
    let path = subline_terminal_proto::socket_dir()?.join(format!("state-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let file = std::fs::OpenOptions::new().read(true).write(true).create_new(true).open(&path)?;
    std::fs::remove_file(&path)?;
    Ok(file)
}

fn write_state(saved: &Saved) -> io::Result<File> {
    let mut file = state_file()?;
    file.write_all(&postcard::to_stdvec(saved).map_err(io::Error::other)?)?;
    file.rewind()?;
    Ok(file)
}

/// The state an older self left in `fd`.
pub fn read_state(fd: RawFd) -> io::Result<Saved> {
    // Safety: the fd was handed over by the exec and is owned here from now on.
    let mut file = unsafe { File::from_raw_fd(fd) };
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    parse(&bytes)
}

fn parse(bytes: &[u8]) -> io::Result<Saved> {
    if let Ok(saved) = postcard::from_bytes(bytes) {
        return Ok(saved);
    }
    if let Ok(SavedBeforeBeside { next, sessions, extras, statuses, pictures, unsent, layouts }) = postcard::from_bytes(bytes) {
        return Ok(Saved { next, sessions, extras, statuses, pictures, unsent, layouts, beside: Vec::new(), tickets: 0 });
    }
    if let Ok(SavedBeforeLayouts { next, sessions, extras, statuses, pictures, unsent }) = postcard::from_bytes(bytes) {
        return Ok(Saved { next, sessions, extras, statuses, pictures, unsent, layouts: Vec::new(), beside: Vec::new(), tickets: 0 });
    }
    if let Ok(SavedBeforeUnsent { next, sessions, extras, statuses, pictures }) = postcard::from_bytes(bytes) {
        return Ok(Saved { next, sessions, extras, statuses, pictures, unsent: Vec::new(), layouts: Vec::new(), beside: Vec::new(), tickets: 0 });
    }
    if let Ok(SavedBeforePictures { next, sessions, extras, statuses }) = postcard::from_bytes(bytes) {
        return Ok(Saved { next, sessions, extras, statuses, pictures: Vec::new(), unsent: Vec::new(), layouts: Vec::new(), beside: Vec::new(), tickets: 0 });
    }
    if let Ok(SavedBeforeStatuses { next, sessions, extras }) = postcard::from_bytes(bytes) {
        return Ok(Saved {
            next,
            sessions,
            extras,
            statuses: Vec::new(),
            pictures: Vec::new(),
            unsent: Vec::new(),
            layouts: Vec::new(),
            beside: Vec::new(),
            tickets: 0,
        });
    }
    let SavedBefore { next, sessions } = postcard::from_bytes(bytes).map_err(io::Error::other)?;
    Ok(Saved {
        next,
        sessions,
        extras: Vec::new(),
        statuses: Vec::new(),
        pictures: Vec::new(),
        unsent: Vec::new(),
        layouts: Vec::new(),
        beside: Vec::new(),
        tickets: 0,
    })
}

#[cfg(test)]
#[test]
fn an_older_selfs_state_reads_without_the_extras() {
    #[derive(Serialize)]
    struct Before<'a> {
        next: u64,
        sessions: &'a [SavedSession],
    }
    let size = Size { cols: 80, rows: 24, cell_width: 8, cell_height: 16 };
    let session = SavedSession { id: 3, name: "kept".into(), title: String::new(), size, ended: None, active_ms: 7, pid: 1, fd: -1, dump: b"hi".to_vec() };
    let old = postcard::to_stdvec(&Before { next: 4, sessions: std::slice::from_ref(&session) }).unwrap();
    let read = parse(&old).unwrap();
    assert_eq!((read.next, read.sessions[0].name.as_str(), read.extras.len()), (4, "kept", 0));
    let extra = SavedExtra { id: 3, used_ms: 9, seen_ms: 8, bell: true };
    #[derive(Serialize)]
    struct BeforeStatuses<'a> {
        next: u64,
        sessions: &'a [SavedSession],
        extras: &'a [SavedExtra],
    }
    let older = postcard::to_stdvec(&BeforeStatuses { next: 4, sessions: std::slice::from_ref(&session), extras: std::slice::from_ref(&extra) }).unwrap();
    let read = parse(&older).unwrap();
    assert_eq!((read.extras[0].used_ms, read.statuses.len()), (9, 0));
    let status = subline_terminal_proto::Status { state: subline_terminal_proto::Activity::Busy, note: "x".into(), since_ms: 5 };
    let status = SavedStatus { id: 3, status, group: 12 };
    #[derive(Serialize)]
    struct BeforePictures<'a> {
        next: u64,
        sessions: &'a [SavedSession],
        extras: &'a [SavedExtra],
        statuses: &'a [SavedStatus],
    }
    let before =
        BeforePictures { next: 4, sessions: std::slice::from_ref(&session), extras: std::slice::from_ref(&extra), statuses: std::slice::from_ref(&status) };
    let read = parse(&postcard::to_stdvec(&before).unwrap()).unwrap();
    assert_eq!((read.statuses[0].group, read.pictures.len()), (12, 0));
    let mut pictures = Pictures::default();
    pictures.restore(7, Picture::new(2, 1, 1, vec![1, 2, 3, 4], (3, 3), (2, 1), 0));
    pictures.version = 5;
    #[derive(Serialize)]
    struct BeforeUnsent<'a> {
        next: u64,
        sessions: &'a [SavedSession],
        extras: &'a [SavedExtra],
        statuses: &'a [SavedStatus],
        pictures: &'a [SavedPictures],
    }
    let pictures = vec![SavedPictures::of(3, &pictures)];
    let before = BeforeUnsent { next: 4, sessions: &[], extras: std::slice::from_ref(&extra), statuses: std::slice::from_ref(&status), pictures: &pictures };
    let read = parse(&postcard::to_stdvec(&before).unwrap()).unwrap();
    assert_eq!((read.statuses[0].group, read.pictures.len(), read.unsent.len()), (12, 1, 0));
    let unsent = vec![(3, b"typed".to_vec())];
    #[derive(Serialize)]
    struct BeforeLayouts<'a> {
        next: u64,
        sessions: &'a [SavedSession],
        extras: &'a [SavedExtra],
        statuses: &'a [SavedStatus],
        pictures: &'a [SavedPictures],
        unsent: &'a [(u64, Vec<u8>)],
    }
    let before = BeforeLayouts { next: 4, sessions: &[], extras: &[], statuses: &[], pictures: &[], unsent: &unsent };
    let read = parse(&postcard::to_stdvec(&before).unwrap()).unwrap();
    assert_eq!((&read.unsent[0].1[..], read.layouts.len()), (&b"typed"[..], 0));
    use subline_terminal_proto::layout::{Layout, Mode, Node};
    let layouts = vec![vec![Layout { mode: Mode::Bsp, root: Node::Pane("kept".into()), focus: 0, zoom: true }]];
    #[derive(Serialize)]
    struct BeforeBeside<'a> {
        next: u64,
        sessions: &'a [SavedSession],
        extras: &'a [SavedExtra],
        statuses: &'a [SavedStatus],
        pictures: &'a [SavedPictures],
        unsent: &'a [(u64, Vec<u8>)],
        layouts: &'a [Vec<Layout>],
    }
    let before = BeforeBeside { next: 4, sessions: &[], extras: &[], statuses: &[], pictures: &[], unsent: &[], layouts: &layouts };
    let read = parse(&postcard::to_stdvec(&before).unwrap()).unwrap();
    assert_eq!((&read.layouts, read.beside.len()), (&layouts, 0));
    let new = Saved {
        next: 4,
        sessions: vec![session],
        extras: vec![extra],
        statuses: vec![status],
        pictures,
        unsent,
        layouts: layouts.clone(),
        beside: vec![(3, 1)],
        tickets: 5,
    };
    let mut read = parse(&postcard::to_stdvec(&new).unwrap()).unwrap();
    assert_eq!((read.extras[0].used_ms, read.statuses[0].group, &read.unsent[0].1[..]), (9, 12, &b"typed"[..]));
    assert_eq!((&read.layouts, &read.beside[..], read.tickets), (&layouts, &[(3, 1)][..], 5));
    let pictures = read.pictures.remove(0).restored();
    let p = pictures.get(7).unwrap();
    assert_eq!((pictures.version, p.version, p.natural, p.grid, &p.rgba[..]), (5, 2, (3, 3), (2, 1), &[1, 2, 3, 4][..]));
}
