//! A session: a program on a PTY, its terminal, and what the daemon keeps of it.

use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use alacritty_terminal::{
    Term,
    event::{Event, EventListener, WindowSize},
    event_loop::Msg,
    grid::{Dimensions, Scroll},
    sync::FairMutex,
    term::test::TermSize,
    vte::ansi::{Processor, StdSyncHandler},
};
use subline_terminal_proto::{self as proto, SessionInfo, Size, Status};

use crate::{
    answers, dump,
    event_loop::{EventLoop, EventLoopSender, State as LoopState},
    ids::{ClientId, SessionId, Source},
    pictures::Pictures,
    pty, scan,
    sync::locked,
    tap,
};

/// What a session tells the daemon: its terminal's events, and the notifications its program
/// asked for.
pub(crate) enum Ev {
    Term(Event),
    Found(scan::Found),
    /// What a graphics command is answered with.
    Answer(String),
}

/// What the thread that reads the sessions' events is sent.
pub(crate) enum Message {
    Event(Source, Ev),
    /// An upgrade was asked for: nothing of a session's, it only wakes the thread.
    #[cfg(unix)]
    Upgrade,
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

pub(crate) struct Session {
    pub(crate) id: SessionId,
    /// The number its program's terminal and reader tell their events with.
    pub(crate) source: Source,
    pub(crate) name: String,
    pub(crate) title: String,
    pub(crate) term: Arc<FairMutex<Term<Proxy>>>,
    /// While the program runs: its reader's channel and thread, its pid and its PTY's master.
    pub(crate) pty: Option<EventLoopSender>,
    pub(crate) reader: Option<JoinHandle<(Reader, LoopState)>>,
    pub(crate) pid: i32,
    pub(crate) fd: pty::Fd,
    pub(crate) size: Size,
    pub(crate) ended: Option<Option<i32>>,
    pub(crate) active_ms: u64,
    /// The colours of the window that last told them, for programs that ask.
    pub(crate) colors: proto::Colors,
    /// The folder the shell said it is in (OSC 7).
    pub(crate) cwd: Option<std::path::PathBuf>,
    /// Lines scrolled into the history so far (see [`scrolled`]).
    pub(crate) scrolled: u64,
    /// Milliseconds since the Unix epoch it was last used (attached, typed into, given the
    /// keys) and last shown to a window.
    pub(crate) used_ms: u64,
    pub(crate) seen_ms: u64,
    /// It rang while no window showed it.
    pub(crate) bell: bool,
    /// The client whose size it has and whose bells, notifications and clipboard it is: the
    /// one that used it last.
    pub(crate) owner: Option<ClientId>,
    /// Whether its program was last told a window showing it has the keys (mode 1004).
    pub(crate) focused: bool,
    /// The process group in front when last looked, and its program's name unless it is the
    /// shell's.
    pub(crate) front_group: i32,
    pub(crate) front: Option<String>,
    /// The clients that take its output as bytes.
    pub(crate) tap: Arc<Mutex<tap::Tap>>,
    /// What its program said it is doing, and the process group in front when it said it.
    pub(crate) status: Option<(Status, i32)>,
    /// When it last rang or asked for a notification.
    pub(crate) notified_ms: u64,
    /// The modes the parser does not know, as the program set them.
    pub(crate) kept: answers::Kept,
    /// How far the program says it has come (OSC 9;4).
    pub(crate) progress: Option<proto::Progress>,
    pub(crate) pictures: Arc<Mutex<Pictures>>,
    /// The session whose program asked for this one to be shown beside it.
    pub(crate) beside: Option<SessionId>,
    /// The last lines of what its terminal shows ([`crate::text::tail`]), as last looked.
    pub(crate) tail: Vec<String>,
    /// The last lines its program said it has to show, and the process group in front when it
    /// said them.
    pub(crate) said: Option<(Vec<String>, i32)>,
}

impl Session {
    /// A session just made: no reader yet, used and seen now.
    pub(crate) fn new(id: SessionId, name: String, term: Arc<FairMutex<Term<Proxy>>>, size: Size, pid: i32, fd: pty::Fd) -> Self {
        let pictures = Pictures::of_cells((size.cell_width, size.cell_height));
        Self {
            id,
            source: Source::of(id),
            name,
            title: String::new(),
            term,
            pty: None,
            reader: None,
            pid,
            fd,
            size,
            ended: None,
            active_ms: now_ms(),
            colors: proto::Colors::default(),
            cwd: None,
            scrolled: 0,
            used_ms: now_ms(),
            seen_ms: now_ms(),
            bell: false,
            owner: None,
            focused: false,
            front_group: 0,
            front: None,
            tap: Arc::default(),
            status: None,
            notified_ms: 0,
            kept: answers::Kept::default(),
            progress: None,
            pictures: Arc::new(Mutex::new(pictures)),
            beside: None,
            tail: Vec::new(),
            said: None,
        }
    }

    pub(crate) fn info(&self, attached: u32) -> SessionInfo {
        SessionInfo {
            name: self.name.clone(),
            title: self.title.clone(),
            attached,
            ended: self.ended,
            active_ms: self.active_ms,
            used_ms: self.used_ms,
            unseen: self.active_ms > self.seen_ms,
            bell: self.bell,
            cwd: self.folder().map(|p| p.to_string_lossy().into_owned()),
            program: self.front.clone().filter(|_| self.ended.is_none()),
            id: self.id.0,
            status: self.status.as_ref().map(|(s, _)| s.clone()),
            notified_ms: self.notified_ms,
            progress: self.progress.filter(|_| self.ended.is_none()),
            beside: self.beside.map(|of| of.0),
            tail: self.said.as_ref().map_or_else(|| self.tail.clone(), |(lines, _)| lines.clone()),
        }
    }

    /// Looks at the end of what its terminal shows again: whether it changed.
    pub(crate) fn look_at_tail(&mut self) -> bool {
        let tail = crate::text::tail(&self.term.lock(), proto::TAIL_LINES);
        std::mem::replace(&mut self.tail, tail.clone()) != tail
    }

    /// The last lines its program says it has to show ([`proto::Request::Say`]); none leaves
    /// them to its terminal.
    pub(crate) fn say(&mut self, lines: Vec<String>) {
        self.look_in_front();
        let group = self.front_group;
        let lines: Vec<String> = lines.into_iter().rev().take(proto::TAIL_LINES).rev().collect();
        self.said = (!lines.is_empty()).then_some((lines, group));
    }

    /// The folder the shell said it is in, else the one it is in.
    pub(crate) fn folder(&self) -> Option<std::path::PathBuf> {
        self.cwd.clone().or_else(|| self.ended.is_none().then(|| pty::cwd_of(self.pid)).flatten())
    }

    /// Looks at who is in front again: whether another program is. A status goes with the
    /// program that was in front when it was said.
    pub(crate) fn look_in_front(&mut self) -> bool {
        let group = pty::front_group(self.fd);
        if self.ended.is_some() || group == self.front_group {
            return false;
        }
        self.front_group = group;
        let gone = self.status.take_if(|(_, g)| *g != group).is_some() | self.progress.take().is_some() | self.said.take_if(|(_, g)| *g != group).is_some();
        let front = pty::front_of(group, self.pid);
        std::mem::replace(&mut self.front, front.clone()) != front || gone
    }

    /// What its program says it is doing (OSC 7501 or the `status` command); `None` clears it.
    /// Saying idle leaves done and error: those go once the session is used.
    pub(crate) fn tell(&mut self, status: Option<(proto::Activity, String)>) {
        self.look_in_front();
        let finished = self.status.as_ref().is_some_and(|(s, _)| matches!(s.state, proto::Activity::Done | proto::Activity::Error));
        if finished && matches!(status, Some((proto::Activity::Idle, _))) {
            return;
        }
        let group = self.front_group;
        self.status = status.map(|(state, note)| (proto::Status { state, note, since_ms: now_ms() }, group));
    }

    /// The session was used: what its program said it finished or failed at has been seen.
    pub(crate) fn seen_what_it_said(&mut self) -> bool {
        match &mut self.status {
            Some((status, _)) if matches!(status.state, proto::Activity::Done | proto::Activity::Error) => {
                status.state = proto::Activity::Idle;
                true
            }
            _ => false,
        }
    }

    /// The terminal written out ([`dump::dump`]), with the modes kept beside it; `drawn` in a
    /// terminal of a client's own, which did not see the pictures sent, without their cells.
    pub(crate) fn dump(&self, term: &Term<Proxy>, drawn: bool) -> Vec<u8> {
        let mut bytes = dump::dump(term, &self.title, !drawn);
        bytes.extend(self.kept.sets().bytes());
        bytes
    }

    /// False when that is its size already.
    pub(crate) fn resize(&mut self, size: Size) -> bool {
        if size == self.size || size.cols == 0 || size.rows == 0 {
            return false;
        }
        self.size = size;
        locked(&self.pictures).cell = (size.cell_width, size.cell_height);
        let mut term = self.term.lock();
        term.resize(TermSize::new(size.cols as usize, size.rows as usize));
        // Output drawn at the old size would muddle a terminal drawing the bytes: all again.
        let mut tap = locked(&self.tap);
        if tap.any() {
            tap.again(&self.dump(&term, true));
        }
        drop((tap, term));
        self.send(Msg::Resize(window_size(size)));
        true
    }

    pub(crate) fn send(&self, msg: Msg) {
        if let Some(pty) = &self.pty {
            let _ = pty.send(msg);
        }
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

/// A title without the spinner glyphs before it (Braille dots, circles half filled, dingbat
/// stars).
pub(crate) fn listed_title(title: &str) -> &str {
    let spinner = |c: char| matches!(c, '\u{2800}'..='\u{28FF}' | '\u{25D0}'..='\u{25D3}' | '\u{2722}'..='\u{273D}');
    let rest = title.trim_start_matches(spinner);
    if rest.len() == title.len() { title } else { rest.trim_start() }
}

/// Bytes the terminal takes as if the program wrote them.
pub(crate) fn feed(term: &mut Term<Proxy>, bytes: &[u8]) {
    Processor::<StdSyncHandler>::new().advance(term, bytes);
}

pub(crate) fn window_size(size: Size) -> WindowSize {
    WindowSize { num_lines: size.rows, num_cols: size.cols, cell_width: size.cell_width, cell_height: size.cell_height }
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::listed_title;

    /// A session with no PTY: nothing is in front (-1).
    #[cfg(unix)]
    #[test]
    fn what_a_program_gone_from_the_front_finished_does_not_hold_off_the_nexts_idle() {
        use std::sync::{Arc, mpsc};

        use alacritty_terminal::{
            Term,
            sync::FairMutex,
            term::{Config, test::TermSize},
        };
        use subline_terminal_proto::{Activity, Size, Status};

        use super::{Proxy, Session};
        use crate::ids::{SessionId, Source};

        let proxy = Proxy { source: Source(1), events: mpsc::channel().0 };
        let term = Term::new(Config::default(), &TermSize::new(8, 2), proxy);
        let size = Size { cols: 8, rows: 2, cell_width: 1, cell_height: 1 };
        let mut s = Session::new(SessionId(1), "s".into(), Arc::new(FairMutex::new(term)), size, 1, -1);
        let done = |group| Some((Status { state: Activity::Done, note: "old".into(), since_ms: 0 }, group));
        (s.front_group, s.status) = (-1, done(-1));
        s.tell(Some((Activity::Idle, "new".into())));
        assert_eq!(s.status.as_ref().map(|(st, _)| st.state), Some(Activity::Done), "its own idle leaves its done");
        (s.front_group, s.status) = (7, done(7));
        s.tell(Some((Activity::Idle, "new".into())));
        assert_eq!(s.status.map(|(st, _)| (st.state, st.note)), Some((Activity::Idle, "new".into())));
    }

    #[test]
    fn a_titles_spinner_is_not_in_the_list() {
        assert_eq!(listed_title("◐ Fix the build"), "Fix the build");
        assert_eq!(listed_title("◑ Fix the build"), "Fix the build");
        assert_eq!(listed_title("✳ Claude Code"), "Claude Code");
        assert_eq!(listed_title("⠋ cargo"), "cargo");
        assert_eq!(listed_title("* not a spinner"), "* not a spinner");
        assert_eq!(listed_title(" vim"), " vim", "as it was when nothing is cut");
        assert_eq!(listed_title("▶ song"), "▶ song", "a shape that says something");
    }
}
