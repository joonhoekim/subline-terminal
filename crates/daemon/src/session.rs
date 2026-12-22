//! A session: what stays the same whatever program runs in it, and the program it has now.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use subline_terminal_proto::{self as proto, SessionInfo, Size};

use crate::{
    attention::Attention,
    ids::{ClientId, SessionId},
    program::{Program, scrolled},
    pty,
    returning::Returning,
    text,
};
#[cfg(unix)]
use crate::{
    draft::Draft,
    hot_restart::{SavedSession, SavedTold},
    ids::Source,
    program::Events,
};

const QUIET_MS: u64 = 10 * 60_000;
const LONGEST_MS: u64 = 12 * 3_600_000;

/// A session. What is here stays when its program is replaced; what goes with the program is
/// in [`Program`].
pub(crate) struct Session {
    pub(crate) id: SessionId,
    pub(crate) name: String,
    pub(crate) size: Size,
    /// The session it is listed under ([`proto::SessionInfo::parent`]).
    pub(crate) parent: Option<SessionId>,
    /// Its descendants hidden in the lists.
    pub(crate) folded: bool,
    /// The client whose size it has and whose bells, notifications and clipboard it is: the
    /// one that used it last.
    pub(crate) owner: Option<ClientId>,
    /// How many windows showed it when the daemon before this one handed it over and have not
    /// attached again yet: it is listed as shown in them for a while (`Daemon::windows_due`).
    pub(crate) awaited: u32,
    /// Whether a window showing it had the keys when last looked: its program hears when that
    /// changes, if it asked to (mode 1004).
    pub(crate) focused: bool,
    /// The colours of the window that last told them, for programs that ask.
    pub(crate) colors: proto::Colors,
    /// The folder a shell in it last said it is in (OSC 7). A program that replaces the shell
    /// starts there unless it is given another.
    pub(crate) cwd: Option<std::path::PathBuf>,
    /// Milliseconds since the Unix epoch it was last used (attached, typed into, given the
    /// keys), last shown to a window, and last had output.
    pub(crate) used_ms: u64,
    pub(crate) seen_ms: u64,
    pub(crate) active_ms: u64,
    /// When it last rang or asked for a notification.
    pub(crate) notified_ms: u64,
    /// When it last put something up for the user itself: a notification, or a bell a window
    /// showing it rang.
    pub(crate) told_itself_ms: u64,
    /// It rang while no window showed it.
    pub(crate) bell: bool,
    /// Nothing of it is told but in the list ([`proto::Act::Mute`]).
    pub(crate) muted: bool,
    /// The user can see it: a window that shows it is visible, and they are not away.
    pub(crate) watched: bool,
    /// Where what the user has not seen begins.
    pub(crate) returning: Returning,
    /// Another session started it, not the user ([`Session::worker`]).
    pub(crate) started_by_session: bool,
    /// What of its state is to be told.
    pub(crate) attention: Attention,
    /// The last lines of what its terminal shows ([`text::tail`]), as last looked.
    pub(crate) tail: Vec<String>,
    /// What others type waits while a client types.
    pub(crate) hold: Option<Hold>,
    /// When a hook last told its status.
    pub(crate) hook_ms: Option<u64>,
    /// The agent conversations its programs said they ran, the newest first
    /// ([`proto::SessionInfo::agents`]).
    pub(crate) agents: Vec<proto::Agent>,
    pub(crate) program: Program,
}

/// How long a hold lasts whose client does not end it.
const HELD: Duration = Duration::from_secs(3);

/// A client's hold on what is typed into a session ([`proto::Act::Hold`]).
pub(crate) struct Hold {
    by: ClientId,
    since: Instant,
    /// What others typed since, and whether the user did.
    kept: Vec<(Vec<u8>, bool)>,
}

impl Session {
    /// A session just made for `program`: used and seen now.
    pub(crate) fn new(id: SessionId, name: String, size: Size, program: Program) -> Self {
        Self {
            id,
            name,
            size,
            parent: None,
            folded: false,
            owner: None,
            focused: false,
            watched: false,
            awaited: 0,
            colors: proto::Colors::default(),
            cwd: None,
            used_ms: now_ms(),
            seen_ms: now_ms(),
            active_ms: now_ms(),
            notified_ms: 0,
            told_itself_ms: 0,
            bell: false,
            muted: false,
            returning: Returning::default(),
            started_by_session: false,
            attention: Attention::default(),
            tail: Vec::new(),
            hold: None,
            hook_ms: None,
            agents: Vec::new(),
            program,
        }
    }

    /// What its program tells of itself ([`proto::Act::SetStatus`]) through process `pid`.
    pub(crate) fn told(&mut self, told: proto::Told, pid: Option<u32>) {
        let proto::Told { status, by, dir, agent, taken, background } = told;
        self.program.tell(status, by, dir);
        self.program.tell_background(background);
        if by == proto::Teller::Hook {
            self.hook_ms = Some(now_ms());
            self.program.hook_told(taken, pid);
        }
        if let Some((transcript, resume)) = agent.filter(|(t, r)| t.is_some() || r.is_some()) {
            let cwd = self.program.dir.as_ref().map(|(d, _)| d.clone()).or_else(|| self.folder().map(|p| p.to_string_lossy().into_owned()));
            self.agents.retain(|a| (&a.transcript, &a.resume) != (&transcript, &resume));
            self.agents.insert(0, proto::Agent { transcript, resume, cwd, at_ms: now_ms() });
            self.agents.truncate(proto::AGENTS);
        }
    }

    /// `bytes` from `client` for the program, as typed by the `user` or by a program: kept while
    /// another client holds the session.
    pub(crate) fn typed(&mut self, client: ClientId, bytes: Vec<u8>, user: bool) {
        match &mut self.hold {
            Some(hold) if hold.by != client && hold.since.elapsed() < HELD => hold.kept.push((bytes, user)),
            Some(hold) if hold.by != client => {
                self.let_go();
                self.program.typed(bytes, user);
            }
            _ => self.program.typed(bytes, user),
        }
    }

    /// Held by `client`, unless another holds it.
    pub(crate) fn held(&mut self, client: ClientId) -> bool {
        if self.hold.as_ref().is_some_and(|hold| hold.by != client && hold.since.elapsed() < HELD) {
            return false;
        }
        self.let_go();
        self.hold = Some(Hold { by: client, since: Instant::now(), kept: Vec::new() });
        true
    }

    /// The hold of `client` ends, if it has one.
    pub(crate) fn released(&mut self, client: ClientId) {
        if self.hold.as_ref().is_some_and(|hold| hold.by == client) {
            self.let_go();
        }
    }

    /// Whoever's hold ends, and what waited goes to the program.
    pub(crate) fn let_go(&mut self) {
        for (bytes, user) in self.hold.take().into_iter().flat_map(|hold| hold.kept) {
            self.program.typed(bytes, user);
        }
    }

    /// Another session started it and is there: that one hears of it, not the user.
    pub(crate) fn worker(&self) -> bool {
        self.started_by_session && self.parent.is_some()
    }

    /// Whether an agent is at work in it, as far as there are signs of it: it told that it is
    /// busy, or put something out a moment ago when it does not tell. One that hung or whose
    /// end nobody told leaves off: nothing was put out or told for [`QUIET_MS`], or for
    /// [`LONGEST_MS`] it only went on putting things out.
    pub(crate) fn working(&self, now: u64) -> bool {
        let program = &self.program;
        let busy = match &program.status {
            Some((status, _)) => status.state == proto::Activity::Busy,
            None => {
                let agent = program.front.name.as_deref().is_some_and(proto::activity::agent);
                agent && self.state().is_none() && now < self.active_ms.saturating_add(proto::activity::BUSY_MS)
            }
        };
        let told = program.told_by.1.max(self.hook_ms.unwrap_or_default()).max(self.used_ms);
        busy && program.running() && signs_of_work(told, self.active_ms, now)
    }

    /// What it does now, as its program told, else (of a program known as an agent) that it
    /// waits, by its bell or notification. No guess says that it finished.
    pub(crate) fn state(&self) -> Option<proto::Activity> {
        let program = &self.program;
        if let Some((status, _)) = &program.status {
            return Some(status.state);
        }
        let agent = program.running() && program.front.name.as_deref().is_some_and(proto::activity::agent);
        let rang = self.notified_ms > 0 && self.notified_ms.saturating_add(proto::activity::RANG_MS) >= self.active_ms;
        (agent && rang).then_some(proto::Activity::Waiting)
    }

    /// The note its program told with `state`, the one it is at.
    pub(crate) fn noted(&self, state: proto::Activity) -> String {
        self.program.status.as_ref().filter(|(status, _)| status.state == state).map(|(status, _)| status.note.clone()).unwrap_or_default()
    }

    /// As it is listed, `attached` windows showing it.
    pub(crate) fn info(&self, attached: u32) -> SessionInfo {
        let program = &self.program;
        SessionInfo {
            name: self.name.clone(),
            title: program.title.clone(),
            attached: attached + self.awaited,
            ended: program.ended(),
            active_ms: self.active_ms,
            used_ms: self.used_ms,
            unseen: self.active_ms > self.seen_ms,
            bell: self.bell,
            cwd: self.folder().map(|p| p.to_string_lossy().into_owned()),
            program: program.front.name.clone().filter(|_| program.running()),
            id: self.id,
            status: program.status.as_ref().map(|(s, _)| s.clone()),
            notified_ms: self.notified_ms,
            progress: program.progress.filter(|_| program.running()),
            parent: self.parent,
            tail: program.said.as_ref().map_or_else(|| self.tail.clone(), |(lines, _)| lines.clone()),
            folded: self.folded,
            pid: program.process().map(|(pid, _)| pid as u32),
            dir: program.dir.as_ref().map(|(dir, _)| dir.clone()),
            said_ms: program.said.as_ref().map(|_| program.said_ms),
            told: program.telling(),
            hook_ms: self.hook_ms,
            agents: self.agents.clone(),
            locks: Vec::new(),
            permissions: Vec::new(),
            taken_ms: program.taken.map(|(ms, _)| ms),
            background: program.background.clone(),
            muted: self.muted,
            out_of_memory: program.out_of_memory,
        }
    }

    /// Looks at the end of what its terminal shows again: whether it changed.
    pub(crate) fn look_at_tail(&mut self) -> bool {
        let tail = text::tail(&self.program.term.lock(), proto::TAIL_LINES);
        std::mem::replace(&mut self.tail, tail.clone()) != tail
    }

    /// The folder the shell said it is in, else the one its program is in.
    pub(crate) fn folder(&self) -> Option<std::path::PathBuf> {
        self.cwd.clone().or_else(|| self.program.process().and_then(|(pid, _)| pty::cwd_of(pid)))
    }

    /// False when that is its size already.
    pub(crate) fn resize(&mut self, size: Size) -> bool {
        if size == self.size || size.cols == 0 || size.rows == 0 {
            return false;
        }
        self.size = size;
        let program = &mut self.program;
        let was = {
            let mut term = program.term.lock();
            let scrolled = scrolled(&mut term, &mut program.scrolled);
            self.returning.before_resize(&term, scrolled)
        };
        program.resize(size);
        let mut term = program.term.lock();
        let scrolled = scrolled(&mut term, &mut program.scrolled);
        self.returning.after_resize(was, &term, scrolled);
        true
    }

    /// The user has it before them from now on, or no longer.
    pub(crate) fn looked_at(&mut self, on: bool) {
        let program = &mut self.program;
        let mut term = program.term.lock();
        let scrolled = scrolled(&mut term, &mut program.scrolled);
        if on {
            self.returning.back(&term, scrolled);
        } else {
            self.returning.left(&term, scrolled);
        }
    }
}

#[cfg(unix)]
impl Session {
    /// What a new daemon is handed of it, `shown` windows showing it.
    pub(crate) fn saved(&mut self, shown: u32) -> SavedSession {
        SavedSession {
            id: self.id.0,
            name: self.name.clone(),
            size: self.size,
            parent: self.parent.map(|of| of.0),
            folded: self.folded,
            cwd: self.cwd.clone(),
            active_ms: self.active_ms,
            used_ms: self.used_ms,
            seen_ms: self.seen_ms,
            notified_ms: self.notified_ms,
            bell: self.bell,
            told: SavedTold {
                dir: self.program.dir.clone(),
                said_ms: self.program.said_ms,
                by: (self.program.told_by.0 as u8, self.program.told_by.1),
                hook_ms: self.hook_ms,
                agents: self.agents.iter().map(|a| (a.transcript.clone(), a.resume.clone(), a.cwd.clone(), a.at_ms)).collect(),
            },
            shown: shown + self.awaited,
            taken: self.program.taken,
            started_by_session: Some(self.started_by_session),
            held: self.attention.holds(),
            draft: self.program.draft.saved(self.program.front.group),
            background: self.program.background.clone(),
            muted: self.muted,
            out_of_memory: self.program.out_of_memory,
            agent: self.program.agent.clone(),
            program: self.program.saved(),
        }
    }

    /// The session an older daemon handed over, its program telling its events to `events`.
    /// Every field is taken by name, so that one added to [`SavedSession`] is not forgotten.
    pub(crate) fn taken_over(saved: SavedSession, events: &Events) -> Self {
        let SavedSession {
            id,
            name,
            size,
            parent,
            cwd,
            active_ms,
            used_ms,
            seen_ms,
            notified_ms,
            bell,
            program,
            folded,
            told,
            shown,
            taken,
            started_by_session,
            held,
            draft,
            muted,
            background,
            out_of_memory,
            agent,
        } = saved;
        let SavedTold { dir, said_ms, by, hook_ms, agents } = told;
        let id = SessionId(id);
        let mut program = Program::taken_over(Source::of(id), size, events, program);
        let teller = [proto::Teller::Command, proto::Teller::Report, proto::Teller::Hook].get(by.0 as usize).copied().unwrap_or(proto::Teller::Command);
        (program.dir, program.said_ms, program.told_by) = (dir, said_ms, (teller, by.1));
        program.out_of_memory = out_of_memory;
        (program.taken, program.agent, program.background) = (taken, agent, background);
        if let Some(draft) = draft {
            program.draft = Draft::taken_over(&draft);
            // Another program that came in front since does not have it.
            program.front.group = draft.group;
        }
        let mut session = Self::new(id, name, size, program);
        (session.hook_ms, session.awaited, session.muted) = (hook_ms, shown, muted);
        session.agents = agents.into_iter().map(|(transcript, resume, cwd, at_ms)| proto::Agent { transcript, resume, cwd, at_ms }).collect();
        (session.active_ms, session.used_ms, session.seen_ms, session.notified_ms) = (active_ms, used_ms, seen_ms, notified_ms);
        (session.bell, session.parent, session.folded, session.cwd) = (bell, parent.map(SessionId), folded, cwd);
        // A build from before this was handed over did not tell who started it.
        session.started_by_session = started_by_session.unwrap_or(session.parent.is_some());
        session.attention = Attention::resumed(session.state(), session.program.told_by.1, held);
        session.look_at_tail();
        session
    }
}

/// A title without the spinner glyphs before it (Braille dots, circles half filled, dingbat
/// stars).
pub(crate) fn listed_title(title: &str) -> &str {
    let spinner = |c: char| matches!(c, '\u{2800}'..='\u{28FF}' | '\u{25D0}'..='\u{25D3}' | '\u{2722}'..='\u{273D}');
    let rest = title.trim_start_matches(spinner);
    if rest.len() == title.len() { title } else { rest.trim_start() }
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Whether a program that is busy still gives signs of it at `now`: it was last told of, or
/// used, at `told_ms` and put something out at `active_ms`.
fn signs_of_work(told_ms: u64, active_ms: u64, now: u64) -> bool {
    now < told_ms.max(active_ms).saturating_add(QUIET_MS) && now < told_ms.saturating_add(LONGEST_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_gives_signs_and_a_stuck_program_stops_counting() {
        let hour = 3_600_000;
        assert!(signs_of_work(0, 0, QUIET_MS - 1));
        assert!(!signs_of_work(0, 0, QUIET_MS), "hung: nothing put out and nothing told");
        assert!(signs_of_work(0, 3 * hour, 3 * hour + 1), "a long command that prints");
        assert!(!signs_of_work(0, 13 * hour, 13 * hour), "it draws, but nobody told of it for long");
        assert!(signs_of_work(5 * hour, 13 * hour, 13 * hour));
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
