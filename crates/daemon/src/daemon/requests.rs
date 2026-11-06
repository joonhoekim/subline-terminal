//! A client's requests.

use alacritty_terminal::event_loop::Msg;
use subline_terminal_proto::{self as proto, Notice, Request};

use super::Daemon;
use crate::{lines, pty, screen};

impl Daemon {
    pub(crate) fn handle(&mut self, client: u64, request: Request) {
        let reply = |d: &Daemon, n: Notice| {
            if let Some(c) = d.clients.get(&client) {
                let _ = c.out.send(n);
            }
        };
        let current = self.clients.get(&client).and_then(|c| c.session);
        match request {
            Request::Hello { .. } => reply(self, Notice::Hello { version: proto::VERSION, build: self.build.clone() }),
            Request::List => reply(self, Notice::Sessions(self.list())),
            Request::New { name, size, cwd } => {
                let name = self.free_name(name.as_deref());
                let env = self.clients.get(&client).and_then(|c| c.env.clone());
                match self.spawn(name, size, cwd, env.as_deref(), None) {
                    Ok(id) => self.attach(client, id, size),
                    Err(err) => reply(self, Notice::Error(format!("could not start a shell: {err}"))),
                }
            }
            Request::Run { name, size, cwd, command } => {
                let program = command
                    .first()
                    .and_then(|p| if cfg!(windows) { std::path::Path::new(p).file_stem() } else { std::path::Path::new(p).file_name() })
                    .map(|n| n.to_string_lossy().into_owned());
                let name = self.free_name(name.as_deref().or(program.as_deref()));
                let env = self.clients.get(&client).and_then(|c| c.env.clone());
                match command.is_empty() {
                    true => reply(self, Notice::Error("nothing to run".into())),
                    false => match self.spawn(name, size, cwd, env.as_deref(), Some(&command)) {
                        Ok(id) => self.attach(client, id, size),
                        Err(err) => reply(self, Notice::Error(format!("could not start {}: {err}", command[0]))),
                    },
                }
            }
            Request::Attach { name, size } => match self.by_name(&name) {
                Some(id) => self.attach(client, id, size),
                None => reply(self, Notice::Error(format!("no session {name}"))),
            },
            Request::AttachBytes { name, size, cwd } => match (self.by_name(&name), cwd) {
                (Some(id), _) => self.attach_bytes(client, id, size),
                (None, Some(cwd)) => {
                    let name = self.free_name(Some(&name));
                    let env = self.clients.get(&client).and_then(|c| c.env.clone());
                    match self.spawn(name, size, Some(cwd), env.as_deref(), None) {
                        Ok(id) => self.attach_bytes(client, id, size),
                        Err(err) => reply(self, Notice::Error(format!("could not start a shell: {err}"))),
                    }
                }
                (None, None) => reply(self, Notice::Error(format!("no session {name}"))),
            },
            Request::Input(bytes) => {
                if let Some(id) = current {
                    self.own(client, id);
                }
                if let Some(s) = current.and_then(|id| self.session(id))
                    && s.ended.is_none()
                {
                    s.send(Msg::Input(bytes.into()));
                }
            }
            Request::Send { name, bytes } => match self.by_name(&name).and_then(|id| self.session(id)) {
                Some(s) if s.ended.is_none() => s.send(Msg::Input(bytes.into())),
                _ => reply(self, Notice::Error(format!("no running session {name}"))),
            },
            // Another window owns the session: its size stays until this one is used.
            Request::Resize(size) => {
                if let Some(c) = self.clients.get_mut(&client) {
                    c.size = Some(size);
                }
                if let Some(s) = current.and_then(|id| self.session(id))
                    && s.owner.is_none_or(|o| o == client)
                {
                    s.resize(size);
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
                None => reply(self, Notice::Error(format!("no session {name}"))),
            },
            Request::Rename { from, to } => {
                let to = to.trim().to_owned();
                if to.is_empty() || self.by_name(&to).is_some() {
                    reply(self, Notice::Error(format!("the name {to:?} is taken or empty")));
                } else if let Some(s) = self.sessions.iter_mut().find(|s| s.name == from) {
                    s.name = to.clone();
                    let id = s.id;
                    self.tell_attached(id, Notice::Attached { name: to });
                    self.list_changed();
                } else {
                    reply(self, Notice::Error(format!("no session {from}")));
                }
            }
            Request::Find { query } => {
                let joined = self.joined(client);
                let found = current.and_then(|id| self.sessions.iter().find(|s| s.id == id)).map(|s| lines::find(&s.term.lock(), &query, joined));
                reply(self, Notice::Found(found.unwrap_or_default()));
            }
            Request::History => {
                let joined = self.joined(client);
                let found = current.and_then(|id| self.sessions.iter().find(|s| s.id == id)).map(|s| lines::history(&s.term.lock(), joined));
                reply(self, Notice::History(found.unwrap_or_default()));
            }
            Request::Prompts => {
                let joined = self.joined(client);
                let found = current.and_then(|id| self.sessions.iter().find(|s| s.id == id)).map(|s| lines::prompts(&s.term.lock(), joined));
                reply(self, Notice::Prompts(found.unwrap_or_default()));
            }
            Request::CommandOutput { below } => {
                let joined = self.joined(client);
                let text = current.and_then(|id| self.sessions.iter().find(|s| s.id == id)).map(|s| {
                    let term = s.term.lock();
                    lines::command_output(&term, lines::row_below(&term, below, joined))
                });
                reply(self, Notice::CommandOutput(text.unwrap_or_default()));
            }
            Request::Subscribe => {
                if let Some(c) = self.clients.get_mut(&client) {
                    c.subscribed = true;
                }
                reply(self, Notice::Sessions(self.list()));
            }
            Request::Focus(focused) => {
                if let Some(id) = current.filter(|_| focused) {
                    self.own(client, id);
                    self.list_changed();
                }
            }
            Request::HistoryOf { name } => match self.by_name(&name).and_then(|id| self.sessions.iter().find(|s| s.id == id)) {
                Some(s) => {
                    let found = lines::history(&s.term.lock(), false);
                    reply(self, Notice::History(found));
                }
                None => reply(self, Notice::Error(format!("no session {name}"))),
            },
            Request::CommandOutputOf { name, below } => match self.by_name(&name).and_then(|id| self.sessions.iter().find(|s| s.id == id)) {
                Some(s) => {
                    let text = lines::output_of(&s.term.lock(), below);
                    reply(self, Notice::CommandOutput(text));
                }
                None => reply(self, Notice::Error(format!("no session {name}"))),
            },
            Request::Peek { name, offset, rows } => {
                let screen = self
                    .by_name(&name)
                    .and_then(|id| self.sessions.iter().find(|s| s.id == id))
                    .map(|s| screen::peek(&s.term.lock(), offset, rows.max(1) as usize));
                reply(self, Notice::Peek { name, screen });
            }
            Request::Cwd => {
                let s = current.and_then(|id| self.sessions.iter().find(|s| s.id == id));
                let cwd = s.and_then(|s| s.cwd.clone().or_else(|| pty::cwd_of(s.pid)));
                reply(self, Notice::Cwd(cwd));
            }
            Request::Environment(vars) => {
                let env = vars
                    .iter()
                    .filter_map(|v| {
                        let at = v.iter().position(|&b| b == b'=')?;
                        Some((proto::os_string(&v[..at]), proto::os_string(&v[at + 1..])))
                    })
                    .collect();
                if let Some(c) = self.clients.get_mut(&client) {
                    c.env = Some(env);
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
                reply(self, Notice::Redrawn(done));
            }
            Request::Colors(colors) => {
                if let Some(s) = current.and_then(|id| self.session(id)) {
                    s.colors = colors;
                }
            }
            Request::ClearHistory => {
                if let Some(id) = current {
                    self.clear_history(id);
                }
            }
            // An old window asks for the program this daemon already is: nothing to become.
            Request::Upgrade { program } if proto::stamp(&program) == self.build => {
                reply(self, Notice::Error(format!("already running {}", program.display())));
            }
            #[cfg(unix)]
            Request::Upgrade { program } => {
                let err = self.upgrade(&program);
                reply(self, Notice::Error(format!("could not become {}: {err}", program.display())));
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
                reply(self, Notice::Error(format!("sessions run on the older subline-terminald ({}): end them for the new one", running.join(", "))));
            }
        }
    }
}
