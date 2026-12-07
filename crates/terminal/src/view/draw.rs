//! Drawing a frame: the terminal, the bars along the top and bottom, the badge, tooltips and menus.

use super::*;

impl View {
    /// "New output" at pane `id`'s bottom right while it looks back, buffer pixels.
    pub(super) fn badge(&self, a: &Arrangement, id: PaneId) -> Option<Label> {
        if !self.panes[&id].unseen || self.picker.is_some() {
            return None;
        }
        let text = lang::t().new_output.to_owned();
        let (cw, ch) = (self.shared.fonts.cell_width, self.shared.fonts.cell_height);
        let (w, h) = (unicode_width::UnicodeWidthStr::width(text.as_str()) as f32 * cw + 2.0 * cw, ch * 1.6);
        let tile = a.tile(id);
        let body = tile.body;
        let margin = 2.0 * self.pad();
        let above = a.lines.over(id, tile).map_or(0.0, |(_, r)| body.bottom() - r.y);
        let rect = (body.right() - w - margin, body.bottom() - h - margin - above, w, h);
        Some(Label { text, rect, bg: self.shared.palette.cursor, fg: self.shared.palette.background, bold: true, alpha: 1.0 })
    }

    /// The pane whose badge is at a surface point.
    pub(super) fn badge_at(&self, at: (f64, f64)) -> Option<PaneId> {
        let a = self.arrangement();
        a.tiles.tiles.iter().map(|(id, _)| *id).find(|&id| self.badge(&a, id).is_some_and(|b| self.inside(at, b.rect)))
    }

    /// What pane `id`'s own line is up for.
    fn pane_line(&self, id: PaneId) -> Option<Line> {
        let pane = &self.panes[&id];
        if self.picker.is_some() {
            None
        } else if pane.pending_paste.is_some() {
            Some(Line::Paste)
        } else if pane.select.is_some() {
            Some(Line::Select)
        } else if self.resizing && id == self.focus && !self.alone() {
            Some(Line::Resize)
        } else if pane.hints.is_some() {
            Some(Line::Hints)
        } else if pane.history.is_some() {
            Some(Line::History)
        } else if pane.find.is_some() {
            Some(Line::Find)
        } else {
            pane.ended.map(|_| Line::Ended)
        }
    }

    /// What the window's line is up for: the palette, the list while it has the keys, or what
    /// the window says for a while.
    pub(super) fn window_line(&self) -> Option<Line> {
        if self.picker.is_some() {
            return None;
        }
        if self.commands.is_some() {
            return Some(Line::Palette);
        }
        let say = (self.side_focus && self.side_shown() > 0).then(|| self.list.say());
        match say {
            Some(picker::Say::Alarm(_) | picker::Say::Typing { .. }) => Some(Line::List),
            _ if self.told.is_some() => Some(Line::Told),
            _ if self.browse.is_some() => Some(Line::Browse),
            Some(picker::Say::Keys(_)) => Some(Line::ListKeys),
            None => None,
        }
    }

    /// A context line's height, buffer pixels.
    fn line_rect_height(&self) -> f32 {
        (self.shared.fonts.cell_height * 1.6).round()
    }

    /// Where the window's line goes: along the terminal area's bottom, its width.
    pub(super) fn window_line_rect(&self) -> Rect {
        let (area, pad, h) = (self.area(), self.pad(), self.line_rect_height());
        Rect { x: area.x + pad, y: area.bottom() - h - pad, w: (area.w - 2.0 * pad).max(0.0), h }
    }

    /// The lines shown in an arrangement of the panes.
    pub(super) fn lines_in(&self, arranged: &panes::Arranged<PaneId>) -> Lines {
        let (pad, h) = (self.pad(), self.line_rect_height());
        let own: Vec<(PaneId, Line, Rect)> = arranged
            .tiles
            .iter()
            .filter_map(|(id, tile)| {
                let rect = Rect { x: tile.text.x, y: tile.body.bottom() - h - pad, w: tile.text.w, h };
                self.pane_line(*id).map(|line| (*id, line, rect))
            })
            .collect();
        let window = self.window_line().map(|line| (line, self.window_line_rect()));
        let window = window.filter(|(line, rect)| !own.iter().any(|(_, l, r)| l < line && r.meets(rect)));
        let panes = own.into_iter().filter(|(_, l, r)| !window.is_some_and(|(line, rect)| line < *l && r.meets(&rect))).collect();
        Lines { window, panes }
    }

    /// The line along the focused pane's bottom, its own or the window's, and where it is.
    fn focused_line(&self) -> Option<(Line, Rect)> {
        let a = self.arrangement();
        a.lines.over(self.focus, a.tile(self.focus))
    }

    /// What the line along the focused pane's bottom says, its own or the window's: what has
    /// the keys for a moment (finding, the list's refusals, questions and a name being typed),
    /// else the session looked at from the list, the list's keys, or the session shown ended.
    #[cfg(test)]
    pub(super) fn context(&self) -> Option<Context> {
        self.focused_line().map(|(line, _)| self.context_of(line, self.focus))
    }

    /// What `line` says, pane `id`'s when it is a pane's.
    fn context_of(&self, line: Line, id: PaneId) -> Context {
        let t = lang::t();
        let preedit = self.preedit.as_str();
        let pane = &self.panes[&id];
        let plain = |words: String, right: String| Context { words, right, tone: Tone::Plain, caret: None };
        match line {
            Line::Paste => {
                let text = pane.pending_paste.as_deref().unwrap_or_default();
                let first = text.split('\r').find(|line| !line.trim().is_empty()).unwrap_or("").trim();
                let words = format!("{} · {first}", (t.paste_ask)(text.trim_end_matches('\r').split('\r').count()));
                let right = lang::hints(&[(Some("⏎"), t.paste), (Some("Esc"), t.cancel)]);
                Context { words, right, tone: Tone::Alarm, caret: None }
            }
            Line::Select => Context { words: t.select_bar.into(), right: t.select_keys.into(), tone: Tone::Look, caret: None },
            Line::Resize => Context { words: t.resize_bar.into(), right: t.resize_keys.into(), tone: Tone::Look, caret: None },
            Line::Hints => plain(t.hints_bar.into(), lang::hints(&[(Some("Esc"), t.cancel)])),
            Line::Palette => {
                let query = self.commands.as_ref().map_or("", |c| c.query.as_str());
                let caret = format!("{}{query}", t.palette_label);
                Context { words: format!("{caret}{preedit}▏"), right: t.palette_keys.into(), tone: Tone::Plain, caret: Some(caret) }
            }
            Line::History => {
                let copy = self.shared.config.keys.short_of_local(bindings::Local::HistoryCopy);
                let right = lang::hints(&[(Some("↑↓"), t.choose), (Some("⏎"), t.go), (copy.as_deref(), t.copy_output), (Some("Esc"), t.close)]);
                plain((t.history_title)(pane.history.as_ref().map_or(0, |h| h.commands.len())), right)
            }
            Line::Find => {
                let words = pane.find.as_ref().map(|f| f.label(preedit)).unwrap_or_default();
                let caret = words[..words.find('▏').unwrap_or(words.len())].trim_end_matches(preedit).to_owned();
                let key = |local| self.shared.config.keys.short_of_local(local);
                let (older, newer) = (key(bindings::Local::FindOlder), key(bindings::Local::FindNewer));
                let right = lang::hints(&[(older.as_deref(), t.find_older), (newer.as_deref(), t.find_newer), (Some("Esc"), t.close)]);
                Context { words, right, tone: Tone::Plain, caret: Some(caret) }
            }
            Line::List | Line::ListKeys => match self.list.say() {
                picker::Say::Alarm(words) => Context { words, right: String::new(), tone: Tone::Alarm, caret: None },
                picker::Say::Typing { label, text, why } => {
                    let caret = format!("{label}{text}");
                    let words = format!("{caret}{preedit}▏");
                    Context { words, right: why.map(|w| format!("⚠ {w}")).unwrap_or_default(), tone: Tone::Plain, caret: Some(caret) }
                }
                picker::Say::Keys(keys) => plain(keys, String::new()),
            },
            Line::Told => match &self.told {
                Some(told) => Context { words: told.words.clone(), right: String::new(), tone: told.tone, caret: None },
                None => plain(String::new(), String::new()),
            },
            Line::Browse => {
                let name = self.browse.as_ref().map_or("", |(name, _)| name.as_str());
                Context { words: (t.browse_bar)(name), right: String::new(), tone: Tone::Look, caret: None }
            }
            Line::Ended => Context { words: (t.ended_bar)(pane.ended.flatten()), right: t.dismiss.into(), tone: Tone::Ended, caret: None },
        }
    }

    /// The line along the focused pane's bottom, its own or the window's.
    pub(super) fn context_line(&self) -> Option<Vec<Label>> {
        let (line, rect) = self.focused_line()?;
        Some(self.line_labels(&self.context_of(line, self.focus), rect))
    }

    /// Every line shown: the panes' and the window's.
    pub(super) fn context_lines(&self, a: &Arrangement) -> Vec<ShownLine> {
        let Lines { window, panes } = &a.lines;
        let panes = panes.iter().map(|&(id, line, rect)| (Some(id), self.context_of(line, id), rect));
        let window = window.map(|(line, rect)| (None, self.context_of(line, self.focus), rect));
        panes
            .chain(window)
            .map(|(pane, context, rect)| {
                let labels = self.line_labels(&context, rect);
                ShownLine { pane, context, labels }
            })
            .collect()
    }

    /// A context line in `rect`: the bar, its words, and at the right the keys, why, or the
    /// button.
    fn line_labels(&self, context: &Context, rect: Rect) -> Vec<Label> {
        let Context { words, right, tone, .. } = context;
        let p = &self.shared.palette;
        let (bg, fg) = match tone {
            Tone::Plain => (p.mix(0.12), p.foreground),
            Tone::Look => (p.cursor, p.background),
            Tone::Alarm | Tone::Ended => (p.rgb(proto::Color::Indexed(1)), p.background),
        };
        let cw = self.shared.fonts.cell_width;
        let (rect, h) = (rect.tuple(), rect.h);
        let width = |s: &str| unicode_width::UnicodeWidthStr::width(s) as f32 * cw;
        let right_w = if right.is_empty() { 0.0 } else { width(right) + 2.0 * cw };
        let text_w = (width(words) + 2.0 * cw).min(rect.2 - right_w).max(0.0);
        let mut out = vec![
            Label { text: String::new(), rect, bg, fg, bold: false, alpha: 0.95 },
            Label { text: words.clone(), rect: (rect.0, rect.1, text_w, h), bg, fg, bold: true, alpha: 0.0 },
        ];
        if right_w > 0.0 && right_w + text_w <= rect.2 {
            let right = right.clone();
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
        out
    }

    /// Where the input method composes when a context line takes what is typed, surface pixels.
    pub(super) fn context_caret(&self, a: &Arrangement) -> Option<(i32, i32, i32, i32)> {
        let lines = self.context_lines(a);
        let typed = |l: &&ShownLine| l.context.caret.is_some() && l.pane.is_none_or(|id| id == self.focus);
        let ShownLine { context: Context { caret: Some(caret), .. }, labels: line, .. } = lines.iter().find(typed)? else { return None };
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
        let mut right = vec![TopButton::Split, TopButton::History, TopButton::Find, TopButton::More];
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
        let cwd = cwd.map(|c| last_folders(&c, self.shared.config.topbar_folders));
        let progress = info.and_then(|i| i.progress);
        let program = match (info.and_then(|i| i.program.clone()), progress.map(crate::status::progress_text)) {
            (Some(program), Some(far)) => Some(format!("{program} {far}")),
            (program, far) => program.or(far),
        };
        let ended = pane.ended.or(info.and_then(|i| i.ended)).map(lang::t().ended_bar);
        let alone = self.alone().then(|| {
            let order = self.tree.panes();
            (lang::t().alone_mark)(order.iter().position(|p| *p == self.focus).unwrap_or_default() + 1, order.len())
        });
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
            [alone, (asking > 0).then(|| format!("? {asking}")), (bells > 0).then(|| format!("! {bells}")), (unseen > 0).then(|| format!("• {unseen}"))]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join("  ")
        } else {
            alone.unwrap_or_default()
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

    pub(super) fn labels(&self, a: &Arrangement) -> Vec<Label> {
        let bar = self.topbar().into_iter().flat_map(|t| t.words.into_iter().chain(t.buttons.into_iter().map(|(_, l)| l)));
        let ids: Vec<PaneId> = a.tiles.tiles.iter().map(|(id, _)| *id).collect();
        bar.chain(ids.iter().flat_map(|&id| self.scrollbar_labels(a, id)))
            .chain(ids.iter().filter_map(|&id| self.badge(a, id)))
            .chain(self.palette_rows().into_iter().flatten().flat_map(|(_, l)| l))
            .chain(ids.iter().flat_map(|&id| self.history_body(a, id).into_iter().chain(self.history_rows(a, id).into_iter().flatten().flat_map(|r| r.labels))))
            .chain(self.context_lines(a).into_iter().flat_map(|l| l.labels))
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

    /// Over the panes when there are more than one: each one's header, the borders between
    /// them, those without the keys dimmed, and where a pane dragged would dock.
    pub(super) fn chrome(&self, a: &Arrangement) -> Vec<Label> {
        if a.tiles.tiles.len() < 2 || self.picker.is_some() {
            return Vec::new();
        }
        let p = &self.shared.palette;
        let patch = |rect: Rect, bg, alpha| Label { text: String::new(), rect: rect.tuple(), bg, fg: bg, bold: false, alpha };
        let headers = a.tiles.tiles.iter().filter_map(|(id, tile)| tile.header.map(|rect| self.header(*id, rect, tile.text.x)));
        let borders = a.tiles.borders.iter().map(|b| patch(b.line, p.mix(0.25), 1.0));
        let dim = self.shared.config.dim;
        let dimmed = a.tiles.tiles.iter().filter(|(id, _)| *id != self.focus && dim > 0.0).map(|(_, tile)| patch(tile.body, p.background, dim));
        // The session chosen on the list is another pane's: that pane is framed, not looked at.
        let chosen = self.list.chosen_name().filter(|_| self.side_focus).and_then(|n| self.pane_showing(&n)).filter(|id| *id != self.focus);
        let framed = chosen.and_then(|id| a.tiles.tile(id)).map(|t| {
            let (r, w) = (t.rect, (2.0 * self.shared.scale as f32).round());
            [(r.x, r.y, r.w, w), (r.x, r.bottom() - w, r.w, w), (r.x, r.y, w, r.h), (r.right() - w, r.y, w, r.h)]
                .map(|(x, y, w, h)| patch(Rect { x, y, w, h }, p.cursor, 1.0))
        });
        // The borders lie on the first pixels of the pane after them: over its dimming.
        headers.flatten().chain(dimmed).chain(borders).chain(framed.into_iter().flatten()).chain(self.dock_label()).collect()
    }

    /// Pane `id`'s header in `rect`, its words from `x`: how its session stands, its name, its
    /// note or title, a badge when it wants looking at, and the button that closes it; strong
    /// while the pane has the keys.
    fn header(&self, id: PaneId, rect: Rect, x: f32) -> Vec<Label> {
        let pane = &self.panes[&id];
        let p = &self.shared.palette;
        let cw = self.shared.fonts.cell_width;
        let (bg, fg, dim) = if id == self.focus { (p.mix(0.16), p.foreground, p.mix(0.6)) } else { (p.mix(0.06), p.mix(0.6), p.mix(0.4)) };
        let close = drag::close_button(rect).tuple();
        let mut out = vec![Label { text: String::new(), rect: rect.tuple(), bg, fg, bold: false, alpha: 1.0 }];
        let mut right = close.0;
        if pane.alerted {
            right -= 2.0 * cw;
            out.push(Label { text: "!".into(), rect: (right, rect.y, 2.0 * cw, rect.h), bg, fg: p.rgb(tui::YELLOW), bold: true, alpha: 0.0 });
        }
        let info = self.info_of(id);
        let doing = info.and_then(crate::status::shown);
        let note = info.and_then(|i| i.status.as_ref()).map(|said| said.note.as_str()).filter(|n| doing.is_some() && !n.is_empty());
        let mark = doing.map(|(state, mark)| {
            let colour = match state {
                proto::Activity::Waiting => tui::YELLOW,
                proto::Activity::Done => tui::GREEN,
                proto::Activity::Error => tui::RED,
                proto::Activity::Busy | proto::Activity::Idle => tui::ACCENT,
            };
            (mark, p.rgb(colour), true)
        });
        let words = [mark, Some((pane.name.as_str(), fg, true)), Some((note.unwrap_or(&pane.title), dim, false))];
        let mut x = x;
        for (text, fg, bold) in words.into_iter().flatten().filter(|(text, ..)| !text.is_empty()) {
            let room = ((right - cw - x) / cw).floor().max(0.0) as usize;
            if room < 2 {
                break;
            }
            let text = tui::fit(text, room);
            let w = tui::width(&text) as f32 * cw;
            out.push(Label { text, rect: (x, rect.y, w, rect.h), bg, fg, bold, alpha: 0.0 });
            x += w + cw;
        }
        out.push(Label { text: crate::boxes::CLOSE.into(), rect: close, bg, fg: dim, bold: true, alpha: 0.0 });
        out
    }

    /// The frame to draw now, glyphs put into the atlas on the way.
    pub fn frame(&mut self, atlas: &mut scene::Atlas, texture: &mut dyn scene::Texture) -> scene::Frame {
        for pane in self.panes.values_mut().filter(|p| p.hscroll.px != p.along_seen) {
            pane.along_seen = pane.hscroll.px;
            pane.along_until = Some(std::time::Instant::now() + BAR_LINGER);
        }
        let a = self.arrangement();
        let labels = self.labels(&a);
        let chrome = self.chrome(&a);
        let grid = self.full_grid();
        let size = self.buffer_size();
        let layout = self.layout_in(&a);
        // The cursor told to the input method (and the compositor, which may lift the window to
        // keep it above an on-screen keyboard) only while it is in sight: looking back in the
        // history it is far below the window.
        let side_keys = self.side_focus && self.side_shown() > 0 && self.picker.is_none();
        let caret = self.context_caret(&a);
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
            let ((ox, oy), cell) = (self.side_origin(), self.window_layout().cell);
            self.tell_ime(self.logical_cell((ox + c.col as f32 * cell.0, oy + c.row as f32 * cell.1), cell));
        }
        let browsed = self.browse.as_ref().and_then(|(_, s)| s.as_ref()).filter(|_| picked.is_none());
        let config = &self.shared.config;
        let (hint_style, hint_color) = (crate::hints::Style::of(&config.hint_style), crate::hints::color_of(&config.hint_color));
        let dressed: Vec<Dressed> = a
            .tiles
            .tiles
            .iter()
            .map(|(id, _)| {
                let pane = &self.panes[id];
                let here = *id == self.focus;
                // The settings and the session looked at from the list are shown in the focused
                // pane's place, the settings alone.
                let live = picked.is_none() && !(here && self.browse.is_some());
                let screen = match (here, &picked) {
                    (true, _) => picked.as_ref().or(browsed).or(pane.screen.as_ref().filter(|_| self.browse.is_none())),
                    (false, Some(_)) => None,
                    (false, None) => pane.screen.as_ref(),
                };
                let lined = pane.link_under.as_ref().filter(|_| live).zip(screen).map(|(link, screen)| {
                    let mut screen = screen.clone();
                    for &(row, col) in &link.cells {
                        if let Some(cell) = screen.cells.get_mut(row * screen.cols as usize + col) {
                            cell.flags |= proto::flags::UNDERLINE;
                        }
                    }
                    screen
                });
                let (lined, boxed) = match (pane.hints.as_ref().filter(|_| live), screen) {
                    (Some(hints), Some(screen)) => {
                        let (over, boxed) = hints.over(screen, hint_style, hint_color);
                        (Some(over), boxed)
                    }
                    _ => (lined, Vec::new()),
                };
                let shown = lined.as_ref().or(screen);
                let selected = pane.selection.filter(|_| live).zip(shown).map(|(sel, screen)| sel.span(screen));
                let selected = if pane.select.is_some() && live { shown.and_then(|screen| pane.select_span(screen)) } else { selected };
                let found = pane.find.as_ref().zip(shown.filter(|_| live)).map(|(f, s)| f.on_screen(s)).unwrap_or_default();
                Dressed { id: *id, screen, lined, boxed, found, selected, live }
            })
            .collect();
        let focused = self.focused && !(self.side_focus && side.is_some()) && self.browse.is_none();
        let preedit = if side_keys || caret.is_some() { "" } else { self.preedit.as_str() };
        let window = self.window_layout();
        let (w, h) = (size.0 as f32, size.1 as f32);
        let whole = (window.pad, window.pad + window.top, (w - 2.0 * window.pad).max(0.0), (h - 2.0 * window.pad - window.top).max(0.0));
        let layouts: Vec<Layout> = dressed.iter().map(|d| self.pane_layout_in(&a, d.id)).collect();
        let panes = dressed
            .iter()
            .zip(layouts)
            .map(|(d, layout)| {
                let pane = &self.panes[&d.id];
                let tile = a.tile(d.id);
                let here = d.id == self.focus;
                let (layout, clip) = if here && picked.is_some() { (window, whole) } else { (layout, tile.text.tuple()) };
                let (z, body) = (pane.zoom, tile.body);
                let sharp = pane.sharp && z != 1.0 && !(here && self.pinch.is_some());
                scene::PaneContent {
                    id: d.id.0,
                    screen: d.lined.as_ref().or(d.screen),
                    layout,
                    clip,
                    zoom: scene::Zoom { view: (z, pane.pan.0 + body.x * (1.0 - z), pane.pan.1 + body.y * (1.0 - z)), sharp },
                    focused: here && focused,
                    cursor_on: !here || self.blink_on || picked.is_some(),
                    preedit: if here { preedit } else { "" },
                    selected: d.selected,
                    found: &d.found,
                    boxed: &d.boxed,
                    box_color: hint_color,
                    pictures: &pane.pictures,
                    pictured: d.live,
                }
            })
            .collect();
        let side_layout = self.window_layout();
        let over = self.side_cols() == 0;
        let content = scene::Content {
            size,
            panes,
            chrome: &chrome,
            labels: &labels,
            side: side.as_ref().map(|s| (s, side_layout, if side_keys && caret.is_none() { self.preedit.as_str() } else { "" }, over)),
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

/// What a pane shows in a frame besides its own: the screen in its place (the settings, or the
/// session looked at from the list), that screen with its links underlined or hints over it,
/// and what is found and selected on it.
struct Dressed<'a> {
    id: PaneId,
    screen: Option<&'a Screen>,
    lined: Option<Screen>,
    boxed: Vec<(usize, usize, usize)>,
    found: Vec<(usize, usize, usize, bool)>,
    selected: Option<((usize, usize), (usize, usize))>,
    /// Its own session's screen, live.
    live: bool,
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

/// `path` as its last `n` folders after an ellipsis, when that is shorter; whole at 0.
fn last_folders(path: &str, n: usize) -> String {
    let folders: Vec<&str> = path.split('/').filter(|f| !f.is_empty()).collect();
    if n == 0 || folders.len() <= n {
        return path.to_owned();
    }
    let last = format!("…/{}", folders[folders.len() - n..].join("/"));
    if tui::width(&last) < tui::width(path) { last } else { path.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::{fit_parts, last_folders};

    #[test]
    fn the_topbars_folder_is_its_last_folders_when_the_settings_ask() {
        assert_eq!(last_folders("/private/tmp/work/deep/here", 0), "/private/tmp/work/deep/here", "whole unless asked");
        assert_eq!(last_folders("/private/tmp/work/deep/here", 2), "…/deep/here");
        assert_eq!(last_folders("~/git/subline-terminal", 1), "…/subline-terminal");
        assert_eq!(last_folders("~/git", 2), "~/git", "no more folders than asked for");
        assert_eq!(last_folders("~/a", 1), "~/a", "no shorter cut");
        assert_eq!(last_folders("/", 1), "/");
    }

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
