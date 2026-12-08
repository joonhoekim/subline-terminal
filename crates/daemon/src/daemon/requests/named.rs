//! Requests that name a session, by its name or its number: started, shown, and done to
//! without showing it.

use std::path::{Path, PathBuf};

use subline_terminal_proto::{Act, Activity, Notice, Size};

use super::super::{Daemon, Feed};
use crate::{
    ids::{ClientId, SessionId},
    screen,
    sync::locked,
    text,
};

impl Daemon {
    /// A new session of `program` (else the shell) in the client's environment, which it then
    /// shows.
    pub(super) fn start(&mut self, client: ClientId, name: String, size: Size, cwd: Option<PathBuf>, program: Option<&[String]>, feed: Feed) {
        let env = self.clients.get(&client).and_then(|c| c.env.clone());
        match self.spawn(name, size, cwd, env.as_deref(), program) {
            Ok(id) => self.attach(client, id, size, feed),
            Err(err) => {
                let what = program.map_or("a shell", |p| p[0].as_str());
                self.reply(client, Notice::Error(format!("could not start {what}: {err}")));
            }
        }
    }

    /// A new session of `command`, named as asked or after the program.
    pub(super) fn run(&mut self, client: ClientId, name: Option<String>, size: Size, cwd: Option<PathBuf>, command: Vec<String>) {
        let program = command
            .first()
            .and_then(|p| if cfg!(windows) { Path::new(p).file_stem() } else { Path::new(p).file_name() })
            .map(|n| n.to_string_lossy().into_owned());
        let name = self.free_name(name.as_deref().or(program.as_deref()));
        match command.is_empty() {
            true => self.reply(client, Notice::Error("nothing to run".into())),
            false => self.start(client, name, size, cwd, Some(&command), Feed::Screens),
        }
    }

    /// The client shows session `name` as bytes; with a folder given, a session not there is
    /// made in it.
    pub(super) fn attach_bytes(&mut self, client: ClientId, name: String, size: Size, cwd: Option<PathBuf>) {
        match (self.by_name(&name), cwd) {
            (Some(id), _) => self.attach(client, id, size, Feed::Bytes),
            (None, Some(cwd)) => {
                let name = self.free_name(Some(&name));
                self.start(client, name, size, Some(cwd), None, Feed::Bytes);
            }
            (None, None) => self.no_session(client, &name),
        }
    }

    pub(super) fn send(&self, client: ClientId, name: &str, bytes: Vec<u8>) {
        match self.named(name) {
            Some(s) if s.program.running() => s.program.write(bytes),
            _ => self.reply(client, Notice::Error(format!("no running session {name}"))),
        }
    }

    pub(super) fn rename_named(&mut self, client: ClientId, from: &str, to: &str) {
        let to = to.trim().to_owned();
        if to.is_empty() || self.by_name(&to).is_some() {
            self.reply(client, Notice::Error(format!("the name {to:?} is taken or empty")));
        } else if let Some(id) = self.by_name(from) {
            self.rename(id, to);
        } else {
            self.no_session(client, from);
        }
    }

    /// Session `id` named `to`, a name no other session has.
    fn rename(&mut self, id: SessionId, to: String) {
        let Some(s) = self.session_mut(id) else { return };
        let from = std::mem::replace(&mut s.name, to.clone());
        self.layouts.renamed(&from, &to);
        self.tell_attached(id, Notice::Attached { name: to });
        self.list_changed();
    }

    pub(super) fn history_of(&self, client: ClientId, name: &str) {
        match self.named(name) {
            Some(s) => self.reply(client, Notice::History(text::history(&s.program.term.lock(), text::Lines::Rows))),
            None => self.no_session(client, name),
        }
    }

    pub(super) fn command_output_of(&self, client: ClientId, name: &str, below: usize) {
        match self.named(name) {
            Some(s) => self.reply(client, Notice::CommandOutput(text::output_of(&s.program.term.lock(), below))),
            None => self.no_session(client, name),
        }
    }

    pub(super) fn peek(&self, client: ClientId, name: String, offset: usize, rows: usize) {
        let screen = self.named(&name).map(|s| screen::peek(&s.program.term.lock(), offset, rows, &locked(&s.program.pictures)));
        self.reply(client, Notice::Peek { name, screen });
    }

    /// What the program of session `id` is doing, said for it by another (a hook).
    pub(super) fn set_status(&mut self, client: ClientId, id: SessionId, status: Option<(Activity, String)>) {
        match self.session_mut(id) {
            Some(s) if s.program.running() => {
                s.program.tell(status);
                self.list_changed();
            }
            _ => self.reply(client, Notice::Error(format!("no running session {id}"))),
        }
    }

    /// The last lines the program of session `id` has to show, said for it by another.
    pub(super) fn say(&mut self, client: ClientId, id: SessionId, lines: Vec<String>) {
        match self.session_mut(id) {
            Some(s) if s.program.running() => {
                s.program.say(lines);
                self.list_changed();
            }
            _ => self.reply(client, Notice::Error(format!("no running session {id}"))),
        }
    }

    pub(super) fn move_in_list(&mut self, client: ClientId, id: SessionId, before: Option<SessionId>) {
        if self.move_session(id, before) {
            self.list_changed();
        } else {
            self.reply(client, Notice::Error(format!("no session {id} to move there")));
        }
    }

    /// Session `id` running `command` (none: the shell) in place of its program, in `cwd` if
    /// given; `client` is told when it could not start.
    pub(super) fn respawn_for(&mut self, client: ClientId, id: SessionId, command: &[String], cwd: Option<PathBuf>) {
        let program = (!command.is_empty()).then_some(command);
        if let Err(err) = self.respawn(client, id, program, cwd) {
            let what = program.map_or("a shell", |p| p[0].as_str());
            let name = self.session(id).map(|s| s.name.clone()).unwrap_or_default();
            self.reply(client, Notice::Error(format!("could not start {what} in {name}: {err}")));
        }
    }

    /// Something done to the session numbered `id`, whatever it is named now.
    pub(super) fn of_session(&mut self, client: ClientId, id: SessionId, act: Act) {
        let Some(s) = self.session(id) else {
            return self.reply(client, Notice::Error(format!("no session numbered {id}")));
        };
        match act {
            Act::Respawn { command, cwd } => self.respawn_for(client, id, &command, cwd),
            Act::Send(bytes) if s.program.running() => s.program.write(bytes),
            Act::Send(_) => self.reply(client, Notice::Error(format!("session {id} has ended"))),
            Act::Kill => {
                self.kill(id);
                self.list_changed();
            }
            Act::Rename { to } => {
                let to = to.trim();
                if to.is_empty() {
                    self.reply(client, Notice::Error("an empty name".into()));
                } else if !named_after(&s.name, to) {
                    let to = self.free_name(Some(to));
                    self.rename(id, to);
                }
            }
            Act::Clipboard(text) => self.tell_owner(id, Notice::Clipboard(text)),
        }
    }
}

/// Whether `name` is `to`, or `to` made free (`to-1`, `to-2`, …): renamed to `to` again, it stays.
fn named_after(name: &str, to: &str) -> bool {
    let number = name.strip_prefix(to).and_then(|rest| rest.strip_prefix('-'));
    name == to || number.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}
