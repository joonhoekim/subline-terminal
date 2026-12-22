//! A session shown beside another, and a window's layout asked for: one window's pane is told,
//! and its answer handed on to the client that asked.

use std::collections::{HashMap, hash_map::Entry};

use subline_terminal_proto::{
    Notice,
    layout::{Place, WindowLayout},
};

use super::Daemon;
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
    /// The client that asked, the window's pane told, and what it was told.
    by: ClientId,
    window: ClientId,
    what: Asking,
}

#[derive(Clone, Copy, PartialEq)]
enum Asking {
    /// Session `id` shown beside.
    Show(SessionId),
    /// The window's panes.
    Layout,
}

impl Asking {
    /// What the client that asked is told when the window goes before it answers.
    fn unanswered(self) -> Notice {
        let why = "the window closed before it answered".to_owned();
        match self {
            Self::Show(id) => Notice::Shown { id, result: Err(why) },
            Self::Layout => Notice::Layout(Err(why)),
        }
    }
}

impl Daemon {
    /// Session `id` to be shown beside session `of`, as `by` asks: it is listed under `of`
    /// from now on when it can be, and the window chosen is told; with none, `by` is told why
    /// at once.
    pub(super) fn show_beside(&mut self, by: ClientId, of: SessionId, id: SessionId, focus: bool, place: Option<Place>) {
        let Some(name) = self.session(id).map(|s| s.name.clone()) else { return };
        let Some(caller) = self.session(of).map(|s| s.name.clone()) else {
            return self.reply(by, Notice::Shown { id, result: Err(format!("no session {of} to show {name} beside")) });
        };
        if self.parent_if_it_can(id, of) {
            if let Some(s) = self.session_mut(id) {
                s.started_by_session = true;
            }
            self.list_changed();
        }
        let Some(window) = self.beside_window(of) else {
            return self.reply(by, Notice::Shown { id, result: Err(format!("no window shows {caller}")) });
        };
        let ticket = self.waiting.ask(Asked { by, window, what: Asking::Show(id) });
        self.reply(window, Notice::ShowBeside { name, focus, ticket, place });
    }

    /// The panes of the window that shows session `of`, as `by` asks: the window chosen as to
    /// show a session beside `of` is told what `told` makes (to tell them, or arrange them
    /// first); with none, `by` is told why at once.
    pub(super) fn ask_layout(&mut self, by: ClientId, of: SessionId, told: fn(Ticket) -> Notice) {
        let Some(name) = self.session(of).map(|s| s.name.clone()) else { return };
        let Some(window) = self.beside_window(of) else {
            return self.reply(by, Notice::Layout(Err(format!("no window shows {name}"))));
        };
        let ticket = self.waiting.ask(Asked { by, window, what: Asking::Layout });
        self.reply(window, told(ticket));
    }

    /// The one window's pane to show a session beside session `of`: the one that owns `of`
    /// when it is a window's, else of the windows' panes showing it the one typed into or given
    /// the keys last. A client drawing `of` in a terminal of its own has no panes.
    fn beside_window(&self, of: SessionId) -> Option<ClientId> {
        let owner = self.owner_client(of).filter(|(_, c)| !c.draws_bytes()).map(|(k, _)| k);
        owner.or_else(|| self.viewers(of).filter(|(_, c)| !c.draws_bytes()).max_by_key(|(k, c)| (c.used_ms, *k)).map(|(k, _)| k))
    }

    /// The window's pane `window` answered `ticket` as shown: handed on to the client that
    /// asked, if it is still there.
    pub(super) fn shown(&mut self, window: ClientId, ticket: Ticket, result: Result<(), String>) {
        if let Some(Asked { by, what: Asking::Show(id), .. }) = self.answered(window, ticket, |w| matches!(w, Asking::Show(_))) {
            self.reply(by, Notice::Shown { id, result });
        }
    }

    /// The window's pane `window` answered `ticket` with its panes: handed on to the client
    /// that asked, if it is still there.
    pub(super) fn laid_out(&mut self, window: ClientId, ticket: Ticket, result: Result<WindowLayout, String>) {
        if let Some(asked) = self.answered(window, ticket, |w| w == Asking::Layout) {
            self.reply(asked.by, Notice::Layout(result));
        }
    }

    /// What `ticket` asked, no longer waited for, when `window` was told it and `kind` takes
    /// it. A ticket not this pane's or not of this kind (or from before a hot restart) is
    /// dropped.
    fn answered(&mut self, window: ClientId, ticket: Ticket, kind: impl Fn(Asking) -> bool) -> Option<Asked> {
        let Entry::Occupied(asked) = self.waiting.asked.entry(ticket) else { return None };
        (asked.get().window == window && kind(asked.get().what)).then(|| asked.remove())
    }

    /// `client` went: what it was asked to show is answered as not shown, and what it asked is
    /// no longer waited for.
    pub(super) fn unanswered(&mut self, client: ClientId) {
        let gone: Vec<Ticket> = self.waiting.asked.iter().filter(|(_, a)| a.window == client || a.by == client).map(|(t, _)| *t).collect();
        for ticket in gone {
            let asked = self.waiting.asked.remove(&ticket).expect("listed above");
            if asked.window == client {
                self.reply(asked.by, asked.what.unanswered());
            }
        }
    }
}
