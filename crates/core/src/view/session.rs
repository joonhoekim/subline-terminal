//! The sessions shown: the daemon's notices, its connections, choosing and switching sessions,
//! and the folder and environment new sessions start with.

use super::*;
use crate::command_palette::Reach;

/// How long the window's line says a machine is being reached: past ssh's `ConnectTimeout`.
const REACHING_FOR: Duration = Duration::from_secs(15);

/// How long the window's line says that a session was ended for lack of memory.
const OUT_OF_MEMORY_FOR: Duration = Duration::from_secs(30);

impl View {
    pub(super) fn set_title(&mut self) {
        let pane = self.pane();
        let title = match () {
            _ if self.page.is_some() => lang::t().picker_title.to_owned(),
            _ if self.showing_slc() => "slc".to_owned(),
            _ if pane.title.is_empty() => pane.name.clone(),
            _ => format!("{} — {}", pane.name, pane.title),
        };
        let title = match &self.machine {
            Some(host) => format!("{host}: {title}"),
            None => title,
        };
        self.shared.out.push(Effect::Title(title.clone()));
        self.window_title = title;
        if self.bar_height() > 0.0 {
            self.changed();
        }
    }

    /// What was read on connection `conn` (`window::listen`): a notice the daemon sent, or
    /// (none) its end.
    pub fn heard(&mut self, conn: ConnId, notice: Option<Notice>) {
        match notice {
            Some(notice) => self.notice(conn, notice),
            None => self.conn_ended(conn),
        }
    }

    /// A notice the daemon sent on connection `conn`: dropped when the window no longer holds it.
    pub(super) fn notice(&mut self, conn: ConnId, notice: Notice) {
        if notice == Notice::Bell && self.ssh_asks(conn) {
        } else if self.conns.window.is(conn) {
            self.daemon_heard();
            self.window_notice(notice);
        } else if let Some(id) = self.pane_of(conn) {
            self.daemon_heard();
            if let Some(pane) = self.panes.all.get_mut(&id) {
                pane.unheard = false;
            }
            self.pane_notice(id, notice);
        }
    }

    /// What the window's own connection is told: the sessions, and what of them no pane shows.
    fn window_notice(&mut self, notice: Notice) {
        self.link_answered();
        match notice {
            Notice::Sessions(mut sessions) => {
                self.tell_out_of_memory(&sessions);
                sessions.retain(|s| s.ended.is_none());
                let fate = self.settle(&sessions);
                self.list_came(&sessions);
                if let Some(words) = fate {
                    self.tell_fate(words);
                }
                if !self.sidebar.focused {
                    self.sidebar.list.choose_current();
                }
                if let Some(page) = &mut self.page {
                    page.set_sessions(sessions);
                }
                self.sessions_known();
                self.changed();
            }
            Notice::Layouts(batch) => self.took(batch),
            Notice::Error(err) => self.refused(err, self.panes.focus),
            Notice::CommandEnded { name, command, status, ms } => self.command_ended(name, command, status, ms),
            Notice::State { name, state, note, ran_ms, worker, .. } => self.state_told(None, name, (state, note), ran_ms, worker),
            Notice::Trouble(why) => self.failed(why),
            Notice::Unshown { name, token } => {
                self.shared.out.push(Effect::NewWindow { args: vec!["attach".into(), name], cwd: None, token });
            }
            Notice::Redrawn(done) => {
                if let Some(page) = &mut self.page {
                    page.redrawn(done);
                    self.changed();
                }
            }
            Notice::Peek { name, screen } => {
                if let Some((_, shown)) = self.sidebar.browse.as_mut().filter(|(n, _)| *n == name) {
                    *shown = screen;
                    self.changed();
                }
            }
            // A session no window shows asked for a notification: told even while this window
            // has the keys, since it is not what the window shows.
            Notice::Elsewhere { name, title, body } => {
                let session = self.told_of(&name);
                let title = if title.is_empty() { name } else { format!("{name}: {title}") };
                self.shared.out.push(Effect::Notify { title, body, session });
            }
            _ => {}
        }
    }

    /// The sessions of `now` that ran until this list and that the kernel ended for lack of
    /// memory, said: they go from the list and their panes close, which looks as if the program
    /// had ended by itself.
    fn tell_out_of_memory(&mut self, now: &[proto::SessionInfo]) {
        let ran = |s: &&proto::SessionInfo| s.ended.is_some() && s.out_of_memory && self.sidebar.list.sessions.iter().any(|was| was.id == s.id);
        let killed: Vec<&proto::SessionInfo> = now.iter().filter(ran).collect();
        if killed.is_empty() {
            return;
        }
        let names: Vec<&str> = killed.iter().map(|s| s.name.as_str()).collect();
        let words = (lang::t().ended_out_of_memory)(&names.join(", "));
        // The window may close with its last session, and its line with it.
        let up = |s: &&proto::SessionInfo| s.parent.and_then(|parent| now.iter().find(|s| s.id == parent));
        let shown: Vec<String> = killed
            .iter()
            .filter(|s| !std::iter::successors(Some(**s), up).take(now.len()).any(|s| s.muted) && self.shows(&s.name))
            .map(|s| s.name.clone())
            .collect();
        self.shared.out.extend(shown.into_iter().map(|title| Effect::Notify { title, body: lang::t().out_of_memory.into(), session: None }));
        eprintln!("subline-terminal: {words}");
        self.tell(words, Tone::Alarm, OUT_OF_MEMORY_FOR);
    }

    /// What pane `id`'s connection is told of the session it shows.
    fn pane_notice(&mut self, id: PaneId, notice: Notice) {
        if !self.panes.all.contains_key(&id) {
            return;
        }
        match notice {
            Notice::Attached { name } => {
                self.slc.attached(self.panes.all[&id].conn.id(), &name, &self.sidebar.list.sessions);
                if id == self.panes.focus {
                    if let Some(current) = self.page.as_mut().and_then(|p| p.current.as_mut()) {
                        current.clone_from(&name);
                    }
                    self.sidebar.list.side_follow();
                    self.sidebar.browse = None;
                }
                if let Some(pane) = self.panes.all.get_mut(&id) {
                    if let Some(parent) = pane.parent_to.take() {
                        self.conns.window.send(&Request::named(name.clone(), Act::SetParent(Some(parent))));
                    }
                    (pane.ended, pane.gone, pane.name) = (None, false, name);
                }
                self.session_answered(id);
                self.sync_list();
                self.set_title();
            }
            Notice::Title(title) => {
                if let Some(pane) = self.panes.all.get_mut(&id) {
                    pane.title = title;
                }
                self.set_title();
            }
            Notice::Exited(exit) => {
                if self.panes.all[&id].upload.is_some() {
                    self.cancel_upload(id);
                }
                let pane = self.panes.all.get_mut(&id).expect("held above");
                pane.ended = Some(exit);
                // One that ended is no session to go back to: the one before it stays.
                if pane.name == self.seen.0 {
                    self.seen.0.clear();
                }
                if pane.gone {
                    return self.cleared(id);
                }
                if self.sidebar.list.by_name(&pane.name).is_none() {
                    self.conns.window.send(&Request::List);
                }
                self.changed();
            }
            Notice::Error(err) if self.slc.opening == Some(self.panes.all[&id].conn.id()) => {
                self.session_answered(id);
                self.back_from_slc();
                self.failed(err);
            }
            // A pane whose session never came (gone, or a name taken) closes, and says why.
            Notice::Error(err) if self.panes.all.len() > 1 && self.panes.all[&id].screen.is_none() => self.close_pane(id, Some((err, Tone::Alarm))),
            Notice::Error(err) => {
                self.session_answered(id);
                self.refused(err, id);
            }
            Notice::CommandEnded { name, command, status, ms } => self.command_ended(name, command, status, ms),
            Notice::State { name, state, note, ran_ms, worker, .. } => self.state_told(Some(id), name, (state, note), ran_ms, worker),
            Notice::Raise { token } => self.raised(id, token),
            Notice::Cwd(cwd) => self.cwd_came(id, cwd),
            Notice::Notify { title, body } => self.notify(id, title, body),
            Notice::Bell => self.notify(id, String::new(), lang::t().bell.into()),
            Notice::ShowBeside { name, focus, ticket, place } => self.show_beside(id, name, focus, ticket, place),
            Notice::Message { from, kind } => self.message(id, &from, kind),
            Notice::TellLayout { ticket } => self.tell_layout(id, ticket),
            Notice::Arrange { ticket } => self.arrange_asked(id, ticket),
            notice => {
                let place = self.place_of(id);
                let (pane, shared) = (self.panes.all.get_mut(&id).expect("held above"), &mut self.shared);
                let screen = matches!(notice, Notice::Screen(_) | Notice::Rows(_));
                pane.notice(shared, &place, notice);
                if let Some(text) = pane.to_send.take() {
                    self.choose_session_for_pane(id, text);
                }
                if screen && id == self.panes.focus {
                    self.inline.updated = true;
                }
            }
        }
    }

    /// A request refused: told on the list while choosing (a name taken), else on the window's
    /// line; a window whose pane `of` never showed its session closes.
    fn refused(&mut self, err: String, of: PaneId) {
        if self.page.is_none() && self.sidebar.focused {
            self.sidebar.list.error(err);
            self.changed();
        } else if let Some(page) = &mut self.page {
            page.error(err);
            self.changed();
        } else {
            self.failed(err);
            if self.panes.all.get(&of).is_some_and(|p| p.screen.is_none()) {
                self.exit();
            }
        }
    }

    /// A command that ran long ended: told unless the window is watching it.
    fn command_ended(&mut self, name: String, command: String, status: Option<i32>, ms: u64) {
        let after = (self.shared.config.command_after as f64 * 1000.0) as u64;
        let watched = name == self.pane().name && self.focused;
        if after > 0 && ms >= after && !watched {
            let how = match status {
                Some(0) | None => "✓".to_owned(),
                Some(code) => format!("✕ {code}"),
            };
            let session = self.told_of(&name);
            self.shared.out.push(Effect::Notify { title: name, body: format!("{command} · {how} · {}", took(ms)), session });
        }
    }

    /// Session `name`, which pane `pane` shows when one does, came to a state and stayed there,
    /// nobody looking at it: told as the settings say.
    fn state_told(&mut self, pane: Option<PaneId>, name: String, (state, note): (Activity, String), ran_ms: Option<u64>, worker: bool) {
        let config = &self.shared.config;
        if (worker && !config.notify_workers) || !config.notify_states.tells(state, ran_ms, (config.done_after as f64 * 1000.0) as u64) {
            return;
        }
        let what = match state {
            Activity::Waiting => lang::t().state_waiting,
            Activity::Error => lang::t().state_error,
            _ => lang::t().state_done,
        };
        let ran = ran_ms.filter(|_| state != Activity::Waiting).map(took);
        let body: Vec<String> = [Some(what.to_owned()), ran, Some(note).filter(|n| !n.is_empty())].into_iter().flatten().collect();
        let body = body.join(" · ");
        match pane {
            Some(id) => self.notify(id, name, body),
            None => {
                let session = self.told_of(&name);
                self.shared.out.push(Effect::Notify { title: name, body, session });
            }
        }
    }

    pub(super) fn choose(&mut self, choice: picker::Choice) {
        if self.away() && self.needs_daemon(&choice) {
            return self.untyped();
        }
        let current = self.page.as_ref().and_then(|p| p.current.clone());
        match choice {
            picker::Choice::New(name) => self.new_view(name),
            // The list over the session shown, its own chosen: back to it as it was.
            picker::Choice::Attach(name) if current.as_ref() == Some(&name) => self.page = None,
            picker::Choice::Attach(name) => self.go_to(name),
            picker::Choice::Open(name) => {
                let args = self.open_args(&name);
                self.shared.out.push(Effect::NewWindow { args, cwd: None, token: None });
                self.fold_viewed(std::slice::from_ref(&name));
                if current.is_some() {
                    self.page = None;
                }
            }
            picker::Choice::OpenAll(names) => {
                self.open_window_of(&names);
                self.fold_viewed(&names);
                if current.is_some() {
                    self.page = None;
                }
            }
            picker::Choice::Beside(name) => {
                self.page = None;
                self.open_beside(name);
            }
            picker::Choice::Fold(name, folded) => self.conns.window.send(&Request::named(name, Act::Fold(folded))),
            picker::Choice::Kill(name) => self.kill(name),
            picker::Choice::KillAll(names) => {
                for name in names {
                    self.kill(name);
                }
            }
            picker::Choice::Rename { from, to } => self.conns.window.send(&Request::named(from, Act::Rename { to, numbered: false })),
            picker::Choice::Reload => self.reload(),
            picker::Choice::Prompt => {
                self.reload();
                self.conns.window.send(&Request::RedrawPrompts);
            }
            picker::Choice::Copy(text) => self.shared.set_clipboard(text),
            picker::Choice::Preview(name) => self.preview(name.and_then(|n| color_themes::load(&n).ok())),
            picker::Choice::Colors(color_theme) => self.preview(color_theme),
            picker::Choice::Font(Some(name)) => {
                self.font_previewed = true;
                self.set_family(Some(name.as_str()).filter(|n| !n.is_empty()));
            }
            picker::Choice::Font(None) => self.font_kept(),
            picker::Choice::OpenConfig => self.open_config_file(),
            picker::Choice::Settings => self.open_settings(),
            picker::Choice::Help => self.open_help(),
            picker::Choice::Remote => {
                self.page = None;
                self.open_remote();
            }
            picker::Choice::Find => self.side_focus(),
            picker::Choice::Close if current.is_some() => self.page = None,
            picker::Choice::Close => self.exit(),
        }
        self.set_title();
    }

    /// Whether what is chosen is done to the sessions, or shows one that no pane here does.
    fn needs_daemon(&self, choice: &picker::Choice) -> bool {
        use picker::Choice;
        match choice {
            Choice::Attach(name) => self.pane_showing(name).is_none() && self.page.as_ref().and_then(|p| p.current.as_ref()) != Some(name),
            Choice::New(_) | Choice::Open(_) | Choice::OpenAll(_) | Choice::Beside(_) | Choice::Fold(..) | Choice::Kill(_) | Choice::KillAll(_) => true,
            Choice::Rename { .. } => true,
            _ => false,
        }
    }

    /// The focused pane shows session `name` in place of its own.
    pub(super) fn show_here(&mut self, name: String) {
        let size = self.grid_of(self.panes.focus);
        self.show_session(Request::Attach { name, size });
    }

    /// The focused pane shows another session, as `request` asks.
    pub(super) fn show_session(&mut self, request: Request) {
        if self.away() {
            return self.untyped();
        }
        let size = match &request {
            Request::New { size, .. } | Request::Attach { size, .. } => Some(*size),
            _ => None,
        };
        // The files were for the session shown before.
        if self.pane().upload.is_some() {
            self.cancel_upload(self.panes.focus);
        }
        let (pane, shared) = self.parts();
        pane.switched();
        pane.part = Part::Switching { agent: pane.part.is_agent() };
        pane.send(request);
        pane.attached_prefs(shared, false);
        pane.sent = size;
    }

    /// Connection `conn` ended. When the window still held it, the daemon went, as a hot restart
    /// does, and every connection with it. When this program was installed anew too, the new one
    /// takes the window's place, or the client on PATH whose daemon now runs; else the window
    /// connects again. A connection the window no longer holds ended as it was closed.
    pub(super) fn conn_ended(&mut self, conn: ConnId) {
        self.asked_no_more(conn);
        if let Some((work, host)) = self.reaching.take_if(|(work, _)| work.id == conn) {
            return match work.came() {
                Some(Ok(())) => self.reached(host),
                Some(Err(why)) => self.reach_failed(host, why),
                None => self.reach_failed(host, "ssh ended".into()),
            };
        }
        if self.try_ended(conn) || self.upload_ended(conn) || self.send_ended(conn) || self.far_ended(conn) {
            return;
        }
        if !self.conns.window.is(conn) && self.pane_of(conn).is_none() {
            return;
        }
        // Another machine may be out of reach for long, and this program could not start there.
        if self.machine.is_some() {
            return self.lose();
        }
        // The others' ends, still to come, are of connections no longer held.
        self.conns.window.close();
        for pane in self.panes.all.values_mut() {
            pane.conn.close();
        }
        if self.became_new() {
            return;
        }
        if let Some(client) = self.conns.client_of_running_daemon(&self.exe.0) {
            let args = self.reopen_args();
            self.shared.out.push(Effect::Become(client, args));
            return;
        }
        self.reconnect();
    }

    /// True when this program was installed anew: the new one takes the window's place.
    pub(super) fn became_new(&mut self) -> bool {
        if proto::program::stamp(&self.exe.0) == self.exe.1 {
            return false;
        }
        let args = self.reopen_args();
        self.shared.out.push(Effect::Become(self.exe.0.clone(), args));
        true
    }

    /// The folder new sessions start in: this one's own when it was given one, else the
    /// program's.
    pub fn set_cwd(&mut self, cwd: std::path::PathBuf) {
        self.cwd = Some(cwd);
    }

    /// The environment new sessions start with, which the window tells the daemon: this one's
    /// own when it was given one (`KEY=value` each), else the program's.
    pub fn set_env(&mut self, env: Vec<Vec<u8>>) {
        if self.machine.is_none() && !self.embedded {
            self.slc.set_env(&env);
        }
        self.env = Some(env);
        self.send_env();
    }

    /// The environment to every pane's connection, for the sessions it starts.
    pub(super) fn send_env(&mut self) {
        if self.embedded {
            return;
        }
        let env = self.session_env().vars();
        for pane in self.panes.all.values_mut() {
            pane.send(Request::Environment(env.clone()));
        }
    }

    /// A window on `host` asked for: the machine is reached first, on a thread of its own, so
    /// that what keeps the window from opening is said here rather than by a window that never
    /// comes.
    pub(super) fn open_machine(&mut self, host: String) {
        match self.conns.reach(&host, &mut self.shared.out) {
            Ok(work) => {
                // One reached before for another window is let go.
                if let Some((before, _)) = self.reaching.take() {
                    before.talk.cancel();
                    self.asked_given_up(before.id);
                }
                match self.remote_dialog() {
                    Some(dialog) => dialog.reach = Some(Reach::Going(host.clone())),
                    None => self.tell((lang::t().reaching)(&host), Tone::Look, REACHING_FOR),
                }
                self.reaching = Some((work, host));
            }
            Err(err) => self.failed((lang::t().machine_failed)(&host, &err.to_string())),
        }
        self.changed();
    }

    /// What the machine being reached said: why it could not be, on its row of the remote
    /// dialog while that is up, else on the window's line.
    fn reach_failed(&mut self, host: String, why: String) {
        match self.remote_dialog() {
            Some(dialog) => {
                crate::window::error(&(lang::t().machine_failed)(&host, &why));
                dialog.reach = Some(Reach::Failed(host, why));
                self.changed();
            }
            None => self.failed((lang::t().machine_failed)(&host, &why)),
        }
    }

    /// The machine being reached was, saying nothing: the window on it is opened, and the
    /// remote dialog goes.
    fn reached(&mut self, host: String) {
        if self.shared.told.as_ref().is_some_and(|t| t.words == (lang::t().reaching)(&host)) {
            self.shared.told = None;
        }
        if self.remote_dialog().is_some() {
            self.palette = None;
        }
        self.changed();
        self.shared.out.push(Effect::OpenMachine(Some(host)));
    }

    /// This window on another machine's daemon closed, a window on this machine's opened in its
    /// place, and the connection let go: it ends once no other window uses it. The sessions
    /// there go on.
    pub(super) fn close_remote(&mut self) {
        let Some(host) = self.machine.clone() else { return };
        self.conns.let_go(&host);
        self.shared.out.push(Effect::OpenMachine(None));
        self.exit();
    }

    /// The remote dialog, when it is up.
    fn remote_dialog(&mut self) -> Option<&mut crate::command_palette::Commands> {
        self.palette.as_mut().filter(|c| c.kind == crate::command_palette::Kind::Remote)
    }

    pub(super) fn cwd(&self) -> Option<std::path::PathBuf> {
        self.cwd.clone().or_else(proto::remote::here)
    }

    /// Connects again (to the new daemon) and shows what was shown: the window's connection,
    /// then each pane's. While the daemon is still starting it is tried again at every tick,
    /// the window saying so on its line, until `RECONNECT_FOR` has gone; then the window closes.
    /// On another machine it is tried for as long as the window is there ([`Self::lose`]).
    pub fn reconnect(&mut self) {
        if self.machine.is_some() {
            return self.lose();
        }
        self.conns.window.close();
        for pane in self.panes.all.values_mut() {
            pane.conn.close();
        }
        self.conns.reconnecting = Some(Instant::now() + RECONNECT_FOR);
        self.reconnect_now();
    }

    /// Every TICK, and as the daemon went: the connections opened again, when they can be.
    pub(super) fn reconnect_now(&mut self) {
        let Some(deadline) = self.conns.reconnecting else { return };
        let env = self.session_env();
        let ids: Vec<PaneId> = self.panes.all.keys().copied().collect();
        let conns = match self.conns.reopen(ids.len(), &env, &mut self.shared.out) {
            Ok(opened) => opened,
            Err(_) if Instant::now() < deadline => return self.tell(lang::t().reconnecting.to_owned(), Tone::Look, RECONNECT_FOR),
            Err(err) => {
                self.conns.reconnecting = None;
                return self.gone(err);
            }
        };
        self.conns.reconnecting = None;
        if self.shared.told.as_ref().is_some_and(|t| t.words == lang::t().reconnecting) {
            self.shared.told = None;
            self.changed();
        }
        self.ask_again();
        let overlaid = self.page.is_some();
        for (id, conn) in ids.into_iter().zip(conns) {
            // A folded pane's session keeps the size it had.
            let folded = self.arranged().tile(id).is_some_and(|t| t.folded);
            let fits = self.grid_of(id);
            let Some(pane) = self.panes.all.get_mut(&id) else { continue };
            let size = pane.sent.filter(|_| folded).unwrap_or(fits);
            pane.connected(conn, size, &self.shared, overlaid);
            if id == self.panes.focus && !pane.name.is_empty() {
                pane.send(Request::Focus(self.focused));
            }
        }
    }

    /// No daemon to connect to: the window closes.
    fn gone(&mut self, err: std::io::Error) {
        crate::window::error(&format!("the daemon went away: {err}"));
        self.exit();
    }
}
