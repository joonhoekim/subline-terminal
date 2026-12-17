//! The command history over the right side and the command palette.

use super::*;

/// Where output opened as a file is written: the user's cache, else the system's temporary
/// folder (`$SUBLINE_TERMINAL_OUTPUT` for tests).
fn output_dir() -> std::path::PathBuf {
    let var = |name: &str| std::env::var_os(name).map(std::path::PathBuf::from).filter(|p| p.is_absolute());
    if let Some(dir) = var("SUBLINE_TERMINAL_OUTPUT") {
        return dir;
    }
    let cache = if cfg!(windows) {
        var("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        std::env::home_dir().map(|home| home.join("Library/Caches"))
    } else {
        var("XDG_CACHE_HOME").or_else(|| std::env::home_dir().map(|home| home.join(".cache")))
    };
    cache.unwrap_or_else(std::env::temp_dir).join("subline-terminal").join("output")
}

impl Shared {
    /// `text` written to a file of its own, named after session `name`, and opened in what
    /// opens files; files written so more than a day ago go.
    pub(super) fn open_text(&mut self, name: &str, text: &str) {
        let dir = output_dir();
        if let Err(err) = std::fs::create_dir_all(&dir) {
            return self.failed(format!("{}: {err}", dir.display()));
        }
        let day = std::time::Duration::from_secs(24 * 60 * 60);
        for old in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if old.metadata().and_then(|m| m.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age > day)) {
                let _ = std::fs::remove_file(old.path());
            }
        }
        let name: String = name.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' }).collect();
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let path = dir.join(format!("{name}-{at}.txt"));
        match std::fs::write(&path, text) {
            Ok(()) => self.open(&path.to_string_lossy()),
            Err(err) => self.failed(format!("{}: {err}", path.display())),
        }
    }
}

impl View {
    /// The commands typed in the session over its right side, with the keys.
    pub(super) fn open_history(&mut self) {
        self.side_unfocus();
        self.palette = None;
        let pane = self.pane_mut();
        pane.find = None;
        pane.command_history = Some(CommandHistory::default());
        pane.send(Request::History);
        self.changed();
    }

    pub(super) fn history_key(&mut self, event: &Key, action: Option<bindings::Action>) {
        use bindings::{Action, Local, Place};
        let local = self.shared.config.keys.local(Place::History, event.keysym, &self.modifiers);
        let Some(h) = &mut self.pane_mut().command_history else { return };
        let n = h.commands.len();
        match (event.keysym, action) {
            (_, Some(Action::History)) | (Keysym::Escape, _) => self.pane_mut().command_history = None,
            (_, Some(action @ (Action::FontBigger | Action::FontSmaller | Action::FontReset | Action::CloseWindow | Action::ClosePane | Action::Palette))) => {
                self.perform(action);
            }
            // The newest is lowest: Up goes to older ones.
            (Keysym::Up, _) => h.selected = crate::tui::step(h.selected, n, true),
            (Keysym::Down, _) => h.selected = crate::tui::step(h.selected, n, false),
            _ if local == Some(Local::HistoryInsert) => self.history_insert(),
            (Keysym::Return | Keysym::KP_Enter, _) => self.history_go(None),
            (_, Some(Action::OpenOutput)) => self.history_output(None, OutputTo::File),
            _ if local == Some(Local::HistoryCopy) => self.history_copy(None),
            _ if local == Some(Local::HistoryCopyCommand) => {
                if let Some(text) = self.history_command() {
                    self.shared.set_clipboard(text);
                }
            }
            _ if local == Some(Local::HistoryCopyBoth) => {
                if let Some(text) = self.history_command() {
                    self.history_output(None, OutputTo::ClipboardUnder(text));
                }
            }
            _ => {}
        }
        self.changed();
    }

    /// Scrolls to command `i` (the chosen one when none), its prompt at the top; the history goes.
    fn history_go(&mut self, i: Option<usize>) {
        let Some(h) = self.pane_mut().command_history.take() else { return };
        if let Some(c) = h.commands.get(i.unwrap_or(h.selected)) {
            let place = self.place();
            let (pane, shared) = self.parts();
            pane.show_line(shared, &place, c.line, true);
        }
        self.changed();
    }

    /// Copies command `i`'s output (the chosen one's when none).
    fn history_copy(&mut self, i: Option<usize>) {
        self.history_output(i, OutputTo::Clipboard);
    }

    /// Asks for command `i`'s output (the chosen one's when none), to go `to` when it comes.
    fn history_output(&mut self, i: Option<usize>, to: OutputTo) {
        let pane = self.pane_mut();
        let Some(line) = pane.command_history.as_ref().and_then(|h| h.commands.get(i.unwrap_or(h.selected))).map(|c| c.line) else { return };
        pane.output_to = to;
        pane.send(Request::CommandOutput { below: line });
    }

    fn history_command(&self) -> Option<String> {
        self.pane().command_history.as_ref().and_then(|h| h.commands.get(h.selected)).map(|c| c.text.clone())
    }

    /// The chosen command typed at the prompt, not run: only while the shell is in front, and a
    /// command of many lines only where it is taken as pasted (each line would run).
    fn history_insert(&mut self) {
        let Some(text) = self.history_command() else { return };
        let info = self.shown_info();
        let pane = self.pane();
        let at_prompt = pane.ended.is_none() && info.is_some_and(|s| s.program.is_none()) && pane.screen.as_ref().is_some_and(|s| !s.modes.alt_screen);
        if !at_prompt || (text.contains('\n') && !pane.bracketed()) {
            return;
        }
        self.pane_mut().command_history = None;
        self.paste_now(self.panes.focus, text.replace('\n', "\r"));
    }

    /// Where pane `id`'s history lies over its right side, buffer pixels: over the terminal
    /// area's, across, when the pane is narrower than the history's least width.
    fn history_rect(&self, a: &Arrangement, id: PaneId) -> Option<Rect> {
        self.panes.all[&id].command_history.as_ref()?;
        let tile = a.tile(id);
        let (pad, cw) = (self.pad(), self.shared.fonts.cell_width);
        let top = tile.body.y + pad;
        let bottom = a.lines.over(id, tile).map_or(tile.body.bottom() - pad, |(_, r)| r.y);
        let least = 24.0 * cw;
        let (right, room) = if tile.text.w >= least {
            (tile.body.right(), tile.text.w)
        } else {
            let area = self.area();
            (area.right(), area.w - 2.0 * pad)
        };
        let w = (48.0 * cw).min(room * 0.6).max(room.min(least));
        Some(Rect::new(right - pad - w, top, w, (bottom - top).max(0.0)))
    }

    /// Pane `id`'s history's rows, the newest lowest, those that fit around the chosen one.
    pub(super) fn history_rows(&self, a: &Arrangement, id: PaneId) -> Option<Vec<HistoryRow>> {
        let h = self.panes.all[&id].command_history.as_ref()?;
        let rect = self.history_rect(a, id)?;
        let (cw, ch) = (self.shared.fonts.cell_width, self.shared.fonts.cell_height);
        let row_h = (ch * 1.5).round();
        let fit = ((rect.h / row_h).floor() as usize).max(1);
        let first = h.selected.saturating_sub(fit - 1);
        let p = &self.shared.palette;
        let width = |s: &str| unicode_width::UnicodeWidthStr::width(s) as f32 * cw;
        let rows = h
            .commands
            .iter()
            .enumerate()
            .skip(first)
            .take(fit)
            .enumerate()
            .map(|(k, (i, c))| {
                let chosen = i == h.selected;
                let bg = if chosen { p.mix(0.24) } else { p.mix(0.1) };
                let y = rect.y + rect.h - row_h * (k + 1) as f32;
                let (mark, colour) = match (c.done, c.status) {
                    (false, _) => ("…".to_owned(), p.rgb(proto::Color::Indexed(3))),
                    (true, Some(0)) => ("✓".to_owned(), p.rgb(proto::Color::Indexed(2))),
                    (true, Some(s)) => (format!("✗{s}"), p.rgb(proto::Color::Indexed(1))),
                    (true, None) => ("·".to_owned(), p.mix(0.55)),
                };
                let time = match (c.done, c.ms) {
                    (false, _) => lang::t().running.to_owned(),
                    (true, Some(ms)) => took(ms),
                    (true, None) => String::new(),
                };
                let copy = lang::t().copy.to_owned();
                let copy_w = width(&copy) + 2.0 * cw;
                let time_w = if time.is_empty() { 0.0 } else { width(&time) + cw };
                let mark_w = 5.0 * cw;
                let text_w = (rect.w - mark_w - time_w - copy_w).max(0.0);
                let room = (text_w / cw).floor().max(1.0) as usize - 1;
                let text = crate::tui::fit(&c.text, room);
                let text = format!("{text}{}", " ".repeat(room.saturating_sub(unicode_width::UnicodeWidthStr::width(text.as_str()))));
                HistoryRow {
                    index: i,
                    labels: [
                        Label { text: mark, rect: Rect::new(rect.x, y, mark_w, row_h), bg, fg: colour, bold: true, alpha: 0.97 },
                        // Labels centre their words: each is as wide as its words, the row's
                        // background drawn under the words'.
                        Label {
                            text: text.clone(),
                            rect: Rect::new(rect.x + mark_w, y, rect.w - mark_w - copy_w, row_h),
                            bg,
                            fg: p.foreground,
                            bold: chosen,
                            alpha: 0.97,
                        },
                        Label {
                            text: time,
                            rect: Rect::new(rect.x + rect.w - copy_w - time_w, y, time_w, row_h),
                            bg,
                            fg: p.mix(0.55),
                            bold: false,
                            alpha: 0.0,
                        },
                        Label {
                            text: copy,
                            rect: Rect::new(rect.x + rect.w - copy_w, y, copy_w, row_h),
                            bg: p.mix(0.18),
                            fg: p.foreground,
                            bold: false,
                            alpha: 0.97,
                        },
                    ],
                }
            })
            .collect();
        Some(rows)
    }

    /// Pane `id`'s history's ground, under its rows: with nothing in it, why.
    pub(super) fn history_body(&self, a: &Arrangement, id: PaneId) -> Option<Label> {
        let rect = self.history_rect(a, id)?;
        let empty = self.panes.all[&id].command_history.as_ref().is_some_and(|h| h.heard && h.commands.is_empty());
        let mut text = if empty { lang::t().history_empty } else { "" };
        if unicode_width::UnicodeWidthStr::width(text) as f32 * self.shared.fonts.cell_width > rect.w {
            text = text.split(" · ").next().unwrap_or_default();
        }
        let p = &self.shared.palette;
        let (text, fg) = (text.to_owned(), p.mix(0.55));
        Some(Label { text, rect, bg: p.mix(0.06), fg, bold: false, alpha: 0.97 })
    }

    /// A press while the focused pane's history is shown: a row goes to its command, its button
    /// copies the output, the line keeps it, elsewhere puts it away.
    pub(super) fn history_press(&mut self, at: (f64, f64)) {
        let a = self.arrangement();
        let rows = self.history_rows(&a, self.panes.focus).unwrap_or_default();
        if let Some(row) = rows.iter().find(|r| {
            let (first, last) = (r.labels[0].rect, r.labels[3].rect);
            self.inside(at, Rect { w: last.right() - first.x, ..first })
        }) {
            if self.inside(at, row.labels[3].rect) {
                return self.history_copy(Some(row.index));
            }
            return self.history_go(Some(row.index));
        }
        if self.history_rect(&a, self.panes.focus).is_some_and(|r| self.inside(at, r)) || self.context_line().is_some_and(|l| self.inside(at, l[0].rect)) {
            return;
        }
        self.pane_mut().command_history = None;
        self.changed();
    }

    /// The command palette up, with the keys.
    pub(super) fn open_palette(&mut self) {
        self.keys_away();
        self.side_unfocus();
        let pane = self.pane_mut();
        pane.find = None;
        pane.command_history = None;
        let sessions: Vec<String> = self.sidebar.list.sessions.iter().filter(|s| !self.shows(&s.name) && s.ended.is_none()).map(|s| s.name.clone()).collect();
        let machines: Vec<String> = self.conns.machines().into_iter().filter(|m| Some(m) != self.machine.as_ref()).collect();
        self.palette =
            Some(crate::command_palette::Commands::new(&self.shared.config.keys, &sessions, crate::color_themes::names(), &machines, self.machine.is_some()));
        self.changed();
    }

    /// The machines' dialog up, with the keys: the palette listing the machines alone.
    pub(super) fn open_machines(&mut self) {
        self.open_palette();
        let machines: Vec<String> = self.conns.machines().into_iter().filter(|m| Some(m) != self.machine.as_ref()).collect();
        self.palette = Some(crate::command_palette::Commands::machines(&machines, self.machine.is_some()));
    }

    /// A key while the palette is up: the keys that change the window go on doing so.
    pub(super) fn palette_key(&mut self, event: &Key, action: Option<bindings::Action>) {
        use bindings::Action;
        if let Some(action @ (Action::FontBigger | Action::FontSmaller | Action::FontReset | Action::CloseWindow | Action::ClosePane)) = action {
            self.perform(action);
            return;
        }
        if action == Some(Action::Palette) || action == Some(Action::Machines) {
            self.palette = None;
            return self.changed();
        }
        let m = self.modifiers;
        let done = self.palette.as_mut().and_then(|c| c.key(event, &m));
        self.palette_done(done);
    }

    fn palette_done(&mut self, done: Option<crate::command_palette::Done>) {
        use crate::command_palette::{Done, Entry, Kind};
        match done {
            None => {}
            Some(Done::Close) => self.palette = None,
            // The machines' dialog stays while its machine is reached, to say how that went.
            Some(Done::Run(Entry::Machine(host))) if self.palette.as_ref().is_some_and(|c| c.kind == Kind::Machines) => self.open_machine(host),
            Some(Done::Run(entry)) => {
                self.palette = None;
                match entry {
                    Entry::Action(action) => {
                        self.perform(action);
                    }
                    Entry::Layout(panes::Mode::Auto) => self.change_to_auto(),
                    Entry::Layout(mode) => self.rearrange(|tree, _, room, master| tree.set_mode(mode, room, master)),
                    Entry::Session(name) => self.choose(picker::Choice::Attach(name)),
                    Entry::Beside(name) => self.open_beside(name),
                    Entry::Setting(key) => {
                        self.open_settings();
                        if let Some(page) = &mut self.page {
                            page.typed(key);
                        }
                    }
                    Entry::Theme(name) => {
                        let key = self.shared.config.theme_key();
                        self.shared.write_setting(key, name.as_str());
                    }
                    Entry::Machine(host) => self.open_machine(host),
                    Entry::ThisMachine => self.shared.out.push(Effect::OpenMachine(None)),
                }
            }
        }
        self.changed();
    }

    /// What the palette finds, as rows over the terminal area above the window's line, the
    /// chosen one marked: each row's place in what is found, and its words and side.
    pub(super) fn palette_rows(&self) -> Option<Vec<(usize, [Label; 3])>> {
        let commands = self.palette.as_ref()?;
        self.window_line()?;
        let line = self.window_line_rect();
        let found = commands.found();
        let (cw, ch) = (self.shared.fonts.cell_width, self.shared.fonts.cell_height);
        let h = (ch * 1.5).round();
        let top = self.area().y + self.pad();
        let fit = (((line.y - top) / h).floor().max(1.0) as usize).min(10);
        let first = commands.selected.saturating_sub(fit - 1);
        let p = &self.shared.palette;
        let width = |s: &str| unicode_width::UnicodeWidthStr::width(s) as f32 * cw;
        let shown: Vec<_> = found.iter().enumerate().skip(first).take(fit).collect();
        let rows = shown
            .iter()
            .rev()
            .enumerate()
            .map(|(k, (i, (item, _)))| {
                let chosen = *i == commands.selected;
                let bg = match (self.pointer.pressed, self.pointer.hover) {
                    (Some(Target::Palette(h)), _) if h == *i => p.mix(0.32),
                    _ if chosen => p.mix(0.24),
                    (None, Some(Target::Palette(h))) if h == *i => p.mix(0.16),
                    _ => p.mix(0.1),
                };
                let rect = Rect::new(line.x, line.y - h * (k + 1) as f32, line.w, h);
                let side_w = (width(&item.side) + 2.0 * cw).min(rect.w / 2.0);
                let words_w = (width(&item.words) + 2.0 * cw).min(rect.w - side_w);
                (
                    *i,
                    [
                        Label { text: String::new(), rect, bg, fg: p.foreground, bold: false, alpha: 0.97 },
                        Label { text: item.words.clone(), rect: Rect::new(rect.x, rect.y, words_w, h), bg, fg: p.foreground, bold: chosen, alpha: 0.0 },
                        Label {
                            text: item.side.clone(),
                            rect: Rect::new(rect.x + rect.w - side_w, rect.y, side_w, h),
                            bg,
                            fg: if item.alarm { p.rgb(proto::Color::Indexed(1)) } else { p.mix(0.55) },
                            bold: false,
                            alpha: 0.0,
                        },
                    ],
                )
            })
            .collect();
        Some(rows)
    }

    /// A press while the palette is up: a row is done, the line keeps it, elsewhere puts it away.
    pub(super) fn palette_press(&mut self, at: (f64, f64)) {
        let row = self.palette_rows().unwrap_or_default().into_iter().find(|(_, l)| self.inside(at, l[0].rect)).map(|(i, _)| i);
        if let Some(i) = row {
            let done = self.palette.as_mut().and_then(|c| c.press(i));
            return self.palette_done(done);
        }
        if self.inside(at, self.window_line_rect()) {
            return;
        }
        self.palette = None;
        self.changed();
    }
}

/// A row of the history: which command, its labels (the row, its words, its time and the copy
/// button).
pub(super) struct HistoryRow {
    index: usize,
    pub(super) labels: [Label; 4],
}
