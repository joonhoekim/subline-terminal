//! A client's requests, each handed to what does it: about the daemon and all its sessions
//! (`list`), about the session the client shows (`attached`), about a session whether it shows
//! it or not (`session`).

mod attached;
mod list;
mod session;

use subline_terminal_proto::{Notice, Request};

use super::{Daemon, Feed};
use crate::{
    ids::{ClientId, SessionId},
    session::Session,
};

impl Daemon {
    pub(crate) fn handle(&mut self, client: ClientId, request: Request) {
        match request {
            Request::Hello { .. } => self.hello(client),
            Request::HotRestart { program } => self.hot_restart_into(client, program),

            Request::Environment(vars) => self.environment(client, &vars),
            Request::List => {
                self.look_at_agents();
                self.reply(client, Notice::Sessions(self.list()));
            }
            Request::Subscribe => self.subscribe(client),
            Request::Events => self.take_events(client),
            Request::RedrawPrompts => self.redraw_prompts(client),
            Request::KeepLayouts(batch) => self.keep_layouts(batch),
            Request::TakeLayouts => self.take_layouts(client),
            Request::Shown { ticket, result } => self.shown(client, ticket, result),
            Request::Layout { ticket, result } => self.laid_out(client, ticket, result),

            Request::New { name, size, cwd, command } => self.new_session(client, name, size, cwd, command),
            Request::Make { name, size, cwd, command } => self.make_session(client, name, size, cwd, command),
            Request::Attach { name, size } => match self.by_name(&name) {
                Some(id) => self.attach(client, id, size, Feed::Screens),
                None => self.no_session(client, &name),
            },
            Request::AttachBytes { name, size, cwd } => self.attach_bytes(client, name, size, cwd),
            Request::Detach => self.detach(client),
            Request::Input(bytes) => self.input(client, bytes),
            Request::Resize(size) => self.resized(client, size),
            Request::Scroll { offset, above } => self.scroll(client, offset, above as usize),
            Request::Unwrap(on) => self.unwrap(client, on),
            Request::Focus(focused) => self.focus(client, focused),
            Request::Colors(colors) => self.colors(client, colors),
            Request::Find { query, by } => self.find(client, &query, by),
            Request::Prompts => self.prompts(client),
            Request::History => self.history(client),
            Request::CommandOutput { below } => self.command_output(client, below),
            Request::TextRows { top, bottom } => self.text_rows(client, top, bottom),
            Request::Image { id } => self.image(client, id),
            Request::Cwd => self.cwd(client),
            Request::ClearHistory => {
                if let Some(id) = self.current(client) {
                    self.clear_history(id);
                }
            }

            Request::Session(target, act) => self.act(client, target, act),
            Request::Lock { name, token, session, pid, command } => self.lock(client, name, token, session, pid, command),
            Request::Locks => self.list_locks(client),
            Request::Permission { asked, for_ms, again } => self.permission(client, asked, for_ms, again),
            Request::Permissions { watch } => self.list_permissions(client, watch),
            Request::Answer { id, decision, from } => self.answer_permission(client, id, decision, from),
            Request::PermissionsOver { session, only } => self.agent_went_on(session, only),
            Request::Notifies => self.notifies(client),
            Request::Push { title, text, from } => self.push(client, &title, &text, from),
            Request::Present(presence) => self.present(client, presence),
            Request::Visible(on) => self.visible(client, on),
            Request::Raise { id, token } => self.raise(client, id, token),
            Request::Window(token) => self.of_window(client, token),
            Request::Windows => self.reply(client, Notice::Windows(self.list_windows())),
            Request::RaiseWindow { number, token } => self.raise_window(client, number, token),
            Request::Alive => self.reply(client, Notice::Alive),
        }
    }

    pub(super) fn reply(&self, client: ClientId, notice: Notice) {
        if let Some(c) = self.clients.get(&client) {
            let _ = c.out.send(notice);
        }
    }

    pub(super) fn no_session(&self, client: ClientId, which: impl std::fmt::Display) {
        self.reply(client, Notice::Error(format!("no session {which}")));
    }

    /// The session the client shows.
    fn current(&self, client: ClientId) -> Option<SessionId> {
        self.clients.get(&client).and_then(|c| c.session)
    }

    fn current_session(&self, client: ClientId) -> Option<&Session> {
        self.current(client).and_then(|id| self.session(id))
    }
}
