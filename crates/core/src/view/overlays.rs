//! The command history over the right side and the command palette.

use super::*;
use crate::{config::Style, style::Shape};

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

/// Row height in interface units, shared by history and the palette.
fn row_spacing(style: Style) -> f32 {
    match style {
        Style::Classic => 1.5,
        Style::Editorial => 1.85,
        Style::Workstation => 1.2,
        Style::Silence => 1.6,
        Style::Garden => 2.0,
        Style::Instrument => 1.1,
        Style::Gameboy => 1.25,
    }
}

fn words_size(style: Style) -> f32 {
    match style {
        Style::Gameboy | Style::Garden | Style::Editorial => 16.0,
        Style::Silence => 12.0,
        Style::Instrument => 13.0,
        _ => 14.0,
    }
}

/// `slot` is reserved before the text. Narrow panels omit it before clipping any words.
fn panel_marker(labels: &mut Vec<Label>, ui: &Ui<'_>, slot: Rect, number: usize, active: bool) {
    let unit = ui.px(1.0).min(slot.w / 4.0).min(slot.h / 4.0);
    let ink = if active { ui.accent } else { ui.rule };
    match ui.style {
        Style::Gameboy => {
            let dot = ui.px(2.0).min(slot.w / 3.0).min(slot.h / 5.0);
            let x = slot.x + ((slot.w - 3.0 * dot) / 2.0).floor().max(0.0);
            let y = slot.y + ((slot.h - 5.0 * dot) / 2.0).floor().max(0.0);
            if active {
                for column in 0..3 {
                    let step = column as f32 * dot;
                    labels.push(Label::patch(Rect::new(x + step, y + step, dot, 5.0 * dot - 2.0 * step), ink, 1.0));
                }
            } else {
                labels.push(Label::patch(Rect::new(x + dot, y + 2.0 * dot, dot, dot), ink, 1.0));
            }
        }
        Style::Garden => {
            let centre = slot.x + slot.w * 0.38;
            let leaf = (slot.w * if active { 0.58 } else { 0.42 }).min(slot.h * 0.4);
            labels.extend([
                Label::patch(Rect::new(centre, slot.y, unit, slot.h), ui.rule, 1.0),
                Label::shape(Rect::new(centre, slot.y + (slot.h - leaf) / 2.0, leaf, leaf), ink, Shape::Leaf),
            ]);
        }
        Style::Instrument => labels.extend([
            Label {
                lettering: ui.text(13.0, true),
                text: format!("{number:02}"),
                rect: slot.inset(unit),
                bg: if active { ui.muted } else { ui.rule },
                fg: if active { ui.surface } else { ui.muted },
                bold: true,
                alpha: if active { 1.0 } else { 0.25 },
            },
            Label::patch(Rect { w: 2.0 * unit, ..slot }, ink, 1.0),
        ]),
        _ => {}
    }
}

/// Only the outer rows carry the inset rule and its square corners.
fn lcd_caps(labels: &mut Vec<Label>, ui: &Ui<'_>, rect: Rect, top: bool, bottom: bool) {
    let dot = ui.px(2.0).min(rect.w / 6.0).min(rect.h / 4.0);
    for (draw, y) in [(top, rect.y), (bottom, rect.bottom() - dot)] {
        if draw {
            labels.extend([
                Label::patch(Rect::new(rect.x + dot, y, dot, dot), ui.accent, 1.0),
                Label::patch(Rect::new(rect.x + 2.0 * dot, y, rect.w - 4.0 * dot, ui.px(1.0).min(dot)), ui.rule, 1.0),
                Label::patch(Rect::new(rect.right() - 2.0 * dot, y, dot, dot), ui.accent, 1.0),
            ]);
        }
    }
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
        let (cw, _) = self.ui().unit((self.shared.fonts.cell_width, self.shared.fonts.cell_height));
        let pad = self.pad();
        let top = (tile.body.y + pad).min(tile.body.bottom());
        let bottom = a.lines.over(id, tile).map_or(tile.body.bottom() - pad, |(_, r)| r.y);
        let least = 24.0 * cw;
        let area = if tile.cols >= 24 { tile.body } else { self.area() };
        let inset = pad.min(area.w / 2.0);
        let room = area.w - 2.0 * inset;
        let w = (48.0 * cw).min(room * 0.6).max(room.min(least));
        Some(Rect::new(area.right() - inset - w, top, w, (bottom - top).max(0.0)))
    }

    fn history_layout(&self, a: &Arrangement, id: PaneId) -> Option<HistoryLayout> {
        let h = self.panes.all[&id].command_history.as_ref()?;
        let mut body = self.history_rect(a, id)?;
        let ui = self.ui();
        let (cw, ch) = ui.unit((self.shared.fonts.cell_width, self.shared.fonts.cell_height));
        let height = (ch * row_spacing(ui.style)).round().min(body.h);
        let fit = if body.w >= cw && body.h >= ch { (body.h / height).floor() as usize } else { 0 };
        let first = h.selected.saturating_sub(fit.saturating_sub(1));
        let count = h.commands.len().saturating_sub(first).min(fit);
        let copy = ((unicode_width::UnicodeWidthStr::width(lang::t().copy) + 2) as f32 * cw).min(body.w / 3.0);
        if self.styled() {
            let drawn = (height * count.max(1) as f32).min(body.h);
            body.y = body.bottom() - drawn;
            body.h = drawn;
        }
        Some(HistoryLayout { body, height, first, count, copy })
    }

    /// Pane `id`'s history's rows, the newest lowest, those that fit around the chosen one.
    pub(super) fn history_rows(&self, a: &Arrangement, id: PaneId) -> Option<Vec<HistoryRow>> {
        let h = self.panes.all[&id].command_history.as_ref()?;
        let layout = self.history_layout(a, id)?;
        let ui = self.ui();
        let target = |target| match target {
            Some(Target::History(row, copy)) if id == self.panes.focus => Some((row, copy)),
            _ => None,
        };
        let pressed = target(self.pointer.pressed);
        let hovered = target(self.pointer.hover).filter(|_| self.pointer.pressed.is_none());
        let rows = (0..layout.count)
            .map(|k| {
                let i = layout.first + k;
                let rect = layout.row(k);
                let state = HistoryEntry {
                    index: i,
                    chosen: i == h.selected,
                    held: pressed.filter(|(row, _)| *row == i).map(|(_, copy)| copy),
                    over: hovered.filter(|(row, _)| *row == i).map(|(_, copy)| copy),
                };
                let mut row = self.history_row(&ui, rect, layout.button(rect), &h.commands[i], state);
                if ui.style == Style::Gameboy {
                    lcd_caps(&mut row.labels, &ui, rect, k + 1 == layout.count, k == 0);
                }
                row
            })
            .collect();
        Some(rows)
    }

    fn history_row(&self, ui: &Ui<'_>, rect: Rect, copy: Rect, c: &proto::Command, entry: HistoryEntry) -> HistoryRow {
        let (cw, _) = ui.unit((self.shared.fonts.cell_width, self.shared.fonts.cell_height));
        let classic = ui.style == Style::Classic;
        let book = ui.style == Style::Editorial;
        let silence = ui.style == Style::Silence;
        let instrument = ui.style == Style::Instrument;
        let lcd = ui.style == Style::Gameboy;
        let reverse = lcd && (entry.chosen || entry.held == Some(false));
        let p = &self.shared.palette;
        let width = |s: &str| unicode_width::UnicodeWidthStr::width(s) as f32 * cw;
        let tint = |colour: Rgb, weight: f32| std::array::from_fn(|j| ui.surface[j] + weight * (colour[j] - ui.surface[j]));
        let bg = match (classic, entry.held == Some(false), entry.chosen, entry.over == Some(false)) {
            (true, true, _, _) => p.mix(0.32),
            (true, _, true, true) => p.mix(0.28),
            (true, _, true, _) => p.mix(0.24),
            (true, _, _, true) => p.mix(0.16),
            (true, _, _, _) => p.mix(0.1),
            (_, _, _, true) if lcd => p.mix(0.16),
            _ if lcd => p.background,
            (_, true, _, _) => tint(ui.accent, 0.24),
            (_, _, true, true) => tint(ui.accent, 0.19),
            (_, _, true, _) => tint(ui.accent, 0.13),
            (_, _, _, true) => tint(p.foreground, 0.08),
            _ => ui.surface,
        };
        let copy_over = entry.over == Some(true);
        let copy_held = entry.held == Some(true);
        let weight = match (copy_held, copy_over, classic) {
            (true, _, _) => 0.36,
            (_, true, _) => 0.28,
            (_, _, true) => 0.18,
            _ => 0.09,
        };
        let quiet_copy = silence && !copy_held && !copy_over;
        let copy_bg = if lcd && copy_held {
            p.foreground
        } else if lcd {
            p.mix(if copy_over { 0.24 } else { 0.08 })
        } else if classic {
            p.mix(weight)
        } else if quiet_copy {
            ui.surface
        } else {
            tint(ui.accent, weight)
        };
        let muted = if classic { p.mix(0.55) } else { ui.muted };
        let (mark, colour) = match (c.done, c.status) {
            (false, _) => ("…".to_owned(), p.rgb(proto::Color::Indexed(3))),
            (true, Some(0)) => ("✓".to_owned(), p.rgb(proto::Color::Indexed(2))),
            (true, Some(s)) => (format!("✗{s}"), p.rgb(proto::Color::Indexed(1))),
            (true, None) => ("·".to_owned(), muted),
        };
        let time = match (c.done, c.ms) {
            (false, _) => lang::t().running.to_owned(),
            (true, Some(ms)) => took(ms),
            (true, None) => String::new(),
        };
        let room = rect.w - copy.w;
        let unit = ui.px(1.0).min(rect.h / 2.0).min(rect.w / 2.0);
        let gutter = if classic || room < 15.0 * cw {
            0.0
        } else {
            cw * match ui.style {
                Style::Silence => 0.75,
                Style::Garden => 2.6,
                Style::Instrument | Style::Editorial => 3.5,
                _ => 1.4,
            }
        };
        let mark_w = (if classic { 5.0 * cw } else { width(&mark) + cw }).min(room * 0.28);
        let time_w = if instrument && room >= 15.0 * cw {
            (8.0 * cw).min(room * 0.28)
        } else if time.is_empty() {
            0.0
        } else {
            (width(&time) + cw).min(room * 0.28)
        };
        let words = Rect::new(rect.x + gutter + mark_w, rect.y, (room - gutter - mark_w - time_w).max(0.0), rect.h);
        let cells = (words.w / cw).floor() as usize;
        let mut text = tui::fit(&c.text, cells.saturating_sub(1));
        let word_w = if classic {
            text.push_str(&" ".repeat(cells.saturating_sub(1).saturating_sub(unicode_width::UnicodeWidthStr::width(text.as_str()))));
            words.w
        } else {
            (width(&text) + cw).min(words.w)
        };
        let detail_size = if lcd { 16.0 } else { 12.0 };
        let alpha = if classic { 0.97 } else { 1.0 };
        let mut labels = vec![
            Label {
                lettering: ui.text(detail_size, true),
                text: mark,
                rect: Rect::new(rect.x + gutter, rect.y, mark_w, rect.h),
                bg,
                fg: if lcd {
                    p.foreground
                } else if silence && c.done && c.status.unwrap_or(0) == 0 {
                    muted
                } else {
                    colour
                },
                bold: true,
                alpha,
            },
            Label {
                lettering: ui.text(words_size(ui.style), false),
                text,
                rect: Rect { w: word_w, ..words },
                bg: if reverse { p.foreground } else { bg },
                fg: if reverse {
                    p.background
                } else if silence && !entry.chosen {
                    muted
                } else {
                    p.foreground
                },
                bold: entry.chosen,
                alpha,
            },
            Label {
                lettering: ui.text(if instrument { 14.0 } else { detail_size }, true),
                text: time,
                rect: Rect::new(copy.x - time_w, rect.y, time_w, rect.h),
                bg: if instrument { tint(ui.rule, 0.18) } else { bg },
                fg: if instrument { p.foreground } else { muted },
                bold: instrument,
                alpha,
            },
            Label {
                lettering: ui.text(detail_size, !silence),
                text: lang::t().copy.to_owned(),
                rect: copy,
                bg: copy_bg,
                fg: if lcd && copy_held {
                    p.background
                } else if lcd || classic {
                    p.foreground
                } else if quiet_copy {
                    muted
                } else {
                    ui.accent
                },
                bold: copy_over || copy_held,
                alpha,
            },
        ];
        if !classic {
            labels.push(Label::patch(Rect::new(words.x + word_w, rect.y, words.w - word_w, rect.h), bg, 1.0));
            if gutter > 0.0 {
                let rect = Rect { w: gutter, ..rect };
                if book {
                    labels.push(Label {
                        lettering: ui.text(12.0, true),
                        text: format!("{:02}", entry.index + 1),
                        rect,
                        bg,
                        fg: if entry.chosen { ui.accent } else { muted },
                        bold: false,
                        alpha,
                    });
                } else {
                    labels.push(Label::patch(rect, bg, 1.0));
                    if ui.style == Style::Workstation {
                        let lamp = (unit * 4.0).min(rect.h / 2.0).min(rect.w / 2.0);
                        labels.push(Label::patch(Rect::new(rect.x + (gutter - lamp) / 2.0, rect.y + (rect.h - lamp) / 2.0, lamp, lamp), colour, 1.0));
                    } else {
                        let active = if lcd { reverse } else { entry.chosen || entry.held.is_some() };
                        panel_marker(&mut labels, ui, rect, entry.index + 1, active);
                    }
                }
            }
            if matches!(ui.style, Style::Gameboy | Style::Silence | Style::Garden) {
                return HistoryRow { labels };
            }
            let rule = if entry.chosen || entry.held.is_some() { ui.accent } else { ui.rule };
            labels.push(Label::patch(Rect { w: unit, ..rect }, rule, 1.0));
            if book {
                let pad = cw.min(rect.w / 8.0);
                labels.push(Label::patch(Rect::new(rect.x + pad, rect.bottom() - unit, rect.w - 2.0 * pad, unit), ui.rule, 1.0));
            } else {
                labels.push(Label::patch(Rect { h: unit, ..rect }, rule, 1.0));
                labels.push(Label::patch(Rect { w: unit.min(copy.w), ..copy }, ui.rule, 1.0));
                labels.push(Label::patch(Rect::new(rect.right() - unit, rect.y, unit, rect.h), rule, 1.0));
            }
        }
        HistoryRow { labels }
    }

    /// Pane `id`'s history's ground, under its rows: with nothing in it, why.
    pub(super) fn history_body(&self, a: &Arrangement, id: PaneId) -> Option<Label> {
        let rect = self.history_layout(a, id)?.body;
        let empty = self.panes.all[&id].command_history.as_ref().is_some_and(|h| h.heard && h.commands.is_empty());
        let mut text = if empty { lang::t().history_empty } else { "" };
        let ui = self.ui();
        let (cw, _) = ui.unit((self.shared.fonts.cell_width, self.shared.fonts.cell_height));
        if unicode_width::UnicodeWidthStr::width(text) as f32 * cw > rect.w {
            text = text.split(" · ").next().unwrap_or_default();
        }
        let p = &self.shared.palette;
        let (bg, fg, alpha) = if ui.style == Style::Classic { (p.mix(0.06), p.mix(0.55), 0.97) } else { (ui.surface, ui.muted, 1.0) };
        let size = if matches!(ui.style, Style::Gameboy | Style::Silence | Style::Garden | Style::Instrument) { words_size(ui.style) } else { 14.0 };
        Some(Label { lettering: ui.text(size, false), text: text.to_owned(), rect, bg, fg, bold: false, alpha })
    }

    /// The command under a surface point and whether the point is on its Copy button.
    pub(super) fn history_hit(&self, at: (f64, f64)) -> Option<(usize, bool)> {
        self.history_layout(&self.arrangement(), self.panes.focus)?.hit(at, self.shared.scale)
    }

    /// A press while the focused pane's history is shown: a row goes to its command, its button
    /// copies the output, the line keeps it, elsewhere puts it away.
    pub(super) fn history_press(&mut self, at: (f64, f64)) {
        if let Some((i, copy)) = self.history_hit(at) {
            return if copy { self.history_copy(Some(i)) } else { self.history_go(Some(i)) };
        }
        let a = self.arrangement();
        if self.history_layout(&a, self.panes.focus).is_some_and(|l| self.inside(at, l.body)) || self.context_line().is_some_and(|l| self.inside(at, l[0].rect))
        {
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
        self.palette = Some(crate::command_palette::Commands::new(
            &self.shared.config.keys,
            &sessions,
            crate::color_themes::names(),
            &machines,
            self.on(),
            self.far_items(),
        ));
        self.changed();
    }

    /// Which machine the window is on, as the palette lists what can be done about it.
    fn on(&self) -> crate::command_palette::On {
        use crate::command_palette::On;
        match &self.machine {
            None => On::This,
            Some(_) if self.away() => On::Lost,
            Some(_) => On::Another,
        }
    }

    /// The remote dialog up, with the keys: the palette listing the machines alone.
    pub(super) fn open_remote(&mut self) {
        self.open_palette();
        let machines: Vec<String> = self.conns.machines().into_iter().filter(|m| Some(m) != self.machine.as_ref()).collect();
        self.palette = Some(crate::command_palette::Commands::machines(&machines, self.on(), self.far_items()));
    }

    /// The folder picker up, at the focused session's folder.
    pub(super) fn open_folders(&mut self) {
        self.open_palette();
        let at = self.info_of(self.panes.focus).and_then(|s| s.cwd.clone()).or_else(|| Some(self.cwd()?.to_string_lossy().into_owned()));
        self.palette = Some(crate::command_palette::Commands::folders(&at.unwrap_or_default()));
        self.list_folders();
    }

    /// A key while the palette is up: the keys that change the window go on doing so.
    pub(super) fn palette_key(&mut self, event: &Key, action: Option<bindings::Action>) {
        use bindings::Action;
        if let Some(action @ (Action::FontBigger | Action::FontSmaller | Action::FontReset | Action::CloseWindow | Action::ClosePane)) = action {
            self.perform(action);
            return;
        }
        if action == Some(Action::Palette) || action == Some(Action::Remote) {
            self.palette = None;
            return self.changed();
        }
        let m = self.modifiers;
        let done = self.palette.as_mut().and_then(|c| c.key(event, &m));
        self.palette_done(done);
        self.list_folders();
    }

    fn palette_done(&mut self, done: Option<crate::command_palette::Done>) {
        use crate::command_palette::{Done, Entry, Kind};
        match done {
            None => {}
            Some(Done::Close) => self.palette = None,
            // The remote dialog stays while its machine is reached, to say how that went.
            Some(Done::Run(Entry::Machine(host))) if self.palette.as_ref().is_some_and(|c| c.kind == Kind::Remote) => self.open_machine(host),
            Some(Done::Run(Entry::Into(folder))) => {
                if let Some(commands) = &mut self.palette {
                    commands.go_into(&folder);
                }
                self.list_folders();
            }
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
                    Entry::Edition(edition) => self.shared.write_setting("ui.edition", edition.name()),
                    Entry::Theme(name) => {
                        let key = self.shared.config.theme_key();
                        self.shared.write_setting(key, name.as_str());
                    }
                    Entry::Machine(host) => self.open_machine(host),
                    Entry::Local => self.shared.out.push(Effect::OpenMachine(None)),
                    Entry::Reconnect => self.attach_again(true),
                    Entry::CloseRemote => self.close_remote(),
                    Entry::Forward(port) => self.forward_port(port, None),
                    Entry::Unforward(port) => self.stop_port(port),
                    Entry::OpenPort(local) => self.visit_port(local),
                    Entry::Editor => self.open_in_editor(),
                    Entry::NewIn(folder) => self.new_view_in(None, Some(folder.into())),
                    Entry::Into(_) => {}
                }
            }
        }
        self.changed();
    }

    /// What the palette finds, as rows over the terminal area above the window's line, the
    /// chosen one marked: each row's place in what is found, and its words and side.
    pub(super) fn palette_rows(&self) -> Option<Vec<(usize, Vec<Label>)>> {
        let commands = self.palette.as_ref()?;
        self.window_line()?;
        let line = self.window_line_rect();
        let line = Rect { y: line.y - self.palette_alarm_height(), ..line };
        let found = commands.found();
        let ui = self.ui();
        let (cw, ch) = ui.unit((self.shared.fonts.cell_width, self.shared.fonts.cell_height));
        let top = self.area().y + self.pad();
        let width = |s: &str| unicode_width::UnicodeWidthStr::width(s) as f32 * cw;
        if ui.style != config::Style::Classic {
            let content = found.iter().map(|(item, _)| width(&item.words) + width(&item.side)).fold(0.0, f32::max);
            let layout = PaletteLayout::new(ui.style, line, top, (cw, ch), content);
            let digits = found.len().max(10).ilog10() as usize + 1;
            let first = commands.selected.saturating_sub(layout.fit.saturating_sub(1));
            let count = layout.fit.min(found.len().saturating_sub(first));
            return Some(
                found
                    .iter()
                    .enumerate()
                    .skip(first)
                    .take(count)
                    .rev()
                    .enumerate()
                    .map(|(k, (i, (item, _)))| {
                        let chosen = i == commands.selected;
                        let rect = layout.row(k);
                        let mut labels = self.styled_palette_row(&ui, rect, item, (i, digits), chosen);
                        if ui.style == Style::Gameboy {
                            lcd_caps(&mut labels, &ui, rect, k + 1 == count, k == 0);
                        }
                        (i, labels)
                    })
                    .collect(),
            );
        }
        let h = (ch * 1.5).round();
        let fit = (((line.y - top) / h).floor().max(1.0) as usize).min(10);
        let first = commands.selected.saturating_sub(fit - 1);
        let p = &self.shared.palette;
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
                    vec![
                        Label { lettering: Lettering::Cell, text: String::new(), rect, bg, fg: p.foreground, bold: false, alpha: 0.97 },
                        Label {
                            lettering: Lettering::Cell,
                            text: item.words.clone(),
                            rect: Rect::new(rect.x, rect.y, words_w, h),
                            bg,
                            fg: p.foreground,
                            bold: chosen,
                            alpha: 0.0,
                        },
                        Label {
                            lettering: Lettering::Cell,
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

    /// The first label covers the entire pointer target, including its marker and shortcut.
    fn styled_palette_row(
        &self,
        ui: &crate::style::Ui<'_>,
        rect: Rect,
        item: &crate::command_palette::Item,
        (i, digits): (usize, usize),
        chosen: bool,
    ) -> Vec<Label> {
        let p = &self.shared.palette;
        let editorial = ui.style == config::Style::Editorial;
        let (cw, ch) = ui.unit((self.shared.fonts.cell_width, self.shared.fonts.cell_height));
        let unit = ui.scale.round().max(1.0).min(rect.w / 2.0).min(rect.h / 2.0);
        let pressed = self.pointer.pressed == Some(Target::Palette(i));
        let hovered = self.pointer.pressed.is_none() && self.pointer.hover == Some(Target::Palette(i));
        let lcd = ui.style == Style::Gameboy;
        let reverse = lcd && (chosen || pressed);
        let weight = if pressed {
            0.24
        } else if chosen {
            0.13
        } else if hovered {
            0.08
        } else {
            0.0
        };
        let tint = if chosen || pressed { ui.accent } else { p.foreground };
        let bg =
            if lcd { if hovered { p.mix(0.16) } else { p.background } } else { std::array::from_fn(|j| ui.surface[j] + (tint[j] - ui.surface[j]) * weight) };
        let patch = |rect, colour| Label::patch(rect, colour, 1.0);
        let word_width = |s: &str| unicode_width::UnicodeWidthStr::width(s) as f32 * cw;
        let pad = (if matches!(ui.style, Style::Editorial | Style::Silence | Style::Garden) { cw } else { cw / 2.0 }).min(rect.w / 8.0);
        let gutter = match ui.style {
            Style::Silence => 0.0,
            Style::Garden => 2.6 * cw,
            Style::Gameboy => 1.4 * cw,
            Style::Editorial | Style::Instrument => digits as f32 * cw + 2.0 * pad,
            _ => 5.0 * unit + pad,
        };
        let gutter = if rect.w >= gutter + 5.0 * cw { gutter } else { 0.0 };
        let left = rect.x + pad + gutter;
        let right = rect.right() - pad;
        let inner = right - left;
        let side_w = if item.side.is_empty() || (inner < 6.0 * cw && !item.alarm) { 0.0 } else { (word_width(&item.side) + cw).min(inner * 0.45) };
        let words_w = (word_width(&item.words) + cw / 2.0).min(inner - side_w);
        let divider = if matches!(ui.style, Style::Workstation | Style::Instrument) { unit.min(side_w / 3.0) } else { 0.0 };
        let side = Rect::new(right - side_w + divider, rect.y, side_w - divider, rect.h);
        let side_fg = if lcd && item.alarm {
            p.foreground
        } else if item.alarm {
            p.rgb(proto::Color::Indexed(1))
        } else {
            ui.muted
        };
        let reading = ui.style == Style::Instrument;
        let mut labels = vec![
            patch(rect, bg),
            Label {
                lettering: ui.text(words_size(ui.style), false),
                text: item.words.clone(),
                rect: Rect::new(left, rect.y, words_w, rect.h),
                bg: if reverse { p.foreground } else { bg },
                fg: if reverse {
                    p.background
                } else if ui.style == Style::Silence && !chosen {
                    ui.muted
                } else {
                    p.foreground
                },
                bold: chosen,
                alpha: if reverse { 1.0 } else { 0.0 },
            },
            Label {
                lettering: ui.text(if lcd { 16.0 } else { 12.0 }, ui.style != Style::Silence),
                text: if side_w > 0.0 { item.side.clone() } else { String::new() },
                rect: side,
                bg: if reading { ui.rule } else { bg },
                fg: side_fg,
                bold: reading,
                alpha: if reading { 0.25 } else { 0.0 },
            },
        ];
        if matches!(ui.style, Style::Gameboy | Style::Silence | Style::Garden | Style::Instrument) {
            if gutter > 0.0 {
                panel_marker(&mut labels, ui, Rect::new(rect.x + pad, rect.y, gutter, rect.h), i + 1, chosen || pressed);
            }
            if reading {
                labels.push(patch(Rect { h: unit, ..rect }, ui.rule));
            }
        } else if editorial {
            labels.push(patch(Rect::new(rect.x, rect.y, unit, rect.h), if chosen || pressed { ui.accent } else { ui.rule }));
            labels.push(patch(Rect::new(rect.x + pad, rect.bottom() - unit, rect.w - 2.0 * pad, unit), ui.rule));
            if gutter > 0.0 {
                labels.push(Label {
                    lettering: ui.text(12.0, true),
                    text: format!("{:0digits$}", i + 1),
                    rect: Rect::new(rect.x + pad, rect.y, gutter - pad, rect.h),
                    bg,
                    fg: if chosen { ui.accent } else { ui.muted },
                    bold: false,
                    alpha: 0.0,
                });
            }
        } else {
            let rule = if chosen || pressed { ui.accent } else { ui.rule };
            labels.push(patch(Rect::new(rect.x, rect.y, unit, rect.h), rule));
            labels.push(patch(Rect::new(rect.right() - unit, rect.y, unit, rect.h), rule));
            labels.push(patch(Rect::new(rect.x, rect.y, rect.w, unit), rule));
            if gutter > 0.0 {
                let lamp = (4.0 * unit).min(ch / 2.0);
                labels.push(patch(Rect::new(rect.x + pad, (rect.y + (rect.h - lamp) / 2.0).round(), lamp, lamp), if item.alarm { side_fg } else { rule }));
            }
            if side_w > 0.0 {
                labels.push(patch(Rect::new(right - side_w, rect.y + unit, divider, rect.h - unit), ui.rule));
            }
        }
        labels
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

/// The probe reads the status, command and time from the first three labels.
pub(super) struct HistoryRow {
    pub(super) labels: Vec<Label>,
}

/// The keyboard selection and pointer state are independent. A true pointer flag names Copy.
struct HistoryEntry {
    index: usize,
    chosen: bool,
    held: Option<bool>,
    over: Option<bool>,
}

/// Rows grow upwards from the context line. Hits use the same rectangles as drawing.
struct HistoryLayout {
    body: Rect,
    height: f32,
    first: usize,
    count: usize,
    copy: f32,
}

impl HistoryLayout {
    fn row(&self, k: usize) -> Rect {
        Rect { y: self.body.bottom() - self.height * (k + 1) as f32, h: self.height, ..self.body }
    }

    fn button(&self, row: Rect) -> Rect {
        Rect { x: row.right() - self.copy, w: self.copy, ..row }
    }

    fn hit(&self, (x, y): (f64, f64), scale: f64) -> Option<(usize, bool)> {
        let (x, y) = ((x * scale) as f32, (y * scale) as f32);
        (0..self.count).find_map(|k| {
            let row = self.row(k);
            (x >= row.x && x < row.right() && y >= row.y && y < row.bottom()).then(|| (self.first + k, x >= self.button(row).x))
        })
    }
}

/// The styled panel shares the prompt's left edge but only uses the width its entries need.
struct PaletteLayout {
    line: Rect,
    row_height: f32,
    fit: usize,
}

impl PaletteLayout {
    fn new(style: config::Style, line: Rect, top: f32, (cw, ch): (f32, f32), content: f32) -> Self {
        let editorial = style == config::Style::Editorial;
        let available = (line.y - top).max(0.0);
        let row_height = (ch * row_spacing(style)).round().min(available);
        let margin = match style {
            Style::Silence => 4.0,
            Style::Garden | Style::Instrument | Style::Editorial => 9.0,
            _ => 6.0,
        };
        let width = (content + cw * margin).max(cw * if editorial { 28.0 } else { 24.0 });
        let fit = if available >= ch && line.w >= cw { ((available / row_height).floor() as usize).min(10) } else { 0 };
        Self { line: Rect { w: width.min(line.w), ..line }, row_height, fit }
    }

    fn row(&self, from_bottom: usize) -> Rect {
        Rect::new(self.line.x, self.line.y - self.row_height * (from_bottom + 1) as f32, self.line.w, self.row_height)
    }
}

#[cfg(test)]
mod palette_tests {
    use super::*;

    #[test]
    fn the_styled_palette_width_fits_its_results_up_to_the_prompt_width() {
        for style in [Style::Editorial, Style::Workstation, Style::Silence, Style::Garden, Style::Instrument, Style::Gameboy] {
            let line = Rect::new(80.0, 300.0, 500.0, 32.0);
            let width = |content| PaletteLayout::new(style, line, 30.0, (10.0, 20.0), content).row(0).w;
            assert!(width(60.0) < width(360.0));
            assert_eq!(width(600.0), line.w);
        }
    }

    #[test]
    fn a_short_window_keeps_the_styled_palette_rows_between_the_top_and_the_prompt() {
        let line = Rect::new(80.0, 50.0, 120.0, 32.0);
        for style in [Style::Editorial, Style::Workstation, Style::Silence, Style::Garden, Style::Instrument, Style::Gameboy] {
            let layout = |top| PaletteLayout::new(style, line, top, (10.0, 20.0), 300.0);
            assert_eq!(layout(34.0).fit, 0);
            let one = layout(30.0);
            assert_eq!(one.fit, 1);
            assert_eq!(one.row(0), Rect::new(line.x, 30.0, line.w, 20.0));
        }
    }

    #[test]
    fn the_palette_keeps_each_styles_row_density_at_a_larger_scale() {
        for scale in [1.0, 2.0] {
            let line = Rect::new(80.0 * scale, 230.0 * scale, 500.0 * scale, 32.0 * scale);
            let layout = |style| PaletteLayout::new(style, line, 30.0 * scale, (10.0 * scale, 20.0 * scale), 120.0 * scale);
            let editorial = layout(config::Style::Editorial);
            let workstation = layout(config::Style::Workstation);
            assert!(editorial.fit < workstation.fit);
            assert_eq!(workstation.row(0).h / scale, 24.0);
            let heights = [Style::Garden, Style::Silence, Style::Instrument].map(|style| layout(style).row(0).h);
            assert!(heights[0] > heights[1] && heights[1] > heights[2]);
        }
    }
}
