//! What a session's program tells: its terminal's events, and what was found in its output.

use std::collections::HashSet;

use alacritty_terminal::{event::Event, event_loop::Msg};
use subline_terminal_proto::{self as proto, Notice};

use super::Daemon;
use crate::{
    answers,
    ids::{SessionId, Source},
    scan,
    session::{self, Ev, feed, now_ms, window_size},
    text,
};

impl Daemon {
    /// An event of the terminal or reader `source` ([`Session::source`]): none of a session's
    /// now (its program replaced, or it is gone) is dropped.
    pub(crate) fn event(&mut self, source: Source, event: Ev, dirty: &mut HashSet<SessionId>) {
        let Some(id) = self.sessions.iter().find(|s| s.source == source).map(|s| s.id) else { return };
        let attached = self.attached(id);
        let answers = self.answers(id);
        let Some(s) = self.session_mut(id) else { return };
        let event = match event {
            Ev::Term(event) => event,
            Ev::Answer(answer) => {
                if answers {
                    s.send(Msg::Input(answer.into_bytes().into()));
                }
                return;
            }
            Ev::Found(scan::Found::Notify(title, body)) => {
                s.notified_ms = now_ms();
                let name = s.name.clone();
                self.list_changed();
                if attached == 0 {
                    for c in self.clients.values().filter(|c| c.subscribed) {
                        let _ = c.out.send(Notice::Elsewhere { name: name.clone(), title: title.clone(), body: body.clone() });
                    }
                    return;
                }
                return self.tell_owner(id, Notice::Notify { title, body });
            }
            Ev::Found(scan::Found::Mode(mode, on)) => {
                s.kept.set(mode, on);
                if mode == 2048 && on && answers {
                    s.send(Msg::Input(answers::resized(s.size).into_bytes().into()));
                }
                dirty.insert(id);
                return;
            }
            Ev::Found(scan::Found::Reset) => {
                s.kept = answers::Kept::default();
                dirty.insert(id);
                return;
            }
            Ev::Found(scan::Found::Ask(ask)) => {
                if answers {
                    let text = match ask {
                        scan::Ask::Scheme => answers::scheme(s.colors.dark()),
                        scan::Ask::Version => answers::version(),
                        scan::Ask::Status => answers::status(),
                        scan::Ask::CellSize => answers::cell_size(s.size),
                        scan::Ask::Caps(names) => answers::caps(&names),
                        scan::Ask::Setting(setting) => answers::setting(&setting, &s.term.lock()),
                    };
                    s.send(Msg::Input(text.into_bytes().into()));
                }
                return;
            }
            Ev::Found(scan::Found::Progress(progress)) => {
                // The program that says it may have just come in front: looked at before, not
                // after, when what it said would go with the one that left.
                let front = s.look_in_front();
                if s.progress != progress || front {
                    s.progress = progress;
                    self.list_changed();
                }
                return;
            }
            Ev::Found(scan::Found::Ended(status, ms)) => {
                // Shorter than any window would tell of.
                if ms < 1000 {
                    return;
                }
                let command = text::history(&s.term.lock(), text::Lines::Rows).into_iter().next().map(|c| c.text).unwrap_or_default();
                let notice = Notice::CommandEnded { name: s.name.clone(), command, status, ms };
                if attached == 0 {
                    for c in self.clients.values().filter(|c| c.subscribed) {
                        let _ = c.out.send(notice.clone());
                    }
                    return;
                }
                return self.tell_owner(id, notice);
            }
            Ev::Found(scan::Found::Told(told)) => {
                s.tell(told.state.map(|state| (state, told.note)));
                if let Some(percent) = told.progress {
                    s.progress = Some(proto::Progress { kind: proto::ProgressKind::Normal, percent });
                }
                self.list_changed();
                return;
            }
            Ev::Found(scan::Found::Cwd(path)) => {
                if s.cwd.as_ref() != Some(&path) {
                    s.cwd = Some(path);
                    self.list_changed();
                }
                return;
            }
        };
        match event {
            Event::Wakeup => {
                let was_unseen = s.active_ms > s.seen_ms;
                s.active_ms = now_ms();
                dirty.insert(id);
                let front = s.look_in_front();
                // Output newly unseen, another program in front, or a while since the list
                // went: the list again.
                if (!was_unseen && attached == 0) || front || now_ms() > self.pushed_ms + 5000 {
                    self.list_changed();
                }
            }
            // The window's title as the program set it; the list's without the spinner some
            // animate at its start (Claude Code's turns every second), which would change it each turn.
            Event::Title(title) => {
                let listed = session::listed_title(&title).to_owned();
                let changed = s.title != listed;
                s.title = listed;
                self.tell_attached(id, Notice::Title(title));
                if changed {
                    self.list_changed();
                }
            }
            Event::ResetTitle => {
                s.title.clear();
                self.tell_attached(id, Notice::Title(String::new()));
                self.list_changed();
            }
            Event::Bell if attached == 0 => {
                (s.bell, s.notified_ms) = (true, now_ms());
                self.list_changed();
            }
            Event::Bell => {
                s.notified_ms = now_ms();
                self.tell_owner(id, Notice::Bell);
                self.list_changed();
            }
            Event::PtyWrite(_) | Event::ColorRequest(..) | Event::TextAreaSizeRequest(_) if !answers => {}
            Event::PtyWrite(text) => s.send(Msg::Input(s.kept.report(text).into_bytes().into())),
            Event::ColorRequest(index, format) => {
                let set = s.term.lock().colors()[index];
                let c = &s.colors;
                let rgb = match set {
                    Some(rgb) => [rgb.r, rgb.g, rgb.b],
                    None if index < 256 => c.indexed(index as u8),
                    None if index == 257 => c.background,
                    None if index == 258 => c.cursor,
                    None => c.foreground,
                };
                let text = format(alacritty_terminal::vte::ansi::Rgb { r: rgb[0], g: rgb[1], b: rgb[2] });
                s.send(Msg::Input(text.into_bytes().into()));
            }
            Event::ClipboardStore(_, text) => self.tell_owner(id, Notice::Clipboard(text)),
            Event::TextAreaSizeRequest(format) => {
                let text = format(window_size(s.size));
                s.send(Msg::Input(text.into_bytes().into()));
            }
            Event::ChildExit(status) => {
                let code = status.code();
                s.ended = Some(code);
                // Left to the window: clicks and drags select on what stays, not go to the program.
                feed(&mut s.term.lock(), b"\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1005l\x1b[?1006l\x1b[?1004l\x1b[?2004l");
                s.status = None;
                s.progress = None;
                dirty.insert(id);
                self.tell_attached(id, Notice::Exited { code });
                self.list_changed();
            }
            _ => {}
        }
    }
}
