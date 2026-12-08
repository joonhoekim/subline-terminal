//! The sessions as the sidebar draws them, and what a press or the wheel on it does.

use super::*;

/// The sidebar's rows under its title: the new session's button, then the search.
const NEW_ROW: usize = 1;

pub(super) const SEARCH_ROW: usize = 2;

fn ago(ms: u64) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let s = now.saturating_sub(ms) / 1000;
    match s {
        0..60 => t().just_now.into(),
        60..3600 => (t().minutes)(s / 60),
        3600..86400 => (t().hours)(s / 3600),
        _ => (t().days)(s / 86400),
    }
}

impl Picker {
    /// The rows a session takes in the sidebar: its name alone, or its name, what it is
    /// doing, its last lines and the line under them.
    pub(super) fn item_rows(&self) -> usize {
        if self.simple { 1 } else { 3 + self.preview }
    }

    /// The sidebar turned `lines` down (less than 0: up) by the wheel.
    pub(crate) fn scroll_side(&mut self, lines: f64) {
        self.wheel += lines / self.item_rows() as f64;
        let whole = self.wheel.trunc();
        self.wheel -= whole;
        let top = self.side_top.unwrap_or(self.side_first.get()) as f64 + whole;
        self.side_top = Some(top.clamp(0.0, self.items().len().saturating_sub(self.side_room.get().max(1)) as f64) as usize);
    }

    /// The sidebar scrolled to keep the chosen item in sight again.
    pub(crate) fn side_follow(&mut self) {
        self.side_top = None;
    }

    /// A press on cell (row, col) of the sidebar, `cols` × `rows`: a session pressed is taken up
    /// at once.
    pub(crate) fn side_tap(&mut self, row: usize, col: usize, cols: u16, rows: u16, how: Press) -> Option<Choice> {
        self.error = None;
        let what = self.side_hit_at(row, col, cols, rows)?;
        match what {
            // Marked, sessions end together; they are not taken up for it.
            Hit::Item(k) if how == Press::Range => {
                (self.selected, self.confirm) = (k, None);
                self.mark_to(k);
                None
            }
            Hit::Item(k) if how == Press::Toggle => {
                (self.selected, self.confirm) = (k, None);
                self.mark_one(self.chosen_name()?);
                None
            }
            Hit::Item(k) => {
                self.selected = k;
                self.unmark();
                self.anchor = self.chosen_name();
                self.take(Choice::Attach)
            }
            Hit::Tab(Tab::Settings) => Some(Choice::Settings),
            Hit::Tab(Tab::Help) => Some(Choice::Help),
            Hit::New => self.new_session(),
            Hit::Find => Some(Choice::Find),
            Hit::Simple => {
                self.simple = !self.simple;
                self.side_top = None;
                None
            }
            Hit::ClearEnded => Some(Choice::KillAll(self.ended())),
            _ => None,
        }
    }

    /// The session at cell (row, col) of the sidebar, `cols` × `rows`.
    pub(crate) fn side_session_at(&self, row: usize, col: usize, cols: u16, rows: u16) -> Option<&SessionInfo> {
        match self.side_hit_at(row, col, cols, rows)? {
            Hit::Item(k) => self.sessions.get(*self.items().get(k)?),
            _ => None,
        }
    }

    /// What a press on cell (row, col) of the sidebar, `cols` × `rows`, would do.
    pub(crate) fn side_hit_at(&self, row: usize, col: usize, cols: u16, rows: u16) -> Option<Hit> {
        self.side(cols, rows, self.side_focused.get()).at(row, col)
    }

    /// The sessions beside the terminal, `cols` × `rows`, the chosen one marked while `focused`
    /// (the keys come to it).
    pub(crate) fn side_screen(&self, cols: u16, rows: u16, focused: bool) -> Screen {
        let mut canvas = self.side(cols, rows, focused);
        if let Some((hit, pressed)) = self.lit {
            canvas.lift(hit, pressed);
        }
        let cursor = Cursor {
            col: (1 + width(t().search) + width(&self.query)).min(canvas.cols - 2) as u16,
            row: SEARCH_ROW as u16,
            shape: CursorShape::Beam,
            visible: focused && self.renaming.is_none(),
            blinking: false,
        };
        Screen {
            cols: canvas.cols as u16,
            rows: canvas.rows as u16,
            cells: canvas.cells,
            cursor,
            modes: Modes::default(),
            offset: 0,
            history: 0,
            above: 0,
            links: Vec::new(),
            scrolled: 0,
            images: vec![],
        }
    }

    pub(super) fn side(&self, cols: u16, rows: u16, focused: bool) -> Canvas<Hit> {
        let (cols, rows) = (cols.max(8) as usize, rows.max(9) as usize);
        self.side_focused.set(focused);
        let mut c = Canvas::new(cols, rows);
        let end = cols - 1;
        for r in 0..rows {
            c.put(r, end..cols, "│", DIM, Color::Background, 0);
        }
        let col = c.put(0, 1..end, t().tab_sessions.trim(), if focused { ACCENT } else { Color::Foreground }, Color::Background, flags::BOLD);
        let count = format!(" · {}", self.sessions.len());
        if col + width(&count) < end {
            c.put(0, col..end, &count, DIM, Color::Background, 0);
        }
        let simple = t().side_simple;
        let at = end.saturating_sub(2 + width(simple) + 1);
        if at > col + width(&count) {
            let (fg, fill) = if self.simple { (Color::Background, ACCENT) } else { (Color::Foreground, SURFACE) };
            badge(&mut c, 0, at, simple, fg, fill, Color::Background);
            c.hit(0, at..end - 1, Hit::Simple);
        }
        // At the bottom: help over the settings, always in sight, and clearing the ended
        // sessions beside the settings when there are, or above both when it does not fit.
        let (left, right) = (1, end.saturating_sub(2).max(3));
        let last = rows - 1;
        let settings = format!("⚙ {}", t().tab_settings.trim());
        let help = format!("? {}", t().tab_help.trim());
        let ended = self.sessions.iter().filter(|s| s.ended.is_some()).count();
        let clear = (ended > 0).then(|| format!("✕ {} {ended}", t().clear_ended));
        let beside = clear.as_ref().is_some_and(|w| pill_width(&settings, None) + 1 + pill_width(w, None) <= right + 1 - left);
        let (settings_right, bottom_rows) = match &clear {
            Some(words) if beside => {
                let at = right + 1 - pill_width(words, None);
                pill(&mut c, last, (at, right), words, None, Hit::ClearEnded);
                (at - 2, 2)
            }
            Some(words) => {
                pill(&mut c, last - 2, (left, right), words, None, Hit::ClearEnded);
                (right, 3)
            }
            None => (right, 2),
        };
        pill(&mut c, last - 1, (left, right), &help, self.keys.help.as_deref(), Hit::Tab(Tab::Help));
        pill(&mut c, last, (left, settings_right), &settings, self.keys.settings.as_deref(), Hit::Tab(Tab::Settings));

        // At the top: a new session, of the name searched for when there is one, then the
        // search, a button until it has the keys.
        let items = self.items();
        let name = self.query.trim();
        let new = format!("+ {}", if name.is_empty() { t().new_session.to_owned() } else { (t().new_session_named)(name) });
        let new_key = match (focused, items.is_empty()) {
            (true, true) => Some("⏎".to_owned()),
            (true, false) => self.keymap.short_of_local(Local::ListNew),
            (false, _) => self.keys.new.clone(),
        };
        pill(&mut c, NEW_ROW, (left, right), &fit(&new, right.saturating_sub(left + 1)), new_key.as_deref(), Hit::New);
        if focused || !self.query.is_empty() {
            let col = c.put(SEARCH_ROW, 1..end, t().search, ACCENT, Color::Background, flags::BOLD);
            c.put(SEARCH_ROW, col..end, &self.query, Color::Foreground, Color::Background, 0);
        } else {
            pill(&mut c, SEARCH_ROW, (left, right), t().side_find, self.keys.find.as_deref(), Hit::Find);
        }
        c.put(SEARCH_ROW + 1, 0..cols, &format!("{}┤", "─".repeat(end)), DIM, Color::Background, 0);
        let selected = self.selected.min(items.len().saturating_sub(1));
        let (top, bottom) = (SEARCH_ROW + 2, rows.saturating_sub(bottom_rows).max(SEARCH_ROW + 3));
        let each = self.item_rows();
        let room = ((bottom - top) / each).max(1);
        if items.is_empty() {
            c.put(top, 1..end, t().find_none.trim(), DIM, Color::Background, 0);
        }
        let first = match self.side_top {
            Some(t) => t.min(items.len().saturating_sub(room)),
            None => selected.saturating_sub(room - 1),
        };
        self.side_first.set(first);
        self.side_room.set(room);
        for (k, &i) in items.iter().enumerate().skip(first).take(room) {
            let r = top + each * (k - first);
            let s = &self.sessions[i];
            let marked = self.marked.contains(&s.name);
            let chosen = match &self.moving {
                Some(m) => m.name == s.name,
                None => marked || (focused && k == selected),
            };
            let bg = match (marked, chosen) {
                (true, _) => tui::PRESSED,
                (false, true) => SURFACE,
                (false, false) => Color::Background,
            };
            // Under all but a session in one row, the line between it and the next.
            let filled = if self.simple { each } else { each - 1 };
            for row in r..r + filled {
                c.fill(row, 0..end, bg);
                c.hit(row, 0..end, Hit::Item(k));
            }
            if !self.simple {
                c.put(r + filled, 0..cols, &format!("{}┤", "─".repeat(end)), DIM, Color::Background, 0);
            }
            let here = self.current.as_ref() == Some(&s.name);
            let beside = !here && self.shown.contains(&s.name);
            if here || beside {
                let colour = if here { ACCENT } else { DIM };
                for row in r..r + filled {
                    c.put(row, 0..end, "▌", colour, bg, 0);
                }
            }
            let (dot, colour) = match (s.ended, here || beside, s.attached) {
                _ if marked => ("✓", ACCENT),
                (Some(_), ..) => ("✕", RED),
                (None, true, _) => ("●", GREEN),
                (None, false, 0) => ("○", Color::Foreground),
                (None, false, _) => ("●", YELLOW),
            };
            c.put(r, 1..end, dot, colour, bg, 0);
            let when = ago(s.active_ms);
            // A bell, else output not seen, before the time.
            let mark = match (s.bell || self.alerted.contains(&s.name), s.unseen && !here && !beside) {
                (true, _) => Some(("!", YELLOW)),
                (false, true) => Some(("•", ACCENT)),
                _ => None,
            };
            // The time as a badge at the right, the mark before it.
            let badge_at = end.saturating_sub(width(&when) + 3);
            let name_end = badge_at.saturating_sub(1 + if mark.is_some() { 2 } else { 0 }).max(4);
            let fits = name_end < badge_at;
            if let Some((m, colour)) = mark.filter(|_| fits) {
                c.put(r, badge_at - 2..end, m, colour, bg, flags::BOLD);
            }
            let fg = match (s.ended.is_some(), here || chosen) {
                (true, _) => DIM,
                (false, true) => ACCENT,
                (false, false) => Color::Foreground,
            };
            // A name the daemon gave (a number) says nothing: the title in its place.
            let numbered = !s.title.is_empty() && s.name.chars().all(|c| c.is_ascii_digit());
            let called = if numbered { fit_title(&s.title, name_end.saturating_sub(3)) } else { fit(&s.name, name_end.saturating_sub(3)) };
            c.put(r, 3..name_end, &called, fg, bg, if here || chosen { flags::BOLD } else { 0 });
            if fits {
                badge(&mut c, r, badge_at, &when, Color::Foreground, if chosen { Color::Background } else { RAISED }, bg);
            }
            if self.simple {
                continue;
            }
            let mut col = 3;
            let doing = crate::activity::shown(s);
            if let Some((state, mark)) = doing {
                let colour = match state {
                    Activity::Waiting => YELLOW,
                    Activity::Done => GREEN,
                    Activity::Error => RED,
                    Activity::Busy | Activity::Idle => ACCENT,
                };
                col = c.put(r + 1, col..end, mark, colour, bg, flags::BOLD) + 1;
            }
            if let Some(p) = s.progress {
                let colour = match p.kind {
                    subline_terminal_proto::ProgressKind::Error => RED,
                    subline_terminal_proto::ProgressKind::Paused => YELLOW,
                    _ => ACCENT,
                };
                col = c.put(r + 1, col..end, &crate::activity::progress_text(p), colour, bg, flags::BOLD) + 1;
            }
            let note = s.status.as_ref().map(|said| said.note.as_str()).filter(|note| doing.is_some() && !note.is_empty());
            // Under a title in the name's place, or with no title, the folder.
            let folder = s.cwd.as_deref().map(tui::tilde).unwrap_or_default();
            let about = note.unwrap_or(if numbered || s.title.is_empty() { &folder } else { &s.title });
            c.put(r + 1, col..end, &fit_title(about, end.saturating_sub(col + 1)), DIM, bg, 0);
            let last = &s.tail[s.tail.len().saturating_sub(self.preview)..];
            for (n, line) in last.iter().enumerate() {
                c.put(r + 2 + n, 2..end, "▏", DIM, bg, 0);
                c.put(r + 2 + n, 3..end, &fit(line, end.saturating_sub(4)), DIM, bg, 0);
            }
        }
        // More sessions than there is room for: where the ones shown are among them all, down
        // the list's edge.
        tui::scrollbar(&mut c, end, (top, bottom), (first, room, items.len()));
        c
    }
}

/// A pill button's cells: its round ends, its words and its key a cell apart.
fn pill_width(words: &str, key: Option<&str>) -> usize {
    2 + width(words) + key.map_or(0, |k| 1 + width(k))
}

/// `words` as a badge on `row` from `at`: round ends of `fill` on `under`, the words between.
fn badge<H: Copy>(c: &mut Canvas<H>, row: usize, at: usize, words: &str, fg: Color, fill: Color, under: Color) {
    let end = c.cols;
    c.put(row, at..end, "\u{e0b6}", fill, under, 0);
    let after = c.put(row, at + 1..end, words, fg, fill, 0);
    c.put(row, after..end, "\u{e0b4}", fill, under, 0);
}

/// A pill button on `row` from `left` to `right` (its round ends there), its words at the
/// left and its key, when it fits, at the right.
fn pill(c: &mut Canvas<Hit>, row: usize, (left, right): (usize, usize), words: &str, key: Option<&str>, what: Hit) {
    if right <= left + 1 {
        return;
    }
    let end = c.cols;
    c.put(row, left..end, "\u{e0b6}", SURFACE, Color::Background, 0);
    c.fill(row, left + 1..right, SURFACE);
    c.put(row, right..end, "\u{e0b4}", SURFACE, Color::Background, 0);
    let after = c.put(row, left + 1..right, words, Color::Foreground, SURFACE, 0);
    if let Some(key) = key.filter(|k| after + 1 + width(k) <= right) {
        c.put(row, right - width(key)..right, key, DIM, SURFACE, 0);
    }
    c.hit(row, left..right + 1, what);
}
