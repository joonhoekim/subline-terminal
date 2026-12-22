//! The sessions as the sidebar draws them, and what a press or the wheel on it does.

use std::ops::Range;

use super::reorder::Mark;
use super::*;
use crate::tree::Row;

pub(crate) mod panel;

/// The sidebar's rows under its title: the new session's button, then the search.
const NEW_ROW: usize = 1;

pub(super) const SEARCH_ROW: usize = 2;

pub(super) fn ago(ms: u64) -> String {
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
    pub(crate) fn item_rows(&self) -> usize {
        if self.simple { 1 } else { 3 + self.preview }
    }

    /// The sidebar turned `lines` down (less than 0: up) by the wheel.
    pub(crate) fn scroll_side(&mut self, lines: f64) {
        self.scroll_items(lines / self.item_rows() as f64);
    }

    pub(crate) fn scroll_items(&mut self, items: f64) {
        self.side_reveal.set(false);
        self.wheel += items;
        let whole = self.wheel.trunc();
        self.wheel -= whole;
        let top = self.side_first.get() as f64 + whole;
        self.side_first.set(top.clamp(0.0, self.items().len().saturating_sub(self.side_room.get().max(1)) as f64) as usize);
    }

    /// The sidebar turned, as it is next drawn, just as far as brings the chosen item in sight:
    /// for an item chosen with the keys, as one pressed is in sight.
    pub(crate) fn side_follow(&mut self) {
        self.side_reveal.set(true);
    }

    /// A press on cell (row, col) of the sidebar, `cols` × `rows`: a session pressed is taken up
    /// at once.
    #[cfg(test)]
    pub(crate) fn side_tap(&mut self, row: usize, col: usize, cols: u16, rows: u16, how: Press) -> Option<Choice> {
        self.side_press(self.side_hit_at(row, col, cols, rows), how)
    }

    pub(crate) fn side_press(&mut self, hit: Option<Hit>, how: Press) -> Option<Choice> {
        self.error = None;
        match hit? {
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
            Hit::Fold(k) => {
                let s = self.sessions.get(*self.items().get(k)?)?;
                let (name, folded) = (s.name.clone(), s.folded);
                self.fold(&name, !folded)
            }
            Hit::Tab(Tab::Settings) => Some(Choice::Settings),
            Hit::Tab(Tab::Help) => Some(Choice::Help),
            Hit::New => self.new_session(),
            Hit::Find => Some(Choice::Find),
            Hit::Simple => {
                self.simple = !self.simple;
                None
            }
            Hit::Remote => Some(Choice::Remote),
            _ => None,
        }
    }

    /// The session at cell (row, col) of the sidebar, `cols` × `rows`.
    #[cfg(test)]
    pub(crate) fn side_session_at(&self, row: usize, col: usize, cols: u16, rows: u16) -> Option<&SessionInfo> {
        self.session_hit(self.side_hit_at(row, col, cols, rows))
    }

    pub(crate) fn session_hit(&self, hit: Option<Hit>) -> Option<&SessionInfo> {
        match hit? {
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
        self.side_layout(cols, rows, focused, false).0
    }

    pub(crate) fn side_layout(&self, cols: u16, rows: u16, focused: bool, ui: bool) -> (Screen, Vec<tui::Heading>) {
        let mut canvas = self.side_canvas(cols, rows, focused, ui);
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
        let screen = Screen {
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
        };
        (screen, canvas.headings.unwrap_or_default())
    }

    pub(super) fn side(&self, cols: u16, rows: u16, focused: bool) -> Canvas<Hit> {
        self.side_canvas(cols, rows, focused, false)
    }

    fn side_canvas(&self, cols: u16, rows: u16, focused: bool, ui: bool) -> Canvas<Hit> {
        let (cols, rows) = (cols.max(8) as usize, rows.max(9) as usize);
        self.side_focused.set(focused);
        let mut c = Canvas::new(cols, rows);
        c.headings = ui.then(Vec::new);
        let end = cols - 1;
        for r in 0..rows {
            c.put(r, end..cols, "│", DIM, Color::Background, 0);
        }
        self.side_title(&mut c, end, focused);
        let bottom_rows = self.side_footer(&mut c, end);
        let drawn = self.rows();
        let items: Vec<usize> = drawn.iter().map(|r| r.index).collect();
        self.side_header(&mut c, end, focused, items.is_empty());
        let selected = self.selected.min(items.len().saturating_sub(1));
        let (top, bottom) = (SEARCH_ROW + 2, rows.saturating_sub(bottom_rows).max(SEARCH_ROW + 3));
        let each = self.item_rows();
        let room = ((bottom - top) / each).max(1);
        if items.is_empty() {
            c.put(top, 1..end, t().find_none.trim(), DIM, Color::Background, 0);
        }
        let first = self.visible_start(items.len(), selected, room);
        let list = SideList {
            // The whole tree, for what a folded row hides and how many each has under it.
            tree: if self.query.is_empty() { crate::tree::rows(&self.sessions, false) } else { Vec::new() },
            drawn,
            items,
            focused,
            selected,
            landing: self.moving.as_ref().and_then(|m| m.landing).map(|l| l.mark),
            each,
            end,
        };
        for k in (first..list.items.len()).take(room) {
            self.side_row(&mut c, &list, k, top + each * (k - first));
        }
        if let Some(Mark::Gap { above, depth }) = list.landing {
            let row = match above {
                None => Some(SEARCH_ROW + 1),
                Some(a) if (first..first + room).contains(&a) => Some(top + each * (a - first) + each - 1),
                Some(_) => None,
            };
            if let Some(row) = row {
                self.drop_mark(&mut c, row, depth, end);
            }
        }
        // More sessions than there is room for: where the ones shown are among them all, down
        // the list's edge.
        tui::scrollbar(&mut c, end, (top, bottom), (first, room, list.items.len()));
        c
    }

    fn visible_start(&self, total: usize, selected: usize, room: usize) -> usize {
        let mut first = self.side_first.get();
        if self.side_reveal.take() {
            first = first.clamp((selected + 1).saturating_sub(room), selected);
        }
        let first = first.min(total.saturating_sub(room));
        self.side_first.set(first);
        self.side_room.set(room);
        first
    }

    /// The sidebar's first row: its title, the count of the sessions, and Simple at the right.
    fn side_title(&self, c: &mut Canvas<Hit>, end: usize, focused: bool) {
        // On a window on another machine, whose sessions these are.
        let title = match &self.machine {
            Some(host) => format!("⇄ {host}"),
            None => t().tab_sessions.trim().to_owned(),
        };
        let col = (1 + width(&title)).min(end);
        c.heading(0, 1..col, title.as_str().into(), if focused { ACCENT } else { Color::Foreground }, Color::Background, true);
        let count = format!(" · {}", self.sessions.len());
        if col + width(&count) < end {
            c.put(0, col..end, &count, DIM, Color::Background, 0);
        }
        let simple = t().side_simple;
        let at = end.saturating_sub(2 + width(simple) + 1);
        if at > col + width(&count) {
            let (fg, fill) = if self.simple { (Color::Background, ACCENT) } else { (Color::Foreground, SURFACE) };
            badge(c, 0, at, simple, fg, fill, Color::Background);
            c.hit(0, at..end - 1, Hit::Simple);
        }
    }

    /// The rows taken by help, settings and machines at the bottom.
    fn side_footer(&self, c: &mut Canvas<Hit>, end: usize) -> usize {
        let (left, right) = (1, end.saturating_sub(2).max(3));
        let last = c.rows - 1;
        let settings = format!("⚙ {}", t().tab_settings.trim());
        let help = format!("? {}", t().tab_help.trim());
        let bottom_rows = 2;
        let machines = format!("⇄ {}", self.machine.as_deref().unwrap_or(t().side_remote));
        let machines_key = self.keys.remote.as_deref();
        let help_row = last - 1;
        let help_right = if pill_width(&help, None) + 1 + pill_width(&machines, machines_key) <= right + 1 - left {
            let at = right + 1 - pill_width(&machines, machines_key);
            pill(c, help_row, (at, right), &machines, machines_key, Hit::Remote);
            at - 2
        } else {
            pill(c, last + 1 - bottom_rows - 1, (left, right), &machines, machines_key, Hit::Remote);
            right
        };
        let bottom_rows = if help_right == right { bottom_rows + 1 } else { bottom_rows };
        pill(c, help_row, (left, help_right), &help, self.keys.help.as_deref(), Hit::Tab(Tab::Help));
        pill(c, last, (left, right), &settings, self.keys.settings.as_deref(), Hit::Tab(Tab::Settings));
        bottom_rows
    }

    /// At the top: a new session, of the name searched for when there is one, then the search,
    /// a button until it has the keys, and the line under them.
    fn side_header(&self, c: &mut Canvas<Hit>, end: usize, focused: bool, none: bool) {
        let (left, right) = (1, end.saturating_sub(2).max(3));
        let name = self.query.trim();
        let new = format!("+ {}", if name.is_empty() { t().new_session.to_owned() } else { (t().new_session_named)(name) });
        let new_key = match (focused, none) {
            (true, true) => Some("⏎".to_owned()),
            (true, false) => self.keymap.short_of_local(Local::ListNew),
            (false, _) => self.keys.new.clone(),
        };
        pill(c, NEW_ROW, (left, right), &fit(&new, right.saturating_sub(left + 1)), new_key.as_deref(), Hit::New);
        if focused || !self.query.is_empty() {
            let col = c.put(SEARCH_ROW, 1..end, t().search, ACCENT, Color::Background, flags::BOLD);
            c.put(SEARCH_ROW, col..end, &self.query, Color::Foreground, Color::Background, 0);
        } else {
            pill(c, SEARCH_ROW, (left, right), t().side_find, self.keys.find.as_deref(), Hit::Find);
        }
        c.put(SEARCH_ROW + 1, 0..c.cols, &format!("{}┤", "─".repeat(end)), DIM, Color::Background, 0);
    }

    /// Item `k` of the list from row `r`: its background, the bar of a session shown, the line
    /// under it, its first row and the rows under that.
    fn side_row(&self, c: &mut Canvas<Hit>, list: &SideList, k: usize, r: usize) {
        let (end, each) = (list.end, list.each);
        let i = list.items[k];
        let s = &self.sessions[i];
        let marked = self.marked.contains(&s.name);
        let chosen = match &self.moving {
            Some(m) => m.name == s.name,
            None => marked || (list.focused && k == list.selected),
        };
        let bg = match (marked, chosen, list.landing == Some(Mark::Onto(k))) {
            (true, ..) => tui::PRESSED,
            (false, true, _) => SURFACE,
            (false, false, true) => RAISED,
            (false, false, false) => Color::Background,
        };
        // Under all but a session in one row, the line between it and the next.
        let filled = if self.simple { each } else { each - 1 };
        for row in r..r + filled {
            c.fill(row, 0..end, bg);
            c.hit(row, 0..end, Hit::Item(k));
        }
        guides(c, r..r + filled, &list.drawn, k, bg);
        let below = list.under(i);
        let hidden: &[usize] = if s.folded { &below } else { &[] };
        let bar = self.bar(i, hidden);
        if let Some(colour) = bar {
            for row in r..r + filled {
                c.put(row, 0..end, "▌", colour, bg, 0);
            }
        }
        if !self.simple {
            // The bar goes on through the line to an item that has one too.
            let joined = bar.is_some()
                && list.items.get(k + 1).is_some_and(|&next| {
                    let below = if self.sessions[next].folded { list.under(next) } else { Vec::new() };
                    self.bar(next, &below).is_some()
                });
            divider(c, r + filled, &list.drawn, k, joined);
        }
        let indent = 2 * list.drawn[k].depth.min(MAX_INDENT);
        // A name the daemon gave (a number) says nothing: the title in its place.
        let numbered = !s.title.is_empty() && s.name.chars().all(|c| c.is_ascii_digit());
        let row = SideRow { k, r, s, indent, bg, marked, chosen, numbered, below: below.len(), hidden, summary: self.summary(hidden) };
        let from = self.side_row_first(c, list, &row);
        if !self.simple {
            self.side_row_under(c, list, &row, from);
        }
    }

    /// An item's first row: its dot, its name or title, and at the right its time as a badge,
    /// before it a bell or output not seen, the count of those under it, and in one row what
    /// those hidden are doing. The column the name begins at.
    fn side_row_first(&self, c: &mut Canvas<Hit>, list: &SideList, row: &SideRow) -> usize {
        let SideRow { k, r, s, indent, bg, marked, chosen, numbered, .. } = *row;
        let end = list.end;
        let here = self.is_current(&s.name);
        let beside = !here && self.shown.contains(&s.name);
        let (dot, colour) = match (s.ended, here || beside, s.attached) {
            _ if marked => ("✓", ACCENT),
            (Some(_), ..) => ("✕", RED),
            (None, true, _) => ("●", GREEN),
            (None, false, 0) => ("○", Color::Foreground),
            (None, false, _) => ("●", YELLOW),
        };
        c.put(r, 1 + indent..end, dot, colour, bg, 0);
        let when = ago(s.active_ms);
        let hid = || row.hidden.iter().map(|&h| &self.sessions[h]);
        // A bell, else that it tells nothing, else output not seen, before the time. One muted
        // that works out of sight has output not seen all the time: the colour tells of that.
        let mark = match (self.rang(s) || hid().any(|h| self.rang(h)), self.unseen(s) || hid().any(|h| self.unseen(h))) {
            (true, _) => Some(("!", YELLOW)),
            (false, unseen) if s.muted => Some((MUTED, if unseen { ACCENT } else { DIM })),
            (false, true) => Some(("•", ACCENT)),
            _ => None,
        };
        let badge_at = end.saturating_sub(width(&when) + 3);
        let least = 4 + indent;
        let mut right = badge_at.saturating_sub(1);
        // In one row the summary leaves the name room for its first letters.
        let shown_name = if numbered { &s.title } else { &s.name };
        let name_room = 3 + indent + width(shown_name).min(8);
        let mut put_right = |c: &mut Canvas<Hit>, text: &str, colour: Color, what: Option<Hit>| {
            let w = width(text);
            if right < least + w + 1 {
                return false;
            }
            c.put(r, right - w..end, text, colour, bg, flags::BOLD);
            if let Some(what) = what {
                c.hit(r, right - w..right, what);
            }
            right -= w + 1;
            true
        };
        if let Some((m, colour)) = mark {
            put_right(c, m, colour, None);
        }
        if self.simple
            && let Some(status) = self.indicator(s)
            && (status.source.is_none() || row.summary.is_empty())
        {
            put_right(c, self.mark(status), status.colour, None);
        }
        if row.below > 0 {
            let count = format!("{}{}", if s.folded { "▸" } else { "▾" }, row.below);
            put_right(c, &count, Color::Foreground, Some(Hit::Fold(k)));
        }
        if self.simple {
            for (words, colour) in fitting(&row.summary, right.saturating_sub(name_room.max(least))).iter().rev() {
                let w = width(words);
                c.put(r, right - w..end, words, *colour, bg, flags::BOLD);
                right -= w + 1;
            }
        }
        let name_end = right.max(least);
        let fits = name_end < badge_at;
        let compact_status = self.indicator(s).filter(|_| self.simple);
        let fg = match (s.ended.is_some(), here || chosen) {
            (true, _) => DIM,
            _ if compact_status.is_some_and(|i| i.state == State::Waiting) => YELLOW,
            (false, true) => ACCENT,
            (false, false) => Color::Foreground,
        };
        let (from, room) = (3 + indent, name_end.saturating_sub(3 + indent));
        let called = if numbered { fit_title(&s.title, room) } else { fit(&s.name, room) };
        let effect = compact_status.filter(|_| from < end && room > 0 && !called.is_empty()).and_then(|status| self.text_motion(status.state));
        let ink = match effect {
            Some((motion, state)) if c.headings.is_some() => crate::activity::text_colour(motion, state, 0, 1, 1, fg, &self.palette),
            _ => fg,
        };
        let used = width(&called).min(room).min(c.cols.saturating_sub(from));
        c.heading(r, from..name_end, called, ink, bg, here || chosen);
        if c.headings.is_none()
            && let Some((motion, state)) = effect
        {
            let offset = r * c.cols + from;
            crate::activity::tint_cells(&mut c.cells[offset..offset + used], motion, state, &self.palette);
        }
        if fits {
            badge(c, r, badge_at, &when, Color::Foreground, if chosen { Color::Background } else { RAISED }, bg);
        }
        from
    }

    /// The rows under an item's first, from column `from`: what it is doing, its progress, the
    /// locks it holds and waits for, the note its program gave or its folder or title, at the right the summary of those hidden;
    /// then its last lines, faint when its program said them before its status last changed.
    fn side_row_under(&self, c: &mut Canvas<Hit>, list: &SideList, row: &SideRow, from: usize) {
        let SideRow { r, s, indent, bg, numbered, .. } = *row;
        let end = list.end;
        let mut about_end = end.saturating_sub(1);
        for (words, colour) in fitting(&row.summary, about_end.saturating_sub(from + 5)).iter().rev() {
            let w = width(words);
            c.put(r + 1, about_end - w..end, words, *colour, bg, flags::BOLD);
            about_end -= w + 1;
        }
        let mut col = from;
        let doing = self.indicator(s);
        if let Some(status) = doing {
            col = c.put(r + 1, col..about_end, self.mark(status), status.colour, bg, flags::BOLD) + 1;
        }
        if let Some(p) = s.progress {
            let colour = match p.kind {
                subline_terminal_proto::ProgressKind::Error => RED,
                subline_terminal_proto::ProgressKind::Paused => YELLOW,
                _ => ACCENT,
            };
            col = c.put(r + 1, col..about_end, &crate::activity::progress_text(p), colour, bg, flags::BOLD) + 1;
        }
        for (words, colour) in self.lock_words(s) {
            col = c.put(r + 1, col..about_end, &words, colour, bg, flags::BOLD) + 1;
        }
        let note = doing.and_then(|status| status.note(s));
        // Under a title in the name's place, or with no title, the folder.
        let folder = s.dir.as_deref().or(s.cwd.as_deref()).map(tui::tilde).unwrap_or_default();
        let about = note.unwrap_or(if numbered || s.title.is_empty() { &folder } else { &s.title });
        let waiting = doing.is_some_and(|i| i.state == State::Waiting);
        let ink = if waiting { YELLOW } else { DIM };
        let end_note = c.put(r + 1, col..about_end, &fit_title(about, about_end.saturating_sub(col)), ink, bg, 0);
        let span = if waiting && end_note == col && from < about_end { from..from + 1 } else { col..end_note };
        if !span.is_empty()
            && r + 1 < c.rows
            && let Some((motion, state)) = doing.and_then(|i| self.text_motion(i.state))
        {
            let offset = (r + 1) * c.cols;
            crate::activity::tint_cells(&mut c.cells[offset + span.start..offset + span.end], motion, state, &self.palette);
        }
        let last = &s.tail[s.tail.len().saturating_sub(self.preview)..];
        let faint = if crate::activity::said_before_change(s) { flags::DIM } else { 0 };
        for (n, line) in last.iter().enumerate() {
            c.put(r + 2 + n, 2 + indent..end, "▏", DIM, bg, 0);
            c.put(r + 2 + n, 3 + indent..end, &fit(line, end.saturating_sub(4 + indent)), DIM, bg, faint);
        }
    }

    /// Where the session dragged would go, between two items: on `row`, from the column of
    /// `depth`.
    fn drop_mark(&self, c: &mut Canvas<Hit>, row: usize, depth: usize, end: usize) {
        let from = 1 + 2 * depth.min(MAX_INDENT);
        if self.simple && row > SEARCH_ROW + 1 {
            let cols = c.cols;
            for cell in &mut c.cells[row * cols + from..row * cols + end] {
                cell.flags |= flags::UNDERLINE;
                cell.underline = Some(ACCENT);
            }
        } else {
            c.put(row, from..end, &"━".repeat(end - from), ACCENT, Color::Background, 0);
        }
    }

    /// Whether the window shows session `name` in its focused pane.
    fn is_current(&self, name: &str) -> bool {
        self.current.as_deref() == Some(name)
    }

    /// Whether session `s` rang, or its program told of something.
    fn rang(&self, s: &SessionInfo) -> bool {
        s.bell || self.alerted.contains(&s.name)
    }

    /// Whether session `s` has output not seen, shown nowhere in the window.
    fn unseen(&self, s: &SessionInfo) -> bool {
        s.unseen && !self.is_current(&s.name) && !self.shown.contains(&s.name)
    }
}

/// The mark of a session that tells the user nothing (`mute-session`).
const MUTED: &str = "⊘";

/// What the rows of the sidebar's list share as they are drawn.
struct SideList {
    /// The rows of the tree drawn, and the session of each.
    drawn: Vec<Row>,
    items: Vec<usize>,
    /// The whole tree, for what a folded row hides and how many each has under it; empty
    /// while searching.
    tree: Vec<Row>,
    focused: bool,
    selected: usize,
    /// Where the session dragged would go.
    landing: Option<Mark>,
    /// The rows an item takes.
    each: usize,
    /// The column of the sidebar's edge.
    end: usize,
}

impl SideList {
    /// The sessions under session `i` in the whole tree.
    fn under(&self, i: usize) -> Vec<usize> {
        let tree = &self.tree;
        tree.iter().position(|row| row.index == i).map(|at| crate::tree::under(tree, at).iter().map(|r| r.index).collect()).unwrap_or_default()
    }
}

/// One item of the sidebar's list as it is drawn.
struct SideRow<'a> {
    /// Its place in the list, and its first row.
    k: usize,
    r: usize,
    s: &'a SessionInfo,
    indent: usize,
    bg: Color,
    marked: bool,
    chosen: bool,
    /// Its name is a number the daemon gave: its title is shown in its place.
    numbered: bool,
    /// How many are under it in the tree.
    below: usize,
    /// Those under it while it is folded.
    hidden: &'a [usize],
    /// What those hidden are doing.
    summary: Vec<(String, Color)>,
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

/// The deepest a row is indented: deeper sessions are drawn at this depth.
const MAX_INDENT: usize = 2;

/// The level a row is drawn at: its depth, as far as rows are indented.
fn level_of(row: &Row) -> usize {
    row.depth.min(MAX_INDENT)
}

/// Whether the guide line of level `level` goes on below row `k`: a row drawn at that level
/// comes before any drawn nearer the left.
fn continues(drawn: &[Row], k: usize, level: usize) -> bool {
    drawn[k + 1..].iter().map(level_of).find(|&l| l <= level).is_some_and(|l| l == level)
}

/// The column of the guide line from a session at depth `level - 1` to its children.
fn guide_col(level: usize) -> usize {
    1 + 2 * (level - 1)
}

/// The guide lines down `rows`, item `k`'s: the branch to its first row, on for the levels
/// that go on below it, and from under its dot when the item after it is drawn under it.
fn guides(c: &mut Canvas<Hit>, rows: Range<usize>, drawn: &[Row], k: usize, bg: Color) {
    let shown = level_of(&drawn[k]);
    for level in 1..=shown {
        let col = guide_col(level);
        let own = level == shown;
        let on = continues(drawn, k, level);
        for row in rows.clone() {
            let line = match (own && row == rows.start, on) {
                (true, true) => "├─",
                (true, false) => "└─",
                (false, true) => "│",
                (false, false) => continue,
            };
            c.put(row, col..col + 2, line, DIM, bg, 0);
        }
    }
    if drawn.get(k + 1).is_some_and(|next| level_of(next) > shown) {
        let col = guide_col(shown + 1);
        for row in rows.start + 1..rows.end {
            c.put(row, col..col + 1, "│", DIM, bg, 0);
        }
    }
}

/// The line under item `k` on `row`: it branches from the guide line of the item after it,
/// and the guide lines of the levels before that one go on through the row at its left. When
/// `joined`, the bar at the left end goes on through the row.
fn divider(c: &mut Canvas<Hit>, row: usize, drawn: &[Row], k: usize, joined: bool) {
    let end = c.cols - 1;
    let next = drawn.get(k + 1).map_or(0, level_of);
    let from = 2 * next;
    c.put(row, from..c.cols, &format!("{}┤", "─".repeat(end - from)), DIM, Color::Background, 0);
    for level in 1..next {
        if continues(drawn, k, level) {
            c.put(row, guide_col(level)..end, "│", DIM, Color::Background, 0);
        }
    }
    if next > 0 {
        c.put(row, guide_col(next)..end, "├", DIM, Color::Background, 0);
    }
    if joined {
        c.put(row, 0..end, "▌", DIM, Color::Background, 0);
    }
}

/// The parts of a summary that fit in `room` cells, each with a cell after it: what waits
/// first, so those that come last are left out.
fn fitting(summary: &[(String, Color)], mut room: usize) -> &[(String, Color)] {
    let n = summary.iter().take_while(|(words, _)| room.checked_sub(width(words) + 1).map(|left| room = left).is_some()).count();
    &summary[..n]
}

impl Picker {
    /// The colour of the bar at the left end of session `i`'s rows, when this window shows it
    /// or one of `hidden`, those its folded row hides: the accent for the focused pane's.
    fn bar(&self, i: usize, hidden: &[usize]) -> Option<Color> {
        let names = || std::iter::once(i).chain(hidden.iter().copied()).map(|s| &self.sessions[s].name);
        if names().any(|n| self.current.as_ref() == Some(n)) { Some(ACCENT) } else { names().any(|n| self.shown.contains(n)).then_some(DIM) }
    }

    /// Count the hidden sessions by their own activity, with the most urgent first.
    fn summary(&self, hidden: &[usize]) -> Vec<(String, Color)> {
        [State::Waiting, State::Error, State::Done, State::Working, State::Monitoring]
            .into_iter()
            .filter_map(|state| {
                let (mark, colour) = crate::activity::mark(state)?;
                let n = hidden.iter().filter(|&&h| self.own_activity(&self.sessions[h]) == Some(state)).count();
                (n > 0).then(|| {
                    let mark = self.work_motion(state).map_or(mark, |motion| motion.glyph());
                    (format!("{mark}{n}"), colour)
                })
            })
            .collect()
    }
}
