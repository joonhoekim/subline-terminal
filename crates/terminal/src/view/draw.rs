//! Drawing a frame: the terminal, the bars along the top and bottom, the badge, tooltips and menus.

use super::*;

impl View {
    /// "New output" at the bottom right while looking back, buffer pixels.
    pub(super) fn badge(&self) -> Option<Label> {
        if !self.pane().unseen || self.picker.is_some() {
            return None;
        }
        let text = lang::t().new_output.to_owned();
        let (cw, ch) = (self.shared.fonts.cell_width, self.shared.fonts.cell_height);
        let (w, h) = (unicode_width::UnicodeWidthStr::width(text.as_str()) as f32 * cw + 2.0 * cw, ch * 1.6);
        let (bw, bh) = self.buffer_size();
        let margin = 2.0 * self.pad();
        let above = self.context_line().map_or(0.0, |l| bh as f32 - l[0].rect.1);
        let rect = (bw as f32 - w - margin, bh as f32 - h - margin - above, w, h);
        Some(Label { text, rect, bg: self.shared.palette.cursor, fg: self.shared.palette.background, bold: true, alpha: 1.0 })
    }

    /// What the line along the pane's bottom says: what has the keys for a moment (finding,
    /// the list's refusals, questions and a name being typed), else the session looked at from
    /// the list, the list's keys, or the session shown ended.
    pub(super) fn context(&self) -> Option<Context> {
        if self.picker.is_some() {
            return None;
        }
        let t = lang::t();
        let preedit = self.preedit.as_str();
        let pane = self.pane();
        if let Some(text) = &pane.pending_paste {
            let first = text.split('\r').find(|line| !line.trim().is_empty()).unwrap_or("").trim();
            let words = format!("{} · {first}", (t.paste_ask)(text.trim_end_matches('\r').split('\r').count()));
            let right = lang::hints(&[(Some("⏎"), t.paste), (Some("Esc"), t.cancel)]);
            return Some(Context { words, right, tone: Tone::Alarm, caret: None });
        }
        if pane.select.is_some() {
            return Some(Context { words: t.select_bar.into(), right: t.select_keys.into(), tone: Tone::Look, caret: None });
        }
        if pane.hints.is_some() {
            let right = lang::hints(&[(Some("Esc"), t.cancel)]);
            return Some(Context { words: t.hints_bar.into(), right, tone: Tone::Plain, caret: None });
        }
        if let Some(commands) = &self.commands {
            let caret = format!("{}{}", t.palette_label, commands.query);
            return Some(Context { words: format!("{caret}{preedit}▏"), right: t.palette_keys.into(), tone: Tone::Plain, caret: Some(caret) });
        }
        if let Some(h) = &pane.history {
            let copy = self.shared.config.keys.short_of_local(bindings::Local::HistoryCopy);
            let right = lang::hints(&[(Some("↑↓"), t.choose), (Some("⏎"), t.go), (copy.as_deref(), t.copy_output), (Some("Esc"), t.close)]);
            return Some(Context { words: (t.history_title)(h.commands.len()), right, tone: Tone::Plain, caret: None });
        }
        if let Some(find) = &pane.find {
            let words = find.label(preedit);
            let caret = words[..words.find('▏').unwrap_or(words.len())].trim_end_matches(preedit).to_owned();
            let key = |local| self.shared.config.keys.short_of_local(local);
            let (older, newer) = (key(bindings::Local::FindOlder), key(bindings::Local::FindNewer));
            let right = lang::hints(&[(older.as_deref(), t.find_older), (newer.as_deref(), t.find_newer), (Some("Esc"), t.close)]);
            return Some(Context { words, right, tone: Tone::Plain, caret: Some(caret) });
        }
        let say = (self.side_focus && self.side_shown() > 0).then(|| self.list.say());
        match say {
            Some(picker::Say::Alarm(words)) => return Some(Context { words, right: String::new(), tone: Tone::Alarm, caret: None }),
            Some(picker::Say::Typing { label, text, why }) => {
                let caret = format!("{label}{text}");
                let words = format!("{caret}{preedit}▏");
                return Some(Context { words, right: why.map(|w| format!("⚠ {w}")).unwrap_or_default(), tone: Tone::Plain, caret: Some(caret) });
            }
            _ => {}
        }
        if let Some((name, _)) = &self.browse {
            return Some(Context { words: (t.browse_bar)(name), right: String::new(), tone: Tone::Look, caret: None });
        }
        if let Some(picker::Say::Keys(keys)) = say {
            return Some(Context { words: keys, right: String::new(), tone: Tone::Plain, caret: None });
        }
        let code = pane.ended?;
        Some(Context { words: (t.ended_bar)(code), right: t.dismiss.into(), tone: Tone::Ended, caret: None })
    }

    /// The context line: the bar, its words, and at the right the keys, why, or the button.
    pub(super) fn context_line(&self) -> Option<Vec<Label>> {
        let Context { words, right, tone, .. } = self.context()?;
        let p = &self.shared.palette;
        let (bg, fg) = match tone {
            Tone::Plain => (p.mix(0.12), p.foreground),
            Tone::Look => (p.cursor, p.background),
            Tone::Alarm | Tone::Ended => (p.rgb(proto::Color::Indexed(1)), p.background),
        };
        let (cw, ch) = (self.shared.fonts.cell_width, self.shared.fonts.cell_height);
        let (bw, bh) = self.buffer_size();
        let pad = self.pad();
        let left = self.pane_left().max(pad);
        let h = (ch * 1.6).round();
        let rect = (left, bh as f32 - h - pad, bw as f32 - left - pad, h);
        let width = |s: &str| unicode_width::UnicodeWidthStr::width(s) as f32 * cw;
        let right_w = if right.is_empty() { 0.0 } else { width(&right) + 2.0 * cw };
        let text_w = (width(&words) + 2.0 * cw).min(rect.2 - right_w).max(0.0);
        let mut out = vec![
            Label { text: String::new(), rect, bg, fg, bold: false, alpha: 0.95 },
            Label { text: words, rect: (rect.0, rect.1, text_w, h), bg, fg, bold: true, alpha: 0.0 },
        ];
        if right_w > 0.0 && right_w + text_w <= rect.2 {
            out.push(match tone {
                Tone::Ended => Label {
                    text: right,
                    rect: (rect.0 + rect.2 - right_w - cw, rect.1 + 0.1 * h, right_w, 0.8 * h),
                    bg: p.background,
                    fg: p.foreground,
                    bold: true,
                    alpha: 1.0,
                },
                _ if right.starts_with('⚠') => Label {
                    text: right,
                    rect: (rect.0 + rect.2 - right_w, rect.1, right_w, h),
                    bg,
                    fg: p.rgb(proto::Color::Indexed(1)),
                    bold: true,
                    alpha: 0.0,
                },
                _ => Label { text: right, rect: (rect.0 + rect.2 - right_w, rect.1, right_w, h), bg, fg: p.mix(0.55), bold: false, alpha: 0.0 },
            });
        }
        Some(out)
    }

    /// Where the input method composes when the context line takes what is typed, surface
    /// pixels.
    pub(super) fn context_caret(&self) -> Option<(i32, i32, i32, i32)> {
        let caret = self.context()?.caret?;
        let line = self.context_line()?;
        let (cw, s) = (self.shared.fonts.cell_width, self.shared.scale as f32);
        let x = line[0].rect.0 + cw * (1.0 + unicode_width::UnicodeWidthStr::width(caret.as_str()) as f32);
        let y = line[0].rect.1 + (line[0].rect.3 - self.shared.fonts.cell_height) / 2.0;
        Some(((x / s) as i32, (y / s) as i32, (cw / s) as i32, (self.shared.fonts.cell_height / s) as i32))
    }

    /// The topbar: the session's name, folder, the program in front and how it stands, the
    /// other sessions' marks while the list is folded away, and the buttons; buffer pixels.
    pub(super) fn topbar(&self) -> Option<Topbar> {
        let h = self.bar_height();
        if h == 0.0 {
            return None;
        }
        let (w, _) = self.buffer_size();
        let w = w as f32;
        let p = &self.shared.palette;
        let bg = p.mix(0.08);
        let dim = p.mix(0.55);
        let cw = self.shared.fonts.cell_width;
        let width = |s: &str| unicode_width::UnicodeWidthStr::width(s) as f32 * cw;
        let lit = |which| p.mix(if self.pressed == Some(Target::Top(which)) { 0.26 } else { 0.16 });
        let button = |at: f32, which: TopButton| {
            let bg = if self.pressed.or(self.hover) == Some(Target::Top(which)) { lit(which) } else { bg };
            (which, Label { text: which.icon().into(), rect: (at, 0.0, h, h), bg, fg: p.foreground, bold: true, alpha: 1.0 })
        };
        let mut buttons = vec![button(0.0, TopButton::Sidebar)];
        let mut right = vec![TopButton::History, TopButton::Find, TopButton::More];
        if self.shared.config.decorations == config::Decorations::Client {
            right.push(TopButton::Close);
        }
        for (i, which) in right.iter().rev().enumerate() {
            buttons.push(button(w - h * (i + 1) as f32, *which));
        }
        let room = (w - h * (1 + right.len()) as f32 - cw).max(0.0);
        let info = self.shown_info();
        let pane = self.pane();
        let name = if pane.name.is_empty() { self.window_title.clone() } else { pane.name.clone() };
        let home = std::env::var("HOME").unwrap_or_default();
        let cwd = info.and_then(|i| i.cwd.clone()).map(|c| match c.strip_prefix(&home) {
            Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => format!("~{rest}"),
            _ => c,
        });
        let progress = info.and_then(|i| i.progress);
        let program = match (info.and_then(|i| i.program.clone()), progress.map(crate::status::progress_text)) {
            (Some(program), Some(far)) => Some(format!("{program} {far}")),
            (program, far) => program.or(far),
        };
        let ended = pane.ended.or(info.and_then(|i| i.ended)).map(lang::t().ended_bar);
        let marks = if self.side_cols() == 0 {
            let others = self.list.sessions.iter().filter(|s| !self.shows(&s.name));
            let (mut asking, mut bells, mut unseen) = (0, 0, 0);
            for s in others {
                match (crate::status::shown(s), s.bell, s.unseen) {
                    (Some((proto::Activity::Waiting | proto::Activity::Done | proto::Activity::Error, _)), ..) => asking += 1,
                    (_, true, _) => bells += 1,
                    (_, false, true) => unseen += 1,
                    _ => {}
                }
            }
            [(asking > 0).then(|| format!("? {asking}")), (bells > 0).then(|| format!("! {bells}")), (unseen > 0).then(|| format!("• {unseen}"))]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join("  ")
        } else {
            String::new()
        };
        let rest = fit_parts([cwd, program, ended], &name, &marks, room, cw);
        let name_w = (width(&name) + 2.0 * cw).min(room);
        let rest_w = width(&rest).min((room - name_w).max(0.0));
        let mut words = vec![
            Label { text: String::new(), rect: (0.0, 0.0, w, h), bg, fg: p.foreground, bold: false, alpha: 1.0 },
            Label { text: name, rect: (h, 0.0, name_w, h), bg, fg: p.foreground, bold: true, alpha: 0.0 },
            Label { text: rest, rect: (h + name_w - cw, 0.0, rest_w, h), bg, fg: dim, bold: false, alpha: 0.0 },
        ];
        if !marks.is_empty() && h + name_w + rest_w + width(&marks) + cw <= h + room {
            let mw = width(&marks) + 2.0 * cw;
            words.push(Label { text: marks, rect: (h + room - mw, 0.0, mw, h), bg, fg: p.rgb(proto::Color::Indexed(3)), bold: true, alpha: 0.0 });
        }
        // How far the program says it has come, along the bar's lower edge.
        if let Some(far) = progress {
            let colour = p.rgb(proto::Color::Indexed(match far.kind {
                proto::ProgressKind::Error => 1,
                proto::ProgressKind::Paused => 3,
                _ => 4,
            }));
            let (part, alpha) = match far.kind {
                proto::ProgressKind::Indeterminate => (1.0, 0.45),
                _ => (far.percent as f32 / 100.0, 1.0),
            };
            let t = (2.0 * self.shared.scale as f32).round().max(1.0);
            words.push(Label { text: String::new(), rect: (0.0, h - t, (w * part).round(), t), bg: colour, fg: colour, bold: false, alpha });
        }
        Some(Topbar { words, buttons })
    }

    pub(super) fn labels(&self) -> Vec<Label> {
        let bar = self.topbar().into_iter().flat_map(|t| t.words.into_iter().chain(t.buttons.into_iter().map(|(_, l)| l)));
        bar.chain(self.scrollbar_labels())
            .chain(self.badge())
            .chain(self.palette_rows().into_iter().flatten().flat_map(|(_, l)| l))
            .chain(self.history_body())
            .chain(self.history_rows().into_iter().flatten().flat_map(|r| r.labels))
            .chain(self.context_line().into_iter().flatten())
            .chain(self.menu_labels())
            .chain(self.tip_label())
            .collect()
    }

    /// The tooltip under the topbar button the pointer rested on: what it does, and its key.
    pub(super) fn tip_label(&self) -> Option<Label> {
        let Some(Target::Top(which)) = self.hover.filter(|_| self.tip.is_some_and(|(_, shown)| shown)) else { return None };
        let bar = self.topbar()?;
        let (_, button) = bar.buttons.iter().find(|(b, _)| *b == which)?;
        let name = (lang::t().action)(which.action());
        let text = match self.shared.config.keys.short_of(which.action()) {
            Some(key) => format!("{name}  {key}"),
            None => name.to_owned(),
        };
        let (cw, ch) = (self.shared.fonts.cell_width, self.shared.fonts.cell_height);
        let (bw, _) = self.buffer_size();
        let w = ((unicode_width::UnicodeWidthStr::width(text.as_str()) + 2) as f32 * cw).min(bw as f32);
        let x = (button.rect.0 + (button.rect.2 - w) / 2.0).clamp(0.0, bw as f32 - w);
        let rect = (x, button.rect.1 + button.rect.3 + (ch * 0.25).round(), w, (ch * 1.5).round());
        let p = &self.shared.palette;
        let bg = p.background.map(|c| c + (1.0 - c) * 0.16);
        Some(Label { text, rect, bg, fg: p.foreground, bold: false, alpha: 0.97 })
    }

    fn menu_labels(&self) -> Vec<Label> {
        let p = &self.shared.palette;
        self.menu
            .iter()
            .flat_map(|m| &m.items)
            .map(|(item, rect)| Label { text: item.words().into(), rect: *rect, bg: p.mix(0.16), fg: p.foreground, bold: false, alpha: 0.97 })
            .collect()
    }

    /// The frame to draw now, glyphs put into the atlas on the way.
    pub fn frame(&mut self, atlas: &mut scene::Atlas, texture: &mut dyn scene::Texture) -> scene::Frame {
        let pane = self.pane_mut();
        if pane.hscroll.px != pane.along_seen {
            pane.along_seen = pane.hscroll.px;
            pane.along_until = Some(std::time::Instant::now() + BAR_LINGER);
        }
        let labels = self.labels();
        let grid = self.full_grid();
        let size = self.buffer_size();
        let layout = self.layout();
        // The cursor told to the input method (and the compositor, which may lift the window to
        // keep it above an on-screen keyboard) only while it is in sight: looking back in the
        // history it is far below the window.
        let side_keys = self.side_focus && self.side_shown() > 0 && self.picker.is_none();
        let caret = self.context_caret();
        if let Some(rect) = caret {
            self.tell_ime(rect);
        } else if let Some(c) = self.pane().screen.as_ref().map(|s| s.cursor).filter(|c| c.visible && self.pane().offset == 0 && !side_keys) {
            let above = self.pane().screen.as_ref().map_or(0.0, |s| s.above as f32);
            let y = layout.origin.1 + (c.row as f32 - above) * layout.cell.1 + layout.shift;
            self.tell_ime(self.logical_cell((layout.origin.0 + c.col as f32 * layout.cell.0, y), layout.cell));
        }
        let mix = |by: f32| {
            let [r, g, bl] = self.shared.palette.mix(by).map(|v| (v * 255.0).round() as u8);
            proto::Color::Rgb(r, g, bl)
        };
        let (plain, raised, pressed) = (mix(0.12), mix(0.2), mix(0.28));
        let surface = |mut screen: Screen| {
            for cell in &mut screen.cells {
                for c in [&mut cell.bg, &mut cell.fg] {
                    match *c {
                        tui::SURFACE => *c = plain,
                        tui::RAISED => *c = raised,
                        tui::PRESSED => *c = pressed,
                        _ => {}
                    }
                }
            }
            screen
        };
        let lit = |side: bool| match self.pressed.map(|t| (t, true)).or(self.hover.map(|t| (t, false))) {
            Some((Target::Side(h), p)) if side => Some((h, p)),
            Some((Target::Picker(h), p)) if !side => Some((h, p)),
            _ => None,
        };
        self.list.lit = lit(true);
        if let Some(picker) = &mut self.picker {
            picker.lit = lit(false);
        }
        let picked = self.picker.as_ref().map(|p| surface(p.screen(grid.cols, grid.rows)));
        let side_cols = self.side_shown();
        let side = (side_cols > 0 && picked.is_none()).then(|| surface(self.list.side_screen(side_cols as u16, grid.rows, self.side_focus)));
        // The sidebar has the keys: the input method composes on its search line.
        if let Some(c) = side.as_ref().map(|s| s.cursor).filter(|_| side_keys && caret.is_none()) {
            let ((ox, oy), cell) = (self.side_origin(), self.base_layout().cell);
            self.tell_ime(self.logical_cell((ox + c.col as f32 * cell.0, oy + c.row as f32 * cell.1), cell));
        }
        let browsed = self.browse.as_ref().and_then(|(_, s)| s.as_ref()).filter(|_| picked.is_none());
        let live = picked.is_none() && self.browse.is_none();
        let pane = &self.panes[&self.focus];
        let screen = picked.as_ref().or(browsed).or(pane.screen.as_ref().filter(|_| self.browse.is_none()));
        let lined = pane.link_under.as_ref().filter(|_| live).zip(screen).map(|(link, screen)| {
            let mut screen = screen.clone();
            for &(row, col) in &link.cells {
                if let Some(cell) = screen.cells.get_mut(row * screen.cols as usize + col) {
                    cell.flags |= proto::flags::UNDERLINE;
                }
            }
            screen
        });
        let config = &self.shared.config;
        let (lined, boxed) = match (pane.hints.as_ref().filter(|_| live), screen) {
            (Some(hints), Some(screen)) => {
                let (over, boxed) = hints.over(screen, crate::hints::Style::of(&config.hint_style), crate::hints::color_of(&config.hint_color));
                (Some(over), boxed)
            }
            _ => (lined, Vec::new()),
        };
        let screen = lined.as_ref().or(screen);
        let selected = pane.selection.filter(|_| live).zip(screen).map(|(sel, screen)| sel.span(screen));
        let selected = if pane.select.is_some() && live { screen.and_then(|screen| pane.select_span(screen)) } else { selected };
        let found = pane.find.as_ref().zip(screen.filter(|_| live)).map(|(f, s)| f.on_screen(s)).unwrap_or_default();
        let sharp = pane.sharp && self.pinch.is_none() && pane.zoom != 1.0;
        let left = self.pane_left();
        let (layout, view) = if sharp {
            self.shared.fonts.draw = self.shared.fonts.size * pane.zoom;
            (zoomed(layout, pane, left), (1.0, 0.0, 0.0))
        } else {
            self.shared.fonts.draw = self.shared.fonts.size;
            (layout, (pane.zoom, pane.pan.0 + left * (1.0 - pane.zoom), pane.pan.1))
        };
        let cursor_on = self.blink_on || picked.is_some();
        let side_layout = {
            let l = self.base_layout();
            scene::Layout { origin: self.side_origin(), shift: 0.0, ..l }
        };
        let focused = self.focused && !(self.side_focus && side.is_some()) && self.browse.is_none();
        let over = self.side_cols() == 0;
        let content = scene::Content {
            screen,
            size,
            layout,
            focused,
            cursor_on,
            preedit: if side_keys || caret.is_some() { "" } else { &self.preedit },
            selected,
            found: &found,
            boxed: &boxed,
            box_color: crate::hints::color_of(&self.shared.config.hint_color),
            view,
            labels: &labels,
            side: side.as_ref().map(|s| (s, side_layout, if side_keys && caret.is_none() { self.preedit.as_str() } else { "" }, over)),
            pictures: &pane.pictures,
            pictured: live,
        };
        let frame = scene::build(atlas, texture, &mut self.shared.fonts, &self.shared.palette, &content);
        self.frames += 1;
        self.shared.dirty = false;
        frame
    }

    /// The cursor's rectangle, logical pixels, told to the input method when it moved.
    fn tell_ime(&mut self, rect: (i32, i32, i32, i32)) {
        if self.ime_cursor != Some(rect) {
            self.ime_cursor = Some(rect);
            self.shared.out.push(Effect::ImeCursor(rect));
        }
    }

    /// A cell at physical `at`, `cell` big, in logical pixels.
    fn logical_cell(&self, at: (f32, f32), cell: (f32, f32)) -> (i32, i32, i32, i32) {
        let s = self.shared.scale as f32;
        ((at.0 / s) as i32, (at.1 / s) as i32, (cell.0 / s) as i32, (cell.1 / s) as i32)
    }
}

/// `layout` drawn at `pane`'s zoom, sharp: the cells themselves bigger, moved by the pan about
/// the pane's left edge.
fn zoomed(layout: Layout, pane: &Pane, left: f32) -> Layout {
    let z = pane.zoom;
    let at = |v: f32, pan: f32, from: f32| (v - from) * z + from + pan;
    Layout {
        origin: (at(layout.origin.0, pane.pan.0, left), at(layout.origin.1, pane.pan.1, 0.0)),
        pad: layout.pad,
        top: layout.top,
        cell: (layout.cell.0 * z, layout.cell.1 * z),
        scale: layout.scale * z,
        shift: layout.shift * z,
    }
}

/// The topbar's words after the name (` · folder · program · ended`) in `room` pixels beside
/// the name and the marks, `cw` a cell: what does not fit goes, the folder's start first (down
/// to 12 cells), then the folder, then the program.
fn fit_parts(mut parts: [Option<String>; 3], name: &str, marks: &str, room: f32, cw: f32) -> String {
    let cells = |s: &str| unicode_width::UnicodeWidthStr::width(s);
    let width = |s: &str| cells(s) as f32 * cw;
    loop {
        let rest: String = parts.iter().flatten().map(|p| format!(" · {p}")).collect();
        let marks_w = if marks.is_empty() { 0.0 } else { width(marks) + 2.0 * cw };
        let over = width(name) + width(&rest) + 2.0 * cw + marks_w - room;
        if over <= 0.0 {
            return rest;
        }
        if let Some(cwd) = parts[0].as_mut().filter(|c| cells(c) > 12) {
            *cwd = tui::fit_end(cwd, cells(cwd).saturating_sub((over / cw).ceil() as usize).max(12));
            continue;
        }
        match parts[..2].iter_mut().find(|p| p.is_some()) {
            Some(p) => *p = None,
            None => return rest,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fit_parts;

    #[test]
    fn the_topbar_cuts_the_folder_then_drops_it_then_the_program() {
        let parts = || [Some("~/a/long/way/down/to/here".to_owned()), Some("vim".to_owned()), None];
        let fit = |room: usize| fit_parts(parts(), "s", "", room as f32, 1.0);
        assert_eq!(fit(80), " · ~/a/long/way/down/to/here · vim", "all of it fits");
        let cut = fit(30);
        assert!(cut.ends_with(" · vim") && cut.chars().count() + 3 <= 30, "the folder cut from its start: {cut:?}");
        assert_eq!(fit(15), " · vim", "the folder gone, cut to 12 cells it still did not fit");
        assert_eq!(fit(4), "", "then the program");
        let ended = fit_parts([None, None, Some("ended".into())], "s", "", 4.0, 1.0);
        assert_eq!(ended, " · ended", "what ended stays");
    }
}
