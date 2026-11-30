//! The session shown: the daemon's notices, choosing and switching sessions, the settings read again.

use super::*;

impl View {
    pub(super) fn set_title(&mut self) {
        let title = match () {
            _ if self.picker.is_some() => lang::t().picker_title.to_owned(),
            _ if self.title.is_empty() => self.name.clone(),
            _ => format!("{} — {}", self.name, self.title),
        };
        self.out.push(Effect::Title(title.clone()));
        self.window_title = title;
        if self.bar_height() > 0.0 {
            self.changed();
        }
    }

    pub fn notice(&mut self, notice: Notice) {
        let notice = match notice {
            // Rows of the screen shown, on it.
            Notice::Rows(rows) => {
                let Some(mut screen) = self.screen.take() else { return };
                if !screen.apply(rows) {
                    return;
                }
                Notice::Screen(screen)
            }
            n => n,
        };
        match notice {
            Notice::Screen(screen) => {
                (self.link_under, self.link_cell, self.hints) = (None, None, None);
                // New output moved what is selected up with the rows.
                if let Some(select) = self.select.as_mut().filter(|_| screen.scrolled > 0) {
                    select.cursor.0 += screen.scrolled;
                    if let Some((anchor, _)) = &mut select.anchor {
                        anchor.0 += screen.scrolled;
                    }
                }
                // Output arrived while looking back: the daemon kept the view still by looking
                // further up, and the scroller follows.
                // (A screen answering an older place the window has since scrolled from is no
                // new output.)
                if self.offset > 0 && screen.scrolled > 0 {
                    self.scroller.px += screen.scrolled as f64 * self.fonts.cell_height as f64;
                    self.offset += screen.scrolled;
                    self.unseen = true;
                }
                for id in self.pictures.screen(&screen) {
                    self.send(Request::Image { id });
                }
                let cursor = (screen.cursor.visible && screen.offset == 0).then_some(screen.cursor.col as usize);
                self.screen = Some(screen);
                if let Some(col) = cursor.filter(|_| std::mem::take(&mut self.follow_cursor)) {
                    self.show_col(col);
                }
                self.changed();
            }
            Notice::Attached { name } => {
                if let Some(current) = self.picker.as_mut().and_then(|p| p.current.as_mut()) {
                    current.clone_from(&name);
                }
                self.list.current = Some(name.clone());
                self.list.side_follow();
                if !self.side_focus {
                    self.list.choose_current();
                }
                (self.ended, self.browse) = (None, None);
                self.send(Request::List);
                self.name = name;
                self.set_title();
            }
            Notice::Title(title) => {
                self.title = title;
                self.set_title();
            }
            // The session shown ended: its last screen stays under a bar until another is
            // chosen or it is cleared away.
            Notice::Exited { code } => {
                self.ended = Some(code);
                self.send(Request::List);
                self.changed();
            }
            Notice::Sessions(sessions) => {
                self.list.set_sessions(sessions.clone());
                if !self.side_focus {
                    self.list.choose_current();
                }
                if let Some(picker) = &mut self.picker {
                    picker.set_sessions(sessions);
                }
                if std::mem::take(&mut self.starting) {
                    self.go_recent(None);
                }
                self.changed();
            }
            // Refused while choosing (a name taken): told on the list.
            Notice::Error(err) if self.picker.is_none() && self.side_focus => {
                self.list.error(err);
                self.changed();
            }
            Notice::Error(err) if self.picker.is_some() => {
                if let Some(picker) = &mut self.picker {
                    picker.error(err);
                }
                self.changed();
            }
            Notice::Error(err) => {
                eprintln!("subline-terminal: {err}");
                if self.screen.is_none() {
                    self.exit = true;
                }
            }
            Notice::Clipboard(text) => self.set_clipboard(text),
            Notice::Found(matches) => {
                if let Some(find) = &mut self.find {
                    find.matches = matches;
                    find.current = 0;
                    self.show_found();
                    self.changed();
                }
            }
            Notice::History(commands) => {
                if let Some(h) = &mut self.history {
                    h.commands = commands.clone();
                    h.heard = true;
                    h.selected = h.selected.min(commands.len().saturating_sub(1));
                    self.changed();
                }
            }
            Notice::Prompts(prompts) => {
                self.prompt_lines = prompts.clone();
                self.jump_to_prompt(prompts);
                self.changed();
            }
            Notice::CommandOutput(text) => self.output_came(text),
            Notice::TextRows(rows) => self.select_rows_came(rows),
            Notice::CommandEnded { name, command, status, ms } => {
                let after = (self.config.command_after as f64 * 1000.0) as u64;
                let watched = name == self.name && self.focused;
                if after > 0 && ms >= after && !watched {
                    let how = match status {
                        Some(0) | None => "✓".to_owned(),
                        Some(code) => format!("✕ {code}"),
                    };
                    self.out.push(Effect::Notify { title: name, body: format!("{command} · {how} · {}", took(ms)) });
                }
            }
            Notice::Cwd(cwd) => self.out.push(Effect::NewWindow { args: vec!["new".into()], cwd: cwd.filter(|d| d.is_dir()) }),
            Notice::Notify { title, body } => self.notify(title, body),
            Notice::Bell => self.notify(String::new(), lang::t().bell.into()),
            Notice::Redrawn(done) => {
                if let Some(picker) = &mut self.picker {
                    picker.redrawn(done);
                    self.changed();
                }
            }
            Notice::Peek { name, screen } if self.scrollback_asked && name == self.name => {
                self.scrollback_asked = false;
                if let Some(screen) = screen {
                    let mut lines = screen.text();
                    while lines.last().is_some_and(String::is_empty) {
                        lines.pop();
                    }
                    self.open_text(&(lines.join("\n") + "\n"));
                }
            }
            Notice::Peek { name, screen } => {
                if let Some((_, shown)) = self.browse.as_mut().filter(|(n, _)| *n == name) {
                    *shown = screen;
                    self.changed();
                }
            }
            // A session no window shows asked for a notification: told even while this window
            // has the keys, since it is not what the window shows.
            Notice::Elsewhere { name, title, body } => {
                let title = if title.is_empty() { name } else { format!("{name}: {title}") };
                self.out.push(Effect::Notify { title, body });
            }
            Notice::Image { id, version, width, height, rgba } => {
                if self.pictures.arrived(id, picture::Picture { version, width, height, rgba: rgba.into() }) {
                    self.changed();
                }
            }
            Notice::Hello { .. } | Notice::Rows(_) | Notice::Bytes(_) => {}
        }
    }

    /// The output's scale changed: the buffer, the glyphs and the grid follow.
    pub fn set_scale(&mut self, scale: f64) {
        if scale == self.scale || scale <= 0.0 {
            return;
        }
        self.scale = scale;
        self.out.push(Effect::Resized);
        self.set_font_size(self.font_size);
    }

    /// The window's new logical size: the grid follows.
    pub fn set_size(&mut self, size: (u32, u32)) {
        self.size = size;
        self.out.push(Effect::Resized);
        self.fit();
        self.changed();
    }

    pub(super) fn set_font_size(&mut self, size: f32) {
        self.font_size = size.clamp(6.0, 72.0);
        self.fonts.set_size(self.font_size * self.scale as f32);
        self.fit();
        self.changed();
    }

    pub(super) fn choose(&mut self, choice: picker::Choice) {
        let size = self.grid();
        let cwd = self.cwd();
        let current = self.picker.as_ref().and_then(|p| p.current.clone());
        match choice {
            picker::Choice::New(name) => {
                self.picker = None;
                self.leaving(None);
                self.switched();
                self.send(Request::New { name, size, cwd });
                self.attached_prefs();
                self.sent = Some(size);
            }
            // The list over the session shown, its own chosen: back to it as it was.
            picker::Choice::Attach(name) if current.as_ref() == Some(&name) => self.picker = None,
            picker::Choice::Attach(name) => {
                self.picker = None;
                self.leaving(Some(&name));
                self.switched();
                self.send(Request::Attach { name, size });
                self.attached_prefs();
                self.sent = Some(size);
            }
            picker::Choice::Open(name) => {
                self.out.push(Effect::NewWindow { args: vec!["attach".into(), name], cwd: None });
                if current.is_some() {
                    self.picker = None;
                }
            }
            picker::Choice::Kill(name) => {
                self.send(Request::Kill { name });
                self.send(Request::List);
            }
            picker::Choice::KillAll(names) => {
                for name in names {
                    self.send(Request::Kill { name });
                }
                self.send(Request::List);
            }
            picker::Choice::Rename { from, to } => {
                self.send(Request::Rename { from, to });
                self.send(Request::List);
            }
            picker::Choice::Reload => self.reload(),
            picker::Choice::Prompt => {
                self.reload();
                self.send(Request::RedrawPrompts);
            }
            picker::Choice::Copy(text) => self.set_clipboard(text),
            picker::Choice::Preview(name) => {
                let previewed = name.and_then(|n| schemes::load(&n).ok()).and_then(|s| s.palette_of().ok());
                self.palette = previewed.unwrap_or_else(|| self.config.palette.clone());
                self.palette.opacity = self.config.palette.opacity;
            }
            picker::Choice::Font(Some(name)) => {
                self.font_previewed = true;
                self.set_family(Some(name.as_str()).filter(|n| !n.is_empty()));
            }
            picker::Choice::Font(None) => self.font_kept(),
            picker::Choice::OpenConfig => self.open_config_file(),
            picker::Choice::Settings => self.open_settings(),
            picker::Choice::Collapse => self.toggle_expanded(),
            picker::Choice::Find => self.side_focus(),
            picker::Choice::Close if current.is_some() => self.picker = None,
            picker::Choice::Close => self.exit = true,
        }
        self.set_title();
    }

    /// The settings file in the desktop's editor, made first if missing.
    fn open_config_file(&mut self) {
        let path = config::path();
        if !path.exists() {
            let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
            let _ = std::fs::write(&path, "# subline-terminal's settings: `subline-terminal config schema` lists them.\n");
        }
        self.open(&path.to_string_lossy());
    }

    /// The session shown is left for `to` (a new one: `None`): the one to go back to.
    fn leaving(&mut self, to: Option<&str>) {
        // One that ended is no session to go back to: the one before it stays.
        if !self.name.is_empty() && self.ended.is_none() && to != Some(self.name.as_str()) {
            self.last = Some(self.name.clone());
        }
    }

    /// Another session is coming to this window: what the window kept of the one before goes.
    fn switched(&mut self) {
        self.offset = 0;
        self.asked_above = false;
        self.scroller.reset();
        self.hscroll.reset();
        self.selection = None;
        self.find = None;
        self.unseen = false;
        self.prompt_lines.clear();
        self.pictures.clear();
    }

    /// The daemon went, as an upgrade does. When this program was installed anew too, the new
    /// one takes the window's place, or the client on PATH whose daemon now runs; else the
    /// window connects again.
    pub fn daemon_gone(&mut self) {
        if proto::stamp(&self.exe.0) != self.exe.1 {
            let args = self.reopen_args();
            self.out.push(Effect::Become(self.exe.0.clone(), args));
            return;
        }
        if let Some(client) = proto::client_of_running_daemon(&self.exe.0, std::env::var_os("PATH").as_deref()) {
            let args = self.reopen_args();
            self.out.push(Effect::Become(client, args));
            return;
        }
        self.reconnect();
    }

    /// What `subline-terminal` is given to show this window again: its session, or the picker.
    pub fn reopen_args(&self) -> Vec<String> {
        match self.name.is_empty() {
            true => vec!["pick".to_owned()],
            false => vec!["attach".to_owned(), self.name.clone()],
        }
    }

    /// The folder new sessions start in: this one's own when it was given one, else the
    /// program's.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn set_cwd(&mut self, cwd: std::path::PathBuf) {
        self.cwd = Some(cwd);
    }

    /// The environment new sessions start with, which the window told the daemon: this one's
    /// own when it was given one (`proto::with_shell` of it), else the program's.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn set_env(&mut self, env: Vec<Vec<u8>>) {
        self.env = Some(env);
    }

    pub(super) fn cwd(&self) -> Option<std::path::PathBuf> {
        self.cwd.clone().or_else(|| std::env::current_dir().ok())
    }

    /// Connects again (to the new daemon) and shows what was shown.
    pub fn reconnect(&mut self) {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let stream = loop {
            match proto::connect_or_start() {
                Ok(stream) => break stream,
                Err(_) if std::time::Instant::now() < deadline => std::thread::sleep(Duration::from_millis(100)),
                Err(err) => {
                    eprintln!("subline-terminal: the daemon went away: {err}");
                    self.exit = true;
                    return;
                }
            }
        };
        let Ok(reader) = stream.try_clone() else { return };
        self.daemon = stream;
        self.pictures = picture::Pictures::default();
        self.out.push(Effect::Listen(reader));
        let size = self.grid();
        self.sent = Some(size);
        self.offset = 0;
        self.asked_above = false;
        self.scroller.reset();
        self.send(Request::Subscribe);
        if !self.name.is_empty() {
            let name = self.name.clone();
            self.send(Request::Attach { name, size });
            self.attached_prefs();
            self.send(Request::Focus(self.focused));
        }
    }

    /// A desktop notification for what the program asked, while the window is not looked at.
    fn notify(&mut self, title: String, body: String) {
        if self.focused {
            return;
        }
        let title = if title.is_empty() { self.name.clone() } else { title };
        self.out.push(Effect::Notify { title, body });
    }

    /// What the session hears of this window once it is attached: its colours and how it shows
    /// long lines.
    pub(super) fn attached_prefs(&mut self) {
        self.send_colors();
        if self.unwrap && self.picker.is_none() {
            self.send(Request::Unwrap(true));
        }
    }

    /// The window's colours to the session, which answers programs that ask with them.
    fn send_colors(&mut self) {
        if self.picker.is_none() {
            let colors = self.palette.colors();
            self.send(Request::Colors(colors));
        }
    }

    /// The window's own colours again once no colour theme is being previewed (the list left
    /// another way than its Esc: another page, or the overlay closed).
    pub(super) fn preview_kept(&mut self) {
        if !self.picker.as_ref().is_some_and(picker::Picker::previewing) {
            self.palette = self.config.palette.clone();
            self.font_kept();
        }
    }

    /// The settings' own font again, if another was being shown.
    fn font_kept(&mut self) {
        if std::mem::take(&mut self.font_previewed) {
            let family = self.config.font.clone();
            self.set_family(family.as_deref());
        }
    }

    /// The text in `family` (none: the system's), and the grid that fits in it.
    fn set_family(&mut self, family: Option<&str>) {
        self.fonts = Fonts::new(family, self.font_size * self.scale as f32, self.config.line_height);
        self.out.push(Effect::ForgetGlyphs);
        self.fit();
        self.changed();
    }

    /// The settings file changed: what it says now, at once.
    pub(super) fn reload(&mut self) {
        let stamp = proto::stamp(&config::path());
        if stamp == self.config_stamp {
            return;
        }
        self.config_stamp = stamp;
        let (mut config, warnings) = config::Config::load();
        for w in &warnings {
            eprintln!("subline-terminal: {}: {w}", config::path().display());
        }
        if config.font != self.config.font || std::mem::take(&mut self.font_previewed) {
            self.fonts = Fonts::new(config.font.as_deref(), self.font_size * self.scale as f32, config.line_height);
            self.out.push(Effect::ForgetGlyphs);
        }
        let size = if config.size != self.config.size { config.size } else { self.font_size };
        self.fonts.line = config.line_height;
        let wrap = (config.wrap != self.config.wrap).then_some(!config.wrap);
        self.palette = config.palette.clone();
        lang::set(lang::resolve(&config.language));
        if self.edge_drag {
            config.sidebar_width = self.config.sidebar_width;
        }
        if config.shell != self.config.shell {
            config.for_sessions();
            let env = self.env.clone().map_or_else(proto::environment, proto::with_shell);
            self.send(Request::Environment(env));
        }
        self.list.set_keymap(&config.keys);
        if let Some(page) = &mut self.picker {
            page.set_keymap(&config.keys);
        }
        self.config = config;
        self.send_colors();
        if let Some(unwrap) = wrap {
            self.set_unwrap(unwrap);
        }
        self.set_font_size(size);
        self.set_title();
    }
}
