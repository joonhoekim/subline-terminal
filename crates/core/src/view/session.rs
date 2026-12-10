//! The sessions shown: the daemon's notices, its connections, choosing and switching sessions,
//! the settings read again.

use super::*;

impl View {
    pub(super) fn set_title(&mut self) {
        let pane = self.pane();
        let title = match () {
            _ if self.page.is_some() => lang::t().picker_title.to_owned(),
            _ if pane.title.is_empty() => pane.name.clone(),
            _ => format!("{} — {}", pane.name, pane.title),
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
        if self.conns.window.is(conn) {
            self.window_notice(notice);
        } else if let Some(id) = self.pane_of(conn) {
            self.pane_notice(id, notice);
        }
    }

    /// What the window's own connection is told: the sessions, and what of them no pane shows.
    fn window_notice(&mut self, notice: Notice) {
        match notice {
            Notice::Sessions(sessions) => {
                self.views_follow(&sessions);
                self.sessions_went(&sessions);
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
                let title = if title.is_empty() { name } else { format!("{name}: {title}") };
                self.shared.out.push(Effect::Notify { title, body });
            }
            _ => {}
        }
    }

    /// What pane `id`'s connection is told of the session it shows.
    fn pane_notice(&mut self, id: PaneId, notice: Notice) {
        if !self.panes.all.contains_key(&id) {
            return;
        }
        match notice {
            Notice::Attached { name } => {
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
                self.sync_list();
                self.set_title();
            }
            Notice::Title(title) => {
                if let Some(pane) = self.panes.all.get_mut(&id) {
                    pane.title = title;
                }
                self.set_title();
            }
            // The session shown ended: its last screen stays under a bar until another is
            // chosen or it is cleared away.
            Notice::Exited(exit) => {
                let pane = self.panes.all.get_mut(&id).expect("held above");
                pane.ended = Some(exit);
                // One that ended is no session to go back to: the one before it stays.
                if pane.name == self.seen.0 {
                    self.seen.0.clear();
                }
                if pane.gone {
                    return self.cleared(id);
                }
                self.changed();
            }
            // A pane whose session never came (gone, or a name taken) closes, and says why.
            Notice::Error(err) if self.panes.all.len() > 1 && self.panes.all[&id].screen.is_none() => self.close_pane(id, Some((err, Tone::Alarm))),
            Notice::Error(err) => self.refused(err, id),
            Notice::CommandEnded { name, command, status, ms } => self.command_ended(name, command, status, ms),
            Notice::Cwd(cwd) => self.cwd_came(id, cwd),
            Notice::Notify { title, body } => self.notify(id, title, body),
            Notice::Bell => self.notify(id, String::new(), lang::t().bell.into()),
            Notice::ShowBeside { name, focus, ticket, place } => self.show_beside(id, name, focus, ticket, place),
            Notice::Message { from, kind } => self.message(id, &from, kind),
            Notice::TellLayout { ticket } => self.tell_layout(id, ticket),
            notice => {
                let place = self.place_of(id);
                let (pane, shared) = (self.panes.all.get_mut(&id).expect("held above"), &mut self.shared);
                pane.notice(shared, &place, notice);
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
            self.shared.out.push(Effect::Notify { title: name, body: format!("{command} · {how} · {}", took(ms)) });
        }
    }

    /// The output's scale changed: the buffer, the glyphs and the grid follow.
    pub fn set_scale(&mut self, scale: f64) {
        if scale == self.shared.scale || scale <= 0.0 {
            return;
        }
        self.shared.scale = scale;
        self.shared.out.push(Effect::Resized);
        self.set_font_size(self.font_size);
    }

    /// The topbar stands for the window's title bar, with `lead` logical pixels at its left kept
    /// for the window's own buttons; none when the window has a title bar of its own.
    pub fn set_title_lead(&mut self, lead: Option<f64>) {
        if lead != self.title_lead {
            self.title_lead = lead;
            self.changed();
        }
    }

    /// The window's new logical size: the grid follows.
    pub fn set_size(&mut self, size: (u32, u32)) {
        self.size = size;
        self.shared.out.push(Effect::Resized);
        self.fit();
        self.changed();
    }

    pub(super) fn set_font_size(&mut self, size: f32) {
        self.font_size = size.clamp(6.0, 72.0);
        self.shared.fonts.set_size(self.font_size * self.shared.scale as f32);
        self.fit();
        self.changed();
    }

    pub(super) fn choose(&mut self, choice: picker::Choice) {
        let current = self.page.as_ref().and_then(|p| p.current.clone());
        match choice {
            picker::Choice::New(name) => self.new_view(name),
            // The list over the session shown, its own chosen: back to it as it was.
            picker::Choice::Attach(name) if current.as_ref() == Some(&name) => self.page = None,
            picker::Choice::Attach(name) => self.go_to(name),
            picker::Choice::Open(name) => {
                let args = self.open_args(&name);
                self.shared.out.push(Effect::NewWindow { args, cwd: None });
                if current.is_some() {
                    self.page = None;
                }
            }
            picker::Choice::OpenAll(names) => {
                self.open_window_of(&names);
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
            picker::Choice::Find => self.side_focus(),
            picker::Choice::Close if current.is_some() => self.page = None,
            picker::Choice::Close => self.exit(),
        }
        self.set_title();
    }

    /// The focused pane shows session `name` in place of its own.
    pub(super) fn show_here(&mut self, name: String) {
        let size = self.grid_of(self.panes.focus);
        self.show_session(Request::Attach { name, size });
    }

    /// The focused pane shows another session, as `request` asks.
    pub(super) fn show_session(&mut self, request: Request) {
        let size = match &request {
            Request::New { size, .. } | Request::Attach { size, .. } => Some(*size),
            _ => None,
        };
        let (pane, shared) = self.parts();
        pane.switched();
        pane.send(request);
        pane.attached_prefs(shared, false);
        pane.sent = size;
    }

    /// The settings file in the desktop's editor, made first if missing.
    fn open_config_file(&mut self) {
        let path = config::path();
        if !path.exists() {
            let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
            let _ = std::fs::write(&path, "# subline-terminal's settings: `subline-terminal config schema` lists them.\n");
        }
        self.shared.open(&path.to_string_lossy());
    }

    /// Connection `conn` ended. When the window still held it, the daemon went, as a hot restart
    /// does, and every connection with it. When this program was installed anew too, the new one
    /// takes the window's place, or the client on PATH whose daemon now runs; else the window
    /// connects again. A connection the window no longer holds ended as it was closed.
    pub(super) fn conn_ended(&mut self, conn: ConnId) {
        if !self.conns.window.is(conn) && self.pane_of(conn).is_none() {
            return;
        }
        // The others' ends, still to come, are of connections no longer held.
        self.conns.window.close();
        for pane in self.panes.all.values_mut() {
            pane.conn.close();
        }
        if proto::program::stamp(&self.exe.0) != self.exe.1 {
            let args = self.reopen_args();
            self.shared.out.push(Effect::Become(self.exe.0.clone(), args));
            return;
        }
        if let Some(client) = self.conns.client_of_running_daemon(&self.exe.0) {
            let args = self.reopen_args();
            self.shared.out.push(Effect::Become(client, args));
            return;
        }
        self.reconnect();
    }

    /// The folder new sessions start in: this one's own when it was given one, else the
    /// program's.
    pub fn set_cwd(&mut self, cwd: std::path::PathBuf) {
        self.cwd = Some(cwd);
    }

    /// The environment new sessions start with, which the window tells the daemon: this one's
    /// own when it was given one (`KEY=value` each), else the program's.
    pub fn set_env(&mut self, env: Vec<Vec<u8>>) {
        self.env = Some(env);
        self.send_env();
    }

    /// The environment to every pane's connection, for the sessions it starts.
    fn send_env(&mut self) {
        let env = self.session_env().vars();
        for pane in self.panes.all.values_mut() {
            pane.send(Request::Environment(env.clone()));
        }
    }

    pub(super) fn cwd(&self) -> Option<std::path::PathBuf> {
        self.cwd.clone().or_else(|| std::env::current_dir().ok())
    }

    /// Connects again (to the new daemon) and shows what was shown: the window's connection,
    /// then each pane's. While the daemon is still starting it is tried again at every tick,
    /// the window saying so on its line, until `RECONNECT_FOR` has gone; then the window closes.
    pub fn reconnect(&mut self) {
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
            let size = self.grid_of(id);
            let Some(pane) = self.panes.all.get_mut(&id) else { continue };
            pane.connected(conn, size, &self.shared, overlaid);
            if id == self.panes.focus && !pane.name.is_empty() {
                pane.send(Request::Focus(self.focused));
            }
        }
    }

    /// No daemon to connect to: the window closes.
    fn gone(&mut self, err: std::io::Error) {
        eprintln!("subline-terminal: the daemon went away: {err}");
        self.exit();
    }

    /// The window's colours to every pane's session.
    fn send_colors(&mut self) {
        let overlaid = self.page.is_some();
        for pane in self.panes.all.values_mut() {
            pane.send_colors(&self.shared, overlaid);
        }
    }

    /// The window in `color_theme`'s colours for now, or (none) in its own again.
    fn preview(&mut self, color_theme: Option<color_themes::ColorTheme>) {
        let previewed = color_theme.and_then(|s| s.palette_of().ok());
        self.shared.palette = previewed.unwrap_or_else(|| self.shared.config.palette.clone());
        self.shared.palette.opacity = self.shared.config.palette.opacity;
    }

    /// The window's own colours again once no colour theme is being previewed (the list left
    /// another way than its Esc: another page, or the overlay closed).
    pub(super) fn preview_kept(&mut self) {
        if !self.page.as_ref().is_some_and(picker::Picker::previewing) {
            self.shared.palette = self.shared.config.palette.clone();
            self.font_kept();
        }
    }

    /// The settings' own font again, if another was being shown.
    fn font_kept(&mut self) {
        if std::mem::take(&mut self.font_previewed) {
            let family = self.shared.config.font.clone();
            self.set_family(family.as_deref());
        }
    }

    /// The text in `family` (none: the system's), and the grid that fits in it.
    fn set_family(&mut self, family: Option<&str>) {
        self.shared.fonts = Fonts::new(family, self.font_size * self.shared.scale as f32, self.shared.config.line_height);
        self.shared.out.push(Effect::ForgetGlyphs);
        self.fit();
        self.changed();
    }

    /// The OS's light or dark mode, as the window reads it now: the colours are its colour
    /// theme's from here on, at once when it changed.
    pub fn set_appearance(&mut self, appearance: config::Appearance) {
        if appearance == self.shared.config.appearance {
            return;
        }
        self.shared.config.appearance = appearance;
        if let Some(page) = &mut self.page {
            page.set_appearance(appearance);
        }
        self.config_stamp.clear();
        self.reload();
    }

    /// The settings file changed, or the colour theme of one's own it names: what they say now,
    /// at once.
    pub(super) fn reload(&mut self) {
        // Taken before the files are read, with the theme they named last: a theme newly named
        // is read once more at the next look.
        let stamp = color_themes::stamp(self.shared.config.theme_in_use());
        if stamp == self.config_stamp {
            return;
        }
        self.config_stamp = stamp;
        let (mut config, warnings) = config::Config::load_in(self.shared.config.appearance);
        for w in &warnings {
            eprintln!("subline-terminal: {}: {w}", config::path().display());
        }
        if let Some(first) = warnings.first() {
            let file = config::path().file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            self.tell(format!("{file}: {first}"), Tone::Alarm, TOLD_FOR);
        }
        let old = &self.shared.config;
        if config.font != old.font || std::mem::take(&mut self.font_previewed) {
            self.shared.fonts = Fonts::new(config.font.as_deref(), self.font_size * self.shared.scale as f32, config.line_height);
            self.shared.out.push(Effect::ForgetGlyphs);
        }
        let old = &self.shared.config;
        let size = if config.size != old.size { config.size } else { self.font_size };
        let wrap = (config.wrap != old.wrap).then_some(!config.wrap);
        if self.pointer.grab == Some(Grab::Edge) {
            config.sidebar_width = old.sidebar_width;
        }
        let env = config.session_env() != old.session_env();
        let simple = config.simple != old.simple;
        if config.keys != old.keys || config.language != old.language {
            self.shared.out.push(Effect::Menu);
        }
        self.shared.fonts.line = config.line_height;
        self.shared.palette = config.palette.clone();
        lang::set(lang::resolve(config.language));
        self.sidebar.list.set_keymap(&config.keys);
        self.sidebar.list.preview = config.preview_lines;
        if simple {
            self.sidebar.list.simple = config.simple;
        }
        if let Some(page) = &mut self.page {
            page.set_keymap(&config.keys);
        }
        self.shared.config = config;
        if env {
            self.send_env();
        }
        self.send_colors();
        if let Some(unwrap) = wrap {
            for pane in self.panes.all.values_mut() {
                pane.set_unwrap(&mut self.shared, unwrap);
            }
        }
        self.set_font_size(size);
        self.set_title();
    }
}
