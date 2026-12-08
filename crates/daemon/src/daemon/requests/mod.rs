//! A client's requests, each handed to what does it: about the session the client shows
//! (`attached`), about a session it names (`named`), about the daemon and all of them (`list`).

mod attached;
mod list;
mod named;

use subline_terminal_proto::{Notice, Request};

use super::{Daemon, Feed};
use crate::{
    ids::{ClientId, SessionId, Ticket},
    session::Session,
};

impl Daemon {
    pub(crate) fn handle(&mut self, client: ClientId, request: Request) {
        match request {
            Request::Hello { .. } => self.hello(client),
            Request::List => self.reply(client, Notice::Sessions(self.list())),
            Request::Subscribe => self.subscribe(client),
            Request::Environment(vars) => self.environment(client, &vars),
            Request::RedrawPrompts => self.redraw_prompts(client),
            Request::KeepLayouts(batch) => self.keep_layouts(batch),
            Request::TakeLayouts => self.take_layouts(client),
            Request::Upgrade { program } => self.upgrade_to(client, program),

            Request::New { name, size, cwd } => {
                let name = self.free_name(name.as_deref());
                self.start(client, name, size, cwd, None, Feed::Screens);
            }
            Request::Run { name, size, cwd, command } => self.run(client, name, size, cwd, command),
            Request::Attach { name, size } => match self.by_name(&name) {
                Some(id) => self.attach(client, id, size, Feed::Screens),
                None => self.no_session(client, &name),
            },
            Request::AttachBytes { name, size, cwd } => self.attach_bytes(client, name, size, cwd),
            Request::Send { name, bytes } => self.send(client, &name, bytes),
            Request::Kill { name } => match self.by_name(&name) {
                Some(id) => {
                    self.kill(id);
                    self.list_changed();
                }
                None => self.no_session(client, &name),
            },
            Request::Rename { from, to } => self.rename_named(client, &from, &to),
            Request::HistoryOf { name } => self.history_of(client, &name),
            Request::CommandOutputOf { name, below } => self.command_output_of(client, &name, below),
            Request::Peek { name, offset, rows } => self.peek(client, name, offset, rows.max(1) as usize),
            Request::Respawn { name, command } => match self.by_name(&name) {
                Some(id) => self.respawn_for(client, id, &command, None),
                None => self.no_session(client, &name),
            },
            Request::SetStatus { id, status } => self.set_status(client, SessionId(id), status),
            Request::Say { id, lines } => self.say(client, SessionId(id), lines),
            Request::Move { id, before } => self.move_in_list(client, SessionId(id), before.map(SessionId)),
            Request::OfSession { id, act } => self.of_session(client, SessionId(id), act),
            Request::ShowBeside { of, name, focus } => self.show_beside(client, SessionId(of), &name, focus),
            Request::Shown { ticket, result } => self.shown(client, Ticket(ticket), result),

            Request::Input(bytes) => self.input(client, bytes),
            Request::Resize(size) => self.resized(client, size),
            Request::Scroll { offset, above } => self.scroll(client, offset, above as usize),
            Request::Unwrap(on) => self.unwrap(client, on),
            Request::Detach => self.detach(client),
            Request::Focus(focused) => self.focus(client, focused),
            Request::Find { query } => self.find(client, &query),
            Request::History => self.history(client),
            Request::Prompts => self.prompts(client),
            Request::TextRows { top, bottom } => self.text_rows(client, top, bottom),
            Request::CommandOutput { below } => self.command_output(client, below),
            Request::Image { id } => self.image(client, id),
            Request::Cwd => self.cwd(client),
            Request::Colors(colors) => self.colors(client, colors),
            Request::ClearHistory => {
                if let Some(id) = self.current(client) {
                    self.clear_history(id);
                }
            }
        }
    }

    pub(super) fn reply(&self, client: ClientId, notice: Notice) {
        if let Some(c) = self.clients.get(&client) {
            let _ = c.out.send(notice);
        }
    }

    fn no_session(&self, client: ClientId, name: &str) {
        self.reply(client, Notice::Error(format!("no session {name}")));
    }

    /// The session the client shows.
    fn current(&self, client: ClientId) -> Option<SessionId> {
        self.clients.get(&client).and_then(|c| c.session)
    }

    fn current_session(&self, client: ClientId) -> Option<&Session> {
        self.current(client).and_then(|id| self.session(id))
    }
}
