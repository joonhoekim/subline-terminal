//! The context lines: a pane's along its bottom, the window's along the terminal area's, what
//! each is up for and what it says.

use super::{
    asking::{MOST_ROWS, shortened, wrapped},
    *,
};

/// What a context line is up for: a pane's (what has its keys for a moment) along its bottom, or the window's along the terminal area's. Where the window's lies
/// over a pane's, the one first here shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Line {
    /// What ssh asks (`View::asked_line`).
    Ask,
    /// Asked before something of the other machine is opened here (`View::far_line`).
    FarAsk,
    Paste,
    Select,
    Hints,
    Palette,
    History,
    Find,
    /// Files on their way to the machine the session is on.
    Upload,
    /// A file fetched from there.
    Fetch,
    /// A port there offered.
    Offer,
    /// The list's refusals, questions and a name being typed.
    List,
    /// The list has the keys to choose the session that text goes to.
    Send,
    /// What the window says for a while (`Shared::told`).
    Told,
    /// The machine the window is on is not attached to (`View::lost_line`).
    Lost,
    /// The daemon is connected and answers nothing (`View::tick_health`).
    Silent,
    /// The keys sizing and placing the panes; the window's line saying why one did nothing
    /// shows over it.
    Resize,
    Browse,
    ListKeys,
}

/// The context lines shown: the window's, and the panes' that it does not lie over.
pub(super) struct Lines {
    window: Option<(Line, Rect)>,
    panes: Vec<(PaneId, Line, Rect)>,
}

impl Lines {
    /// The line along the bottom of pane `id`: its own, or the window's over it.
    pub(super) fn over(&self, id: PaneId, tile: &panes::Tile) -> Option<(Line, Rect)> {
        let own = self.panes.iter().find(|(p, ..)| *p == id).map(|&(_, line, rect)| (line, rect));
        own.or(self.window.filter(|(_, rect)| rect.meets(&tile.body)))
    }
}

/// A context line shown: the pane it is of (none, the window's), what it says, and its labels.
pub(super) struct ShownLine {
    pub(super) pane: Option<PaneId>,
    pub(super) context: Context,
    pub(super) labels: Vec<Label>,
}

/// What the context line says, and the words before where typing goes when it takes it.
pub(super) struct Context {
    pub(super) words: String,
    pub(super) right: String,
    pub(super) tone: Tone,
    caret: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Tone {
    Plain,
    Look,
    Alarm,
}

impl View {
    /// What pane `id`'s own line is up for: the first of these the pane has up. The order is
    /// the lines' own, not the one a key goes by (`KeysTo`).
    pub(super) fn pane_line(&self, id: PaneId) -> Option<Line> {
        let pane = &self.panes.all[&id];
        if self.page.is_some() {
            None
        } else if pane.pending_paste.is_some() {
            Some(Line::Paste)
        } else if pane.select.is_some() {
            Some(Line::Select)
        } else if self.resize.on && id == self.panes.focus && !self.alone() {
            Some(Line::Resize)
        } else if pane.hints.is_some() {
            Some(Line::Hints)
        } else if pane.command_history.is_some() {
            Some(Line::History)
        } else if pane.find.is_some() {
            Some(Line::Find)
        } else if pane.upload.is_some() {
            Some(Line::Upload)
        } else {
            None
        }
    }

    /// What the window's line is up for: the palette, the list while it has the keys, or what
    /// the window says for a while.
    pub(super) fn window_line(&self) -> Option<Line> {
        if self.asked() {
            return Some(Line::Ask);
        }
        if self.far_asks() {
            return Some(Line::FarAsk);
        }
        if self.page.is_some() {
            return None;
        }
        if self.palette.is_some() {
            return Some(Line::Palette);
        }
        let say = self.list_has_keys().then(|| self.sidebar.list.say());
        match say {
            Some(picker::Say::Alarm(_) | picker::Say::Typing { .. }) => Some(Line::List),
            Some(_) if self.sending.asks().is_some() => Some(Line::Send),
            _ if self.shared.told.is_some() => Some(Line::Told),
            _ if self.away() => Some(Line::Lost),
            _ if self.health.silent => Some(Line::Silent),
            _ if self.fetches() => Some(Line::Fetch),
            _ if self.far_offers() => Some(Line::Offer),
            _ if self.sidebar.browse.is_some() => Some(Line::Browse),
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
            .filter(|(_, tile)| !tile.folded)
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
        a.lines.over(self.panes.focus, a.tile(self.panes.focus))
    }

    /// What the line along the focused pane's bottom is up for.
    #[cfg(test)]
    pub(super) fn line(&self) -> Option<Line> {
        self.focused_line().map(|(line, _)| line)
    }

    /// What the line along the focused pane's bottom says, its own or the window's: what has
    /// the keys for a moment (finding, the list's refusals, questions and a name being typed),
    /// else the session looked at from the list, or the list's keys.
    pub(super) fn context(&self) -> Option<Context> {
        self.focused_line().map(|(line, _)| self.context_of(line, self.panes.focus))
    }

    /// What `line` says, pane `id`'s when it is a pane's.
    pub(super) fn context_of(&self, line: Line, id: PaneId) -> Context {
        let t = lang::t();
        let preedit = self.ime.preedit.as_str();
        let pane = &self.panes.all[&id];
        let plain = |words: String, right: String| Context { words, right, tone: Tone::Plain, caret: None };
        match line {
            Line::Ask => {
                let (words, right, caret) = self.asked_line();
                Context { words, right, tone: Tone::Plain, caret }
            }
            Line::Paste => {
                let (text, hidden) = pane.pending_paste.as_ref().map_or(("", 0), |(text, hidden)| (text.as_str(), *hidden));
                let first = text.split('\r').find(|line| !line.trim().is_empty()).unwrap_or("").trim();
                let mut words = (t.paste_ask)(text.trim_end_matches('\r').split('\r').count());
                if hidden > 0 {
                    words += &format!(" · {}", (t.hidden_removed)(hidden));
                }
                let words = format!("{words} · {first}");
                let right = lang::hints(&[(Some("⏎"), t.paste), (Some("Esc"), t.cancel)]);
                Context { words, right, tone: Tone::Alarm, caret: None }
            }
            Line::Select => Context { words: t.select_bar.into(), right: t.select_keys.into(), tone: Tone::Look, caret: None },
            Line::Resize => {
                use bindings::Local::*;
                let keys = &self.shared.config.keys;
                let together = |locals: [bindings::Local; 4]| {
                    let said: Vec<String> = locals.iter().filter_map(|l| keys.short_of_local(*l)).collect();
                    (!said.is_empty()).then(|| super::told::said_together(&said))
                };
                let size = together([ResizeLeft, ResizeRight, ResizeUp, ResizeDown]);
                let moves = together([ResizeMoveLeft, ResizeMoveRight, ResizeMoveUp, ResizeMoveDown]);
                let (master, even) = (keys.short_of_local(ResizePromote), keys.short_of_local(ResizeEqualize));
                let right = lang::hints(&[
                    (size.as_deref(), t.resize_size),
                    (size.as_ref().map(|_| "⇧"), t.resize_faster),
                    (moves.as_deref(), t.resize_move),
                    (master.as_deref(), t.resize_master),
                    (even.as_deref(), t.resize_even),
                    (Some("Esc"), t.resize_end),
                ]);
                Context { words: t.resize_bar.into(), right, tone: Tone::Look, caret: None }
            }
            Line::Hints => plain(t.hints_bar.into(), lang::hints(&[(Some("Esc"), t.cancel)])),
            Line::Palette => {
                let query = self.palette.as_ref().map_or("", |c| c.query.as_str());
                use crate::command_palette::Kind;
                let kind = self.palette.as_ref().map_or(Kind::All, |c| c.kind);
                let machines = kind == Kind::Remote;
                let (label, keys) = match kind {
                    Kind::Remote => (t.remote_label, t.remote_keys),
                    Kind::Folder => (t.folder_label, t.folder_keys),
                    Kind::All => (t.palette_label, t.palette_keys),
                };
                let caret = format!("{label}{query}");
                let hint = if machines && query.is_empty() && preedit.is_empty() { format!("  {}", t.remote_hint) } else { String::new() };
                Context { words: format!("{caret}{preedit}▏{hint}"), right: keys.into(), tone: Tone::Plain, caret: Some(caret) }
            }
            Line::History => {
                let copy = self.shared.config.keys.short_of_local(bindings::Local::HistoryCopy);
                let right = lang::hints(&[(Some("↑↓"), t.choose), (Some("⏎"), t.go), (copy.as_deref(), t.copy_output), (Some("Esc"), t.close)]);
                plain((t.history_title)(pane.command_history.as_ref().map_or(0, |h| h.commands.len())), right)
            }
            Line::Find => {
                let words = pane.find.as_ref().map(|f| f.label(preedit)).unwrap_or_default();
                let caret = words[..words.find('▏').unwrap_or(words.len())].trim_end_matches(preedit).to_owned();
                let key = |local| self.shared.config.keys.short_of_local(local);
                let (older, newer) = (key(bindings::Local::FindOlder), key(bindings::Local::FindNewer));
                let (regex, case) = (key(bindings::Local::FindRegex), key(bindings::Local::FindCase));
                let right = lang::hints(&[
                    (older.as_deref(), t.find_older),
                    (newer.as_deref(), t.find_newer),
                    (regex.as_deref(), t.find_regex),
                    (case.as_deref(), t.find_case),
                    (Some("Esc"), t.close),
                ]);
                Context { words, right, tone: Tone::Plain, caret: Some(caret) }
            }
            Line::Upload => {
                let words = pane.upload.as_ref().zip(self.machine.as_ref()).map(|(upload, host)| upload.words(host)).unwrap_or_default();
                Context { words, right: lang::hints(&[(Some("Esc"), t.cancel)]), tone: Tone::Look, caret: None }
            }
            Line::List | Line::ListKeys => match self.sidebar.list.say() {
                picker::Say::Alarm(words) => Context { words, right: String::new(), tone: Tone::Alarm, caret: None },
                picker::Say::Typing { label, text, why } => {
                    let caret = format!("{label}{text}");
                    let words = format!("{caret}{preedit}▏");
                    Context { words, right: why.map(|w| format!("⚠ {w}")).unwrap_or_default(), tone: Tone::Plain, caret: Some(caret) }
                }
                picker::Say::Keys(keys) => plain(keys, String::new()),
            },
            Line::Send => {
                let words = (t.send_ask)(self.sending.asks().unwrap_or_default());
                Context { words, right: lang::hints(&[(Some("⏎"), t.send_there), (Some("Esc"), t.cancel)]), tone: Tone::Look, caret: None }
            }
            Line::Told => match &self.shared.told {
                Some(told) => Context { words: told.words.clone(), right: String::new(), tone: told.tone, caret: None },
                None => plain(String::new(), String::new()),
            },
            Line::FarAsk | Line::Fetch | Line::Offer => {
                let (words, right, tone) = self.far_line(line);
                Context { words, right, tone, caret: None }
            }
            Line::Lost => {
                let (words, tone) = self.lost_line();
                Context { words, right: lang::hints(&[(Some("⏎"), t.reconnect)]), tone, caret: None }
            }
            Line::Silent => {
                let words = self.machine.as_deref().map_or_else(|| t.daemon_silent.to_owned(), t.remote_silent);
                Context { words, right: String::new(), tone: Tone::Alarm, caret: None }
            }
            Line::Browse => {
                let name = self.sidebar.browse.as_ref().map_or("", |(name, _)| name.as_str());
                Context { words: (t.browse_bar)(name), right: String::new(), tone: Tone::Look, caret: None }
            }
        }
    }

    /// Rows for what `line` in `rect` says when it is an alarm that does not fit: why something
    /// failed ends in what to do about it, which a row cut short leaves out. The last row is the
    /// line itself, empty when the keys at its right leave the words no room; but for the
    /// palette, whose line takes what is typed.
    fn alarm_rows(&self, line: Line, context: &Context, rect: Rect) -> Vec<String> {
        let cols = ((rect.w / self.shared.fonts.cell_width) as usize).saturating_sub(2).max(1);
        let width = |s: &str| unicode_width::UnicodeWidthStr::width(s);
        let beside = if context.right.is_empty() { cols } else { cols.saturating_sub(width(&context.right) + 2) };
        let (words, room) = match line {
            Line::Told | Line::Lost if context.tone == Tone::Alarm => (context.words.clone(), beside),
            // Beside the machine's name there is less than half of the row.
            Line::Palette => {
                let found = self.palette.as_ref().map(|c| c.found()).unwrap_or_default();
                let Some((item, _)) = found.into_iter().find(|(item, _)| item.alarm) else { return Vec::new() };
                (item.side, (cols * 2 / 5).max(1))
            }
            _ => return Vec::new(),
        };
        if width(&words) <= room {
            return Vec::new();
        }
        let fit = ((rect.y - self.area().y - self.pad()) / self.alarm_row_height()).floor().max(0.0) as usize;
        // The palette keeps two rows for what is found.
        let most = if line == Line::Palette { fit.saturating_sub(2) } else { fit + 1 };
        if most == 0 {
            return Vec::new();
        }
        let mut rows = shortened(wrapped(&words, cols), most.min(MOST_ROWS), false);
        if line != Line::Palette && rows.len() < most && rows.last().is_some_and(|last| width(last.trim_end()) > beside) {
            rows.push(String::new());
        }
        rows
    }

    fn alarm_row_height(&self) -> f32 {
        (self.shared.fonts.cell_height * 1.3).round()
    }

    /// How high the rows between the palette's line and what it found are.
    pub(super) fn palette_alarm_height(&self) -> f32 {
        let context = self.context_of(Line::Palette, self.panes.focus);
        self.alarm_rows(Line::Palette, &context, self.window_line_rect()).len() as f32 * self.alarm_row_height()
    }

    /// `line` in `rect`, with the rows above it that it takes ([`Self::alarm_rows`]).
    fn whole_line(&self, line: Line, context: &Context, rect: Rect) -> Vec<Label> {
        let mut rows = self.alarm_rows(line, context, rect);
        let mut labels = match rows.pop_if(|_| line != Line::Palette) {
            Some(last) => {
                // With no row left for them, the keys go and not the words.
                let last = last.trim_end().to_owned();
                let width = |s: &str| unicode_width::UnicodeWidthStr::width(s) as f32 * self.shared.fonts.cell_width;
                let fits = width(&last) + width(&context.right) + 4.0 * self.shared.fonts.cell_width <= rect.w;
                let right = if fits { context.right.clone() } else { String::new() };
                let end = Context { words: last, right, tone: context.tone, caret: None };
                self.line_labels(&end, rect)
            }
            None => self.line_labels(context, rect),
        };
        let (p, h, n) = (&self.shared.palette, self.alarm_row_height(), rows.len());
        let (bg, fg, cw) = (p.rgb(proto::Color::Indexed(1)), p.background, self.shared.fonts.cell_width);
        labels.extend(rows.into_iter().enumerate().flat_map(|(i, text)| {
            let rect = Rect::new(rect.x, rect.y - h * (n - i) as f32, rect.w, h);
            let text = text.trim_end().to_owned();
            // As wide as the words, which are drawn in the middle of their place.
            let w = (unicode_width::UnicodeWidthStr::width(text.as_str()) as f32 + 2.0) * cw;
            let words = Rect::new(rect.x, rect.y, w.min(rect.w), h);
            let label = |text, rect, alpha| Label { lettering: Lettering::Cell, text, rect, bg, fg, bold: true, alpha };
            [label(String::new(), rect, 0.95), label(text, words, 0.0)]
        }));
        labels
    }

    /// The line along the focused pane's bottom, its own or the window's.
    pub(super) fn context_line(&self) -> Option<Vec<Label>> {
        let (line, rect) = self.focused_line()?;
        Some(self.whole_line(line, &self.context_of(line, self.panes.focus), rect))
    }

    /// Every line shown: the panes' and the window's.
    pub(super) fn context_lines(&self, a: &Arrangement) -> Vec<ShownLine> {
        let Lines { window, panes } = &a.lines;
        let panes = panes.iter().map(|&(id, line, rect)| (Some(id), line, self.context_of(line, id), rect));
        let window = window.map(|(line, rect)| (None, line, self.context_of(line, self.panes.focus), rect));
        panes
            .chain(window)
            .map(|(pane, line, context, rect)| {
                let labels = self.whole_line(line, &context, rect);
                ShownLine { pane, context, labels }
            })
            .collect()
    }

    /// A context line in `rect`: the bar, its words, and at the right the keys, why, or the
    /// button.
    pub(super) fn line_labels(&self, context: &Context, rect: Rect) -> Vec<Label> {
        let Context { words, right, tone, .. } = context;
        let p = &self.shared.palette;
        let (bg, fg) = match tone {
            Tone::Plain => (p.mix(0.12), p.foreground),
            Tone::Look => (p.cursor, p.background),
            Tone::Alarm => (p.rgb(proto::Color::Indexed(1)), p.background),
        };
        let cw = self.shared.fonts.cell_width;
        let h = rect.h;
        let width = |s: &str| unicode_width::UnicodeWidthStr::width(s) as f32 * cw;
        // What is typed and said comes before the keys: they go when they leave it no third.
        let right_w = match width(right) + 2.0 * cw {
            _ if right.is_empty() => 0.0,
            w if w + width(words) + 2.0 * cw > rect.w && w * 3.0 > rect.w * 2.0 => 0.0,
            w => w,
        };
        let text_w = (width(words) + 2.0 * cw).min(rect.w - right_w).max(0.0);
        let mut out = vec![
            Label { lettering: Lettering::Cell, text: String::new(), rect, bg, fg, bold: false, alpha: 0.95 },
            Label { lettering: Lettering::Cell, text: words.clone(), rect: Rect::new(rect.x, rect.y, text_w, h), bg, fg, bold: true, alpha: 0.0 },
        ];
        if right_w > 0.0 && right_w + text_w <= rect.w {
            let right = right.clone();
            out.push(if right.starts_with('⚠') {
                Label {
                    lettering: Lettering::Cell,
                    text: right,
                    rect: Rect::new(rect.x + rect.w - right_w, rect.y, right_w, h),
                    bg,
                    fg: p.rgb(proto::Color::Indexed(1)),
                    bold: true,
                    alpha: 0.0,
                }
            } else {
                Label {
                    lettering: Lettering::Cell,
                    text: right,
                    rect: Rect::new(rect.x + rect.w - right_w, rect.y, right_w, h),
                    bg,
                    fg: p.mix(0.55),
                    bold: false,
                    alpha: 0.0,
                }
            });
        }
        out
    }

    /// Where the input method composes when a context line takes what is typed, surface pixels.
    pub(super) fn context_caret(&self, a: &Arrangement) -> Option<(i32, i32, i32, i32)> {
        let lines = self.context_lines(a);
        let typed = |l: &&ShownLine| l.context.caret.is_some() && l.pane.is_none_or(|id| id == self.panes.focus);
        let ShownLine { context: Context { caret: Some(caret), .. }, labels: line, .. } = lines.iter().find(typed)? else { return None };
        let (cw, s) = (self.shared.fonts.cell_width, self.shared.scale as f32);
        let x = line[0].rect.x + cw * (1.0 + unicode_width::UnicodeWidthStr::width(caret.as_str()) as f32);
        let y = line[0].rect.y + (line[0].rect.h - self.shared.fonts.cell_height) / 2.0;
        Some(((x / s) as i32, (y / s) as i32, (cw / s) as i32, (self.shared.fonts.cell_height / s) as i32))
    }
}
