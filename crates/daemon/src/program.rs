//! A session's program: the process on its PTY, the terminal its output is read into, and
//! what it set or said that is its alone. A session that is given another program gets
//! another of these.

use std::{
    borrow::Cow,
    collections::VecDeque,
    io,
    path::Path,
    sync::{Arc, Mutex, mpsc},
    thread::{self, JoinHandle},
};

use alacritty_terminal::{
    Term,
    event::{Event, EventListener, WindowSize},
    event_loop::Msg,
    grid::{Dimensions, Scroll},
    sync::FairMutex,
    term::{Config, test::TermSize},
    vte::ansi::{CursorStyle, Processor, StdSyncHandler},
};
use subline_terminal_proto::{self as proto, Size, Status, settings::HISTORY};

#[cfg(unix)]
use crate::hot_restart::{SavedLife, SavedPictures, SavedProgram};
use crate::{
    agent, answers,
    draft::{Draft, Typed},
    dump,
    event_loop::{EventLoop, EventLoopSender, State as LoopState},
    ids::Source,
    pictures::Pictures,
    pty, scan,
    screen::UNCHOSEN,
    session::now_ms,
    sync::locked,
    tap::Tap,
};

/// How the daemon's terminals are set, with a history of `rows`.
pub(crate) fn configured(rows: usize) -> Config {
    let default_cursor_style = CursorStyle { shape: UNCHOSEN, blinking: false };
    Config { scrolling_history: rows, kitty_keyboard: true, default_cursor_style, ..Config::default() }
}

/// The main screen, no mouse, focus, colour scheme or size reports, no keys but the usual ones,
/// the cursor shown and as the settings have it, plain text, wrapped and not inserted, ASCII,
/// scrolling the whole screen with the cursor where it is.
const RESET_MODES: &[u8] = b"\x1b[?1049l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1005l\x1b[?1006l\x1b[?1016l\x1b[?1004l\x1b[?2031l\x1b[?2048l\x1b[<99u\x1b[=0;1u\x1b[?1l\x1b>\x1b[?25h\x1b[0 q\x1b[?12l\x1b[0m\x1b[?7h\x1b[4l\x1b[20l\x1b(B\x1b)B\x1b*B\x1b+B\x0f\x1b[?6l\x1b7\x1b[r\x1b8";

/// What a program tells the daemon: its terminal's events, and what was found in its output.
pub(crate) enum Ev {
    Term(Event),
    Found(scan::Found),
    /// What a graphics command is answered with.
    Answer(String),
}

/// What the thread that reads the programs' events is sent.
pub(crate) enum Message {
    Event(Source, Ev),
    /// What a client asked for has a time of its own (`server::due`), sooner maybe than what
    /// the thread sleeps for.
    Due,
    /// A hot restart was asked for: nothing of a program's, it only wakes the thread.
    #[cfg(unix)]
    HotRestart,
    /// What kept the machine awake as `hold` ended by itself.
    AwakeEnded {
        hold: u64,
        why: String,
    },
    /// The command that sent the message of this number ended.
    PushEnded(u64),
}

pub(crate) type Events = mpsc::Sender<Message>;

#[derive(Clone)]
pub(crate) struct Proxy {
    pub(crate) source: Source,
    pub(crate) events: Events,
}

impl EventListener for Proxy {
    fn send_event(&self, event: Event) {
        let _ = self.events.send(Message::Event(self.source, Ev::Term(event)));
    }
}

pub(crate) type Reader = EventLoop<pty::Pty, Proxy>;

/// A program and what is its alone.
///
/// Three locks are shared with the thread that reads its PTY: the terminal's, the tap's and
/// the pictures'. The order they are taken in is the daemon's own lock first (the reader never
/// takes that one: it tells the daemon through [`Events`]), then the terminal's, then the
/// tap's or the pictures', and never those two together. The reader holds the terminal while
/// it hands what it parsed to the tap and does a graphics command to the pictures, so a tap
/// or pictures held while waiting for the terminal would stop both for good. Locks of two
/// programs are not held together.
pub(crate) struct Program {
    /// The number its terminal and reader tell their events with.
    pub(crate) source: Source,
    pub(crate) term: Arc<FairMutex<Term<Proxy>>>,
    /// The clients that take its output as bytes.
    pub(crate) tap: Arc<Mutex<Tap>>,
    pub(crate) pictures: Arc<Mutex<Pictures>>,
    /// The modes the parser does not know, as it set them.
    pub(crate) kept: answers::Kept,
    /// The title it set, without a spinner ([`crate::session::listed_title`]).
    pub(crate) title: String,
    /// Rows its history holds at most ([`Program::keep_history`]).
    history: usize,
    /// Lines scrolled into the history so far (see [`scrolled`]).
    pub(crate) scrolled: u64,
    /// The name of the command it was started with ([`named`]); none when it is the shell a
    /// session starts by default. A shell at its prompt is no program in front, and what was
    /// started as a program is in front itself, under this name, for as long as it runs.
    pub(crate) started_with: Option<String>,
    pub(crate) front: Front,
    /// What it said it is doing, and the process group in front when it said it.
    pub(crate) status: Option<(Status, i32)>,
    /// What told the status, and when its state became what it is.
    pub(crate) told_by: (proto::Teller, u64),
    /// The agent whose hook told of it last, as far as it is known ([`agent::above`]).
    pub(crate) agent: Vec<agent::Process>,
    /// When a hook last told that it took a prompt (0: a hook told of it, and of no prompt
    /// yet), and the process group in front then.
    pub(crate) taken: Option<(u64, i32)>,
    /// The work it waits for, only while its status is done or idle.
    pub(crate) background: Option<String>,
    /// Its own last report (OSC 7501) was that it waits, whatever a hook told since.
    pub(crate) reports_waiting: bool,
    /// The folder it said it works in, and the process group in front when it said it.
    pub(crate) dir: Option<(String, i32)>,
    notes: Notes,
    /// How far it says it has come (OSC 9;4).
    pub(crate) progress: Option<proto::Progress>,
    /// The last lines it said it has to show, and the process group in front when it said them.
    pub(crate) said: Option<(Vec<String>, i32)>,
    /// When it said them.
    pub(crate) said_ms: u64,
    /// What the user typed into it and has not sent.
    pub(crate) draft: Draft,
    pub(crate) redraw: Redraw,
    /// The kernel ended it for lack of memory.
    pub(crate) out_of_memory: bool,
    pub(crate) life: Life,
}

/// A shell told to draw its prompt again, until it did. Meanwhile the old prompt is gone from
/// the screen, and the new one may be made by the settings from before.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Redraw {
    #[default]
    No,
    /// The key was typed. readline may still draw the old prompt after it.
    Asked { again: bool },
    /// The shell told its folder, as it does before each new prompt: the next one drawn is it.
    Drawing { again: bool },
}

/// Where the note of a program's status comes from: the `status` command's goes over what the
/// program reports by itself (OSC 7501).
#[derive(Default)]
struct Notes {
    /// The command's, until the program starts on something new.
    told: Option<String>,
    /// The program came to rest since then: busy again, it is on something new.
    rested: bool,
    /// The program's own, the latest last: one that comes back by the command (which keeps the
    /// note it finds when it is given none) is still the program's.
    reported: VecDeque<String>,
}

/// How many of a program's own notes are known again.
const REPORTED: usize = 8;

impl Notes {
    /// The command told `note`.
    fn tell(&mut self, note: &str) {
        if note.is_empty() {
            self.told = None;
        } else if self.told.as_deref() != Some(note) && !self.reported.iter().any(|n| n == note) {
            (self.told, self.rested) = (Some(note.to_owned()), false);
        }
    }

    /// The program reported `state` with `note`: the note that shows.
    fn report(&mut self, state: proto::Activity, note: String) -> String {
        use proto::Activity::*;
        match state {
            Busy if self.rested => self.told = None,
            Busy | Waiting => {}
            Idle | Done | Error => self.rested = true,
        }
        if !note.is_empty() && self.reported.back() != Some(&note) {
            self.reported.push_back(note.clone());
            if self.reported.len() > REPORTED {
                self.reported.pop_front();
            }
        }
        // What it waits for is for the user to see.
        if state == Waiting && !note.is_empty() {
            return note;
        }
        self.told.clone().unwrap_or(note)
    }
}

/// Who is in front on the program's PTY, as last looked.
#[derive(Default)]
pub(crate) struct Front {
    /// The process group; 0 before the first look.
    pub(crate) group: i32,
    /// Its leader's name, unless that is the session's own process and a shell (a shell at
    /// its prompt).
    pub(crate) name: Option<String>,
}

/// The name of a program started with `command`: the command's file name, on Windows without
/// its extension. The process's own name is not asked for: that of a script is its
/// interpreter's.
pub(crate) fn named(command: &[String]) -> Option<String> {
    let path = Path::new(command.first()?);
    if cfg!(windows) { path.file_stem() } else { path.file_name() }.map(|n| n.to_string_lossy().into_owned())
}

/// Whether the program runs, and what the daemon holds of it while it does.
pub(crate) enum Life {
    /// It runs, and a thread reads its PTY, which the thread owns: `input` is the way to it.
    Running { pid: i32, fd: pty::Fd, input: EventLoopSender, reader: JoinHandle<(Reader, LoopState)> },
    /// It runs, and nothing reads its PTY: its reader stopped for a hot restart, and holds the PTY
    /// open until a new daemon or a new reader has it. `unsent` is what the reader was given
    /// and did not write.
    #[cfg(unix)]
    Stopped { pid: i32, fd: pty::Fd, input: EventLoopSender, reader: Box<(Reader, LoopState)>, unsent: Vec<u8> },
    /// It ended with this code, or (none) no code is known: it was killed by a signal, could
    /// not be read, or ended while no daemon was told.
    Ended(Option<i32>),
}

impl Program {
    /// A program that is not read: an empty terminal of `size`, and how it ended.
    pub(crate) fn ended_with(source: Source, size: Size, events: &Events, code: Option<i32>) -> Self {
        let proxy = Proxy { source, events: events.clone() };
        let term = Term::new(configured(HISTORY), &TermSize::new(size.cols as usize, size.rows as usize), proxy);
        Self {
            source,
            term: Arc::new(FairMutex::new(term)),
            tap: Arc::default(),
            pictures: Arc::new(Mutex::new(Pictures::of_cells((size.cell_width, size.cell_height)))),
            kept: answers::Kept::default(),
            title: String::new(),
            history: HISTORY,
            scrolled: 0,
            started_with: None,
            front: Front::default(),
            status: None,
            told_by: (proto::Teller::Command, 0),
            agent: Vec::new(),
            taken: None,
            background: None,
            reports_waiting: false,
            dir: None,
            notes: Notes::default(),
            progress: None,
            said: None,
            said_ms: 0,
            draft: Draft::default(),
            redraw: Redraw::No,
            out_of_memory: false,
            life: Life::Ended(code),
        }
    }

    /// Its history holds `rows` from now on. The rows it has stay when they are more, until they
    /// are cleared: then it holds no more than those meanwhile. A full-screen program's screen
    /// has no history, and hides how much there is: the next look after it is in time.
    pub(crate) fn keep_history(&mut self, rows: usize) {
        if rows == self.history {
            return;
        }
        let mut term = self.term.lock();
        let holds = rows.max(term.grid().history_size());
        if holds != self.history && !alt_screen(&term) {
            term.set_options(configured(holds));
            self.history = holds;
        }
    }

    /// The terminal's modes as a shell expects them, whatever a program left. Bracketed paste
    /// stays: the shell at its prompt has asked for it.
    pub(crate) fn reset_modes(&mut self) {
        let mut term = self.term.lock();
        feed(&mut term, RESET_MODES);
        self.kept = answers::Kept::default();
        let mut tap = locked(&self.tap);
        if tap.any() {
            tap.again(&self.dump(&term, dump::For::Client));
        }
    }

    /// Tells the shell at its prompt to draw it again: now, or once it has drawn the one it draws.
    pub(crate) fn redraw_prompt(&mut self) {
        match &mut self.redraw {
            Redraw::No => {
                self.write(proto::shell_integration::REDRAW);
                self.redraw = Redraw::Asked { again: false };
            }
            Redraw::Asked { again } | Redraw::Drawing { again } => *again = true,
        }
    }

    /// The shell told its folder.
    pub(crate) fn folder_told(&mut self) {
        if let Redraw::Asked { again } = self.redraw {
            self.redraw = Redraw::Drawing { again };
        }
    }

    /// A prompt was drawn.
    pub(crate) fn prompted(&mut self) {
        if let Redraw::Drawing { again } = self.redraw {
            self.redraw = Redraw::No;
            if again {
                self.redraw_prompt();
            }
        }
    }

    /// The program on `pty`, read into an empty terminal of `size`; `started_with` names it
    /// unless it is the shell.
    pub(crate) fn start(source: Source, size: Size, pty: pty::Pty, events: &Events, started_with: Option<String>) -> io::Result<Self> {
        let mut program = Self::ended_with(source, size, events, None);
        program.started_with(started_with);
        program.read(pty, events)?;
        Ok(program)
    }

    /// It was started with a command of this name, and is in front under it from the start.
    pub(crate) fn started_with(&mut self, name: Option<String>) {
        self.front.name = name.clone();
        self.started_with = name;
    }

    /// Starts a thread that reads `pty` into the terminal: the program runs from now on.
    pub(crate) fn read(&mut self, mut pty: pty::Pty, events: &Events) -> io::Result<()> {
        let source = self.source;
        let (pid, fd) = (pty.pid(), pty.fd());
        let found = events.clone();
        pty.found_to(move |f| drop(found.send(Message::Event(source, Ev::Found(f)))));
        let (tap, pictures, answers) = (self.tap.clone(), self.pictures.clone(), events.clone());
        let parsed = Box::new(move |bytes: &[u8], held| locked(&tap).parsed(bytes, held));
        let graphics = Box::new(move |term: &mut Term<Proxy>, format: crate::pictures::Format, body: &[u8]| {
            if let Some(answer) = locked(&pictures).receive(term, format, body) {
                let _ = answers.send(Message::Event(source, Ev::Answer(answer)));
            }
        });
        let proxy = Proxy { source, events: events.clone() };
        let reader = EventLoop::new(self.term.clone(), proxy, pty, parsed, graphics)?;
        let input = reader.channel();
        self.life = Life::Running { pid, fd, input, reader: reader.spawn() };
        Ok(())
    }

    pub(crate) fn running(&self) -> bool {
        !matches!(self.life, Life::Ended(_))
    }

    /// How it ended, as the list tells it: none while it runs.
    pub(crate) fn ended(&self) -> Option<proto::Exit> {
        match self.life {
            Life::Ended(code) => Some(proto::Exit { code }),
            _ => None,
        }
    }

    /// Whether it ended with nothing left to tell: a program with 0, a shell with any code, as
    /// that is its last command's.
    pub(crate) fn ended_as_it_should(&self) -> bool {
        match self.life {
            Life::Ended(Some(code)) => code == 0 || self.started_with.is_none(),
            _ => false,
        }
    }

    /// Its pid and its PTY's master, while it runs.
    pub(crate) fn process(&self) -> Option<(i32, pty::Fd)> {
        match self.life {
            Life::Running { pid, fd, .. } => Some((pid, fd)),
            #[cfg(unix)]
            Life::Stopped { pid, fd, .. } => Some((pid, fd)),
            Life::Ended(_) => None,
        }
    }

    /// To its reader; nowhere once it has ended.
    pub(crate) fn send(&self, msg: Msg) {
        match &self.life {
            Life::Running { input, .. } => drop(input.send(msg)),
            #[cfg(unix)]
            Life::Stopped { input, .. } => drop(input.send(msg)),
            Life::Ended(_) => {}
        }
    }

    /// Bytes for the program to read, as if typed. None are not passed on: a write of nothing
    /// tells the loop that the PTY takes no more, and what is typed after it would wait behind it.
    pub(crate) fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        let bytes = bytes.into();
        if !bytes.is_empty() {
            self.send(Msg::Input(bytes));
        }
    }

    /// As [`Self::write`], what was typed, by the user or a program. A key that answers a
    /// question is no text of a message, nor are the keys of a full-screen program.
    pub(crate) fn typed(&mut self, bytes: Vec<u8>, how: Typed) {
        let parks = self.front.name.as_deref() == Some(proto::PARKS_DRAFTS);
        let asks = self.status.as_ref().is_some_and(|(s, _)| s.state == proto::Activity::Waiting);
        let text = !asks && (parks || !alt_screen(&self.term.lock()));
        self.draft.typed(&bytes, if text { how } else { Typed::Answer }, parks);
        self.write(bytes);
    }

    /// It ended with `code`: what it said it was doing goes, and the mouse is left to the
    /// window, whose clicks and drags select on what stays.
    pub(crate) fn exited(&mut self, code: Option<i32>) {
        self.life = Life::Ended(code);
        feed(&mut self.term.lock(), b"\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1005l\x1b[?1006l\x1b[?1004l\x1b[?2004l");
        (self.status, self.progress, self.notes, self.dir) = (None, None, Notes::default(), None);
        self.agent.clear();
    }

    /// Ends it for good, its PTY hung up; the thread that waits the program out, when one does.
    pub(crate) fn end(self) -> Option<JoinHandle<()>> {
        self.send(Msg::Shutdown);
        match self.life {
            Life::Running { pid, fd, reader, .. } => {
                let ending = pty::hang_up(pid, fd);
                // Let go of off this thread, as closing a PTY may wait.
                thread::spawn(move || drop(reader.join()));
                ending
            }
            #[cfg(unix)]
            Life::Stopped { pid, fd, reader, .. } => {
                let ending = pty::hang_up(pid, fd);
                thread::spawn(move || drop(reader));
                ending
            }
            Life::Ended(_) => None,
        }
    }

    /// The terminal takes `size`, the clients drawing its bytes start again (output drawn at
    /// the old size would muddle them), and the program is told.
    pub(crate) fn resize(&self, size: Size) {
        locked(&self.pictures).cell = (size.cell_width, size.cell_height);
        let mut term = self.term.lock();
        crate::screen::resize(&mut term, TermSize::new(size.cols as usize, size.rows as usize));
        let mut tap = locked(&self.tap);
        if tap.any() {
            tap.again(&self.dump(&term, dump::For::Client));
        }
        drop((tap, term));
        self.send(Msg::Resize(window_size(size)));
    }

    /// The clients that took `old`'s output as bytes take this one's from now on, starting
    /// again from its screen as it is: what `old` still writes goes to none of them.
    pub(crate) fn take_clients_of(&self, old: &Program) {
        let clients = locked(&old.tap).give_up();
        let term = self.term.lock();
        locked(&self.tap).take_over(clients, &self.dump(&term, dump::For::Client));
    }

    /// The terminal written out ([`dump::dump`]), with the modes kept beside it. `term` is its
    /// terminal, locked.
    pub(crate) fn dump(&self, term: &Term<Proxy>, reader: dump::For) -> Vec<u8> {
        let mut bytes = dump::dump(term, &self.title, reader);
        bytes.extend(self.kept.sets().bytes());
        bytes
    }

    /// Looks at who is in front again: whether another program is, or the agent that told of
    /// itself ended.
    pub(crate) fn look_in_front(&mut self) -> bool {
        let ended = self.agent_ended();
        let front = match self.process() {
            Some((pid, fd)) => self.in_front_now(pty::front_group(fd), pid),
            None => false,
        };
        front || ended
    }

    /// Whether the agent that told of itself has ended since. What was told while it ran goes
    /// with it, also when its process group is still in front.
    pub(crate) fn agent_ended(&mut self) -> bool {
        if self.agent.is_empty() || agent::any_runs(&self.agent) {
            return false;
        }
        self.agent.clear();
        self.reports_waiting = false;
        self.notes = Notes::default();
        (self.status, self.taken, self.dir, self.said, self.progress) = (None, None, None, None, None);
        true
    }

    /// Process group `group` is in front now: whether another program is than was. What the
    /// group that was said goes with it. Its leader's name is read at every look: a shell's
    /// child is in front under the shell's name until it becomes the program, and a program
    /// may become another. The program's own group (`pid`'s, and no group, which is all
    /// Windows tells) is named by what it was started with: nothing when that is the shell.
    fn in_front_now(&mut self, group: i32, pid: i32) -> bool {
        let mut gone = false;
        if group != self.front.group {
            // Another program, and not the first look at the one there is.
            if std::mem::replace(&mut self.front.group, group) != 0 {
                self.draft = Draft::default();
            }
            self.reports_waiting = false;
            self.agent.clear();
            self.taken = self.taken.filter(|(_, g)| *g == group);
            let status_gone = self.status.take_if(|(_, g)| *g != group).is_some();
            if self.status.is_none() {
                (self.notes, self.background) = (Notes::default(), None);
            }
            let dir_gone = self.dir.take_if(|(_, g)| *g != group).is_some();
            gone = status_gone | dir_gone | self.progress.take().is_some() | self.said.take_if(|(_, g)| *g != group).is_some();
        }
        let own = group <= 0 || group == pid;
        let name = if own { self.started_with.clone() } else { pty::front_of(group) };
        std::mem::replace(&mut self.front.name, name.clone()) != name || gone
    }

    /// What the `status` command or a hook (`by`) says it is doing; `None` clears it, and the
    /// folder it said. `dir`, when given, is the folder it works in from now on.
    pub(crate) fn tell(&mut self, status: Option<(proto::Activity, String)>, by: proto::Teller, dir: Option<String>) {
        self.look_in_front();
        match &status {
            Some((_, note)) => self.notes.tell(note),
            None => (self.notes, self.dir) = (Notes::default(), None),
        }
        if let Some(dir) = dir {
            self.dir = Some((dir, self.front.group));
        }
        self.set_status(status, by);
    }

    /// The work it left running, just after [`Program::tell`]: empty for none, and `None` for
    /// what it told before.
    pub(crate) fn tell_background(&mut self, work: Option<String>) {
        use proto::Activity::{Done, Idle};
        let rests = matches!(&self.status, Some((s, _)) if matches!(s.state, Done | Idle));
        if let Some(work) = work.filter(|_| rests) {
            self.background = Some(work).filter(|w| !w.trim().is_empty());
        }
    }

    /// The hook `pid` told of it, just after [`Program::tell`]: that it took a prompt, or of
    /// another thing.
    pub(crate) fn hook_told(&mut self, taken: bool, pid: Option<u32>) {
        self.agent = pid.zip(self.process()).map(|(pid, (own, _))| agent::above(pid, own)).unwrap_or_default();
        let before = self.taken.map_or(0, |(ms, _)| ms);
        self.taken = Some((if taken { now_ms() } else { before }, self.front.group));
    }

    /// What it reports by itself that it is doing (OSC 7501); `None` clears it.
    pub(crate) fn report(&mut self, status: Option<(proto::Activity, String)>) {
        self.look_in_front();
        self.reports_waiting = matches!(status, Some((proto::Activity::Waiting, _)));
        if status.is_none() {
            self.notes = Notes::default();
        }
        let status = status.map(|(state, note)| (state, self.notes.report(state, note)));
        self.set_status(status, proto::Teller::Report);
    }

    /// Idle leaves done and error until the session is used. A hook may announce the end
    /// of a turn after its failure has already been reported.
    fn set_status(&mut self, status: Option<(proto::Activity, String)>, by: proto::Teller) {
        use proto::Activity::{Done, Error, Idle};
        let was = self.status.as_ref().map(|(s, _)| s.state);
        let next = status.as_ref().map(|(state, _)| *state);
        if matches!((was, next, by), (Some(Done | Error), Some(Idle), _) | (Some(Error), Some(Done), proto::Teller::Hook)) {
            return;
        }
        if !matches!(next, Some(Done | Idle)) {
            self.background = None;
        }
        let (group, now) = (self.front.group, now_ms());
        let changed = if was == next { self.told_by.1 } else { now };
        self.told_by = (by, changed);
        self.status = status.map(|(state, note)| (proto::Status { state, note, since_ms: now }, group));
    }

    /// How its status was told, while it has one.
    pub(crate) fn telling(&self) -> Option<proto::Telling> {
        let (by, changed_ms) = self.told_by;
        self.status.as_ref().map(|(_, group)| proto::Telling { by, group: *group, changed_ms })
    }

    /// The last lines it says it has to show ([`proto::Act::Say`]); none leaves them to
    /// its terminal.
    pub(crate) fn say(&mut self, lines: Vec<String>) {
        self.look_in_front();
        let lines: Vec<String> = lines.into_iter().rev().take(proto::TAIL_LINES).rev().collect();
        self.said = (!lines.is_empty()).then_some((lines, self.front.group));
        self.said_ms = now_ms();
    }

    /// The session was used: what it said it finished or failed at has been seen.
    pub(crate) fn seen_what_it_said(&mut self) -> bool {
        match &mut self.status {
            Some((status, _)) if matches!(status.state, proto::Activity::Done | proto::Activity::Error) => {
                status.state = proto::Activity::Idle;
                true
            }
            _ => false,
        }
    }
}

#[cfg(unix)]
impl Program {
    /// What a new daemon is handed of it: its terminal written out, and while it runs its PTY
    /// and what was typed or answered and not taken yet.
    pub(crate) fn saved(&mut self) -> SavedProgram {
        let life = match self.process() {
            Some((pid, fd)) => SavedLife::Running { pid, fd, unsent: self.unsent().to_vec() },
            None => SavedLife::Ended(self.ended().and_then(|exit| exit.code)),
        };
        SavedProgram {
            title: self.title.clone(),
            dump: self.dump(&self.term.lock(), dump::For::Daemon),
            status: self.status.clone(),
            said: self.said.clone(),
            pictures: SavedPictures::of(&locked(&self.pictures)),
            life,
            started_with: self.started_with.clone(),
        }
    }

    /// The program an older daemon handed over, in a terminal of `size` that tells its events
    /// as `source`: its PTY read again while it runs, else ended.
    pub(crate) fn taken_over(source: Source, size: Size, events: &Events, saved: SavedProgram) -> Self {
        use std::os::fd::{FromRawFd, OwnedFd};

        let SavedProgram { title, dump, status, said, pictures, life, started_with } = saved;
        let ended = match life {
            SavedLife::Ended(code) => code,
            // Ended, how unknown, unless its PTY is read again below.
            SavedLife::Running { .. } => None,
        };
        let mut program = Self::ended_with(source, size, events, ended);
        // As much as may come: the settings are gone by once it is all there.
        program.keep_history(proto::settings::HISTORY_RANGE.1);
        feed(&mut program.term.lock(), &dump);
        program.kept = answers::Kept::in_dump(&dump);
        let cell = std::mem::replace(&mut *locked(&program.pictures), pictures.restored()).cell;
        locked(&program.pictures).cell = cell;
        (program.title, program.status, program.said) = (title, status, said);
        program.started_with(started_with);
        if let SavedLife::Running { pid, fd, unsent } = life {
            // Safety: the fd was kept open across the exec for this session alone.
            let master = unsafe { OwnedFd::from_raw_fd(fd) };
            // Reaped by the daemon before, which did not say so: the fd is let go.
            if !pty::reaped(pid) && pty::Pty::adopt(master, pid).and_then(|pty| program.read(pty, events)).is_ok() {
                // A full-screen program draws again: the dump is not all it set.
                pty::size_changed(fd);
                if !unsent.is_empty() {
                    program.write(unsent);
                }
            }
        }
        program
    }

    /// Its reader, told to shut down before, is waited for and kept, stopped, with the PTY it
    /// owns. False when the reader was lost: nothing holds the PTY, and the program has ended
    /// as far as the daemon can tell.
    pub(crate) fn stop(&mut self) -> bool {
        match std::mem::replace(&mut self.life, Life::Ended(None)) {
            Life::Running { pid, fd, input, reader } => match reader.join() {
                Ok(reader) => {
                    self.life = Life::Stopped { pid, fd, input, reader: Box::new(reader), unsent: Vec::new() };
                    true
                }
                Err(_) => false,
            },
            other => {
                self.life = other;
                true
            }
        }
    }

    /// What its stopped reader was given since and did not write, all of it so far; a size it
    /// was given is set.
    pub(crate) fn unsent(&mut self) -> &[u8] {
        match &mut self.life {
            Life::Stopped { reader, unsent, .. } => {
                let (reader, state) = &mut **reader;
                unsent.extend(reader.unsent(state));
                unsent
            }
            _ => &[],
        }
    }

    /// Its PTY read again after a stop, through an fd of its own, and given what the stopped
    /// reader did not write. When that cannot be, it stays stopped, its PTY open.
    pub(crate) fn revive(&mut self, events: &Events) -> io::Result<()> {
        use std::os::fd::{FromRawFd, OwnedFd};

        let Life::Stopped { pid, fd, .. } = self.life else { return Ok(()) };
        // Safety: dup of an fd the stopped reader holds open.
        let dup = unsafe { libc::dup(fd) };
        if dup < 0 {
            return Err(io::Error::last_os_error());
        }
        // Safety: the fd was just made by dup.
        let pty = pty::Pty::adopt(unsafe { OwnedFd::from_raw_fd(dup) }, pid)?;
        self.unsent();
        let stopped = std::mem::replace(&mut self.life, Life::Ended(None));
        if let Err(err) = self.read(pty, events) {
            self.life = stopped;
            return Err(err);
        }
        if let Life::Stopped { unsent, .. } = stopped
            && !unsent.is_empty()
        {
            self.write(unsent);
        }
        Ok(())
    }
}

/// Lines the terminal has scrolled up into its history, all told, even once the history is
/// full and the oldest go: the grid's display offset, held at 1 (the grid's own view is not
/// used), is moved on by every line scrolled, and put back after each count.
pub(crate) fn scrolled(term: &mut Term<Proxy>, total: &mut u64) -> u64 {
    let d = term.grid().display_offset();
    *total += d.saturating_sub(1) as u64;
    if d != 1 && term.grid().history_size() > 0 {
        term.scroll_display(Scroll::Bottom);
        term.scroll_display(Scroll::Delta(1));
    }
    *total
}

/// A full-screen program draws: no history, nothing joined.
pub(crate) fn alt_screen(term: &Term<Proxy>) -> bool {
    term.mode().contains(alacritty_terminal::term::TermMode::ALT_SCREEN)
}

/// Bytes the terminal takes as if the program wrote them.
pub(crate) fn feed(term: &mut Term<Proxy>, bytes: &[u8]) {
    Processor::<StdSyncHandler>::new().advance(&mut crate::screen::Writer(term), bytes);
}

pub(crate) fn window_size(size: Size) -> WindowSize {
    WindowSize { num_lines: size.rows, num_cols: size.cols, cell_width: size.cell_width, cell_height: size.cell_height }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use subline_terminal_proto::{Activity, Size, Status, Teller};

    use super::{Program, Redraw};
    use crate::ids::Source;

    #[test]
    fn only_a_hooks_done_leaves_a_told_error_in_place() {
        let size = Size { cols: 8, rows: 2, cell_width: 1, cell_height: 1 };
        let mut p = Program::ended_with(Source(1), size, &mpsc::channel().0, None);
        for by in [Teller::Hook, Teller::Command, Teller::Report] {
            let failure = Some((Activity::Error, "failed".into()));
            if by == Teller::Report {
                p.report(failure);
            } else {
                p.tell(failure, by, None);
            }
            let before = p.status.clone();
            p.tell(Some((Activity::Done, String::new())), Teller::Hook, None);
            assert_eq!(p.status, before);
            assert_eq!(p.telling().unwrap().by, by);
            p.tell(Some((Activity::Done, "fixed".into())), Teller::Command, None);
            assert_eq!(p.status.as_ref().unwrap().0.state, Activity::Done);
        }
    }

    #[test]
    fn what_a_program_gone_from_the_front_finished_does_not_hold_off_the_nexts_idle() {
        let size = Size { cols: 8, rows: 2, cell_width: 1, cell_height: 1 };
        let mut p = Program::ended_with(Source(1), size, &mpsc::channel().0, None);
        let done = |group| Some((Status { state: Activity::Done, note: "old".into(), since_ms: 0 }, group));
        p.in_front_now(7, 1);
        p.status = done(7);
        p.report(Some((Activity::Idle, "new".into())));
        assert_eq!(p.status.as_ref().map(|(st, _)| st.state), Some(Activity::Done), "its own idle leaves its done");
        assert!(p.in_front_now(9, 1), "what the one that left said went");
        p.report(Some((Activity::Idle, "new".into())));
        assert_eq!(p.status.map(|(st, _)| (st.state, st.note)), Some((Activity::Idle, "new".into())));
    }

    #[test]
    fn a_prompt_is_drawn_again_once_the_shell_told_its_folder_and_drew_one() {
        let size = Size { cols: 8, rows: 2, cell_width: 1, cell_height: 1 };
        let mut p = Program::ended_with(Source(1), size, &mpsc::channel().0, None);
        p.redraw_prompt();
        p.prompted();
        assert!(p.redraw == Redraw::Asked { again: false }, "readline drew the old one after the key");
        p.redraw_prompt();
        p.folder_told();
        p.prompted();
        assert!(p.redraw == Redraw::Asked { again: false }, "told twice: the key typed once more");
        p.folder_told();
        p.prompted();
        assert!(p.redraw == Redraw::No);
    }

    #[test]
    fn what_told_the_status_when_its_state_changed_and_the_folder_go_with_the_program_in_front() {
        let size = Size { cols: 8, rows: 2, cell_width: 1, cell_height: 1 };
        let mut p = Program::ended_with(Source(1), size, &mpsc::channel().0, None);
        p.in_front_now(7, 1);
        p.tell(Some((Activity::Busy, String::new())), Teller::Hook, Some("/r/wt".into()));
        let told = p.telling().unwrap();
        assert_eq!((told.by, told.group), (Teller::Hook, 7));
        assert_eq!(p.dir, Some(("/r/wt".into(), 7)));
        assert!(told.changed_ms > 0);
        let changed = 1;
        p.told_by.1 = changed;
        p.tell(Some((Activity::Busy, "x".into())), Teller::Command, None);
        assert_eq!(p.telling().map(|t| (t.by, t.changed_ms)), Some((Teller::Command, changed)), "the same state told again");
        assert_eq!(p.dir.as_ref().map(|(d, _)| d.as_str()), Some("/r/wt"), "kept when not told");
        p.report(Some((Activity::Idle, String::new())));
        assert!(p.telling().is_some_and(|t| t.by == Teller::Report && t.changed_ms > changed));
        assert!(p.in_front_now(9, 1));
        assert_eq!((p.telling(), &p.dir), (None, &None), "gone with the program that told them");
        p.tell(Some((Activity::Busy, String::new())), Teller::Command, Some("/r".into()));
        p.tell(None, Teller::Command, None);
        assert_eq!(p.dir, None, "said nothing again");
    }

    #[test]
    fn the_status_commands_note_stays_over_the_programs_reports_until_it_starts_on_something_new() {
        use Activity::*;
        let size = Size { cols: 8, rows: 2, cell_width: 1, cell_height: 1 };
        let mut p = Program::ended_with(Source(1), size, &mpsc::channel().0, None);
        let tell = |p: &mut Program, state, note: &str| p.tell(Some((state, note.into())), Teller::Command, None);
        let report = |p: &mut Program, state, note: &str| {
            p.report(Some((state, note.into())));
            p.status.as_ref().map(|(st, _)| (st.state, st.note.clone())).unwrap()
        };
        let is = |state, note: &str| (state, note.to_owned());
        assert_eq!(report(&mut p, Busy, "Running a"), is(Busy, "Running a"));
        tell(&mut p, Done, "3 files changed");
        // The turn it was told in goes on to its end.
        assert_eq!(report(&mut p, Busy, "Running b"), is(Busy, "3 files changed"));
        assert_eq!(report(&mut p, Waiting, "permission"), is(Waiting, "permission"), "what it waits for shows");
        assert_eq!(report(&mut p, Busy, ""), is(Busy, "3 files changed"));
        assert_eq!(report(&mut p, Done, ""), is(Done, "3 files changed"));
        assert_eq!(report(&mut p, Idle, ""), is(Done, "3 files changed"));
        assert_eq!(report(&mut p, Busy, "Running c"), is(Busy, "Running c"), "its next work");
        // A hook keeps the note it finds, which the program may have changed since.
        assert_eq!(report(&mut p, Busy, "Running d"), is(Busy, "Running d"));
        tell(&mut p, Busy, "Running c");
        assert_eq!(report(&mut p, Busy, "Running e"), is(Busy, "Running e"), "its own note is not the command's");
        tell(&mut p, Busy, "2 of 4");
        tell(&mut p, Busy, "");
        assert_eq!(report(&mut p, Busy, "Running f"), is(Busy, "Running f"), "an empty one takes it back");
        tell(&mut p, Busy, "2 of 4");
        p.report(None);
        assert_eq!(report(&mut p, Busy, "Running g"), is(Busy, "Running g"), "cleared");
    }
}
