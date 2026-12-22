//! What a session's program tells: its terminal's events, and what was found in its output.

use std::collections::HashSet;

use alacritty_terminal::{event::Event, vte::ansi::Rgb};
use subline_terminal_proto::{self as proto, Notice};

use super::Daemon;
use crate::{
    answers,
    ids::{SessionId, Source},
    program::{Ev, window_size},
    scan,
    session::{self, now_ms},
    text,
};

/// Whether what ended so was killed with no chance to end by itself. A program that is no shell of
/// the user's may be a script or `sh -c`, which tells of what it ran (128 and the signal); the
/// user's shell ends with the code of its last command, whoever ends it.
fn killed(status: std::process::ExitStatus, shell: bool) -> bool {
    #[cfg(unix)]
    if std::os::unix::process::ExitStatusExt::signal(&status) == Some(libc::SIGKILL) {
        return true;
    }
    !shell && status.code() == Some(137)
}

impl Daemon {
    /// An event of the program whose terminal and reader tell with `source`. One of no
    /// session's program now (it was replaced, or its session is gone) is dropped. The
    /// sessions whose screens changed are put in `dirty`.
    pub(crate) fn event(&mut self, source: Source, event: Ev, dirty: &mut HashSet<SessionId>) {
        let Some(id) = self.sessions.iter().find(|s| s.program.source == source).map(|s| s.id) else { return };
        match event {
            Ev::Term(event) => self.terminal_event(id, event, dirty),
            Ev::Answer(answer) => self.answer(id, answer),
            Ev::Found(found) => self.found(id, found, dirty),
        }
    }

    fn terminal_event(&mut self, id: SessionId, event: Event, dirty: &mut HashSet<SessionId>) {
        match event {
            Event::Wakeup => self.output_came(id, dirty),
            Event::Title(title) => self.title_set(id, title),
            Event::ResetTitle => self.title_reset(id),
            Event::Bell => self.rang(id),
            Event::PtyWrite(text) => self.reported(id, text),
            Event::ColorRequest(index, format) => self.color_asked(id, index, |rgb| format(rgb)),
            Event::TextAreaSizeRequest(format) => self.size_asked(id, |size| format(size)),
            Event::ClipboardStore(_, text) => self.tell_owner(id, Notice::Clipboard(text)),
            Event::ChildExit(status) => {
                let shell = self.session(id).is_none_or(|s| s.program.started_with.is_none());
                let out_of_memory = killed(status, shell) && self.memory.claim();
                if let Some(s) = self.session_mut(id) {
                    s.program.out_of_memory = out_of_memory;
                }
                self.exited(id, status.code(), dirty)
            }
            _ => {}
        }
    }

    fn found(&mut self, id: SessionId, found: scan::Found, dirty: &mut HashSet<SessionId>) {
        match found {
            scan::Found::Notify(title, body) => self.notified(id, title, body),
            scan::Found::Mode(mode, on) => self.mode_set(id, mode, on, dirty),
            scan::Found::Reset => self.modes_reset(id, dirty),
            scan::Found::Ask(ask) => self.asked(id, ask),
            scan::Found::Progress(progress) => self.progress_said(id, progress),
            scan::Found::Ended(status, ms) => self.command_ended(id, status, ms),
            scan::Found::Told(told) => self.told(id, told),
            scan::Found::Cwd(path) => self.folder_said(id, path),
            scan::Found::Prompted => {
                if let Some(s) = self.session_mut(id) {
                    s.program.prompted();
                }
            }
        }
    }

    /// `text` for the program of session `id` to read, when this daemon is the one that
    /// answers its questions ([`Daemon::answers`]).
    fn answer(&mut self, id: SessionId, text: String) {
        if self.answers(id)
            && let Some(s) = self.session(id)
        {
            s.program.write(text.into_bytes());
        }
    }

    /// To the window that owns session `id`; when nothing shows it, `elsewhere` to one window.
    fn tell_owner_or_window(&self, id: SessionId, notice: Notice, elsewhere: Notice) {
        if self.muted(id) {
            return;
        }
        if self.attached(id) > 0 {
            return self.tell_owner(id, notice);
        }
        if let Some(window) = self.window() {
            self.reply(window, elsewhere);
        }
    }

    /// Output came: the session's screen is to be shown, and the list sent when the output is
    /// newly unseen, another program is in front, or a while has passed since the list went.
    fn output_came(&mut self, id: SessionId, dirty: &mut HashSet<SessionId>) {
        let attached = self.attached(id);
        let Some(s) = self.session_mut(id) else { return };
        let was_unseen = s.active_ms > s.seen_ms;
        s.active_ms = now_ms();
        dirty.insert(id);
        let front = s.program.look_in_front();
        if (!was_unseen && attached == 0) || front || now_ms() > self.pushed_ms + 5000 {
            self.list_changed();
        }
    }

    /// The window's title as the program set it; the list's without the spinner some animate
    /// at its start, which would change the list with every turn.
    fn title_set(&mut self, id: SessionId, title: String) {
        let Some(s) = self.session_mut(id) else { return };
        let listed = session::listed_title(&title).to_owned();
        let changed = s.program.title != listed;
        s.program.title = listed;
        self.tell_attached(id, Notice::Title(title));
        if changed {
            self.list_changed();
        }
    }

    fn title_reset(&mut self, id: SessionId) {
        let Some(s) = self.session_mut(id) else { return };
        s.program.title.clear();
        self.tell_attached(id, Notice::Title(String::new()));
        self.list_changed();
    }

    /// The bell: the owner's window rings; with no window showing the session, the list says
    /// it rang.
    fn rang(&mut self, id: SessionId) {
        let attached = self.attached(id);
        let heard = self.heard(id);
        self.state_moved(id);
        let Some(s) = self.session_mut(id) else { return };
        s.notified_ms = now_ms();
        if heard {
            s.told_itself_ms = s.notified_ms;
        }
        if attached == 0 {
            s.bell = true;
        } else if !self.muted(id) {
            self.tell_owner(id, Notice::Bell);
        }
        self.list_changed();
    }

    /// The parser's report to the program, with the modes kept here as they are.
    fn reported(&mut self, id: SessionId, text: String) {
        let Some(s) = self.session(id) else { return };
        let text = s.program.kept.report(text);
        self.answer(id, text);
    }

    /// The colour `index` as the program set it, else the window's.
    fn color_asked(&mut self, id: SessionId, index: usize, format: impl FnOnce(Rgb) -> String) {
        let Some(s) = self.session(id) else { return };
        let c = &s.colors;
        let rgb = match s.program.term.lock().colors()[index] {
            Some(rgb) => [rgb.r, rgb.g, rgb.b],
            None if index < 256 => c.indexed(index as u8),
            None if index == 257 => c.background,
            None if index == 258 => c.cursor,
            None => c.foreground,
        };
        self.answer(id, format(Rgb { r: rgb[0], g: rgb[1], b: rgb[2] }));
    }

    fn size_asked(&mut self, id: SessionId, format: impl FnOnce(alacritty_terminal::event::WindowSize) -> String) {
        let Some(s) = self.session(id) else { return };
        self.answer(id, format(window_size(s.size)));
    }

    /// The program of session `id` ended by itself, with `code`. A session that was seen to end
    /// as it should is removed from the list, after the list has told its end once (`wait` and
    /// `events` take the code from there); any other stays until it is removed.
    fn exited(&mut self, id: SessionId, code: Option<i32>, dirty: &mut HashSet<SessionId>) {
        let seen = self.attached(id) > 0;
        let Some(s) = self.session_mut(id) else { return };
        s.program.exited(code);
        let as_it_should = s.program.ended_as_it_should();
        dirty.insert(id);
        self.tidy_tree();
        self.tell_attached(id, Notice::Exited(proto::Exit { code }));
        self.locks_of_session_gone(id);
        self.permissions_over(proto::Over::Ended, |p| p.asked.session == id);
        self.list_changed();
        if seen && as_it_should {
            self.kill(id);
            self.list_changed();
        }
    }

    /// A notification the program asked for: to the owner's window, or, with no window showing
    /// the session, to one window with the session's name.
    fn notified(&mut self, id: SessionId, title: String, body: String) {
        let heard = self.heard(id) || (self.attached(id) == 0 && self.window().is_some());
        self.state_moved(id);
        let Some(s) = self.session_mut(id) else { return };
        s.notified_ms = now_ms();
        if heard {
            s.told_itself_ms = s.notified_ms;
        }
        let name = s.name.clone();
        self.list_changed();
        let elsewhere = Notice::Elsewhere { name, title: title.clone(), body: body.clone() };
        self.tell_owner_or_window(id, Notice::Notify { title, body }, elsewhere);
    }

    /// One of the modes kept here ([`scan::MODES`]) set or reset; a program that asks to be
    /// told the size in band (2048) is told it at once.
    fn mode_set(&mut self, id: SessionId, mode: u16, on: bool, dirty: &mut HashSet<SessionId>) {
        let Some(s) = self.session_mut(id) else { return };
        s.program.kept.set(mode, on);
        let size = s.size;
        dirty.insert(id);
        if mode == 2048 && on {
            self.answer(id, answers::resized(size));
        }
    }

    fn modes_reset(&mut self, id: SessionId, dirty: &mut HashSet<SessionId>) {
        let Some(s) = self.session_mut(id) else { return };
        s.program.kept = answers::Kept::default();
        dirty.insert(id);
    }

    /// A question the parser does not know, answered.
    fn asked(&mut self, id: SessionId, ask: scan::Ask) {
        let Some(s) = self.session(id) else { return };
        let text = match ask {
            scan::Ask::Scheme => answers::scheme(s.colors.dark()),
            scan::Ask::Version => answers::version(),
            scan::Ask::Status => answers::status(),
            scan::Ask::CellSize => answers::cell_size(s.size),
            scan::Ask::Caps(names) => answers::caps(&names),
            scan::Ask::Setting(setting) => answers::setting(&setting, &s.program.term.lock()),
        };
        self.answer(id, text);
    }

    fn progress_said(&mut self, id: SessionId, progress: Option<proto::Progress>) {
        let Some(s) = self.session_mut(id) else { return };
        // The program that says it may have just come in front: looked at before, not after,
        // when what it said would go with the one that left.
        let front = s.program.look_in_front();
        if s.program.progress != progress || front {
            s.program.progress = progress;
            self.list_changed();
        }
    }

    /// A command the shell ran ended after `ms`: told when it ran long enough for a window to
    /// tell of, to the owner's window or, with none showing the session, to one window.
    fn command_ended(&mut self, id: SessionId, status: Option<i32>, ms: u64) {
        if ms < 1000 {
            return;
        }
        let Some(s) = self.session(id) else { return };
        let command = text::history(&s.program.term.lock(), text::Lines::Rows).into_iter().next().map(|c| c.text).unwrap_or_default();
        let notice = Notice::CommandEnded { name: s.name.clone(), command, status, ms };
        self.tell_owner_or_window(id, notice.clone(), notice);
    }

    fn told(&mut self, id: SessionId, told: scan::Told) {
        let Some(s) = self.session_mut(id) else { return };
        let waits = told.state == Some(proto::Activity::Waiting);
        s.program.report(told.state.map(|state| (state, told.note)));
        if let Some(percent) = told.progress {
            s.program.progress = Some(proto::Progress { kind: proto::ProgressKind::Normal, percent });
        }
        self.permissions_reported(id, waits);
        self.list_changed();
    }

    fn folder_said(&mut self, id: SessionId, path: std::path::PathBuf) {
        let Some(s) = self.session_mut(id) else { return };
        s.program.folder_told();
        if s.cwd.as_ref() != Some(&path) {
            s.cwd = Some(path);
            self.list_changed();
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::{os::unix::process::ExitStatusExt, process::ExitStatus};

    use super::killed;

    #[test]
    fn a_shell_left_after_a_command_was_killed_was_not_killed_itself() {
        let (by_signal, by_code) = (ExitStatus::from_raw(libc::SIGKILL), ExitStatus::from_raw(137 << 8));
        assert!(killed(by_signal, true) && killed(by_signal, false));
        assert!(killed(by_code, false) && !killed(by_code, true));
        assert!(!killed(ExitStatus::from_raw(libc::SIGTERM), false));
    }
}
