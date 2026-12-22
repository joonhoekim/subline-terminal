//! Requests about the session the client shows.

use subline_terminal_proto::{self as proto, Notice, Size};

use super::super::Daemon;
use crate::{answers, find, ids::ClientId, session::now_ms, sync::locked, text};

impl Daemon {
    /// What was typed: the client used its session, whose program reads it.
    pub(super) fn input(&mut self, client: ClientId, bytes: Vec<u8>) {
        if let Some(c) = self.clients.get_mut(&client) {
            c.used_ms = now_ms();
        }
        let Some(id) = self.current(client) else { return };
        self.own(client, id);
        let mut read = false;
        if let Some(s) = self.session_mut(id) {
            s.typed(client, bytes, true);
            read = s.returning.read();
        }
        if read {
            self.show_each(self.viewers(id).map(|(k, _)| k).collect());
        }
    }

    /// The client's size; its session takes it unless another window owns the session, whose
    /// size stays until this one is used. The other windows showing the session are shown it
    /// at its new size: its program may draw nothing when told.
    pub(super) fn resized(&mut self, client: ClientId, size: Size) {
        if let Some(c) = self.clients.get_mut(&client) {
            c.size = Some(size);
        }
        let own = self.current_session(client).filter(|s| s.owner.is_none_or(|o| o == client)).map(|s| s.id);
        if let Some(id) = own {
            self.resize(id, size);
            self.show_others(client, id);
        }
        self.show(client);
    }

    pub(super) fn scroll(&mut self, client: ClientId, offset: usize, above: usize) {
        if let Some(c) = self.clients.get_mut(&client) {
            c.view.scroll_to(offset, above);
        }
        self.show(client);
    }

    pub(super) fn unwrap(&mut self, client: ClientId, on: bool) {
        if let Some(c) = self.clients.get_mut(&client) {
            c.view.unwrap(on);
        }
        self.show(client);
    }

    pub(super) fn detach(&mut self, client: ClientId) {
        self.leave(client);
        if let Some(c) = self.clients.get_mut(&client) {
            c.session = None;
        }
        self.list_changed();
    }

    /// The client's window has the keys or lost them: with them it used its session, whose
    /// program hears of the change if it asked to.
    pub(super) fn focus(&mut self, client: ClientId, focused: bool) {
        self.away();
        if let Some(c) = self.clients.get_mut(&client) {
            c.focused = focused;
            if focused {
                c.used_ms = now_ms();
            }
        }
        let Some(id) = self.current(client) else { return };
        if focused {
            self.own(client, id);
            self.list_changed();
        }
        self.refocus(id, None);
        // Nothing the program does shows where the new begins.
        if focused && self.session(id).is_some_and(|s| s.returning.is_back()) {
            self.show_each(self.viewers(id).map(|(k, _)| k).collect());
        }
        self.may_be_away();
    }

    pub(super) fn find(&self, client: ClientId, query: &str, by: proto::FindBy) {
        self.reply(client, Notice::Found(self.read_term(client, |t, lines| find::find(t, query, by, lines))));
    }

    pub(super) fn history(&self, client: ClientId) {
        self.reply(client, Notice::History(self.read_term(client, text::history)));
    }

    pub(super) fn prompts(&self, client: ClientId) {
        self.reply(client, Notice::Prompts(self.read_term(client, text::prompts)));
    }

    pub(super) fn text_rows(&self, client: ClientId, top: usize, bottom: usize) {
        self.reply(client, Notice::TextRows(self.read_term(client, |t, _| text::rows(t, top, bottom))));
    }

    pub(super) fn command_output(&self, client: ClientId, below: usize) {
        self.reply(client, Notice::CommandOutput(self.read_term(client, |t, lines| text::command_output(t, text::row_below(t, below, lines)))));
    }

    /// A picture's pixels; an empty picture when the session has none of that id.
    pub(super) fn image(&self, client: ClientId, id: u32) {
        let pictures = self.current_session(client).map(|s| locked(&s.program.pictures));
        let notice = match pictures.as_ref().and_then(|p| p.get(id)) {
            Some(p) => Notice::Image { id, version: p.version, width: p.width, height: p.height, rgba: p.rgba.clone() },
            None => Notice::Image { id, version: 0, width: 0, height: 0, rgba: Vec::new() },
        };
        drop(pictures);
        self.reply(client, notice);
    }

    pub(super) fn cwd(&self, client: ClientId) {
        let cwd = self.current_session(client).and_then(|s| s.folder());
        self.reply(client, Notice::Cwd(cwd));
    }

    /// The window's colours, for programs that ask; one that asked to hear the scheme change
    /// (2031) is told when dark turns light or back.
    pub(super) fn colors(&mut self, client: ClientId, colors: proto::Colors) {
        let Some(id) = self.current(client) else { return };
        let answers = self.answers(id);
        let Some(s) = self.session_mut(id) else { return };
        let was = s.colors.dark();
        s.colors = colors;
        if was != colors.dark() && s.program.kept.scheme && answers {
            s.program.write(answers::scheme(colors.dark()).into_bytes());
        }
    }
}
