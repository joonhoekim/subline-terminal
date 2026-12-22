//! The sessions: started, sized, moved, cleared, ended, and given another program.

use std::io;

use alacritty_terminal::grid::Dimensions;
use subline_terminal_proto::{Exit, Notice, Over, Size};

use super::Daemon;
use crate::{
    answers,
    ids::{ClientId, SessionId, Source},
    program::{Program, alt_screen, feed, named, scrolled, window_size},
    pty,
    session::Session,
    text,
};

impl Daemon {
    pub(super) fn spawn(
        &mut self,
        name: String,
        size: Size,
        cwd: Option<std::path::PathBuf>,
        env: Option<&[(std::ffi::OsString, std::ffi::OsString)]>,
        program: Option<&[String]>,
    ) -> io::Result<SessionId> {
        let id = SessionId(self.next);
        let pty = self.start_pty(id, &name, size, cwd.as_deref(), env, program)?;
        let program = Program::start(Source::of(id), size, pty, &self.events, program.and_then(named))?;
        let mut session = Session::new(id, name, size, program);
        session.program.keep_history(self.settings.now().history);
        self.sessions.push(session);
        Ok(id)
    }

    /// A PTY running `program` (else the shell) for session `id` called `name`. It takes the
    /// next number, which the program on it tells its events with (a new session's is its
    /// own); one that could not be started takes none.
    fn start_pty(
        &mut self,
        id: SessionId,
        name: &str,
        size: Size,
        cwd: Option<&std::path::Path>,
        env: Option<&[(std::ffi::OsString, std::ffi::OsString)]>,
        program: Option<&[String]>,
    ) -> io::Result<pty::Pty> {
        let pty = pty::Pty::spawn(window_size(size), cwd, name, id.0, env, program)?;
        self.next += 1;
        Ok(pty)
    }

    /// Session `id` takes `size`, and its program is told in band if it asked to be (2048).
    pub(super) fn resize(&mut self, id: SessionId, size: Size) {
        let answers = self.answers(id);
        if let Some(s) = self.session_mut(id)
            && s.resize(size)
            && s.program.kept.resize
            && answers
        {
            s.program.write(answers::resized(size).into_bytes());
        }
    }

    /// Session `id` taken to just before session `before` in the list, or to its end. False
    /// when either is not there.
    pub(super) fn move_session(&mut self, id: SessionId, before: Option<SessionId>) -> bool {
        let Some(from) = self.sessions.iter().position(|s| s.id == id) else { return false };
        if before.is_some_and(|b| b == id || self.session(b).is_none()) {
            return false;
        }
        let session = self.sessions.remove(from);
        let to = before.and_then(|b| self.sessions.iter().position(|s| s.id == b)).unwrap_or(self.sessions.len());
        self.sessions.insert(to, session);
        true
    }

    /// The history goes; outside a full-screen program the rows above the newest prompt (the
    /// shell in front) or the cursor's row go first, so that line ends up at the top.
    pub(super) fn clear_history(&mut self, id: SessionId) {
        let history = self.settings.now().history;
        let Some(s) = self.session_mut(id) else { return };
        let program = &mut s.program;
        let front = program.process().is_some_and(|(pid, fd)| pty::in_front(fd, pid));
        let mut term = program.term.lock();
        if !alt_screen(&term) {
            let cursor = term.grid().cursor.point.line.0;
            let rows = term.grid().screen_lines() as i32;
            let prompt = front.then(|| text::prompts(&term, text::Lines::Rows).first().map(|&up| rows - 1 - up as i32)).flatten();
            let top = prompt.filter(|row| (0..=cursor).contains(row)).unwrap_or(cursor);
            if top > 0 {
                feed(&mut term, format!("\x1b[{top}S\x1b[{top}A").as_bytes());
            }
        }
        scrolled(&mut term, &mut program.scrolled);
        feed(&mut term, b"\x1b[3J");
        drop(term);
        // The rows that kept it above a smaller setting are gone, and what comes next is not.
        program.keep_history(history);
        s.returning = Default::default();
        self.show_from_the_bottom(id);
    }

    /// The windows showing session `id` start over on what its terminal has now: the place
    /// each looked at is no longer there.
    pub(super) fn show_from_the_bottom(&mut self, id: SessionId) {
        for c in self.clients.values_mut().filter(|c| c.shows(id)) {
            c.view.follow();
        }
        let shown = self.viewers(id).map(|(k, _)| k).collect();
        self.show_each(shown);
    }

    /// The program of a session that is no more, or that has another: ended, and waited out
    /// off this thread.
    fn end(&mut self, program: Program) {
        self.ending.retain(|t| !t.is_finished());
        self.ending.extend(program.end());
    }

    /// Ends the program (the PTY hangs up when its reader goes) and forgets the session.
    pub(super) fn kill(&mut self, id: SessionId) {
        let Some(i) = self.sessions.iter().position(|s| s.id == id) else {
            return;
        };
        let s = self.sessions.remove(i);
        self.layouts.removed(&s.name);
        self.locks_of_session_gone(id);
        self.permissions_over(Over::Ended, |p| p.asked.session == id);
        self.tidy_tree();
        let running = s.program.running();
        self.end(s.program);
        if running {
            self.tell_attached(id, Notice::Exited(Exit { code: None }));
        }
        for c in self.clients.values_mut().filter(|c| c.shows(id)) {
            c.session = None;
        }
    }

    /// Session `id`'s program ended, untold, and `program` (else the shell) started in its
    /// place in `cwd` (else its folder), in `client`'s environment. The session is the same
    /// one ([`Session`]) with another [`Program`], on an empty screen, which the windows
    /// showing it start over on. What the old program still tells comes with its own source
    /// and is dropped ([`Daemon::event`]).
    pub(super) fn respawn(&mut self, client: ClientId, id: SessionId, program: Option<&[String]>, cwd: Option<std::path::PathBuf>) -> io::Result<()> {
        let env = self.env_of(client);
        let Some(s) = self.session(id) else { return Ok(()) };
        let (name, size, cwd) = (s.name.clone(), s.size, cwd.or_else(|| s.folder()));
        let source = Source(self.next);
        let pty = self.start_pty(id, &name, size, cwd.as_deref(), env.as_deref(), program)?;
        // One that cannot be read has ended: the old one is gone all the same.
        let mut new =
            Program::start(source, size, pty, &self.events, program.and_then(named)).unwrap_or_else(|_| Program::ended_with(source, size, &self.events, None));
        new.keep_history(self.settings.now().history);
        let s = self.session_mut(id).expect("looked up above");
        s.returning = Default::default();
        new.take_clients_of(&s.program);
        let old = std::mem::replace(&mut s.program, new);
        let ended = !s.program.running();
        self.end(old);
        self.locks_of_session_gone(id);
        self.permissions_over(Over::Ended, |p| p.asked.session == id);
        self.tell_attached(id, Notice::Attached { name });
        self.tell_attached(id, Notice::Title(String::new()));
        self.show_from_the_bottom(id);
        if ended {
            self.tell_attached(id, Notice::Exited(Exit { code: None }));
        }
        self.list_changed();
        Ok(())
    }
}
