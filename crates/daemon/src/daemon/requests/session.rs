//! Requests that give the client a session to show (a new one, or one drawn as bytes), and
//! those about a session by its name or its number, whether the client shows it or not.

use std::path::{Path, PathBuf};

use subline_terminal_proto::{Act, MessageKind, Notice, Size, Target};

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
    fn start(&mut self, client: ClientId, name: String, size: Size, cwd: Option<PathBuf>, program: Option<&[String]>, feed: Feed) {
        let env = self.clients.get(&client).and_then(|c| c.env.clone());
        match self.spawn(name, size, cwd, env.as_deref(), program) {
            Ok(id) => self.attach(client, id, size, feed),
            Err(err) => {
                let what = program.map_or("a shell", |p| p[0].as_str());
                self.reply(client, Notice::Error(format!("could not start {what}: {err}")));
            }
        }
    }

    /// A new session of `command` (none: the shell), named as asked, else after the program.
    pub(super) fn new_session(&mut self, client: ClientId, name: Option<String>, size: Size, cwd: Option<PathBuf>, command: Vec<String>) {
        let program = command
            .first()
            .and_then(|p| if cfg!(windows) { Path::new(p).file_stem() } else { Path::new(p).file_name() })
            .map(|n| n.to_string_lossy().into_owned());
        let name = self.free_name(name.as_deref().or(program.as_deref()));
        self.start(client, name, size, cwd, (!command.is_empty()).then_some(&command), Feed::Screens);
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

    /// `act` done to the session `target` names, whatever shows it.
    pub(super) fn act(&mut self, client: ClientId, target: Target, act: Act) {
        let found = match &target {
            Target::Name(name) => self.by_name(name),
            Target::Id(id) => self.session(*id).map(|s| s.id),
        };
        let Some(id) = found else {
            return match (target, act) {
                (Target::Name(name), Act::Peek { .. }) => self.reply(client, Notice::Peek { name, screen: None }),
                (target, _) => self.no_session(client, target),
            };
        };
        let running = self.session(id).is_some_and(|s| s.program.running());
        match act {
            Act::Send { .. } | Act::SetStatus(_) | Act::Say(_) if !running => self.reply(client, Notice::Error(format!("session {target} has ended"))),
            Act::Send { bytes, from } => {
                if let Some(s) = self.session(id) {
                    s.program.write(bytes);
                }
                if let Some(from) = from {
                    self.passed(from, id, MessageKind::Typed);
                }
            }
            Act::Read { by } => self.passed(id, by, MessageKind::Read),
            Act::SetStatus(status) => {
                if let Some(s) = self.session_mut(id) {
                    s.program.tell(status);
                }
                self.list_changed();
            }
            Act::Say(lines) => {
                if let Some(s) = self.session_mut(id) {
                    s.program.say(lines);
                }
                self.list_changed();
            }
            Act::Kill => {
                self.kill(id);
                self.list_changed();
            }
            Act::Rename { to, numbered } => self.rename_to(client, id, to.trim(), numbered),
            Act::Respawn { command, cwd } => self.respawn_for(client, id, &command, cwd),
            Act::Clipboard(text) => self.tell_owner(id, Notice::Clipboard(text)),
            Act::Peek { offset, rows } => self.peek(client, id, offset, rows.max(1) as usize),
            Act::History => {
                if let Some(s) = self.session(id) {
                    self.reply(client, Notice::History(text::history(&s.program.term.lock(), text::Lines::Rows)));
                }
            }
            Act::CommandOutput { below } => {
                if let Some(s) = self.session(id) {
                    self.reply(client, Notice::CommandOutput(text::output_of(&s.program.term.lock(), below)));
                }
            }
            Act::Move { before } => self.move_in_list(client, id, before),
            Act::ShowBeside { of, focus } => self.show_beside(client, of, id, focus),
            Act::SetParent(parent) => match self.set_parent(id, parent) {
                Ok(true) => self.list_changed(),
                Ok(false) => {}
                Err(why) => self.reply(client, Notice::Error(format!("session {target} cannot be listed there: {why}"))),
            },
            Act::Fold(folded) => {
                if self.fold(id, folded) {
                    self.list_changed();
                }
            }
        }
    }

    /// Something passed from session `from` to session `to`, two sessions there are: the windows
    /// that show `to` are told, by the name of `from`.
    fn passed(&self, from: SessionId, to: SessionId, kind: MessageKind) {
        if from != to
            && self.session(to).is_some()
            && let Some(from) = self.session(from)
        {
            self.tell_attached(to, Notice::Message { from: from.name.clone(), kind });
        }
    }

    /// Session `id` named `to`: refused when the name is empty or, unless `numbered`, another's;
    /// numbered, it takes the first of `to`, `to-1`, `to-2`… that is free, and stays as it is when
    /// it has one of those already.
    fn rename_to(&mut self, client: ClientId, id: SessionId, to: &str, numbered: bool) {
        let Some(name) = self.session(id).map(|s| s.name.clone()) else { return };
        if to.is_empty() || (!numbered && self.by_name(to).is_some()) {
            self.reply(client, Notice::Error(format!("the name {to:?} is taken or empty")));
        } else if !numbered {
            self.rename(id, to.to_owned());
        } else if !named_after(&name, to) {
            let to = self.free_name(Some(to));
            self.rename(id, to);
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

    fn peek(&self, client: ClientId, id: SessionId, offset: usize, rows: usize) {
        let Some(s) = self.session(id) else { return };
        let screen = screen::peek(&s.program.term.lock(), offset, rows, &locked(&s.program.pictures));
        self.reply(client, Notice::Peek { name: s.name.clone(), screen: Some(screen) });
    }

    fn move_in_list(&mut self, client: ClientId, id: SessionId, before: Option<SessionId>) {
        if self.move_session(id, before) {
            self.list_changed();
        } else {
            self.reply(client, Notice::Error(format!("no session {id} to move there")));
        }
    }

    /// Session `id` running `command` (none: the shell) in place of its program, in `cwd` if
    /// given; `client` is told when it could not start.
    fn respawn_for(&mut self, client: ClientId, id: SessionId, command: &[String], cwd: Option<PathBuf>) {
        let program = (!command.is_empty()).then_some(command);
        if let Err(err) = self.respawn(client, id, program, cwd) {
            let what = program.map_or("a shell", |p| p[0].as_str());
            let name = self.session(id).map(|s| s.name.clone()).unwrap_or_default();
            self.reply(client, Notice::Error(format!("could not start {what} in {name}: {err}")));
        }
    }
}

/// Whether `name` is `to`, or `to` made free (`to-1`, `to-2`, …): renamed to `to` again, it stays.
fn named_after(name: &str, to: &str) -> bool {
    let number = name.strip_prefix(to).and_then(|rest| rest.strip_prefix('-'));
    name == to || number.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}
