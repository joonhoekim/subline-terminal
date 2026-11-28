//! The command history over the right side and the command palette.

use super::*;

/// Where output opened as a file is written: the user's cache, else the system's temporary
/// folder (`$SUBLINE_TERMINAL_OUTPUT` for tests).
fn output_dir() -> Option<std::path::PathBuf> {
    let var = |name: &str| std::env::var_os(name).map(std::path::PathBuf::from).filter(|p| p.is_absolute());
    if let Some(dir) = var("SUBLINE_TERMINAL_OUTPUT") {
        return Some(dir);
    }
    let cache = if cfg!(windows) {
        var("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        std::env::home_dir().map(|home| home.join("Library/Caches"))
    } else {
        var("XDG_CACHE_HOME").or_else(|| std::env::home_dir().map(|home| home.join(".cache")))
    };
    Some(cache.unwrap_or_else(std::env::temp_dir).join("subline-terminal").join("output"))
}

impl View {
    /// The commands typed in the session over its right side, with the keys.
    pub(super) fn open_history(&mut self) {
        self.side_unfocus();
        self.find = None;
        self.commands = None;
        self.history = Some(History::default());
        self.send(Request::History);
        self.changed();
    }

    pub(super) fn history_key(&mut self, event: &Key, action: Option<bindings::Action>) {
        use bindings::{Action, Local, Place};
        let local = self.config.keys.local(Place::History, event.keysym, &self.modifiers);
        let Some(h) = &mut self.history else { return };
        let n = h.commands.len();
        match (event.keysym, action) {
            (_, Some(Action::History)) | (Keysym::Escape, _) => self.history = None,
            (_, Some(action @ (Action::FontBigger | Action::FontSmaller | Action::FontReset | Action::CloseWindow | Action::Palette))) => {
                self.perform(action);
            }
            // The newest is lowest: Up goes to older ones.
            (Keysym::Up, _) if n > 0 => h.selected = (h.selected + 1).min(n - 1),
            (Keysym::Down, _) => h.selected = h.selected.saturating_sub(1),
            _ if local == Some(Local::HistoryInsert) => self.history_insert(),
            (Keysym::Return | Keysym::KP_Enter, _) => self.history_go(None),
            (_, Some(Action::OpenOutput)) => self.history_output(None, OutputTo::File),
            _ if local == Some(Local::HistoryCopy) => self.history_copy(None),
            _ if local == Some(Local::HistoryCopyCommand) => {
                if let Some(text) = self.history_command() {
                    self.set_clipboard(text);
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
        let Some(h) = self.history.take() else { return };
        if let Some(c) = h.commands.get(i.unwrap_or(h.selected)) {
            self.show_line(c.line, true);
        }
        self.changed();
    }

    /// Copies command `i`'s output (the chosen one's when none).
    fn history_copy(&mut self, i: Option<usize>) {
        self.history_output(i, OutputTo::Clipboard);
    }

    /// Asks for command `i`'s output (the chosen one's when none), to go `to` when it comes.
    fn history_output(&mut self, i: Option<usize>, to: OutputTo) {
        let Some(line) = self.history.as_ref().and_then(|h| h.commands.get(i.unwrap_or(h.selected))).map(|c| c.line) else { return };
        self.output_to = to;
        self.send(Request::CommandOutput { below: line });
    }

    fn history_command(&self) -> Option<String> {
        self.history.as_ref().and_then(|h| h.commands.get(h.selected)).map(|c| c.text.clone())
    }

    /// The chosen command typed at the prompt, not run: only while the shell is in front, and a
    /// command of many lines only where it is taken as pasted (each line would run).
    fn history_insert(&mut self) {
        let Some(text) = self.history_command() else { return };
        let info = self.list.sessions.iter().find(|s| s.name == self.name);
        let at_prompt = self.ended.is_none() && info.is_some_and(|s| s.program.is_none()) && self.screen.as_ref().is_some_and(|s| !s.modes.alt_screen);
        let pasted = self.screen.as_ref().is_some_and(|s| s.modes.bracketed_paste);
        if !at_prompt || (text.contains('\n') && !pasted) {
            return;
        }
        self.history = None;
        self.paste_now(text.replace('\n', "\r"));
    }

    /// A command's output, come from the daemon, goes where it was asked for.
    pub(super) fn output_came(&mut self, text: String) {
        match std::mem::take(&mut self.output_to) {
            OutputTo::Clipboard => self.set_clipboard(text),
            OutputTo::ClipboardUnder(command) => self.set_clipboard(format!("$ {command}\n{text}")),
            OutputTo::File => self.open_text(&text),
        }
    }

    /// `text` written to a file of its own and opened in what opens files; files written so
    /// more than a day ago go.
    pub(super) fn open_text(&mut self, text: &str) {
        let Some(dir) = output_dir() else { return };
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let day = std::time::Duration::from_secs(24 * 60 * 60);
        for old in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if old.metadata().and_then(|m| m.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age > day)) {
                let _ = std::fs::remove_file(old.path());
            }
        }
        let name: String = self.name.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' }).collect();
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let path = dir.join(format!("{name}-{at}.txt"));
        match std::fs::write(&path, text) {
            Ok(()) => self.open(&path.to_string_lossy()),
            Err(err) => eprintln!("subline-terminal: {}: {err}", path.display()),
        }
    }

    /// Where the history lies over the session's right side, buffer pixels.
    fn history_rect(&self) -> Option<(f32, f32, f32, f32)> {
        self.history.as_ref()?;
        let (bw, bh) = self.buffer_size();
        let pad = self.pad();
        let top = self.bar_height() + pad;
        let bottom = self.context_line().map_or(bh as f32 - pad, |l| l[0].rect.1);
        let pane = bw as f32 - self.pane_left().max(pad) - pad;
        let w = (48.0 * self.fonts.cell_width).min(pane * 0.6).max(pane.min(24.0 * self.fonts.cell_width));
        Some((bw as f32 - pad - w, top, w, (bottom - top).max(0.0)))
    }

    /// The history's rows, the newest lowest, those that fit around the chosen one.
    pub(super) fn history_rows(&self) -> Option<Vec<HistoryRow>> {
        let h = self.history.as_ref()?;
        let rect = self.history_rect()?;
        let (cw, ch) = (self.fonts.cell_width, self.fonts.cell_height);
        let row_h = (ch * 1.5).round();
        let fit = ((rect.3 / row_h).floor() as usize).max(1);
        let first = h.selected.saturating_sub(fit - 1);
        let p = &self.palette;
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
                let y = rect.1 + rect.3 - row_h * (k + 1) as f32;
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
                let text_w = (rect.2 - mark_w - time_w - copy_w).max(0.0);
                let room = (text_w / cw).floor().max(1.0) as usize - 1;
                let text = crate::tui::fit(&c.text, room);
                let text = format!("{text}{}", " ".repeat(room.saturating_sub(unicode_width::UnicodeWidthStr::width(text.as_str()))));
                HistoryRow {
                    index: i,
                    labels: [
                        Label { text: mark, rect: (rect.0, y, mark_w, row_h), bg, fg: colour, bold: true, alpha: 0.97 },
                        // Labels centre their words: each is as wide as its words, the row's
                        // background drawn under the words'.
                        Label {
                            text: text.clone(),
                            rect: (rect.0 + mark_w, y, rect.2 - mark_w - copy_w, row_h),
                            bg,
                            fg: p.foreground,
                            bold: chosen,
                            alpha: 0.97,
                        },
                        Label { text: time, rect: (rect.0 + rect.2 - copy_w - time_w, y, time_w, row_h), bg, fg: p.mix(0.55), bold: false, alpha: 0.0 },
                        Label { text: copy, rect: (rect.0 + rect.2 - copy_w, y, copy_w, row_h), bg: p.mix(0.18), fg: p.foreground, bold: false, alpha: 0.97 },
                    ],
                }
            })
            .collect();
        Some(rows)
    }

    /// The history's ground, under its rows: with nothing in it, why.
    pub(super) fn history_body(&self) -> Option<Label> {
        let rect = self.history_rect()?;
        let empty = self.history.as_ref().is_some_and(|h| h.heard && h.commands.is_empty());
        let mut text = if empty { lang::t().history_empty } else { "" };
        if unicode_width::UnicodeWidthStr::width(text) as f32 * self.fonts.cell_width > rect.2 {
            text = text.split(" · ").next().unwrap_or_default();
        }
        let (text, fg) = (text.to_owned(), self.palette.mix(0.55));
        Some(Label { text, rect, bg: self.palette.mix(0.06), fg, bold: false, alpha: 0.97 })
    }

    /// A press while the history is shown: a row goes to its command, its button copies the
    /// output, the line keeps it, elsewhere puts it away.
    pub(super) fn history_press(&mut self, at: (f64, f64)) {
        let rows = self.history_rows().unwrap_or_default();
        if let Some(row) = rows.iter().find(|r| {
            self.inside(at, (r.labels[0].rect.0, r.labels[0].rect.1, r.labels[3].rect.0 + r.labels[3].rect.2 - r.labels[0].rect.0, r.labels[0].rect.3))
        }) {
            if self.inside(at, row.labels[3].rect) {
                return self.history_copy(Some(row.index));
            }
            return self.history_go(Some(row.index));
        }
        if self.history_rect().is_some_and(|r| self.inside(at, r)) || self.context_line().is_some_and(|l| self.inside(at, l[0].rect)) {
            return;
        }
        self.history = None;
        self.changed();
    }

    /// The command palette up, with the keys.
    pub(super) fn open_palette(&mut self) {
        self.side_unfocus();
        self.find = None;
        self.history = None;
        let sessions: Vec<String> = self.list.sessions.iter().filter(|s| s.name != self.name && s.ended.is_none()).map(|s| s.name.clone()).collect();
        self.commands = Some(crate::commands::Commands::new(&self.config.keys, &sessions, crate::schemes::names()));
        self.changed();
    }

    /// A key while the palette is up: the keys that change the window go on doing so.
    pub(super) fn palette_key(&mut self, event: &Key, action: Option<bindings::Action>) {
        use bindings::Action;
        if let Some(action @ (Action::FontBigger | Action::FontSmaller | Action::FontReset | Action::CloseWindow)) = action {
            self.perform(action);
            return;
        }
        if action == Some(Action::Palette) {
            self.commands = None;
            return self.changed();
        }
        let m = self.modifiers;
        let done = self.commands.as_mut().and_then(|c| c.key(event, &m));
        self.palette_done(done);
    }

    fn palette_done(&mut self, done: Option<crate::commands::Done>) {
        use crate::commands::{Done, Entry};
        match done {
            None => {}
            Some(Done::Close) => self.commands = None,
            Some(Done::Run(entry)) => {
                self.commands = None;
                match entry {
                    Entry::Action(action) => {
                        self.perform(action);
                    }
                    Entry::Session(name) => self.choose(picker::Choice::Attach(name)),
                    Entry::Setting(key) => {
                        self.open_settings();
                        if let Some(page) = &mut self.picker {
                            page.typed(key);
                        }
                    }
                    Entry::Theme(name) => {
                        write_setting("colors.theme", name.as_str());
                    }
                }
            }
        }
        self.changed();
    }

    /// What the palette finds, as rows over the pane above the context line, the chosen one
    /// marked: each row's place in what is found, and its words and side.
    pub(super) fn palette_rows(&self) -> Option<Vec<(usize, [Label; 3])>> {
        let commands = self.commands.as_ref()?;
        let line = self.context_line()?[0].rect;
        let found = commands.found();
        let (cw, ch) = (self.fonts.cell_width, self.fonts.cell_height);
        let h = (ch * 1.5).round();
        let top = self.bar_height() + self.pad();
        let fit = (((line.1 - top) / h).floor().max(1.0) as usize).min(10);
        let first = commands.selected.saturating_sub(fit - 1);
        let p = &self.palette;
        let width = |s: &str| unicode_width::UnicodeWidthStr::width(s) as f32 * cw;
        let shown: Vec<_> = found.iter().enumerate().skip(first).take(fit).collect();
        let rows = shown
            .iter()
            .rev()
            .enumerate()
            .map(|(k, (i, (item, _)))| {
                let chosen = *i == commands.selected;
                let bg = match (self.pressed, self.hover) {
                    (Some(Target::Palette(h)), _) if h == *i => p.mix(0.32),
                    _ if chosen => p.mix(0.24),
                    (None, Some(Target::Palette(h))) if h == *i => p.mix(0.16),
                    _ => p.mix(0.1),
                };
                let rect = (line.0, line.1 - h * (k + 1) as f32, line.2, h);
                let side_w = (width(&item.side) + 2.0 * cw).min(rect.2 / 2.0);
                let words_w = (width(&item.words) + 2.0 * cw).min(rect.2 - side_w);
                (
                    *i,
                    [
                        Label { text: String::new(), rect, bg, fg: p.foreground, bold: false, alpha: 0.97 },
                        Label { text: item.words.clone(), rect: (rect.0, rect.1, words_w, h), bg, fg: p.foreground, bold: chosen, alpha: 0.0 },
                        Label { text: item.side.clone(), rect: (rect.0 + rect.2 - side_w, rect.1, side_w, h), bg, fg: p.mix(0.55), bold: false, alpha: 0.0 },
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
            let done = self.commands.as_mut().and_then(|c| c.press(i));
            return self.palette_done(done);
        }
        if self.context_line().is_some_and(|l| self.inside(at, l[0].rect)) {
            return;
        }
        self.commands = None;
        self.changed();
    }
}
