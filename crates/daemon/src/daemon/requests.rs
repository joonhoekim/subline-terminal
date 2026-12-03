//! A client's requests.

use std::path::PathBuf;

use alacritty_terminal::event_loop::Msg;
use subline_terminal_proto::{self as proto, Notice, Request, Size};

use super::Daemon;
use crate::{asks, lines, pty, screen, server::locked, session::now_ms};

impl Daemon {
    pub(crate) fn handle(&mut self, client: u64, request: Request) {
        let current = self.clients.get(&client).and_then(|c| c.session);
        match request {
            Request::Hello { .. } => self.reply(client, Notice::Hello { version: proto::VERSION, build: self.build.clone() }),
            Request::List => self.reply(client, Notice::Sessions(self.list())),
            Request::New { name, size, cwd } => {
                let name = self.free_name(name.as_deref());
                self.start(client, name, size, cwd, None, false);
            }
            Request::Run { name, size, cwd, command } => {
                let program = command
                    .first()
                    .and_then(|p| if cfg!(windows) { std::path::Path::new(p).file_stem() } else { std::path::Path::new(p).file_name() })
                    .map(|n| n.to_string_lossy().into_owned());
                let name = self.free_name(name.as_deref().or(program.as_deref()));
                match command.is_empty() {
                    true => self.reply(client, Notice::Error("nothing to run".into())),
                    false => self.start(client, name, size, cwd, Some(&command), false),
                }
            }
            Request::Attach { name, size } => match self.by_name(&name) {
                Some(id) => self.attach(client, id, size, false),
                None => self.reply(client, Notice::Error(format!("no session {name}"))),
            },
            Request::AttachBytes { name, size, cwd } => match (self.by_name(&name), cwd) {
                (Some(id), _) => self.attach(client, id, size, true),
                (None, Some(cwd)) => {
                    let name = self.free_name(Some(&name));
                    self.start(client, name, size, Some(cwd), None, true);
                }
                (None, None) => self.reply(client, Notice::Error(format!("no session {name}"))),
            },
            Request::Input(bytes) => {
                if let Some(c) = self.clients.get_mut(&client) {
                    c.used_ms = now_ms();
                }
                if let Some(id) = current {
                    self.own(client, id);
                }
                if let Some(s) = current.and_then(|id| self.session_mut(id))
                    && s.ended.is_none()
                {
                    s.send(Msg::Input(bytes.into()));
                }
            }
            Request::Send { name, bytes } => match self.by_name(&name).and_then(|id| self.session_mut(id)) {
                Some(s) if s.ended.is_none() => s.send(Msg::Input(bytes.into())),
                _ => self.reply(client, Notice::Error(format!("no running session {name}"))),
            },
            // Another window owns the session: its size stays until this one is used.
            Request::Resize(size) => {
                if let Some(c) = self.clients.get_mut(&client) {
                    c.size = Some(size);
                }
                if let Some(id) = current.filter(|&id| self.session(id).is_some_and(|s| s.owner.is_none_or(|o| o == client))) {
                    self.resize(id, size);
                }
                self.show(client);
            }
            Request::Scroll { offset, above } => {
                if let Some(c) = self.clients.get_mut(&client) {
                    c.offset = offset;
                    c.above = above as usize;
                    c.seen_scrolled = None;
                    c.anchor = None;
                }
                self.show(client);
            }
            Request::Unwrap(on) => {
                if let Some(c) = self.clients.get_mut(&client) {
                    (c.unwrapped, c.offset, c.anchor, c.seen_scrolled) = (on, 0, None, None);
                }
                self.show(client);
            }
            Request::Detach => {
                self.leave(client);
                if let Some(c) = self.clients.get_mut(&client) {
                    c.session = None;
                }
                self.list_changed();
            }
            Request::Kill { name } => match self.by_name(&name) {
                Some(id) => {
                    self.kill(id);
                    self.list_changed();
                }
                None => self.reply(client, Notice::Error(format!("no session {name}"))),
            },
            Request::Rename { from, to } => {
                let to = to.trim().to_owned();
                if to.is_empty() || self.by_name(&to).is_some() {
                    self.reply(client, Notice::Error(format!("the name {to:?} is taken or empty")));
                } else if let Some(s) = self.sessions.iter_mut().find(|s| s.name == from) {
                    s.name = to.clone();
                    let id = s.id;
                    self.layouts.renamed(&from, &to);
                    self.tell_attached(id, Notice::Attached { name: to });
                    self.list_changed();
                } else {
                    self.reply(client, Notice::Error(format!("no session {from}")));
                }
            }
            Request::Find { query } => {
                let joined = self.joined(client);
                let found = current.and_then(|id| self.session(id)).map(|s| lines::find(&s.term.lock(), &query, joined));
                self.reply(client, Notice::Found(found.unwrap_or_default()));
            }
            Request::History => {
                let joined = self.joined(client);
                let found = current.and_then(|id| self.session(id)).map(|s| lines::history(&s.term.lock(), joined));
                self.reply(client, Notice::History(found.unwrap_or_default()));
            }
            Request::Prompts => {
                let joined = self.joined(client);
                let found = current.and_then(|id| self.session(id)).map(|s| lines::prompts(&s.term.lock(), joined));
                self.reply(client, Notice::Prompts(found.unwrap_or_default()));
            }
            Request::TextRows { top, bottom } => {
                let rows = current.and_then(|id| self.session(id)).map(|s| lines::rows(&s.term.lock(), top, bottom));
                self.reply(client, Notice::TextRows(rows.unwrap_or_default()));
            }
            Request::CommandOutput { below } => {
                let joined = self.joined(client);
                let text = current.and_then(|id| self.session(id)).map(|s| {
                    let term = s.term.lock();
                    lines::command_output(&term, lines::row_below(&term, below, joined))
                });
                self.reply(client, Notice::CommandOutput(text.unwrap_or_default()));
            }
            Request::Subscribe => {
                if let Some(c) = self.clients.get_mut(&client) {
                    c.subscribed = true;
                }
                self.reply(client, Notice::Sessions(self.list()));
            }
            Request::Focus(focused) => {
                if let Some(c) = self.clients.get_mut(&client) {
                    c.focused = focused;
                    if focused {
                        c.used_ms = now_ms();
                    }
                }
                if let Some(id) = current.filter(|_| focused) {
                    self.own(client, id);
                    self.list_changed();
                }
                if let Some(id) = current {
                    self.refocus(id, None);
                }
            }
            Request::HistoryOf { name } => match self.named(&name) {
                Some(s) => {
                    let found = lines::history(&s.term.lock(), false);
                    self.reply(client, Notice::History(found));
                }
                None => self.reply(client, Notice::Error(format!("no session {name}"))),
            },
            Request::CommandOutputOf { name, below } => match self.named(&name) {
                Some(s) => {
                    let text = lines::output_of(&s.term.lock(), below);
                    self.reply(client, Notice::CommandOutput(text));
                }
                None => self.reply(client, Notice::Error(format!("no session {name}"))),
            },
            Request::Image { id } => {
                let pictures = current.and_then(|s| self.session(s)).map(|s| locked(&s.pictures));
                let notice = match pictures.as_ref().and_then(|p| p.get(id)) {
                    Some(p) => Notice::Image { id, version: p.version, width: p.width, height: p.height, rgba: p.rgba.clone() },
                    None => Notice::Image { id, version: 0, width: 0, height: 0, rgba: Vec::new() },
                };
                drop(pictures);
                self.reply(client, notice);
            }
            Request::SetStatus { id, status } => match self.session_mut(id) {
                Some(s) if s.ended.is_none() => {
                    s.tell(status);
                    self.list_changed();
                }
                _ => self.reply(client, Notice::Error(format!("no running session {id}"))),
            },
            Request::Peek { name, offset, rows } => {
                let screen = self.named(&name).map(|s| screen::peek(&s.term.lock(), offset, rows.max(1) as usize, &locked(&s.pictures)));
                self.reply(client, Notice::Peek { name, screen });
            }
            Request::Cwd => {
                let s = current.and_then(|id| self.session(id));
                let cwd = s.and_then(|s| s.cwd.clone().or_else(|| pty::cwd_of(s.pid)));
                self.reply(client, Notice::Cwd(cwd));
            }
            Request::Environment(vars) => {
                if let Some(c) = self.clients.get_mut(&client) {
                    c.env = Some(proto::parse_environment(&vars));
                }
            }
            Request::RedrawPrompts => {
                let mut done = proto::Redrawn::default();
                for s in self.sessions.iter_mut().filter(|s| s.ended.is_none()) {
                    let front = pty::in_front(s.fd, s.pid);
                    match lines::newest_prompt(&s.term.lock()) {
                        Some(true) if front => {
                            s.send(Msg::Input(proto::REDRAW.into()));
                            done.now.push(s.name.clone());
                        }
                        Some(_) => done.next.push(s.name.clone()),
                        None => done.without.push(s.name.clone()),
                    }
                }
                self.reply(client, Notice::Redrawn(done));
            }
            Request::Colors(colors) => {
                let answers = current.is_some_and(|id| self.answers(id));
                if let Some(s) = current.and_then(|id| self.session_mut(id)) {
                    let was = s.colors.dark();
                    s.colors = colors;
                    if was != colors.dark() && s.kept.scheme && answers {
                        s.send(Msg::Input(asks::scheme(colors.dark()).into_bytes().into()));
                    }
                }
            }
            Request::ClearHistory => {
                if let Some(id) = current {
                    self.clear_history(id);
                }
            }
            Request::KeepLayouts(batch) => {
                let there: Vec<&str> = self.sessions.iter().map(|s| s.name.as_str()).collect();
                self.layouts.keep(batch, |name| there.contains(&name));
            }
            Request::TakeLayouts => {
                let batch = self.layouts.take();
                self.reply(client, Notice::Layouts(batch));
            }
            Request::ShowBeside { of, name, focus } => self.show_beside(client, of, &name, focus),
            Request::Shown { ticket, result } => self.shown(client, ticket, result),
            Request::Respawn { name, command } => {
                let program = (!command.is_empty()).then_some(command.as_slice());
                match self.by_name(&name).map(|id| self.respawn(client, id, program)) {
                    None => self.reply(client, Notice::Error(format!("no session {name}"))),
                    Some(Err(err)) => {
                        let what = program.map_or("a shell", |p| p[0].as_str());
                        self.reply(client, Notice::Error(format!("could not start {what} in {name}: {err}")));
                    }
                    Some(Ok(())) => {}
                }
            }
            // An old window asks for the program this daemon already is: nothing to become.
            Request::Upgrade { program } if proto::stamp(&program) == self.build => {
                self.reply(client, Notice::Error(format!("already running {}", program.display())));
            }
            #[cfg(unix)]
            Request::Upgrade { program } => {
                if self.upgrade_to.is_some() {
                    self.reply(client, Notice::Error("an upgrade is under way".into()));
                } else if self.events.send((0, crate::session::Ev::Wake)).is_ok() {
                    self.upgrade_to = Some((program, client));
                } else {
                    self.reply(client, Notice::Error("the daemon cannot upgrade: its events are not read".into()));
                }
            }
            // Nothing hands a ConPTY over: with none running this daemon ends for the new one,
            // which the client starts once the connection closes.
            #[cfg(windows)]
            Request::Upgrade { .. } => {
                let running: Vec<&str> = self.sessions.iter().filter(|s| s.ended.is_none()).map(|s| s.name.as_str()).collect();
                if running.is_empty() {
                    let _ = std::fs::remove_file(proto::socket_path());
                    std::process::exit(0);
                }
                self.reply(client, Notice::Error(format!("sessions run on the older subline-terminald ({}): end them for the new one", running.join(", "))));
            }
        }
    }

    pub(super) fn reply(&self, client: u64, notice: Notice) {
        if let Some(c) = self.clients.get(&client) {
            let _ = c.out.send(notice);
        }
    }

    /// A new session of `program` (else the shell) in the client's environment, which it then
    /// shows.
    fn start(&mut self, client: u64, name: String, size: Size, cwd: Option<PathBuf>, program: Option<&[String]>, bytes: bool) {
        let env = self.clients.get(&client).and_then(|c| c.env.clone());
        match self.spawn(name, size, cwd, env.as_deref(), program) {
            Ok(id) => self.attach(client, id, size, bytes),
            Err(err) => {
                let what = program.map_or("a shell", |p| p[0].as_str());
                self.reply(client, Notice::Error(format!("could not start {what}: {err}")));
            }
        }
    }
}
