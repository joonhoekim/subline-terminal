//! Requests that give the client a session to show (a new one, or one drawn as bytes), and
//! those about a session by its name or its number, whether the client shows it or not.

use std::path::PathBuf;

use subline_terminal_proto::{self as proto, Act, MessageKind, Notice, Size, Target};

use super::super::{Daemon, Feed};
use crate::{
    draft::Typed,
    ids::{ClientId, SessionId},
    program::named,
    screen,
    sync::locked,
    text,
};

impl Daemon {
    /// A new session of `program` (else the shell) in the client's environment, which it then
    /// shows.
    fn start(&mut self, client: ClientId, name: String, size: Size, cwd: Option<PathBuf>, program: Option<&[String]>, feed: Feed) {
        let env = self.env_of(client);
        match self.spawn(name, size, cwd, env.as_deref(), program) {
            Ok(id) => self.attach(client, id, size, feed),
            Err(err) => self.reply(client, Notice::Error(format!("could not start {}: {err}", what(program)))),
        }
    }

    /// A new session of `command` (none: the shell), named as asked, else after the program.
    pub(super) fn new_session(&mut self, client: ClientId, name: Option<String>, size: Size, cwd: Option<PathBuf>, command: Vec<String>) {
        let program = named(&command);
        let name = self.free_name(name.as_deref().or(program.as_deref()));
        self.start(client, name, size, cwd, (!command.is_empty()).then_some(&command), Feed::Screens);
    }

    /// As [`Self::new_session`], and nobody shows it: a program that ends at once was not seen
    /// to end by the client that had it started.
    pub(super) fn make_session(&mut self, client: ClientId, name: Option<String>, size: Size, cwd: Option<PathBuf>, command: Vec<String>) {
        let name = self.free_name(name.as_deref().or(named(&command).as_deref()));
        let program = (!command.is_empty()).then_some(&command[..]);
        let env = self.env_of(client);
        match self.spawn(name.clone(), size, cwd, env.as_deref(), program) {
            Ok(id) => {
                self.reply(client, Notice::Made { id, name });
                self.list_changed();
            }
            Err(err) => self.reply(client, Notice::Error(format!("could not start {}: {err}", what(program)))),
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
            Act::Send { .. } | Act::Paste { .. } | Act::Hold { .. } | Act::SetStatus(_) | Act::Say(_) if !running => {
                self.reply(client, Notice::Error(format!("session {target} has ended")))
            }
            Act::Send { bytes, from } => self.send_to(client, id, bytes, Typed::Keys, from),
            Act::Paste { bytes, from } => self.send_to(client, id, bytes, Typed::Text, from),
            Act::Read { by } => self.passed(id, by, MessageKind::Read),
            Act::SetStatus(status) => self.set_status(client, id, status),
            Act::Say(lines) => self.say(id, lines),
            Act::Kill => self.kill_listed(id),
            Act::Rename { to, numbered } => self.rename_to(client, id, to.trim(), numbered),
            Act::Respawn { command, cwd } => self.respawn_for(client, id, &command, cwd),
            Act::Clipboard(text) => self.tell_owner(id, Notice::Clipboard(text)),
            Act::Peek { offset, rows } => self.peek(client, id, offset, rows.max(1) as usize),
            Act::History => self.history_of(client, id),
            Act::CommandOutput { below } => self.output_of(client, id, below),
            Act::Move { before } => self.move_in_list(client, id, before),
            Act::ShowBeside { of, focus, place } => self.show_beside(client, of, id, focus, place),
            Act::SetParent(parent) => self.list_under(client, id, &target, parent),
            Act::Layout => self.ask_layout(client, id, |ticket| Notice::TellLayout { ticket }),
            Act::Arrange => self.ask_layout(client, id, |ticket| Notice::Arrange { ticket }),
            Act::Fold(folded) => self.fold_listed(id, folded),
            Act::Hold { unless_draft } => self.hold(client, id, unless_draft),
            Act::Reset => {
                if let Some(s) = self.session_mut(id) {
                    s.program.reset_modes();
                }
                self.show_from_the_bottom(id);
            }
            Act::Mute(muted) => self.mute(id, muted),
            Act::Release => {
                if let Some(s) = self.session_mut(id) {
                    s.released(client);
                }
            }
        }
    }

    /// Bytes for session `id`'s program to read, as if typed; typed from session `from`, the
    /// windows showing `id` are told.
    fn send_to(&mut self, client: ClientId, id: SessionId, bytes: Vec<u8>, how: Typed, from: Option<SessionId>) {
        if let Some(s) = self.session_mut(id) {
            s.typed(client, bytes, how);
        }
        if let Some(from) = from {
            self.passed(from, id, MessageKind::Typed);
        }
    }

    /// Session `id` held by `client`, and told whether it is.
    fn hold(&mut self, client: ClientId, id: SessionId, unless_draft: bool) {
        let Some(s) = self.session_mut(id) else { return };
        let draft = s.program.draft.any();
        let taken = !(unless_draft && draft) && s.held(client);
        self.reply(client, Notice::Held { taken, draft });
    }

    /// What session `id`'s program says it is doing through `client`, in the list.
    fn set_status(&mut self, client: ClientId, id: SessionId, told: proto::Told) {
        let pid = self.clients.get(&client).and_then(|c| c.pid);
        if let Some(s) = self.session_mut(id) {
            s.told(told, pid);
        }
        self.list_changed();
    }

    /// The last lines session `id`'s program says it has to show, in the list.
    fn say(&mut self, id: SessionId, lines: Vec<String>) {
        if let Some(s) = self.session_mut(id) {
            s.program.say(lines);
        }
        self.list_changed();
    }

    /// Session `id` ended and gone from the list.
    fn kill_listed(&mut self, id: SessionId) {
        self.kill(id);
        self.list_changed();
    }

    /// The commands typed at session `id`'s prompts, to `client`.
    fn history_of(&self, client: ClientId, id: SessionId) {
        if let Some(s) = self.session(id) {
            self.reply(client, Notice::History(text::history(&s.program.term.lock(), text::Lines::Rows)));
        }
    }

    /// The output of the command whose prompt is row `below` up from the bottom of session `id`,
    /// to `client`.
    fn output_of(&self, client: ClientId, id: SessionId, below: usize) {
        if let Some(s) = self.session(id) {
            self.reply(client, Notice::CommandOutput(text::output_of(&s.program.term.lock(), below)));
        }
    }

    /// Session `id` (`target`, as asked) listed under `parent`, else at the top; `client` is
    /// told why when it cannot be.
    fn list_under(&mut self, client: ClientId, id: SessionId, target: &Target, parent: Option<SessionId>) {
        let window = self.clients.get(&client).is_some_and(|c| c.notifies);
        let set = self.set_parent(id, parent);
        if set.is_ok()
            && let Some(s) = self.session_mut(id)
        {
            // Moved in a window, a session stays whose it was, until it is taken to the top.
            s.started_by_session = parent.is_some() && (s.started_by_session || !window);
        }
        match set {
            Ok(true) => self.list_changed(),
            Ok(false) => {}
            Err(why) => self.reply(client, Notice::Error(format!("session {target} cannot be listed there: {why}"))),
        }
    }

    /// Session `id`'s descendants hidden in the lists, or shown.
    fn fold_listed(&mut self, id: SessionId, folded: bool) {
        if self.fold(id, folded) {
            self.list_changed();
        }
    }

    /// Something passed from session `from` to session `to`, two sessions there are: the windows
    /// that show `to` are told, by the name of `from`, and the clients that asked for the events
    /// by their numbers.
    fn passed(&self, from: SessionId, to: SessionId, kind: MessageKind) {
        let Some(name) = self.session(from).map(|s| s.name.clone()).filter(|_| from != to && self.session(to).is_some()) else { return };
        self.tell_attached(to, Notice::Message { from: name, kind });
        let passed = Notice::Passed { from, to, kind, ms: crate::session::now_ms() };
        for c in self.clients.values().filter(|c| c.events) {
            let _ = c.out.send(passed.clone());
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
            let name = self.session(id).map(|s| s.name.clone()).unwrap_or_default();
            self.reply(client, Notice::Error(format!("could not start {} in {name}: {err}", what(program))));
        }
    }
}

/// What a program that could not start is called: its command, else the shell.
fn what(program: Option<&[String]>) -> &str {
    program.map_or("a shell", |p| p[0].as_str())
}

/// Whether `name` is `to`, or `to` made free (`to-1`, `to-2`, …): renamed to `to` again, it stays.
fn named_after(name: &str, to: &str) -> bool {
    let number = name.strip_prefix(to).and_then(|rest| rest.strip_prefix('-'));
    name == to || number.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}
