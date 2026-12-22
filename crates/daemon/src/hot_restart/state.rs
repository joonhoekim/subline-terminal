//! The state one daemon hands the next: what it holds, and the bytes it is written as.
//!
//! # The format
//!
//! A record is its fields one after another, each as postcard writes it, with nothing between
//! or around them. The state is one record ([`Saved`]); each session in it is a record of its
//! own ([`SavedSession`]), written as a string of bytes with its length before it, so that
//! one can be read past without knowing all its fields. There is no version in the bytes.
//!
//! The format grows in one way, which is all that keeps two builds' states readable by each
//! other:
//!
//! - A new field is added after the last field of its record, and read with
//!   [`Fields::since`]: bytes that end before it are a build's from before the field, and it
//!   reads as its default.
//! - A field is never removed, reordered, or changed in what it is written as. The types of
//!   the protocol written here (`Size`, `Status`, `SavedLayout`) and those below that are written
//!   whole (`SavedLife`, `SavedPictures`) are fields in that sense: none of them changes shape.
//! - Bytes after the last field a build knows are not read: a newer build's fields.
//! - Bytes that end inside a field are an error, and nothing of the state is taken. Bytes cut
//!   off just where an added field begins cannot be told from an earlier build's, and read
//!   as those.
//!
//! The fields every record has here are the first published build's: they are all required.

use std::{
    ffi::OsString,
    io,
    os::{
        fd::RawFd,
        unix::ffi::{OsStrExt, OsStringExt},
    },
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use subline_terminal_proto::{SavedLayout, Size, Status, layout::Mode};

use crate::{
    pictures::{Picture, Pictures},
    push::Message,
};

/// What a daemon hands the one it becomes.
#[derive(Debug, PartialEq)]
pub(crate) struct Saved {
    /// The number the next session or program gets.
    pub next: u64,
    /// The last ticket a window was given to answer a session shown beside another with, so
    /// that one given before is never taken for one given after.
    pub tickets: u64,
    /// The layouts of windows that closed, batches the newest first.
    pub layouts: Vec<Vec<SavedLayout>>,
    /// The sessions, in the list's order.
    pub sessions: Vec<SavedSession>,
    /// The locks held, each with those waiting for it: the field after where the layouts in
    /// auto are.
    pub locks: Vec<SavedLock>,
    /// The messages still to be sent to the user: the field after the locks.
    pub pushes: Vec<Message>,
}

/// A lock as it goes over, written whole: its name, who holds it, then who waits for it in
/// order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedLock {
    pub name: String,
    pub holder: SavedLocker,
    pub waiters: Vec<SavedLocker>,
}

/// One that holds a lock or waits for it, as it goes over: the number it asked with, by which
/// it takes its place back, and who it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedLocker {
    pub token: u64,
    pub session: Option<u64>,
    pub pid: u32,
    pub command: String,
    pub since_ms: u64,
}

/// A session as it goes over: what is the session's, then its program.
#[derive(Debug, PartialEq)]
pub(crate) struct SavedSession {
    pub id: u64,
    pub name: String,
    pub size: Size,
    /// The session it is listed under. Written where the first published build wrote the
    /// session it was shown beside, which is what it was then.
    pub parent: Option<u64>,
    /// The folder a shell in it last said it is in.
    pub cwd: Option<std::path::PathBuf>,
    pub active_ms: u64,
    pub used_ms: u64,
    pub seen_ms: u64,
    pub notified_ms: u64,
    pub bell: bool,
    pub program: SavedProgram,
    /// Its descendants hidden in the lists: the field after the program's life.
    pub folded: bool,
    /// What its programs told of themselves beyond the status: the field after the name of the
    /// command its program was started with.
    pub told: SavedTold,
    /// How many windows show it: the field after what its programs told.
    pub shown: u32,
    /// When a hook last told that its program took a prompt, and the process group in front
    /// then: the field after how many windows show it.
    pub taken: Option<(u64, i32)>,
    /// Another session started it, not the user: the field after what it took.
    /// None from a build that did not know.
    pub started_by_session: Option<bool>,
    /// Its state is to be sent to the user once they are away: the field after who started it.
    pub held: bool,
    /// What the user typed into its program and did not send: the field after
    /// whether its state is to be sent.
    pub draft: Option<SavedDraft>,
    /// Nothing of it is told to the user: the field after the draft.
    pub muted: bool,
    /// The kernel ended its program for lack of memory: the field after whether it is muted.
    pub out_of_memory: bool,
    /// The processes of the agent whose hook told of it last ([`crate::agent`]): the field after
    /// what ended its program.
    pub agent: Vec<(i32, u64)>,
    /// The work it waits for at rest: the field after its agent.
    pub background: Option<String>,
}

/// Text typed and not sent ([`crate::draft::Draft`]) as it goes over, written as one field: how
/// many characters are in the input and how many put aside, whether a paste has begun and not
/// ended, whether the last byte was a backslash, and the process group in front it was typed to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedDraft {
    pub chars: u64,
    pub aside: u64,
    pub paste: bool,
    pub backslash: bool,
    pub group: i32,
}

/// What a session's programs told of themselves beyond the status, written as one field. It
/// holds no type of the protocol, so that none of those is bound to keep its shape.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedTold {
    /// The folder its program said it works in, and the process group in front when it said it.
    pub dir: Option<(String, i32)>,
    /// When its program said its last lines.
    pub said_ms: u64,
    /// What told its program's status (0 the command, 1 the program's report, 2 a hook), and
    /// when the state became what it is.
    pub by: (u8, u64),
    /// When a hook last told its status.
    pub hook_ms: Option<u64>,
    /// The agent conversations, the newest first.
    pub agents: Vec<SavedAgent>,
}

/// An agent conversation as it goes over: transcript, the command that opens it again, folder,
/// when told.
pub(crate) type SavedAgent = (Option<String>, Option<String>, Option<String>, u64);

/// A session's program as it goes over.
#[derive(Debug, PartialEq)]
pub(crate) struct SavedProgram {
    pub title: String,
    /// Its terminal written out ([`crate::dump`]), with the modes kept beside it.
    pub dump: Vec<u8>,
    /// What it said it is doing, and the process group in front when it said it.
    pub status: Option<(Status, i32)>,
    /// The last lines it said it has to show, and the process group in front when it said them.
    pub said: Option<(Vec<String>, i32)>,
    pub pictures: SavedPictures,
    pub life: SavedLife,
    /// The file name of the command it was started with, unless it is the shell: the field
    /// after the session's folding.
    pub started_with: Option<String>,
}

/// Whether a program runs as it goes over.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum SavedLife {
    /// It runs: its pid, its PTY's master, kept open across the exec, and what it was still
    /// to be sent.
    Running { pid: i32, fd: RawFd, unsent: Vec<u8> },
    /// It ended, with this code when one is known.
    Ended(Option<i32>),
}

/// A session's pictures, the oldest first, and where its versions and the ids it gives have
/// come to.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedPictures {
    version: u32,
    next: u32,
    pictures: Vec<SavedPicture>,
}

#[derive(PartialEq, Serialize, Deserialize)]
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
    /// The PTYs' masters that are to stay open across the exec.
    pub(crate) fn ptys(&self) -> Vec<RawFd> {
        let running = |s: &SavedSession| match s.program.life {
            SavedLife::Running { fd, .. } => Some(fd),
            SavedLife::Ended(_) => None,
        };
        self.sessions.iter().filter_map(running).collect()
    }

    pub(crate) fn to_bytes(&self) -> io::Result<Vec<u8>> {
        let mut record = Record::default();
        record.field(&self.next)?;
        record.field(&self.tickets)?;
        let (layouts, even) = written_as(&self.layouts, Mode::Even, Mode::Bsp);
        let (layouts, auto) = written_as(&layouts, Mode::Auto, Mode::MasterStack);
        record.field(&layouts)?;
        record.field(&self.sessions.iter().map(SavedSession::to_bytes).collect::<io::Result<Vec<_>>>()?)?;
        record.field(&even)?;
        record.field(&auto)?;
        record.field(&self.locks)?;
        record.field(&self.pushes)?;
        Ok(record.0)
    }

    /// The state in `bytes`, as the module's doc says it is read.
    pub(crate) fn read(bytes: &[u8]) -> io::Result<Self> {
        let mut fields = Fields(bytes);
        let next = fields.required("next")?;
        let tickets = fields.required("tickets")?;
        let mut layouts: Vec<Vec<SavedLayout>> = fields.required("layouts")?;
        let sessions: Vec<Vec<u8>> = fields.required("sessions")?;
        let sessions = sessions.iter().map(|bytes| SavedSession::read(bytes)).collect::<io::Result<_>>()?;
        for (name, mode) in [("even", Mode::Even), ("auto", Mode::Auto)] {
            let places: Vec<(u32, u32)> = fields.since(name)?;
            for (batch, at) in places {
                if let Some(layout) = layouts.get_mut(batch as usize).and_then(|b| b.get_mut(at as usize)) {
                    layout.mode = mode;
                }
            }
        }
        let locks = fields.since("locks")?;
        let pushes = fields.since("pushes")?;
        Ok(Self { next, tickets, layouts, sessions, locks, pushes })
    }
}

/// `layouts` with those in `mode`, which the builds before it cannot read, as the first
/// published build's `known`; and where those were, each its batch and its place in it.
fn written_as(layouts: &[Vec<SavedLayout>], mode: Mode, known: Mode) -> (Vec<Vec<SavedLayout>>, Vec<(u32, u32)>) {
    let mut places = Vec::new();
    let layouts = layouts
        .iter()
        .enumerate()
        .map(|(b, batch)| {
            batch
                .iter()
                .enumerate()
                .map(|(i, layout)| {
                    let mut layout = layout.clone();
                    if layout.mode == mode {
                        layout.mode = known;
                        places.push((b as u32, i as u32));
                    }
                    layout
                })
                .collect()
        })
        .collect();
    (layouts, places)
}

impl SavedSession {
    fn to_bytes(&self) -> io::Result<Vec<u8>> {
        let (mut record, program) = (Record::default(), &self.program);
        record.field(&self.id)?;
        record.field(&self.name)?;
        record.field(&self.size)?;
        record.field(&self.parent)?;
        record.field(&self.cwd.as_ref().map(|p| p.as_os_str().as_bytes()))?;
        record.field(&self.active_ms)?;
        record.field(&self.used_ms)?;
        record.field(&self.seen_ms)?;
        record.field(&self.notified_ms)?;
        record.field(&self.bell)?;
        record.field(&program.title)?;
        record.field(&program.dump)?;
        record.field(&program.status)?;
        record.field(&program.said)?;
        record.field(&program.pictures)?;
        record.field(&program.life)?;
        record.field(&self.folded)?;
        record.field(&program.started_with)?;
        record.field(&self.told)?;
        record.field(&self.shown)?;
        record.field(&self.taken)?;
        record.field(&self.started_by_session)?;
        record.field(&self.held)?;
        record.field(&self.draft)?;
        record.field(&self.muted)?;
        record.field(&self.out_of_memory)?;
        record.field(&self.agent)?;
        record.field(&self.background)?;
        Ok(record.0)
    }

    fn read(bytes: &[u8]) -> io::Result<Self> {
        let mut fields = Fields(bytes);
        let id: u64 = fields.required("a session's id")?;
        let field = |name: &str| format!("session {id}'s {name}");
        let mut session = Self {
            id,
            name: fields.required(&field("name"))?,
            size: fields.required(&field("size"))?,
            parent: fields.required(&field("parent"))?,
            cwd: fields.required::<Option<Vec<u8>>>(&field("cwd"))?.map(|p| OsString::from_vec(p).into()),
            active_ms: fields.required(&field("active_ms"))?,
            used_ms: fields.required(&field("used_ms"))?,
            seen_ms: fields.required(&field("seen_ms"))?,
            notified_ms: fields.required(&field("notified_ms"))?,
            bell: fields.required(&field("bell"))?,
            program: SavedProgram {
                title: fields.required(&field("title"))?,
                dump: fields.required(&field("dump"))?,
                status: fields.required(&field("status"))?,
                said: fields.required(&field("said"))?,
                pictures: fields.required(&field("pictures"))?,
                life: fields.required(&field("life"))?,
                started_with: None,
            },
            folded: fields.required(&field("folded"))?,
            told: SavedTold::default(),
            shown: 0,
            taken: None,
            started_by_session: None,
            held: false,
            draft: None,
            muted: false,
            out_of_memory: false,
            agent: Vec::new(),
            background: None,
        };
        session.program.started_with = fields.required(&field("started_with"))?;
        session.told = fields.since(&field("told"))?;
        session.shown = fields.since(&field("shown"))?;
        session.taken = fields.since(&field("taken"))?;
        session.started_by_session = fields.since(&field("started_by_session"))?;
        session.held = fields.since(&field("held"))?;
        session.draft = fields.since(&field("draft"))?;
        session.muted = fields.since(&field("muted"))?;
        session.out_of_memory = fields.since(&field("out_of_memory"))?;
        session.agent = fields.since(&field("agent"))?;
        session.background = fields.since(&field("background"))?;
        Ok(session)
    }
}

/// A record being written, a field at a time.
#[derive(Default)]
struct Record(Vec<u8>);

impl Record {
    fn field(&mut self, value: &impl Serialize) -> io::Result<()> {
        self.0 = postcard::to_extend(value, std::mem::take(&mut self.0)).map_err(io::Error::other)?;
        Ok(())
    }
}

/// What is left of a record's bytes, read a field at a time. What is left after the last
/// field read is a newer build's, and is dropped unread.
struct Fields<'a>(&'a [u8]);

impl Fields<'_> {
    /// The next field. `name` says which in the error when it is not all there.
    fn required<T: DeserializeOwned>(&mut self, name: &str) -> io::Result<T> {
        let (field, rest) = postcard::take_from_bytes(self.0).map_err(|e| io::Error::other(format!("{name}: {e}")))?;
        self.0 = rest;
        Ok(field)
    }

    /// The next field, or its default when the bytes end before it: the build that wrote them
    /// did not have it yet. This is how a field added after the first published build is
    /// read; fields added together are read as one, a tuple, so that the first without the
    /// second is an error.
    fn since<T: DeserializeOwned + Default>(&mut self, name: &str) -> io::Result<T> {
        if self.0.is_empty() { Ok(T::default()) } else { self.required(name) }
    }
}

#[cfg(test)]
mod tests {
    use subline_terminal_proto::{
        Activity,
        layout::{Mode, SavedNode},
    };

    use super::*;

    const SIZE: Size = Size { cols: 80, rows: 24, cell_width: 8, cell_height: 16 };

    /// A picture numbered 7, of the pictures' second version of five.
    fn pictures() -> Pictures {
        let mut pictures = Pictures::default();
        pictures.restore(7, Picture::new(2, 1, 1, vec![1, 2, 3, 4], (3, 3), (2, 1), 0));
        pictures.version = 5;
        pictures
    }

    /// A session running with everything kept of it, and one ended with as little as can be.
    fn saved() -> Saved {
        let kept = SavedSession {
            id: 3,
            name: "kept".into(),
            size: SIZE,
            parent: None,
            cwd: Some("/w".into()),
            active_ms: 7,
            used_ms: 9,
            seen_ms: 8,
            notified_ms: 6,
            bell: true,
            program: SavedProgram {
                title: "t".into(),
                dump: b"hi".to_vec(),
                status: Some((Status { state: Activity::Busy, note: "x".into(), since_ms: 5 }, 12)),
                said: Some((vec!["said".into()], 12)),
                pictures: SavedPictures::of(&pictures()),
                life: SavedLife::Running { pid: 41, fd: 9, unsent: b"typed".to_vec() },
                started_with: None,
            },
            folded: false,
            told: SavedTold::default(),
            shown: 0,
            taken: None,
            started_by_session: None,
            held: false,
            draft: None,
            muted: false,
            out_of_memory: false,
            agent: Vec::new(),
            background: None,
        };
        let over = SavedSession {
            id: 4,
            name: "over".into(),
            size: SIZE,
            parent: Some(3),
            cwd: None,
            active_ms: 7,
            used_ms: 7,
            seen_ms: 6,
            notified_ms: 0,
            bell: false,
            program: SavedProgram {
                title: String::new(),
                dump: Vec::new(),
                status: None,
                said: None,
                pictures: SavedPictures::of(&Pictures::default()),
                life: SavedLife::Ended(Some(2)),
                started_with: None,
            },
            folded: false,
            told: SavedTold::default(),
            shown: 0,
            taken: None,
            started_by_session: None,
            held: false,
            draft: None,
            muted: false,
            out_of_memory: false,
            agent: Vec::new(),
            background: None,
        };
        let layouts = vec![vec![SavedLayout { mode: Mode::Bsp, root: SavedNode::Pane("kept".into()), focus: 0, zoom: true }]];
        Saved { next: 5, tickets: 6, layouts, sessions: vec![kept, over], locks: Vec::new(), pushes: Vec::new() }
    }

    /// `saved()` as the first published build writes it.
    #[rustfmt::skip]
    const WRITTEN: [u8; 119] = [
        5,
        6,
        1, 1, 1, 0, 4, 107, 101, 112, 116, 0, 1,
        2,
        70,
            3, 4, 107, 101, 112, 116, 80, 24, 8, 16, 0, 1, 2, 47, 119, 7, 9, 8, 6, 1,
            1, 116, 2, 104, 105,
            1, 0, 1, 120, 5, 24,
            1, 1, 4, 115, 97, 105, 100, 24,
            5, 255, 255, 255, 7, 1, 7, 2, 1, 1, 3, 3, 2, 1, 0, 4, 1, 2, 3, 4,
            0, 82, 18, 5, 116, 121, 112, 101, 100,
            0, 0,
        33,
            4, 4, 111, 118, 101, 114, 80, 24, 8, 16, 1, 3, 0, 7, 7, 6, 0, 0,
            0, 0,
            0,
            0,
            0, 255, 255, 255, 7, 0,
            1, 1, 4,
            0, 0,
    ];

    /// The sessions' records in `WRITTEN`.
    fn written_sessions() -> Vec<Vec<u8>> {
        let mut fields = Fields(&WRITTEN);
        let _: (u64, u64, Vec<Vec<SavedLayout>>) = (fields.required("").unwrap(), fields.required("").unwrap(), fields.required("").unwrap());
        fields.required("").unwrap()
    }

    #[test]
    fn the_state_is_written_as_the_first_published_build_wrote_it_and_reads_back() {
        for (session, written) in saved().sessions.iter().zip(written_sessions()) {
            let told = postcard::to_stdvec(&SavedTold::default()).unwrap();
            assert_eq!(
                session.to_bytes().unwrap(),
                [written, told, vec![0; 9]].concat(),
                "ends not folded, started with the shell, told nothing, shown nowhere, took nothing, by whom not known, nothing held, no draft, not muted, not out of memory, of no agent, no work left running"
            );
        }
        assert_eq!(Saved::read(&saved().to_bytes().unwrap()).unwrap(), saved());
        assert_eq!(Saved::read(&WRITTEN).unwrap(), saved());
        assert_eq!(saved().ptys(), [9]);
        let restored = Saved::read(&WRITTEN).unwrap().sessions.remove(0).program.pictures.restored();
        let p = restored.get(7).unwrap();
        assert_eq!((restored.version, p.version, p.natural, p.grid, &p.rgba[..]), (5, 2, (3, 3), (2, 1), &[1, 2, 3, 4][..]));
    }

    /// The bytes are what the build of protocol 42 itself wrote, for a folded session that two
    /// windows showed: sessions are taken over from it without a restart of their programs.
    #[test]
    fn the_state_a_daemon_of_protocol_42_hands_over_is_read_whole() {
        #[rustfmt::skip]
        const HANDED_OVER: [u8; 136] = [
            5, 6, 1, 1, 1, 0, 4, 107, 101, 112, 116, 0, 1, 2, 77, 3, 4, 107, 101, 112, 116, 80, 24, 8,
            16, 0, 1, 2, 47, 119, 7, 9, 8, 6, 1, 1, 116, 2, 104, 105, 1, 0, 1, 120, 5, 24, 1, 1,
            4, 115, 97, 105, 100, 24, 5, 255, 255, 255, 7, 1, 7, 2, 1, 1, 3, 3, 2, 1, 0, 4, 1, 2,
            3, 4, 0, 82, 18, 5, 116, 121, 112, 101, 100, 1, 0, 0, 0, 0, 0, 0, 0, 2, 40, 4, 4, 111,
            118, 101, 114, 80, 24, 8, 16, 1, 3, 0, 7, 7, 6, 0, 0, 0, 0, 0, 0, 0, 255, 255, 255, 7,
            0, 1, 1, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        let mut handed_over = saved();
        handed_over.sessions[0].folded = true;
        handed_over.sessions[0].shown = 2;
        assert_eq!(Saved::read(&HANDED_OVER).unwrap(), handed_over);
    }

    /// The state with a field after its last, and a field after the last of each session.
    fn newer() -> Vec<u8> {
        let saved = saved();
        let sessions: Vec<Vec<u8>> = saved.sessions.iter().map(|s| [s.to_bytes().unwrap(), b"\x02a session's".to_vec()].concat()).collect();
        let mut record = Record::default();
        record.field(&saved.next).unwrap();
        record.field(&saved.tickets).unwrap();
        record.field(&saved.layouts).unwrap();
        record.field(&sessions).unwrap();
        record.field(&Vec::<(u32, u32)>::new()).unwrap();
        record.field(&Vec::<(u32, u32)>::new()).unwrap();
        record.field(&saved.locks).unwrap();
        record.field(&saved.pushes).unwrap();
        record.field(&"the state's").unwrap();
        record.0
    }

    #[test]
    fn a_layout_in_even_goes_over_as_bsp_and_where_it_is_after_the_sessions() {
        let mut even = saved();
        let row = SavedNode::Split {
            dir: subline_terminal_proto::layout::Dir::Row,
            children: vec![(500, SavedNode::Pane("kept".into())), (500, SavedNode::Pane("over".into()))],
        };
        even.layouts.insert(0, vec![SavedLayout { mode: Mode::Even, root: row, focus: 1, zoom: false }]);
        let bytes = even.to_bytes().unwrap();
        assert_eq!(Saved::read(&bytes).unwrap(), even);
        let mut fields = Fields(&bytes);
        let (_, _, layouts): (u64, u64, Vec<Vec<SavedLayout>>) = (fields.required("").unwrap(), fields.required("").unwrap(), fields.required("").unwrap());
        assert_eq!(layouts[0][0].mode, Mode::Bsp, "an earlier build reads the field as it always was");
        let _: Vec<Vec<u8>> = fields.required("").unwrap();
        assert_eq!(fields.required::<Vec<(u32, u32)>>("").unwrap(), [(0, 0)]);
    }

    #[test]
    fn a_layout_in_auto_goes_over_as_master_stack_and_where_it_is_after_those_in_even() {
        let mut auto = saved();
        for (batch, mode) in [Mode::Auto, Mode::Even].into_iter().enumerate() {
            auto.layouts.insert(batch, vec![SavedLayout { mode, root: SavedNode::Pane("kept".into()), focus: 0, zoom: false }]);
        }
        let bytes = auto.to_bytes().unwrap();
        assert_eq!(Saved::read(&bytes).unwrap(), auto);
        let mut fields = Fields(&bytes);
        let (_, _, layouts): (u64, u64, Vec<Vec<SavedLayout>>) = (fields.required("").unwrap(), fields.required("").unwrap(), fields.required("").unwrap());
        assert_eq!(layouts.iter().map(|b| b[0].mode).collect::<Vec<_>>(), [Mode::MasterStack, Mode::Bsp, Mode::Bsp], "an earlier build reads the field");
        let _: Vec<Vec<u8>> = fields.required("").unwrap();
        assert_eq!(fields.required::<Vec<(u32, u32)>>("").unwrap(), [(1, 0)], "even's, where the build before auto reads them");
        assert_eq!(fields.required::<Vec<(u32, u32)>>("").unwrap(), [(0, 0)]);
        auto.layouts[0][0].mode = Mode::MasterStack;
        assert_eq!(Saved::read(&bytes[..bytes.len() - 5]).unwrap(), auto, "the build before auto's bytes, which end before the locks");
    }

    #[test]
    fn the_locks_go_over_after_the_layouts_in_auto() {
        let locker = |token, session| SavedLocker { token, session, pid: 40, command: "cargo bench".into(), since_ms: 9 };
        let mut locked = saved();
        locked.locks = vec![SavedLock { name: "bench".into(), holder: locker(1, Some(3)), waiters: vec![locker(2, None)] }];
        let bytes = locked.to_bytes().unwrap();
        assert_eq!(Saved::read(&bytes).unwrap(), locked);
        let before = saved().to_bytes().unwrap();
        assert_eq!(bytes[..before.len() - 2], before[..before.len() - 2], "the fields before are as they were");
        assert_eq!(bytes[before.len() - 2..before.len() + 6], [1, 5, b'b', b'e', b'n', b'c', b'h', 1]);
        assert!(Saved::read(&bytes[..bytes.len() - 2]).is_err(), "cut inside the locks");
    }

    #[test]
    fn the_messages_still_to_be_sent_go_over_after_the_locks() {
        let mut waiting = saved();
        waiting.pushes = vec![Message::new("title", "text", "kept")];
        let bytes = waiting.to_bytes().unwrap();
        assert_eq!(Saved::read(&bytes).unwrap(), waiting);
        let before = saved().to_bytes().unwrap();
        assert_eq!(bytes[..before.len() - 1], before[..before.len() - 1], "the fields before are as they were");
        assert_eq!(Saved::read(&before[..before.len() - 1]).unwrap(), saved(), "the build before's bytes");
    }

    #[test]
    fn what_was_added_to_a_session_since_the_draft_goes_over_last() {
        let mut marked = saved();
        (marked.sessions[0].muted, marked.sessions[1].out_of_memory) = (true, true);
        marked.sessions[1].background = Some("make".into());
        assert_eq!(Saved::read(&marked.to_bytes().unwrap()).unwrap(), marked);
        let bytes = marked.sessions[0].to_bytes().unwrap();
        assert!(bytes.ends_with(&[0, 1, 0, 0, 0]), "{bytes:?}");
        let before = SavedSession::read(&bytes[..bytes.len() - 4]).unwrap();
        assert_eq!(before, saved().sessions[0], "the build before's bytes");
    }

    #[test]
    fn a_session_folded_goes_over_folded() {
        let mut folded = saved();
        folded.sessions[0].folded = true;
        let bytes = folded.sessions[0].to_bytes().unwrap();
        let folding = written_sessions()[0].len() - 2;
        assert_eq!(bytes[folding..folding + 2], [1, 0]);
        assert_eq!(Saved::read(&folded.to_bytes().unwrap()).unwrap(), folded);
    }

    #[test]
    fn a_session_started_with_a_program_goes_over_with_its_name_after_the_folding() {
        let mut named = saved();
        named.sessions[0].program.started_with = Some("top".into());
        let bytes = named.sessions[0].to_bytes().unwrap();
        let folding = written_sessions()[0].len() - 2;
        assert_eq!(bytes[folding..folding + 6], [0, 1, 3, b't', b'o', b'p']);
        assert_eq!(Saved::read(&named.to_bytes().unwrap()).unwrap(), named);
        assert!(SavedSession::read(&bytes[..folding + 5]).is_err(), "cut inside the name");
    }

    #[test]
    fn what_a_session_was_told_goes_over_after_the_programs_name_and_reads_as_nothing_from_a_build_before_it() {
        let mut told = saved();
        told.sessions[0].told = SavedTold {
            dir: Some(("/w/wt".into(), 12)),
            said_ms: 11,
            by: (2, 10),
            hook_ms: Some(10),
            agents: vec![(Some("/t.jsonl".into()), Some("claude --resume a".into()), Some("/w/wt".into()), 10)],
        };
        let bytes = told.sessions[0].to_bytes().unwrap();
        let before = written_sessions()[0].len();
        assert_eq!(bytes[..before], written_sessions()[0], "after the fields of the build before");
        assert_eq!(Saved::read(&told.to_bytes().unwrap()).unwrap(), told);
        assert_eq!(SavedSession::read(&bytes[..before]).unwrap(), saved().sessions.remove(0), "the build before's bytes");
        assert!(SavedSession::read(&bytes[..before + 3]).is_err(), "cut inside it");
    }

    #[test]
    fn how_many_windows_show_a_session_goes_over_after_what_it_was_told() {
        let mut shown = saved();
        shown.sessions[0].shown = 2;
        let bytes = shown.sessions[0].to_bytes().unwrap();
        assert_eq!(bytes[bytes.len() - 9..], [2, 0, 0, 0, 0, 0, 0, 0, 0], "before what it took");
        assert_eq!(Saved::read(&shown.to_bytes().unwrap()).unwrap(), shown);
        assert_eq!(SavedSession::read(&bytes[..bytes.len() - 9]).unwrap(), saved().sessions.remove(0), "the build before's bytes");
    }

    #[test]
    fn when_a_program_took_a_prompt_goes_over_after_how_many_windows_show_it() {
        let mut took = saved();
        took.sessions[0].taken = Some((9, 12));
        let bytes = took.sessions[0].to_bytes().unwrap();
        assert_eq!(bytes[bytes.len() - 11..], [0, 1, 9, 24, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(Saved::read(&took.to_bytes().unwrap()).unwrap(), took);
        assert_eq!(SavedSession::read(&bytes[..bytes.len() - 10]).unwrap(), saved().sessions.remove(0), "the build before's bytes");
    }

    #[test]
    fn who_started_a_session_goes_over_after_what_it_took_and_is_not_known_from_a_build_before_it() {
        let mut worker = saved();
        worker.sessions[0].started_by_session = Some(true);
        let bytes = worker.sessions[0].to_bytes().unwrap();
        assert_eq!(bytes[bytes.len() - 8..], [1, 1, 0, 0, 0, 0, 0, 0]);
        assert_eq!(Saved::read(&worker.to_bytes().unwrap()).unwrap(), worker);
        assert_eq!(SavedSession::read(&bytes[..bytes.len() - 7 - 1]).unwrap().started_by_session, None);
    }

    #[test]
    fn a_state_kept_for_the_phone_goes_over_after_who_started_the_session() {
        let mut held = saved();
        held.sessions[0].held = true;
        let bytes = held.sessions[0].to_bytes().unwrap();
        assert_eq!(bytes[bytes.len() - 6..], [1, 0, 0, 0, 0, 0]);
        assert_eq!(Saved::read(&held.to_bytes().unwrap()).unwrap(), held);
        assert!(!SavedSession::read(&bytes[..bytes.len() - 6]).unwrap().held, "the build before's bytes");
    }

    #[test]
    fn a_draft_goes_over_after_what_is_held() {
        let mut typed = saved();
        typed.sessions[0].draft = Some(SavedDraft { chars: 3, aside: 4, paste: true, backslash: false, group: 12 });
        let bytes = typed.sessions[0].to_bytes().unwrap();
        assert_eq!(bytes[bytes.len() - 11..], [0, 1, 3, 4, 1, 0, 24, 0, 0, 0, 0]);
        assert_eq!(Saved::read(&typed.to_bytes().unwrap()).unwrap(), typed);
        assert_eq!(SavedSession::read(&bytes[..bytes.len() - 10]).unwrap(), saved().sessions.remove(0), "the build before's bytes");
        assert!(SavedSession::read(&bytes[..bytes.len() - 5]).is_err(), "cut inside it");
    }

    #[test]
    fn the_processes_of_an_agent_go_over_last() {
        let mut told = saved();
        told.sessions[0].agent = vec![(7, 9)];
        let bytes = told.sessions[0].to_bytes().unwrap();
        assert_eq!(bytes[bytes.len() - 5..], [0, 1, 14, 9, 0]);
        assert_eq!(Saved::read(&told.to_bytes().unwrap()).unwrap(), told);
        assert_eq!(SavedSession::read(&bytes[..bytes.len() - 4]).unwrap(), saved().sessions.remove(0), "the build before's bytes");
        assert!(SavedSession::read(&bytes[..bytes.len() - 2]).is_err(), "cut inside it");
    }

    #[test]
    fn what_a_newer_build_wrote_after_the_last_field_is_not_read() {
        assert_ne!(newer(), WRITTEN);
        assert_eq!(Saved::read(&newer()).unwrap(), saved());
    }

    #[test]
    fn a_field_added_later_reads_as_its_default_from_a_build_before_it() {
        /// The state's fields, then one added after them.
        fn added<T: DeserializeOwned + Default>(bytes: &[u8]) -> io::Result<T> {
            let mut fields = Fields(bytes);
            let _: (u64, u64, Vec<Vec<SavedLayout>>, Vec<Vec<u8>>) = (fields.required("")?, fields.required("")?, fields.required("")?, fields.required("")?);
            fields.since("added")
        }
        let later = postcard::to_extend(&"added", WRITTEN.to_vec()).unwrap();
        assert_eq!(added::<String>(&WRITTEN).unwrap(), "");
        assert_eq!(added::<String>(&later).unwrap(), "added");
        assert!(added::<String>(&later[..later.len() - 1]).is_err(), "cut inside it");
        // Two added together: the first without the second is no build's.
        assert!(added::<(String, u32)>(&later).is_err());
    }

    #[test]
    fn a_state_cut_short_is_an_error() {
        for cut in 0..WRITTEN.len() {
            let read = Saved::read(&WRITTEN[..cut]);
            assert!(read.is_err(), "cut at {cut} read {read:?}");
        }
        let err = Saved::read(&WRITTEN[..WRITTEN.len() - 1]).unwrap_err().to_string();
        assert!(err.starts_with("sessions: "), "{err}");
    }

    #[test]
    fn a_session_cut_short_is_an_error_that_names_it() {
        let saved = saved();
        let session = saved.sessions[0].to_bytes().unwrap();
        // Cut where an added field begins, they are an earlier build's.
        let before = written_sessions()[0].len();
        for cut in (0..session.len() - 9).filter(|cut| *cut != before) {
            assert!(SavedSession::read(&session[..cut]).is_err(), "cut at {cut}");
        }
        let err = SavedSession::read(&session[..before - 1]).unwrap_err().to_string();
        assert!(err.starts_with("session 3's started_with: "), "{err}");
        let err = SavedSession::read(&session[..session.len() - 10]).unwrap_err().to_string();
        assert!(err.starts_with("session 3's told: "), "{err}");
    }
}
