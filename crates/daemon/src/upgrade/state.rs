//! The state one daemon leaves for the next: what it holds, and the bytes it is written as.
//!
//! The bytes are postcard's for [`Tables`]: its fields one after another, with nothing between
//! or around them. A field is only ever added after the last, so what an older daemon wrote is
//! the beginning of what a newer one writes, up to the end of a field. That is all that tells
//! the daemons' states apart: there is no version in them.

use std::{io, os::fd::RawFd};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use subline_terminal_proto::{Layout, Size, Status};

use crate::pictures::{Picture, Pictures};

/// What a daemon hands the one it becomes.
#[derive(Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub(crate) struct Saved {
    /// The id the next session gets.
    pub next: u64,
    pub sessions: Vec<SavedSession>,
    /// The layouts of windows that closed, batches the newest first.
    pub layouts: Vec<Vec<Layout>>,
    /// The last ticket a window was given to answer a session shown beside another with, so
    /// that one given before is never taken for one given after.
    pub tickets: u64,
}

/// A session as it goes over.
#[derive(Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub(crate) struct SavedSession {
    pub id: u64,
    pub name: String,
    pub title: String,
    pub size: Size,
    pub ended: Option<Option<i32>>,
    pub active_ms: u64,
    /// The program and its PTY's master while it runs, -1 once it has ended.
    pub pid: i32,
    pub fd: RawFd,
    pub dump: Vec<u8>,
    /// `active_ms` from a daemon that kept neither.
    pub used_ms: u64,
    pub seen_ms: u64,
    pub bell: bool,
    /// What its program said it is doing, and the process group in front when it said it.
    pub status: Option<(Status, i32)>,
    /// None from a daemon that kept no pictures.
    pub pictures: Option<SavedPictures>,
    /// What its program was still to be sent.
    pub unsent: Vec<u8>,
    /// The session it was shown beside.
    pub beside: Option<u64>,
}

/// A session's pictures, the oldest first, and where its versions and the ids it gives have
/// come to.
#[derive(Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub(crate) struct SavedPictures {
    version: u32,
    next: u32,
    pictures: Vec<SavedPicture>,
}

#[derive(Serialize, Deserialize)]
#[cfg_attr(test, derive(PartialEq))]
struct SavedPicture {
    id: u32,
    version: u32,
    width: u32,
    height: u32,
    natural: (u32, u32),
    grid: (u16, u16),
    number: u32,
    rgba: Vec<u8>,
}

impl std::fmt::Debug for SavedPicture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SavedPicture({} v{} {}x{})", self.id, self.version, self.width, self.height)
    }
}

impl SavedPictures {
    pub(crate) fn of(pictures: &Pictures) -> Self {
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
        Self { version: pictures.version, next: pictures.next, pictures: all }
    }

    pub(crate) fn restored(self) -> Pictures {
        let mut pictures = Pictures::default();
        (pictures.version, pictures.next) = (self.version, self.next);
        for p in self.pictures {
            pictures.restore(p.id, Picture::new(p.version, p.width, p.height, p.rgba, p.natural, p.grid, p.number));
        }
        pictures
    }
}

impl Saved {
    pub(crate) fn into_bytes(self) -> io::Result<Vec<u8>> {
        postcard::to_stdvec(&Tables::from(self)).map_err(io::Error::other)
    }

    /// The state in `bytes`, which a daemon of any protocol wrote: see [`Tables::read`].
    pub(crate) fn read(bytes: &[u8]) -> io::Result<Self> {
        Tables::read(bytes).map(Self::from)
    }
}

/// The state as it is written. A session's row is what the first daemons kept of it; what was
/// kept since is in a table of its own after the rest, its rows found by the session's id.
///
/// The fields and the rows' own stay in this order, and a new field goes after the last: read
/// it in [`Tables::read`] with [`Fields::since`].
#[derive(Debug, Serialize)]
struct Tables {
    next: u64,
    sessions: Vec<SessionRow>,
    /// Since protocol 14, a row for every session.
    extras: Vec<ExtraRow>,
    /// Since protocol 20, a row for each session whose program said what it does.
    statuses: Vec<StatusRow>,
    /// Since protocol 23, a row for every session.
    pictures: Vec<PicturesRow>,
    /// Since protocol 26, a row (the id, the bytes) for each session with any.
    unsent: Vec<(u64, Vec<u8>)>,
    /// Since protocol 27.
    layouts: Vec<Vec<Layout>>,
    /// Since protocol 28, as the tickets: a row (the id, the id of the one it is beside) for
    /// each session beside another.
    beside: Vec<(u64, u64)>,
    tickets: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct SessionRow {
    id: u64,
    name: String,
    title: String,
    size: Size,
    ended: Option<Option<i32>>,
    active_ms: u64,
    pid: i32,
    fd: RawFd,
    dump: Vec<u8>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ExtraRow {
    id: u64,
    used_ms: u64,
    seen_ms: u64,
    bell: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct StatusRow {
    id: u64,
    status: Status,
    group: i32,
}

#[derive(Debug, Serialize, Deserialize)]
struct PicturesRow {
    id: u64,
    version: u32,
    next: u32,
    pictures: Vec<SavedPicture>,
}

impl Tables {
    /// The tables in `bytes`. One that the daemon that wrote them did not have yet is empty,
    /// and what a newer daemon wrote after the last is not read.
    ///
    /// Bytes that end inside a field are an error. Bytes cut off just where a field ends
    /// cannot be told from an older daemon's, and read as those.
    fn read(bytes: &[u8]) -> io::Result<Self> {
        let mut fields = Fields(bytes);
        let next = fields.required("next")?;
        let sessions = fields.required("sessions")?;
        let extras = fields.since("extras")?;
        let statuses = fields.since("statuses")?;
        let pictures = fields.since("pictures")?;
        let unsent = fields.since("unsent")?;
        let layouts = fields.since("layouts")?;
        let (beside, tickets) = fields.since("beside and tickets")?;
        Ok(Self { next, sessions, extras, statuses, pictures, unsent, layouts, beside, tickets })
    }
}

/// What is left of a state's bytes, read a field at a time.
struct Fields<'a>(&'a [u8]);

impl Fields<'_> {
    /// The next field. `name` says which in the error when it is not all there.
    fn required<T: DeserializeOwned>(&mut self, name: &str) -> io::Result<T> {
        let (field, rest) = postcard::take_from_bytes(self.0).map_err(|e| io::Error::other(format!("{name}: {e}")))?;
        self.0 = rest;
        Ok(field)
    }

    /// The next field, or its default when the bytes end before it: the daemon that wrote
    /// them did not have it yet. Fields that came in one protocol are read as one, a tuple, so
    /// that the first without the second is an error.
    fn since<T: DeserializeOwned + Default>(&mut self, name: &str) -> io::Result<T> {
        if self.0.is_empty() { Ok(T::default()) } else { self.required(name) }
    }
}

impl From<Saved> for Tables {
    fn from(saved: Saved) -> Self {
        let mut tables = Self {
            next: saved.next,
            sessions: Vec::new(),
            extras: Vec::new(),
            statuses: Vec::new(),
            pictures: Vec::new(),
            unsent: Vec::new(),
            layouts: saved.layouts,
            beside: Vec::new(),
            tickets: saved.tickets,
        };
        for s in saved.sessions {
            let id = s.id;
            tables.extras.push(ExtraRow { id, used_ms: s.used_ms, seen_ms: s.seen_ms, bell: s.bell });
            if let Some((status, group)) = s.status {
                tables.statuses.push(StatusRow { id, status, group });
            }
            if let Some(SavedPictures { version, next, pictures }) = s.pictures {
                tables.pictures.push(PicturesRow { id, version, next, pictures });
            }
            if !s.unsent.is_empty() {
                tables.unsent.push((id, s.unsent));
            }
            if let Some(of) = s.beside {
                tables.beside.push((id, of));
            }
            tables.sessions.push(SessionRow {
                id,
                name: s.name,
                title: s.title,
                size: s.size,
                ended: s.ended,
                active_ms: s.active_ms,
                pid: s.pid,
                fd: s.fd,
                dump: s.dump,
            });
        }
        tables
    }
}

impl From<Tables> for Saved {
    fn from(tables: Tables) -> Self {
        let Tables { next, sessions, mut extras, mut statuses, mut pictures, mut unsent, layouts, mut beside, tickets } = tables;
        let sessions = sessions
            .into_iter()
            .map(|s| {
                let extra = taken(&mut extras, |e| e.id == s.id);
                SavedSession {
                    id: s.id,
                    name: s.name,
                    title: s.title,
                    size: s.size,
                    ended: s.ended,
                    active_ms: s.active_ms,
                    pid: s.pid,
                    fd: s.fd,
                    dump: s.dump,
                    used_ms: extra.as_ref().map_or(s.active_ms, |e| e.used_ms),
                    seen_ms: extra.as_ref().map_or(s.active_ms, |e| e.seen_ms),
                    bell: extra.is_some_and(|e| e.bell),
                    status: taken(&mut statuses, |r| r.id == s.id).map(|r| (r.status, r.group)),
                    pictures: taken(&mut pictures, |r| r.id == s.id).map(|r| SavedPictures { version: r.version, next: r.next, pictures: r.pictures }),
                    unsent: taken(&mut unsent, |(id, _)| *id == s.id).map(|(_, bytes)| bytes).unwrap_or_default(),
                    beside: taken(&mut beside, |(id, _)| *id == s.id).map(|(_, of)| of),
                }
            })
            .collect();
        Self { next, sessions, layouts, tickets }
    }
}

/// The first of `rows` that `is` the one looked for, out of them.
fn taken<T>(rows: &mut Vec<T>, is: impl Fn(&T) -> bool) -> Option<T> {
    rows.iter().position(is).map(|at| rows.swap_remove(at))
}

#[cfg(test)]
mod tests {
    use subline_terminal_proto::{
        Activity,
        layout::{Mode, Node},
    };

    use super::*;

    const SIZE: Size = Size { cols: 80, rows: 24, cell_width: 8, cell_height: 16 };

    fn status() -> Status {
        Status { state: Activity::Busy, note: "x".into(), since_ms: 5 }
    }

    /// A picture numbered 7, of the pictures' second version of five.
    fn pictures() -> Pictures {
        let mut pictures = Pictures::default();
        pictures.restore(7, Picture::new(2, 1, 1, vec![1, 2, 3, 4], (3, 3), (2, 1), 0));
        pictures.version = 5;
        pictures
    }

    fn layouts() -> Vec<Vec<Layout>> {
        vec![vec![Layout { mode: Mode::Bsp, root: Node::Pane("kept".into()), focus: 0, zoom: true }]]
    }

    /// A session running with everything kept of it, and one ended with as little as can be.
    fn saved() -> Saved {
        let kept = SavedSession {
            id: 3,
            name: "kept".into(),
            title: "t".into(),
            size: SIZE,
            ended: None,
            active_ms: 7,
            pid: 41,
            fd: 9,
            dump: b"hi".to_vec(),
            used_ms: 9,
            seen_ms: 8,
            bell: true,
            status: Some((status(), 12)),
            pictures: Some(SavedPictures::of(&pictures())),
            unsent: b"typed".to_vec(),
            beside: None,
        };
        let over = SavedSession {
            id: 4,
            name: "over".into(),
            title: "t".into(),
            size: SIZE,
            ended: Some(Some(2)),
            active_ms: 7,
            pid: -1,
            fd: -1,
            dump: b"hi".to_vec(),
            used_ms: 7,
            seen_ms: 6,
            bell: false,
            status: None,
            pictures: Some(SavedPictures::of(&Pictures::default())),
            unsent: Vec::new(),
            beside: Some(3),
        };
        Saved { next: 5, sessions: vec![kept, over], layouts: layouts(), tickets: 6 }
    }

    /// `saved()` as the daemons of protocols 28 to 31 write it.
    #[rustfmt::skip]
    const WRITTEN: [u8; 110] = [
        5,
        2,
        3, 4, 107, 101, 112, 116, 1, 116, 80, 24, 8, 16, 0, 7, 82, 18, 2, 104, 105,
        4, 4, 111, 118, 101, 114, 1, 116, 80, 24, 8, 16, 1, 1, 4, 7, 1, 1, 2, 104, 105,
        2, 3, 9, 8, 1, 4, 7, 6, 0,
        1, 3, 0, 1, 120, 5, 24,
        2,
        3, 5, 255, 255, 255, 7, 1, 7, 2, 1, 1, 3, 3, 2, 1, 0, 4, 1, 2, 3, 4,
        4, 0, 255, 255, 255, 7, 0,
        1, 3, 5, 116, 121, 112, 101, 100,
        1, 1, 1, 0, 4, 107, 101, 112, 116, 0, 1,
        1, 4, 3,
        6,
    ];

    #[test]
    fn the_state_is_written_as_it_always_was_and_reads_back() {
        assert_eq!(saved().into_bytes().unwrap(), WRITTEN);
        assert_eq!(Saved::read(&WRITTEN).unwrap(), saved());
        let restored = Saved::read(&WRITTEN).unwrap().sessions.remove(0).pictures.unwrap().restored();
        let p = restored.get(7).unwrap();
        assert_eq!((restored.version, p.version, p.natural, p.grid, &p.rgba[..]), (5, 2, (3, 3), (2, 1), &[1, 2, 3, 4][..]));
    }

    #[test]
    fn what_a_newer_daemon_wrote_after_the_last_field_is_not_read() {
        let mut bytes = WRITTEN.to_vec();
        bytes.extend_from_slice(&[1, 0xff, 0xff, 0xff]);
        assert_eq!(Saved::read(&bytes).unwrap(), saved());
    }

    /// Where each field of `tables` ends in its bytes, fields of one protocol as one.
    fn ends(tables: &Tables) -> Vec<usize> {
        fn len(field: &impl Serialize) -> usize {
            postcard::to_stdvec(field).unwrap().len()
        }
        let Tables { next, sessions, extras, statuses, pictures, unsent, layouts, beside, tickets } = tables;
        let lens = [len(next), len(sessions), len(extras), len(statuses), len(pictures), len(unsent), len(layouts), len(beside) + len(tickets)];
        lens.iter()
            .scan(0, |end, len| {
                *end += len;
                Some(*end)
            })
            .collect()
    }

    #[test]
    fn a_state_cut_short_reads_only_where_an_older_daemons_ends() {
        let ends = ends(&Tables::from(saved()));
        assert_eq!(ends.last(), Some(&WRITTEN.len()));
        // The daemons of protocol 13 and before, 14 to 19, 20 to 22, 23 to 25, 26, 27, and since.
        let older = &ends[1..];
        for cut in 0..=WRITTEN.len() {
            let read = Tables::read(&WRITTEN[..cut]);
            let Some(known) = older.iter().position(|end| *end == cut) else {
                assert!(read.is_err(), "{cut} bytes read as {read:?}");
                continue;
            };
            // Written again, the tables it had are the same bytes and the others are empty.
            let mut expected = WRITTEN[..cut].to_vec();
            let fields_after = [7, 6, 5, 4, 3, 2, 0][known];
            expected.resize(cut + fields_after, 0);
            assert_eq!(postcard::to_stdvec(&read.unwrap()).unwrap(), expected, "{cut} bytes");
        }
        let inside_the_layouts = ends[6] - 1;
        let err = Saved::read(&WRITTEN[..inside_the_layouts]).unwrap_err().to_string();
        assert!(err.starts_with("layouts: "), "{err}");
    }

    #[test]
    fn beside_without_the_tickets_is_an_error() {
        let before_the_tickets = WRITTEN.len() - 1;
        let err = Saved::read(&WRITTEN[..before_the_tickets]).unwrap_err().to_string();
        assert!(err.starts_with("beside and tickets: "), "{err}");
    }

    #[test]
    fn an_older_selfs_state_reads_without_the_extras() {
        #[derive(Serialize)]
        struct Before<'a> {
            next: u64,
            sessions: &'a [SessionRow],
        }
        let session =
            SessionRow { id: 3, name: "kept".into(), title: String::new(), size: SIZE, ended: None, active_ms: 7, pid: 1, fd: -1, dump: b"hi".to_vec() };
        let old = postcard::to_stdvec(&Before { next: 4, sessions: std::slice::from_ref(&session) }).unwrap();
        let read = Tables::read(&old).unwrap();
        assert_eq!((read.next, read.sessions[0].name.as_str(), read.extras.len()), (4, "kept", 0));
        let extra = ExtraRow { id: 3, used_ms: 9, seen_ms: 8, bell: true };
        #[derive(Serialize)]
        struct BeforeStatuses<'a> {
            next: u64,
            sessions: &'a [SessionRow],
            extras: &'a [ExtraRow],
        }
        let older = postcard::to_stdvec(&BeforeStatuses { next: 4, sessions: std::slice::from_ref(&session), extras: std::slice::from_ref(&extra) }).unwrap();
        let read = Tables::read(&older).unwrap();
        assert_eq!((read.extras[0].used_ms, read.statuses.len()), (9, 0));
        let status = StatusRow { id: 3, status: status(), group: 12 };
        #[derive(Serialize)]
        struct BeforePictures<'a> {
            next: u64,
            sessions: &'a [SessionRow],
            extras: &'a [ExtraRow],
            statuses: &'a [StatusRow],
        }
        let before =
            BeforePictures { next: 4, sessions: std::slice::from_ref(&session), extras: std::slice::from_ref(&extra), statuses: std::slice::from_ref(&status) };
        let read = Tables::read(&postcard::to_stdvec(&before).unwrap()).unwrap();
        assert_eq!((read.statuses[0].group, read.pictures.len()), (12, 0));
        #[derive(Serialize)]
        struct BeforeUnsent<'a> {
            next: u64,
            sessions: &'a [SessionRow],
            extras: &'a [ExtraRow],
            statuses: &'a [StatusRow],
            pictures: &'a [PicturesRow],
        }
        let SavedPictures { version, next, pictures } = SavedPictures::of(&pictures());
        let pictures = vec![PicturesRow { id: 3, version, next, pictures }];
        let before =
            BeforeUnsent { next: 4, sessions: &[], extras: std::slice::from_ref(&extra), statuses: std::slice::from_ref(&status), pictures: &pictures };
        let read = Tables::read(&postcard::to_stdvec(&before).unwrap()).unwrap();
        assert_eq!((read.statuses[0].group, read.pictures.len(), read.unsent.len()), (12, 1, 0));
        let unsent = vec![(3, b"typed".to_vec())];
        #[derive(Serialize)]
        struct BeforeLayouts<'a> {
            next: u64,
            sessions: &'a [SessionRow],
            extras: &'a [ExtraRow],
            statuses: &'a [StatusRow],
            pictures: &'a [PicturesRow],
            unsent: &'a [(u64, Vec<u8>)],
        }
        let before = BeforeLayouts { next: 4, sessions: &[], extras: &[], statuses: &[], pictures: &[], unsent: &unsent };
        let read = Tables::read(&postcard::to_stdvec(&before).unwrap()).unwrap();
        assert_eq!((&read.unsent[0].1[..], read.layouts.len()), (&b"typed"[..], 0));
        let layouts = layouts();
        #[derive(Serialize)]
        struct BeforeBeside<'a> {
            next: u64,
            sessions: &'a [SessionRow],
            extras: &'a [ExtraRow],
            statuses: &'a [StatusRow],
            pictures: &'a [PicturesRow],
            unsent: &'a [(u64, Vec<u8>)],
            layouts: &'a [Vec<Layout>],
        }
        let before = BeforeBeside { next: 4, sessions: &[], extras: &[], statuses: &[], pictures: &[], unsent: &[], layouts: &layouts };
        let read = Tables::read(&postcard::to_stdvec(&before).unwrap()).unwrap();
        assert_eq!((&read.layouts, read.beside.len(), read.tickets), (&layouts, 0, 0));
        let new = Tables {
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
        let mut read = Tables::read(&postcard::to_stdvec(&new).unwrap()).unwrap();
        assert_eq!((read.extras[0].used_ms, read.statuses[0].group, &read.unsent[0].1[..]), (9, 12, &b"typed"[..]));
        assert_eq!((&read.layouts, &read.beside[..], read.tickets), (&layouts, &[(3, 1)][..], 5));
        let PicturesRow { version, next, pictures, .. } = read.pictures.remove(0);
        let pictures = SavedPictures { version, next, pictures }.restored();
        let p = pictures.get(7).unwrap();
        assert_eq!((pictures.version, p.version, p.natural, p.grid, &p.rgba[..]), (5, 2, (3, 3), (2, 1), &[1, 2, 3, 4][..]));
    }

    #[test]
    fn a_session_gets_what_an_older_daemon_did_not_keep_of_it_as_a_new_one_has_it() {
        let session =
            SessionRow { id: 3, name: "kept".into(), title: String::new(), size: SIZE, ended: None, active_ms: 7, pid: 1, fd: -1, dump: b"hi".to_vec() };
        let old = postcard::to_stdvec(&(4u64, vec![session])).unwrap();
        let mut read = Saved::read(&old).unwrap();
        assert_eq!((read.next, read.sessions.len(), read.layouts.len(), read.tickets), (4, 1, 0, 0));
        let s = read.sessions.remove(0);
        assert_eq!((s.name.as_str(), s.used_ms, s.seen_ms, s.bell), ("kept", 7, 7, false));
        assert_eq!((s.status, s.pictures, s.unsent, s.beside), (None, None, Vec::new(), None));
    }

    #[test]
    fn the_rows_of_a_session_that_is_not_there_go() {
        let mut tables = Tables::from(saved());
        tables.sessions.remove(0);
        let read = Saved::from(tables);
        assert_eq!(read.sessions, [saved().sessions.remove(1)]);
    }
}
