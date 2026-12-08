//! Requests about the session the client shows.

use subline_terminal_proto::{self as proto, Notice, Size};

use super::super::Daemon;
use crate::{answers, ids::ClientId, session::now_ms, sync::locked, text};

impl Daemon {
    /// What was typed: the client used its session, whose program reads it.
    pub(super) fn input(&mut self, client: ClientId, bytes: Vec<u8>) {
        if let Some(c) = self.clients.get_mut(&client) {
            c.used_ms = now_ms();
        }
        let Some(id) = self.current(client) else { return };
        self.own(client, id);
        if let Some(s) = self.session(id) {
            s.program.write(bytes);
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
    }

    pub(super) fn find(&self, client: ClientId, query: &str) {
        let lines = self.counts(client);
        let found = self.current_session(client).map(|s| text::find(&s.program.term.lock(), query, lines));
        self.reply(client, Notice::Found(found.unwrap_or_default()));
    }

    pub(super) fn history(&self, client: ClientId) {
        let lines = self.counts(client);
        let found = self.current_session(client).map(|s| text::history(&s.program.term.lock(), lines));
        self.reply(client, Notice::History(found.unwrap_or_default()));
    }

    pub(super) fn prompts(&self, client: ClientId) {
        let lines = self.counts(client);
        let found = self.current_session(client).map(|s| text::prompts(&s.program.term.lock(), lines));
        self.reply(client, Notice::Prompts(found.unwrap_or_default()));
    }

    pub(super) fn text_rows(&self, client: ClientId, top: usize, bottom: usize) {
        let rows = self.current_session(client).map(|s| text::rows(&s.program.term.lock(), top, bottom));
        self.reply(client, Notice::TextRows(rows.unwrap_or_default()));
    }

    pub(super) fn command_output(&self, client: ClientId, below: usize) {
        let lines = self.counts(client);
        let text = self.current_session(client).map(|s| {
            let term = s.program.term.lock();
            text::command_output(&term, text::row_below(&term, below, lines))
        });
        self.reply(client, Notice::CommandOutput(text.unwrap_or_default()));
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
