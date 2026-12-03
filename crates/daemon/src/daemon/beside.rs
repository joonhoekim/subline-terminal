//! A session shown beside another: one window's pane is told, and its answer handed on to the
//! client that asked.

use std::collections::HashMap;

use subline_terminal_proto::Notice;

use super::Daemon;

/// The windows told and not answered yet, by ticket. Tickets go on from the last an older self
/// gave: an answer to one of its own, sent late by a window that came back, matches none.
#[derive(Default)]
pub(super) struct Waiting {
    asked: HashMap<u64, Asked>,
    /// The last ticket given.
    tickets: u64,
}

impl Waiting {
    /// None waiting, the tickets going on after `last`.
    #[cfg(unix)]
    pub(super) fn after(last: u64) -> Self {
        Self { asked: HashMap::new(), tickets: last }
    }

    #[cfg(unix)]
    pub(super) fn last_ticket(&self) -> u64 {
        self.tickets
    }
}

struct Asked {
    /// The client that asked, the window's pane told, and the session to show.
    by: u64,
    window: u64,
    id: u64,
}

impl Daemon {
    /// Session `name` to be shown beside session `of`, as `by` asks: it is beside `of` from now
    /// on, and the window chosen is told; with none, `by` is told why at once.
    pub(super) fn show_beside(&mut self, by: u64, of: u64, name: &str, focus: bool) {
        let Some(id) = self.by_name(name) else {
            return self.reply(by, Notice::Error(format!("no session {name}")));
        };
        let Some(caller) = self.session(of).map(|s| s.name.clone()) else {
            return self.reply(by, Notice::Shown { id, result: Err(format!("no session {of} to show {name} beside")) });
        };
        if id != of
            && let Some(s) = self.session_mut(id).filter(|s| s.beside != Some(of))
        {
            s.beside = Some(of);
            self.list_changed();
        }
        let Some(window) = self.beside_window(of) else {
            return self.reply(by, Notice::Shown { id, result: Err(format!("no window shows {caller}")) });
        };
        let waiting = &mut self.waiting;
        waiting.tickets += 1;
        let ticket = waiting.tickets;
        waiting.asked.insert(ticket, Asked { by, window, id });
        self.reply(window, Notice::ShowBeside { name: name.to_owned(), focus, ticket });
    }

    /// The one window's pane to show a session beside session `of`: the one that owns `of`
    /// when it is a window's, else of the windows' panes showing it the one typed into or given
    /// the keys last. A client drawing `of` in a terminal of its own has no panes.
    fn beside_window(&self, of: u64) -> Option<u64> {
        let showing = |k: &u64| self.clients.get(k).is_some_and(|c| c.session == Some(of) && !c.bytes);
        let owner = self.session(of).and_then(|s| s.owner).filter(showing);
        owner.or_else(|| self.clients.iter().filter(|(k, _)| showing(k)).max_by_key(|(k, c)| (c.used_ms, **k)).map(|(k, _)| *k))
    }

    /// The window's pane `window` answered `ticket`: handed on to the client that asked, if
    /// it is still there. A ticket not this pane's (or from before an upgrade) is dropped.
    pub(super) fn shown(&mut self, window: u64, ticket: u64, result: Result<(), String>) {
        if !self.waiting.asked.get(&ticket).is_some_and(|a| a.window == window) {
            return;
        }
        let asked = self.waiting.asked.remove(&ticket).expect("looked up above");
        self.reply(asked.by, Notice::Shown { id: asked.id, result });
    }

    /// `client` went: what it was asked to show is answered as not shown, and what it asked is
    /// no longer waited for.
    pub(super) fn unanswered(&mut self, client: u64) {
        let gone: Vec<u64> = self.waiting.asked.iter().filter(|(_, a)| a.window == client || a.by == client).map(|(t, _)| *t).collect();
        for ticket in gone {
            let asked = self.waiting.asked.remove(&ticket).expect("listed above");
            if asked.window == client {
                self.reply(asked.by, Notice::Shown { id: asked.id, result: Err("the window closed before it answered".into()) });
            }
        }
    }
}
