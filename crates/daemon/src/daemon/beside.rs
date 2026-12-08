//! A session shown beside another: one window's pane is told, and its answer handed on to the
//! client that asked.

use std::collections::{HashMap, hash_map::Entry};

use subline_terminal_proto::Notice;

use super::{Daemon, Feed};
use crate::ids::{ClientId, SessionId, Ticket};

/// The windows told and not answered yet, by ticket. Tickets go on from the last an older self
/// gave: an answer to one of its own, sent late by a window that came back, matches none.
pub(super) struct Waiting {
    asked: HashMap<Ticket, Asked>,
    last: Ticket,
}

impl Default for Waiting {
    fn default() -> Self {
        Self { asked: HashMap::new(), last: Ticket(0) }
    }
}

impl Waiting {
    /// None waiting, the tickets going on after `last`.
    #[cfg(unix)]
    pub(super) fn after(last: Ticket) -> Self {
        Self { asked: HashMap::new(), last }
    }

    /// A ticket for `asked`, the next after the last given.
    fn ask(&mut self, asked: Asked) -> Ticket {
        self.last = Ticket(self.last.0 + 1);
        self.asked.insert(self.last, asked);
        self.last
    }

    #[cfg(unix)]
    pub(super) fn last_ticket(&self) -> Ticket {
        self.last
    }
}

struct Asked {
    /// The client that asked, the window's pane told, and the session to show.
    by: ClientId,
    window: ClientId,
    id: SessionId,
}

impl Daemon {
    /// Session `name` to be shown beside session `of`, as `by` asks: it is beside `of` from now
    /// on, and the window chosen is told; with none, `by` is told why at once.
    pub(super) fn show_beside(&mut self, by: ClientId, of: SessionId, name: &str, focus: bool) {
        let Some(id) = self.by_name(name) else {
            return self.reply(by, Notice::Error(format!("no session {name}")));
        };
        let Some(caller) = self.session(of).map(|s| s.name.clone()) else {
            return self.reply(by, Notice::Shown { id: id.0, result: Err(format!("no session {of} to show {name} beside")) });
        };
        if id != of
            && let Some(s) = self.session_mut(id).filter(|s| s.beside != Some(of))
        {
            s.beside = Some(of);
            self.list_changed();
        }
        let Some(window) = self.beside_window(of) else {
            return self.reply(by, Notice::Shown { id: id.0, result: Err(format!("no window shows {caller}")) });
        };
        let ticket = self.waiting.ask(Asked { by, window, id });
        self.reply(window, Notice::ShowBeside { name: name.to_owned(), focus, ticket: ticket.0 });
    }

    /// The one window's pane to show a session beside session `of`: the one that owns `of`
    /// when it is a window's, else of the windows' panes showing it the one typed into or given
    /// the keys last. A client drawing `of` in a terminal of its own has no panes.
    fn beside_window(&self, of: SessionId) -> Option<ClientId> {
        let showing = |k: &ClientId| self.clients.get(k).is_some_and(|c| c.session == Some(of) && c.feed != Feed::Bytes);
        let owner = self.session(of).and_then(|s| s.owner).filter(showing);
        owner.or_else(|| self.clients.iter().filter(|(k, _)| showing(k)).max_by_key(|(k, c)| (c.used_ms, **k)).map(|(k, _)| *k))
    }

    /// The window's pane `window` answered `ticket`: handed on to the client that asked, if
    /// it is still there. A ticket not this pane's (or from before an upgrade) is dropped.
    pub(super) fn shown(&mut self, window: ClientId, ticket: Ticket, result: Result<(), String>) {
        let Entry::Occupied(asked) = self.waiting.asked.entry(ticket) else { return };
        if asked.get().window == window {
            let asked = asked.remove();
            self.reply(asked.by, Notice::Shown { id: asked.id.0, result });
        }
    }

    /// `client` went: what it was asked to show is answered as not shown, and what it asked is
    /// no longer waited for.
    pub(super) fn unanswered(&mut self, client: ClientId) {
        let gone: Vec<Ticket> = self.waiting.asked.iter().filter(|(_, a)| a.window == client || a.by == client).map(|(t, _)| *t).collect();
        for ticket in gone {
            let asked = self.waiting.asked.remove(&ticket).expect("listed above");
            if asked.window == client {
                self.reply(asked.by, Notice::Shown { id: asked.id.0, result: Err("the window closed before it answered".into()) });
            }
        }
    }
}
