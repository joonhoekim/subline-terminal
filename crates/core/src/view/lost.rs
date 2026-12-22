//! A window on another machine whose connection was lost: the panes stay as they were, the
//! daemon there is tried again at growing intervals, at once when something tells that it may
//! be reached or the user asks, and the panes go back to their sessions, what became of them
//! told. This machine's daemon is `View::reconnect`'s.

use std::time::SystemTime;

use subline_terminal_proto::remote::{Again, Refusal, Signs};

use super::{
    conn::{Apart, Conn},
    *,
};

/// How long after a try that failed the next one comes, the last for all after.
const WAITS: [u64; 8] = [2, 5, 10, 20, 30, 60, 120, 300];
/// A connection that lasted this long was a good one: the next loss starts with quick tries.
const STEADY: Duration = Duration::from_secs(60);
/// Ticks this far apart: the machine slept.
const SLEPT: Duration = Duration::from_secs(10);
/// How long the daemon has to answer once the machine woke.
const ANSWERS_WITHIN: Duration = Duration::from_secs(10);
/// How long the line says that what was typed went nowhere.
const UNTYPED_FOR: Duration = Duration::from_secs(4);
/// How long the line says what became of the sessions.
const FATE_FOR: Duration = Duration::from_secs(60);

/// How the window stands with the other machine.
pub(super) struct Link {
    pub(super) lost: Option<Lost>,
    /// When the panes last went to their sessions: a machine up for less was started since.
    pub(super) since: SystemTime,
    pub(super) steady_from: Instant,
    /// Into `WAITS`.
    step: usize,
    /// The connection went before, and none was steady since.
    shaky: bool,
    pub(super) ticked: SystemTime,
    /// The daemon was asked whether it is still there: until when it has to answer.
    pub(super) answers_by: Option<Instant>,
    /// What the line says became of the sessions, until something is typed.
    fate: Option<String>,
}

impl Default for Link {
    fn default() -> Self {
        let now = SystemTime::now();
        Self { lost: None, since: now, steady_from: Instant::now(), step: 0, shaky: false, ticked: now, answers_by: None, fate: None }
    }
}

/// How long until the next try, longer each time: `step` goes on.
fn wait(step: &mut usize) -> Duration {
    let wait = WAITS[(*step).min(WAITS.len() - 1)];
    *step += 1;
    Duration::from_secs(wait)
}

pub(super) struct Lost {
    pub(super) quick_until: Instant,
    trying: Option<Try>,
    /// When it is tried again; none while only the user can go on.
    pub(super) next: Option<Instant>,
    why: Option<Refusal>,
    signs: Signs,
    /// Nothing was heard after what was typed last: it may not have reached the session.
    doubted: bool,
    /// Something was typed: until when the line says that it went nowhere.
    untyped: Option<Instant>,
    /// The connections are open again and the sessions awaited.
    pub(super) back: Option<Back>,
    /// What the line last said.
    said: String,
}

struct Try {
    work: Apart<Result<Again, Refusal>>,
    asked: bool,
}

pub(super) struct Back {
    pub(super) conns: Vec<Conn>,
    up: Option<Duration>,
}

/// The seconds left as the line says them: the last ten one by one, then by tens and by
/// minutes, so that a window left for a day is not drawn every second.
fn shown_left(left: Duration) -> u64 {
    let left = left.as_secs_f64().ceil() as u64;
    left.next_multiple_of(match left {
        0..=10 => 1,
        11..=60 => 10,
        _ => 60,
    })
}

/// `names` in a line: the first three, and how many more.
fn few(names: &[String]) -> String {
    let more = names.len().saturating_sub(3);
    let first = names[..names.len() - more].join(", ");
    if more > 0 { format!("{first} +{more}") } else { first }
}

impl View {
    /// Whether the window is on another machine and not attached to it now.
    pub(super) fn away(&self) -> bool {
        self.link.lost.is_some()
    }

    /// The connection to the other machine went.
    pub(super) fn lose(&mut self) {
        let Some(host) = self.machine.clone() else { return };
        self.conns.window.close();
        let (mut uploading, mut waited) = (false, false);
        let mut doubted = self.link.lost.as_ref().is_some_and(|l| l.doubted);
        for pane in self.panes.all.values_mut() {
            pane.conn.close();
            doubted |= std::mem::take(&mut pane.unheard);
            if let Some(upload) = pane.upload.take() {
                uploading = true;
                waited |= upload.holds_input();
            }
        }
        if uploading {
            let t = lang::t();
            let words = (t.upload_cut)(&host);
            self.failed(if waited { format!("{words} · {}", t.upload_untyped) } else { words });
        }
        self.conns.cut = Some((lang::t().lost)(&host));
        // One that went again before the sessions came was no connection yet.
        let steady = self.link.lost.is_none() && self.link.steady_from.elapsed() >= STEADY;
        if steady {
            (self.link.step, self.link.shaky) = (0, false);
        }
        self.link.answers_by = None;
        let now = Instant::now();
        // One that goes each time soon after it was opened is not opened without a pause.
        let next = std::mem::replace(&mut self.link.shaky, true).then(|| now + wait(&mut self.link.step));
        self.link.lost = Some(Lost {
            quick_until: if steady { now + RECONNECT_FOR } else { now },
            trying: None,
            next,
            why: None,
            signs: self.conns.signs(&host),
            doubted,
            untyped: None,
            back: None,
            said: String::new(),
        });
        if next.is_none() {
            self.attach_again(false);
        }
        self.changed();
    }

    /// The other machine's daemon tried again; `asked`, by the user.
    pub(super) fn attach_again(&mut self, asked: bool) {
        let (Some(host), panes) = (self.machine.clone(), self.panes.all.len()) else { return };
        let Some(lost) = &mut self.link.lost else { return };
        // What the user is being asked is not asked twice.
        if lost.back.is_some() || lost.trying.as_ref().is_some_and(|t| t.asked) {
            return;
        }
        lost.untyped = None;
        // As they are before the try: what changes during it counts once it failed.
        lost.signs = self.conns.signs(&host);
        match self.conns.attach_again(&host, panes, asked, &mut self.shared.out) {
            Ok(work) => lost.trying = Some(Try { work, asked }),
            Err(err) => self.not_attached(Refusal::Failed(err.to_string())),
        }
        self.changed();
    }

    /// The end of `conn` heard: true when it was a try's, or of a connection opened by one.
    pub(super) fn try_ended(&mut self, conn: ConnId) -> bool {
        let Some(lost) = &mut self.link.lost else { return false };
        if lost.back.as_ref().is_some_and(|b| b.conns.iter().any(|c| c.is(conn))) {
            self.lose();
            return true;
        }
        let Some(tried) = lost.trying.take_if(|t| t.work.id == conn) else { return false };
        match tried.work.came() {
            Some(Ok(again)) => self.attached_again(again),
            Some(Err(refusal)) => self.not_attached(refusal),
            None => self.not_attached(Refusal::Failed("the try ended".into())),
        }
        true
    }

    /// What the ssh of the try `conn` asks through.
    pub(super) fn try_talk(&self, conn: ConnId) -> Option<subline_terminal_proto::remote::ask::Talk> {
        self.link.lost.as_ref()?.trying.as_ref().filter(|t| t.work.id == conn).map(|t| t.work.talk.clone())
    }

    /// The user would not answer what the ssh of the try `conn` asked: nothing is tried until
    /// they ask for it.
    pub(super) fn try_given_up(&mut self, conn: ConnId) {
        let Some(lost) = &mut self.link.lost else { return };
        if let Some(tried) = lost.trying.take_if(|t| t.work.id == conn) {
            tried.work.talk.cancel();
            lost.next = None;
            lost.why = Some(Refusal::Asks(String::new()));
        }
    }

    fn attached_again(&mut self, again: Again) {
        if self.became_new() {
            return;
        }
        match self.conns.adopt(again.streams, &mut self.shared.out) {
            Ok(conns) => {
                if let Some(lost) = &mut self.link.lost {
                    lost.back = Some(Back { conns, up: again.up });
                }
                self.ask_again();
                self.changed();
            }
            Err(err) => self.not_attached(Refusal::Failed(err.to_string())),
        }
    }

    fn not_attached(&mut self, refusal: Refusal) {
        // Installed anew here too, this program may speak what the daemon there does.
        if matches!(refusal, Refusal::Version(_)) && self.became_new() {
            return;
        }
        let Some(host) = &self.machine else { return };
        let Some(lost) = &mut self.link.lost else { return };
        if lost.why.as_ref() != Some(&refusal) {
            crate::window::error(&format!("not attached to {host}: {}", refusal.why()));
        }
        let now = Instant::now();
        lost.next = match refusal {
            Refusal::Asks(_) | Refusal::Version(_) => None,
            _ if now < lost.quick_until => Some(now),
            _ => Some(now + wait(&mut self.link.step)),
        };
        // ssh got there, and the connection it left up is this try's own: no sign of anything new.
        if matches!(refusal, Refusal::Version(_) | Refusal::Failed(_)) {
            lost.signs.shared |= self.conns.signs(host).shared;
        }
        lost.why = Some(refusal);
        self.changed();
    }

    /// Every TICK, on a window on another machine.
    pub(super) fn tick_link(&mut self) {
        let Some(host) = &self.machine else { return };
        let now = SystemTime::now();
        let slept = now.duration_since(self.link.ticked).is_ok_and(|gap| gap >= SLEPT);
        self.link.ticked = now;
        let now = Instant::now();
        let Some(lost) = &mut self.link.lost else {
            if slept {
                // The connection may be dead, which ssh finds out only later.
                self.conns.window.send(&Request::List);
                self.link.answers_by = Some(now + ANSWERS_WITHIN);
            } else if self.link.answers_by.is_some_and(|by| by <= now) {
                self.lose();
            }
            return;
        };
        if lost.untyped.is_some_and(|until| until <= now) {
            lost.untyped = None;
        }
        let signs = self.conns.signs(host);
        lost.signs.worsen(&signs);
        let quiet = lost.trying.as_ref().is_none_or(|t| !t.asked) && lost.back.is_none();
        let sign = lost.trying.is_none() && signs.better_than(&lost.signs);
        if quiet && (slept || sign) {
            self.link.step = 0;
            self.attach_again(false);
        } else if lost.trying.is_none() && lost.next.is_some_and(|at| at <= now) {
            self.attach_again(false);
        }
        // The seconds left count down.
        let said = self.lost_line().0;
        if let Some(lost) = self.link.lost.as_mut().filter(|l| l.said != said) {
            lost.said = said;
            self.changed();
        }
    }

    /// The daemon answered on the window's connection.
    pub(super) fn link_answered(&mut self) {
        self.link.answers_by = None;
    }

    /// Something typed or asked for that needs the other machine: it goes nowhere, and the line
    /// says so.
    pub(super) fn untyped(&mut self) {
        if let Some(lost) = &mut self.link.lost {
            lost.untyped = Some(Instant::now() + UNTYPED_FOR);
            self.changed();
        }
    }

    /// What the window's line says while the connection is lost, and whether it is an alarm.
    pub(super) fn lost_line(&self) -> (String, Tone) {
        let t = lang::t();
        let (Some(host), Some(lost)) = (&self.machine, &self.link.lost) else { return (String::new(), Tone::Look) };
        if lost.untyped.is_some() {
            return ((t.lost_untyped)(host), Tone::Alarm);
        }
        let left = lost.next.map(|at| shown_left(at.saturating_duration_since(Instant::now())));
        let gone = || {
            let words = (t.lost)(host);
            if lost.doubted { format!("{words} · {}", t.lost_doubted) } else { words }
        };
        let words = match (&lost.why, left) {
            _ if lost.trying.is_some() || lost.back.is_some() => (t.lost_trying)(host),
            (Some(Refusal::Asks(why)), _) if why.contains("has changed") => return (why.clone(), Tone::Alarm),
            (Some(Refusal::Asks(_)), _) => return ((t.lost_asks)(host), Tone::Alarm),
            (Some(Refusal::Version(why)), _) => return (why.clone(), Tone::Alarm),
            (Some(Refusal::Failed(why)), Some(left)) => format!("{why} · {}", (t.lost_next)(left)),
            (_, Some(left)) => format!("{} · {}", gone(), (t.lost_next)(left)),
            _ => gone(),
        };
        (words, Tone::Look)
    }

    /// Whether a try is under way, for the topbar.
    pub(super) fn trying(&self) -> bool {
        self.link.lost.as_ref().is_some_and(|l| l.trying.is_some() || l.back.is_some())
    }

    /// The first list of the sessions after the connections were opened again: each pane goes
    /// back to its session. What became of the sessions that are not there any more, in words.
    /// The list itself is still to be taken (`View::list_came`), which closes their panes.
    pub(super) fn settle(&mut self, sessions: &[proto::SessionInfo]) -> Option<String> {
        self.link.lost.as_ref()?.back.as_ref()?;
        let back = self.link.lost.take()?.back?;
        self.conns.cut = None;
        let away_for = self.link.since.elapsed().unwrap_or_default();
        (self.link.since, self.link.steady_from) = (SystemTime::now(), Instant::now());

        let old = &mut self.sidebar.list.sessions;
        // A daemon started anew numbers its sessions from the first again, and may name them as
        // before. It is the one there was when a program of then still runs; with none known to
        // tell by, the name has to do.
        let runs = |was: &proto::SessionInfo, s: &proto::SessionInfo| s.id == was.id && s.pid.is_some() && s.pid == was.pid;
        let known = old.iter().any(|was| was.pid.is_some() && sessions.iter().any(|s| s.id == was.id && s.pid.is_some()));
        let same_daemon = !known || old.iter().any(|was| sessions.iter().any(|s| runs(was, s)));
        let same = |was: &proto::SessionInfo| sessions.iter().find(|s| runs(was, s) || (same_daemon && s.id == was.id && s.name == was.name));
        let had = old.len();
        let (mut names, mut gone) = (HashMap::new(), Vec::new());
        for (i, was) in old.iter_mut().enumerate() {
            match same(was) {
                Some(now) => drop(names.insert(was.name.clone(), now.name.clone())),
                None => {
                    gone.push(was.name.clone());
                    was.id = SessionId(u64::MAX - i as u64);
                }
            }
        }
        let ids: Vec<PaneId> = self.panes.all.keys().copied().collect();
        let overlaid = self.page.is_some();
        for (id, conn) in ids.into_iter().zip(back.conns) {
            let folded = self.arranged().tile(id).is_some_and(|t| t.folded);
            let fits = self.grid_of(id);
            let Some(pane) = self.panes.all.get_mut(&id) else { continue };
            if let Some(now) = names.get(&pane.name) {
                pane.name.clone_from(now);
            } else if !pane.name.is_empty() && (gone.contains(&pane.name) || !sessions.iter().any(|s| s.name == pane.name)) {
                (pane.conn, pane.awaited, pane.told_visible) = (conn, 0, true);
                pane.ended.get_or_insert(proto::Exit { code: None });
                continue;
            }
            let size = pane.sent.filter(|_| folded).unwrap_or(fits);
            pane.connected(conn, size, &self.shared, overlaid);
            if id == self.panes.focus && !pane.name.is_empty() {
                pane.send(Request::Focus(self.focused));
            }
        }
        self.set_title();
        let host = self.machine.as_deref()?;
        if gone.is_empty() {
            return None;
        }
        let all = gone.len() == had;
        if all {
            // The window stays to tell it, though the tree it followed went.
            self.following = None;
        }
        let t = lang::t();
        // A little apart, for clocks that were set.
        let rebooted = back.up.is_some_and(|up| up + Duration::from_secs(5) < away_for);
        Some(match () {
            _ if rebooted => (t.lost_rebooted)(host, &few(&gone)),
            _ if all => (t.lost_restarted)(host, &few(&gone)),
            _ => (t.lost_ended)(host, &few(&gone)),
        })
    }

    /// What became of the sessions while the window was away, said.
    pub(super) fn tell_fate(&mut self, words: String) {
        crate::window::error(&words);
        self.link.fate = Some(words.clone());
        self.tell(words, Tone::Alarm, FATE_FOR);
    }

    /// Something is typed into a session: what became of the others was read, and the line,
    /// which lies over the last rows, goes.
    pub(super) fn fate_read(&mut self) {
        if let Some(fate) = self.link.fate.take()
            && self.shared.told.take_if(|t| t.words == fate).is_some()
        {
            self.changed();
        }
    }
}
