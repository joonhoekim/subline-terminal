//! Text selected in a pane sent to a session chosen in the list: pasted there with the name of
//! the session it is from, without Enter, which is left to the user with what is to be done.

use std::{
    io,
    time::{Duration, Instant},
};

use super::{conn::Apart, *};

/// Bytes sent at most. An agent reads a longer text itself, from a file or a command.
const LIMIT: usize = 128 << 10;

/// How long the daemon has to answer. A hold ends by itself after three seconds.
const WITHIN: Duration = Duration::from_secs(2);

/// Text selected, and the session it is from.
#[derive(Debug, PartialEq)]
struct Quote {
    text: String,
    name: String,
    id: Option<SessionId>,
}

impl Quote {
    fn message(&self) -> String {
        let lines = self.text.trim_end().lines().map(|l| format!("\n> {l}").trim_end().to_owned());
        format!("session {}:{}", self.name, lines.collect::<String>())
    }
}

/// Text on its way: to which session, and what came of it.
struct Going {
    work: Apart<Result<(), Why>>,
    id: SessionId,
    name: String,
}

#[derive(Default)]
pub(super) struct Sending {
    /// Waits for a session to be chosen in the list.
    chosen: Option<Quote>,
    going: Vec<Going>,
}

impl Sending {
    /// How many lines wait for a session to be chosen.
    pub(super) fn asks(&self) -> Option<usize> {
        self.chosen.as_ref().map(|q| q.text.trim_end().lines().count())
    }

    pub(super) fn under_way(&self) -> bool {
        !self.going.is_empty()
    }

    pub(super) fn give_up(&mut self) {
        self.chosen = None;
    }
}

/// Why nothing was pasted.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Why {
    Gone,
    Workbench,
    Waiting,
    Held,
    NoPaste,
    Failed(String),
}

impl From<io::Error> for Why {
    fn from(err: io::Error) -> Self {
        Why::Failed(err.to_string())
    }
}

/// A session of the list and its process.
type Chosen = (SessionId, Option<u32>);

/// The daemon's answer to `request` that `wanted` takes.
fn ask<T>(daemon: &mut proto::Stream, request: &Request, wanted: impl Fn(Notice) -> Option<T>) -> Result<T, Why> {
    let until = Instant::now() + WITHIN;
    proto::write(daemon, request)?;
    while Instant::now() < until {
        match proto::read::<Notice>(daemon)? {
            Some(Notice::Error(why)) => return Err(Why::Failed(why)),
            Some(notice) => {
                if let Some(answer) = wanted(notice) {
                    return Ok(answer);
                }
            }
            None => return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into()),
        }
    }
    Err(io::Error::from(io::ErrorKind::TimedOut).into())
}

/// Whether session `id` may get text: it runs with the process it was chosen with, as numbers
/// start over with the daemon, and asks nothing the text would answer.
fn look(daemon: &mut proto::Stream, (id, pid): Chosen) -> Result<(), Why> {
    let sessions = ask(daemon, &Request::List, |n| if let Notice::Sessions(all) = n { Some(all) } else { None })?;
    let session = sessions.iter().find(|s| s.id == id && s.pid == pid && s.ended.is_none()).ok_or(Why::Gone)?;
    if slc::is_workbench(session) {
        return Err(Why::Workbench);
    }
    if session.status.as_ref().is_some_and(|s| s.state == Activity::Waiting) {
        return Err(Why::Waiting);
    }
    Ok(())
}

/// `text` pasted into session `id` with nothing typed by others in between.
fn paste(daemon: &mut proto::Stream, chosen: Chosen, text: &str, from: Option<SessionId>) -> Result<(), Why> {
    let (id, _) = chosen;
    daemon.set_read_timeout(Some(WITHIN))?;
    daemon.set_write_timeout(Some(WITHIN))?;
    look(daemon, chosen)?;
    let held = ask(daemon, &Request::numbered(id, Act::Hold { unless_draft: false }), |n| if let Notice::Held { taken, .. } = n { Some(taken) } else { None })?;
    if !held {
        return Err(Why::Held);
    }
    let pasted = (|| {
        // It may have asked something before the hold.
        look(daemon, chosen)?;
        let peek = Request::numbered(id, Act::Peek { offset: 0, rows: 1 });
        let screen = ask(daemon, &peek, |n| if let Notice::Peek { screen, .. } = n { Some(screen) } else { None })?.ok_or(Why::Gone)?;
        // Without it every line would be run or sent by itself.
        if !screen.modes.bracketed_paste {
            return Err(Why::NoPaste);
        }
        proto::write(daemon, &Request::numbered(id, Act::Send { bytes: keys::bracketed(&keys::pasted(text)), from }))?;
        Ok(())
    })();
    let _ = proto::write(daemon, &Request::numbered(id, Act::Release));
    pasted?;
    // The answer tells that the daemon took all before it.
    ask(daemon, &Request::List, |n| matches!(n, Notice::Sessions(_)).then_some(()))
}

impl View {
    /// The focused pane's selection to be sent: its session is chosen in the list.
    pub(super) fn send_selection(&mut self) {
        let pane = self.pane();
        let text = pane.selection.as_ref().zip(pane.screen.as_ref()).map(|(sel, screen)| sel.text(screen)).unwrap_or_default();
        self.choose_session_for(text);
    }

    /// As `choose_session_for`, of pane `id`, which lost the keys meanwhile when it is not focused.
    pub(super) fn choose_session_for_pane(&mut self, id: PaneId, text: String) {
        if id == self.panes.focus && self.page.is_none() {
            self.choose_session_for(text);
        }
    }

    /// The session `text`, selected in the focused pane, goes to is chosen in the list.
    pub(super) fn choose_session_for(&mut self, text: String) {
        if text.trim().is_empty() {
            return self.failed(lang::t().send_nothing.into());
        }
        if text.len() > LIMIT {
            return self.failed((lang::t().send_long)(LIMIT >> 10));
        }
        let quote = Quote { text, name: self.pane().name.clone(), id: self.info_of(self.panes.focus).map(|s| s.id) };
        self.side_focus();
        self.sending.chosen = Some(quote);
    }

    /// A choice on the list while text waits for a session: true when it was about the text.
    pub(super) fn send_choice(&mut self, choice: &picker::Choice) -> bool {
        use picker::Choice;
        if self.sending.chosen.is_none() {
            return false;
        }
        match choice {
            Choice::Attach(name) => {
                self.send_to(name);
                true
            }
            // They show a session, which is not what the list asks for now.
            Choice::New(_) | Choice::Open(_) | Choice::OpenAll(_) | Choice::Beside(_) => true,
            _ => false,
        }
    }

    fn send_to(&mut self, name: &str) {
        let Some((id, pid)) = self.sidebar.list.by_name(name).map(|s| (s.id, s.pid)) else { return };
        let Some(quote) = self.sending.chosen.take() else { return };
        self.side_unfocus();
        if self.away() {
            return self.untyped();
        }
        let env = self.session_env();
        let work = self.conns.with_daemon(&env, move |daemon| paste(daemon, (id, pid), &quote.message(), quote.id), &mut self.shared.out);
        match work {
            Ok(work) => self.sending.going.push(Going { work, id, name: name.to_owned() }),
            Err(err) => self.failed((lang::t().send_failed)(name, &err.to_string())),
        }
    }

    /// The end of `conn` heard: true when text was on its way with it. The session that has the
    /// text is shown, for the rest of the message.
    pub(super) fn send_ended(&mut self, conn: ConnId) -> bool {
        let Some(at) = self.sending.going.iter().position(|g| g.work.id == conn) else { return false };
        let Going { work, id, name } = self.sending.going.remove(at);
        // Renamed meanwhile.
        let name = self.sidebar.list.sessions.iter().find(|s| s.id == id).map_or(name, |s| s.name.clone());
        let t = lang::t();
        match work.came().unwrap_or_else(|| Err(Why::Failed(String::new()))) {
            Ok(()) => self.choose(picker::Choice::Attach(name)),
            Err(why) => self.failed(match why {
                Why::Gone => (t.send_gone)(&name),
                Why::Workbench => (t.send_workbench)(&name),
                Why::Waiting => (t.send_waiting)(&name),
                Why::Held => (t.send_held)(&name),
                Why::NoPaste => (t.send_no_paste)(&name),
                Why::Failed(why) => (t.send_failed)(&name, &why),
            }),
        }
        self.changed();
        true
    }
}
