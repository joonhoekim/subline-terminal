//! Drawing the page: the search line, the groups, the entries, what the chosen one is told
//! beside them, the keys along the bottom, and the list a value is chosen from.

use subline_terminal_proto::{
    Color,
    activity::{MotionStyle, State, TextEffect},
    flags,
};

use super::{
    Entry, Group, Hit, INTEGRATION, SWATCHES, Section, Settings, bars,
    gallery::{Gallery, Listed},
    label, named,
    themes::theme_color,
};
use crate::{
    bindings::{Category, Local},
    color_themes,
    config::{self, Kind},
    lang::t,
    tui::{self, ACCENT, Canvas, DIM, RED, SURFACE, YELLOW, fit, more_marks, scrollbar, width, wrap},
};

/// The page is this many cells wide or more: the groups are listed at the left and the list
/// has the chosen one's entries alone.
const RAIL_COLS: usize = 104;

/// The page is this many cells wide or more: the chosen entry is told about beside the list.
pub(crate) const PANE_COLS: usize = 72;

/// Edition cards need room for two families and a size, but no description pane.
pub(crate) const EDITION_COLS: usize = 56;

/// The list at the left's width: its longest line, and room for the marks and a count.
fn rail_width() -> usize {
    let groups = Group::ALL.iter().map(|g| width(g.name()) + if *g == Group::Keys { width(FOLDED) } else { 0 });
    let categories = Category::ALL.iter().map(|c| width(c.name()) + INDENT);
    groups.chain(categories).max().unwrap_or(0) + 8
}

fn hex(text: &str) -> Option<Color> {
    config::hex_bytes(text).map(|[r, g, b]| Color::Rgb(r, g, b))
}

/// The keys' categories under the Keys group are set in this far.
const INDENT: usize = 2;

/// Folded and unfolded, as the Keys group shows it.
const FOLDED: &str = " ▸";
const OPEN: &str = " ▾";

/// A line of the entries' list.
#[derive(Clone, Copy, PartialEq)]
enum Line {
    /// A group's (or a keys' category's) name, before its entries.
    Heading(Section),
    /// An entry, into those found.
    Entry(usize),
}

impl Settings {
    /// Draws the page under the frame's top (the tabs) from row `top`.
    pub(crate) fn draw<H: Copy + From<Hit>>(&self, c: &mut Canvas<H>, top: usize) {
        let (cols, rows) = (c.cols, c.rows);
        let bottom = rows - 2;
        let pane = cols >= PANE_COLS;
        // The groups' column ends at `rail` (0: none), the list at `split`.
        let rail = if cols >= RAIL_COLS { rail_width() } else { 0 };
        let split = if pane { rail + ((cols - rail) * 11 / 20).max(30) } else { cols - 1 };
        self.draw_line(c);
        if let Some(g) = &self.gallery {
            return self.draw_gallery(c, top, g);
        }
        c.put(2, 0..cols, &format!("├{}┤", "─".repeat(cols - 2)), DIM, Color::Background, 0);
        for line in [rail, split].into_iter().filter(|line| (1..cols - 1).contains(line)) {
            c.put(2, line..cols, "┬", DIM, Color::Background, 0);
            c.put(bottom, line..cols, "┴", DIM, Color::Background, 0);
            for r in top..bottom {
                c.put(r, line..cols, "│", DIM, Color::Background, 0);
            }
        }
        if rail > 0 {
            self.draw_groups(c, top, bottom, rail);
        }
        self.draw_entries(c, (top, bottom), (rail + 1, split), rail > 0);
        if pane && let Some(e) = self.chosen() {
            self.draw_chosen(c, top, bottom, (split + 2, cols - 2), e);
        }
        // Narrow, the bars cover the list's last rows.
        if !pane && self.picking().is_some() && bottom > top + bars::ROWS + 1 {
            let from = bottom - bars::ROWS - 1;
            for r in from..bottom {
                c.fill(r, 1..cols - 1, Color::Background);
                c.hit(r, 1..cols - 1, H::from(Hit::Bars));
            }
            c.put(from, 1..cols - 1, &"─".repeat(cols - 2), DIM, Color::Background, 0);
            self.draw_bars(c, from + 1, (2, cols - 2));
        }
        let sessions = self.short(Local::SettingsSessions);
        let buttons = self.buttons();
        let mut keys: Vec<(&str, &str, Option<H>)> = buttons.iter().map(|(key, words, what)| (key.as_str(), *words, what.map(H::from))).collect();
        if self.editing.is_none() && !self.recording {
            keys.push(("↑↓", t().choose, None));
            keys.push(("Tab", t().section, None));
            if !sessions.is_empty() {
                keys.push((sessions.as_str(), t().sessions, None));
            }
        }
        c.keys(rows - 1, 0..cols, &keys);
    }

    /// The keys along the page's bottom: what they do to the chosen entry as it is, each a
    /// button; while a value is typed or a key awaited, what ends that.
    pub(super) fn buttons(&self) -> Vec<(String, &'static str, Option<Hit>)> {
        if self.recording {
            return vec![("Esc".into(), t().stop, None)];
        }
        if self.editing.is_some() {
            let mut keys = vec![("Enter".into(), t().this_one, None), ("Esc".into(), t().stop, None)];
            if self.picking().is_some() {
                let two = |a: Local, b: Local| format!("{}{}", self.short(a), self.short(b));
                let (bars, nudge) = (two(Local::SettingsColorUp, Local::SettingsColorDown), two(Local::SettingsColorLess, Local::SettingsColorMore));
                keys.extend([(bars, t().bar, None), (format!("⇧{nudge}"), t().far, None), (nudge, t().nudge, None)]);
                keys.retain(|(key, ..)| !key.is_empty() && key != "⇧");
            }
            return keys;
        }
        let mut keys: Vec<(&str, &'static str, Hit)> = match self.chosen().map(|e| e.kind) {
            Some(kind) if Listed::of(kind).is_some() => vec![("Enter", t().see_all, Hit::Edit), ("←", t().previous, Hit::Less), ("→", t().next, Hit::More)],
            Some(Kind::Number { .. }) => vec![("←", t().less, Hit::Less), ("→", t().more, Hit::More), ("Enter", t().type_in, Hit::Edit)],
            Some(Kind::Choice { .. }) => vec![("←", t().previous, Hit::Less), ("→", t().next, Hit::More)],
            Some(Kind::Bool { .. }) => vec![("Enter", t().switch, Hit::Edit)],
            Some(Kind::Keys) => vec![("Enter", t().record, Hit::Edit)],
            Some(Kind::Color { .. }) => vec![("Enter", t().mend, Hit::Edit)],
            Some(Kind::Colors) => vec![("←", t().previous, Hit::Less), ("→", t().next, Hit::More), ("Enter", t().mend, Hit::Edit)],
            Some(_) => vec![("Enter", t().type_in, Hit::Edit)],
            None => Vec::new(),
        };
        let mut keys: Vec<(String, &'static str, Option<Hit>)> = keys.drain(..).map(|(key, words, what)| (key.to_owned(), words, Some(what))).collect();
        if self.chosen().is_some_and(|e| matches!(e.kind, Kind::Keys)) {
            keys.push((self.short(Local::SettingsOff), t().turn_off, Some(Hit::Off)));
        }
        if self.chosen().is_some() {
            keys.push((self.short(Local::SettingsDefault), t().default_short, Some(Hit::Default)));
        }
        if !self.clashes.is_empty() && !self.only_clashes() && self.chosen().is_some_and(|e| matches!(e.kind, Kind::Keys)) {
            keys.push((self.short(Local::SettingsClashes), t().clashes, Some(Hit::Clashes)));
        }
        if self.only_clashes() {
            keys.push(("Esc".into(), t().every_setting, Some(Hit::Clashes)));
        } else if self.query.is_empty() {
            keys.push(("Esc".into(), t().back, Some(Hit::Back)));
        } else {
            keys.push(("Esc".into(), t().clear_search, Some(Hit::ClearSearch)));
        }
        keys.retain(|(key, ..)| !key.is_empty());
        keys
    }

    /// The key of the page's own as a button shows it; empty when it has none.
    fn short(&self, local: Local) -> String {
        self.keymap.short_of_local(local).unwrap_or_default()
    }

    /// The search line, or the value being typed, with what it says on its right.
    fn draw_line<H: Copy + From<Hit>>(&self, c: &mut Canvas<H>) {
        let cols = c.cols;
        let (line, _) = self.line();
        let naming = self.gallery.as_ref().is_some_and(|g| g.naming.is_some());
        let colour = if self.editing.is_some() || self.recording || naming { YELLOW } else { ACCENT };
        let label_end = line.find('›').map_or(0, |i| i + '›'.len_utf8());
        let col = c.put(1, 2..cols - 1, &line[..label_end], colour, Color::Background, flags::BOLD);
        c.put(1, col..cols - 1, &line[label_end..], Color::Foreground, Color::Background, 0);
        if let Some(why) = &self.line_error {
            let said = format!("⚠ {why}");
            let at = cols.saturating_sub(2 + width(&said)).max(2 + width(&line) + 4);
            c.put(1, at..cols - 1, &said, RED, Color::Background, flags::BOLD);
        } else if self.gallery.is_some() {
            let hint = (t().now)(&self.chosen().map(|e| self.shown(e).0).unwrap_or_default());
            let start = cols.saturating_sub(2 + width(&hint));
            if start > width(&line) + 3 {
                c.put(1, start..cols - 1, &hint, DIM, Color::Background, 0);
            }
        } else if self.editing.is_none() && !self.recording {
            // What the key chosen shares a combination with: said here, where every width has room.
            let shares = self.chosen().and_then(|e| self.clash(e)).map(|with| with.iter().map(|name| format!("keys.{name}")).collect::<Vec<_>>().join(", "));
            let say_shares = |c: &mut Canvas<H>, end: usize| {
                let said = shares.as_ref().map(|with| fit(&format!("⚠ {with}"), end.saturating_sub(2 + width(&line) + 4)));
                if let Some(said) = said.as_ref().filter(|said| !said.is_empty()) {
                    c.put(1, end.saturating_sub(width(said))..end, said, YELLOW, Color::Background, flags::BOLD);
                }
                said.is_some()
            };
            if !self.query.is_empty() {
                let count = format!("{}  ×", self.found().len());
                let x = cols.saturating_sub(width(&count) + 2);
                if x > width(&line) + 3 {
                    c.put(1, x..cols - 1, &count, ACCENT, Color::Background, flags::BOLD);
                    c.hit(1, x..cols - 1, H::from(Hit::ClearSearch));
                }
                say_shares(c, x.saturating_sub(2));
                return;
            }
            if say_shares(c, cols.saturating_sub(2)) {
                return;
            }
            // The file, whole from its end while there is room: a press opens it.
            let room = (cols - 2).saturating_sub(2 + width(&line) + 4 + width(&(t().file)("")));
            let hint = (t().file)(&tui::fit_end(&tui::tilde(&self.path.display().to_string()), room));
            let at = cols.saturating_sub(2 + width(&hint));
            if room > 8 {
                let end = c.put(1, at..cols - 1, &hint, DIM, Color::Background, 0);
                c.hit(1, at..end, H::from(Hit::File));
            }
        }
    }

    /// The entries in the columns `x..end`: with a heading where the group changes, or
    /// (`grouped`, the groups being listed beside) those of the chosen one's group alone. What
    /// a search found is listed whole.
    fn draw_entries<H: Copy + From<Hit>>(&self, c: &mut Canvas<H>, (top, bottom): (usize, usize), (x, end): (usize, usize), grouped: bool) {
        let found = self.found();
        if found.is_empty() {
            c.put(top, x + 2..end, t().no_settings, Color::Foreground, Color::Background, flags::BOLD);
            if top + 1 < bottom {
                let last = c.put(top + 1, x + 2..end, &format!("Esc  {}", t().clear_search), ACCENT, Color::Background, 0);
                c.hit(top + 1, x + 2..last, H::from(Hit::ClearSearch));
            }
            self.turned.first.set(0);
            self.turned.most.set(0);
            self.turned.room.set(0);
            return;
        }
        let selected = self.selected.min(found.len().saturating_sub(1));
        let only = self.chosen().map(Entry::section).filter(|_| grouped && self.query.is_empty() && !self.only_clashes());
        let mut lines: Vec<Line> = Vec::new();
        let mut last = None;
        for (k, &i) in found.iter().enumerate() {
            let g = self.entries[i].section();
            if only.is_some_and(|only| only != g) {
                continue;
            }
            if last != Some(g) && self.query.is_empty() && only.is_none() {
                lines.push(Line::Heading(g));
                last = Some(g);
            }
            lines.push(Line::Entry(k));
        }
        let room = bottom - top;
        let most = lines.len().saturating_sub(room);
        let mut first = self.turned.first.get().min(most);
        if self.turned.follows {
            let at = lines.iter().position(|line| *line == Line::Entry(selected)).unwrap_or(0);
            // The first of a group comes with its heading.
            let from = if at > 0 && matches!(lines[at - 1], Line::Heading(_)) { at - 1 } else { at };
            if from < first {
                first = from;
            } else if at >= first + room {
                first = at + 1 - room;
            }
        }
        self.turned.first.set(first);
        self.turned.most.set(most);
        self.turned.room.set(lines.iter().skip(first).take(room).filter(|line| matches!(line, Line::Entry(_))).count());
        for (n, line) in lines.iter().enumerate().skip(first).take(room) {
            let r = top + n - first;
            let k = match *line {
                Line::Entry(k) => k,
                Line::Heading(section) => {
                    c.put(r, x + 1..end, &format!("── {} ", section.heading()), DIM, Color::Background, flags::BOLD);
                    continue;
                }
            };
            let e = &self.entries[found[k]];
            let chosen = k == selected;
            let bg = if chosen { SURFACE } else { Color::Background };
            c.fill(r, x..end, bg);
            if chosen {
                c.put(r, x..end, "▌", ACCENT, bg, 0);
            }
            c.hit(r, x..end, H::from(Hit::Entry(k)));
            // Its name in the screens' language, then its key in the file, dim, while it fits.
            let name = |c: &mut Canvas<H>, vcol: usize| {
                let (fg, bold) = if chosen { (ACCENT, flags::BOLD) } else { (Color::Foreground, 0) };
                let end = vcol.saturating_sub(1);
                let called = label(&e.key);
                if called.is_empty() {
                    c.put(r, x + 2..end, &fit(&e.key, end.saturating_sub(x + 3)), fg, bg, bold);
                    return;
                }
                let col = c.put(r, x + 2..end, &fit(called, end.saturating_sub(x + 3)), fg, bg, bold);
                if (!self.query.is_empty() || e.group != Group::Appearance) && col + 2 + width(&e.key) < end {
                    c.put(r, col + 2..end, &e.key, DIM, bg, 0);
                }
            };
            // The colour being typed shows as it is typed.
            let typed = self.editing.as_deref().filter(|_| chosen).and_then(hex);
            if matches!(e.kind, Kind::Colors) {
                // Eight colours side by side, a cell between them while there is room; the
                // chosen line marks the one the keys change.
                let each = if end - x >= 48 { 3 } else { 2 };
                let vcol = end.saturating_sub(each * SWATCHES + 2);
                name(c, vcol);
                for i in 0..SWATCHES {
                    let (at, picked) = (vcol + i * each, chosen && i == self.swatch);
                    let rgb = typed.filter(|_| picked).or_else(|| hex(&self.color(&format!("colors.palette.{}", e.from + i)).0));
                    c.put(r, at + each - 2..end, "██", rgb.unwrap_or(DIM), bg, 0);
                    if picked {
                        c.put(r, at..end, "▸", Color::Foreground, bg, flags::BOLD);
                    }
                    c.hit(r, at..at + each, H::from(Hit::Swatch(k, i)));
                }
                continue;
            }
            let (value, set) = self.shown(e);
            let value = if e.unit.is_empty() { value } else { format!("{value} {}", e.unit) };
            let number = matches!(e.kind, Kind::Number { .. }) && end - x >= 30;
            let suffix = if number {
                " + "
            } else if Listed::of(e.kind).is_some() {
                " ▼ "
            } else {
                ""
            };
            let right = end - 2 - width(suffix);
            let value = if e.key == "ui.activity_style" {
                format!("{} {value}", self.sample(self.config.ui_activity_style))
            } else if matches!(e.kind, Kind::Bool { .. }) {
                format!("[{}]", t().on_off[usize::from(value != "true")])
            } else {
                value
            };
            let value = fit(&value, ((end - x) / 2).saturating_sub(if number { 4 } else { 2 }));
            let vcol = right.saturating_sub(width(&value));
            let start = if number { vcol - 3 } else { vcol };
            // A colour's swatch stands before its value.
            name(c, if matches!(e.kind, Kind::Color { .. }) { vcol.saturating_sub(3) } else { start });
            if let (Kind::Color { .. }, Some(rgb)) = (e.kind, typed.or_else(|| hex(&value))) {
                c.put(r, vcol.saturating_sub(3)..end, "██", rgb, bg, 0);
            }
            let clashes = self.clash(e).is_some();
            let fg = match (clashes, chosen || set) {
                (true, _) => YELLOW,
                (false, true) => ACCENT,
                (false, false) => Color::Foreground,
            };
            c.put(r, vcol..right, &value, fg, bg, if chosen { flags::BOLD } else { 0 });
            c.put(r, right..end - 1, suffix, ACCENT, bg, 0);
            c.hit(r, vcol..end - 1, H::from(Hit::Value(k)));
            if number {
                c.put(r, start..vcol, " − ", ACCENT, bg, 0);
                c.hit(r, start..vcol, H::from(Hit::Step(k, -1)));
                c.hit(r, right..end - 1, H::from(Hit::Step(k, 1)));
            }
        }
        more_marks(c, (top, bottom), end, first, lines.len().saturating_sub(first + room));
        scrollbar(c, end - 1, (top, bottom), (first, room, lines.len()));
    }

    /// The groups down the page's left, in the columns before `end`, the Keys group unfolded
    /// into its categories while one of its entries is chosen: the chosen entry's marked, each
    /// with how many entries it has (of those found, while searching); a press goes to its
    /// first.
    fn draw_groups<H: Copy + From<Hit>>(&self, c: &mut Canvas<H>, top: usize, bottom: usize, end: usize) {
        let found = self.found();
        let now = self.chosen().map(Entry::section);
        let open = self.chosen().is_some_and(|e| e.group == Group::Keys);
        let mut lines: Vec<(Section, usize)> = Vec::new();
        for group in Group::ALL {
            lines.push((Section::Group(group), 0));
            if group == Group::Keys && open {
                lines.extend(Category::ALL.map(|c| (Section::Keys(c), INDENT)));
            }
        }
        for (n, (section, indent)) in lines.into_iter().enumerate().take(bottom - top) {
            let r = top + n;
            // Keys unfolded is a heading over the category chosen.
            let (chosen, heading) = (now == Some(section), section == Section::Group(Group::Keys) && open);
            let count = found.iter().filter(|&&i| section.holds(&self.entries[i])).count();
            let bg = if chosen { SURFACE } else { Color::Background };
            c.fill(r, 1..end, bg);
            if chosen {
                c.put(r, 1..end, "▌", ACCENT, bg, 0);
            }
            let fg = match (chosen || heading, count) {
                (true, _) => ACCENT,
                (false, 0) => DIM,
                (false, _) => Color::Foreground,
            };
            let name = match section {
                Section::Group(Group::Keys) => format!("{}{}", Group::Keys.name(), if open { OPEN } else { FOLDED }),
                Section::Group(g) => g.name().to_owned(),
                Section::Keys(c) => c.name().to_owned(),
            };
            c.put(r, 3 + indent..end, &name, fg, bg, if chosen || heading { flags::BOLD } else { 0 });
            let count = count.to_string();
            c.put(r, end.saturating_sub(width(&count) + 1)..end, &count, DIM, bg, 0);
            c.hit(r, 1..end, H::from(Hit::Section(section)));
        }
    }

    /// The chosen entry in `x..end`: what it does, its default and range, and buttons.
    fn draw_chosen<H: Copy + From<Hit>>(&self, c: &mut Canvas<H>, top: usize, bottom: usize, (x, end): (usize, usize), e: &Entry) {
        let mut r = top;
        let key = self.target(e);
        let called = label(&e.key);
        if !called.is_empty() {
            c.put(r, x..end, &fit(called, end - x), ACCENT, Color::Background, flags::BOLD);
            r += 1;
        }
        c.put(r, x..end, &fit(&key, end - x), if called.is_empty() { ACCENT } else { DIM }, Color::Background, if called.is_empty() { flags::BOLD } else { 0 });
        r += 1;
        // A palette's line tells of the colour chosen on it.
        let about = match e.kind {
            Kind::Colors => {
                let (value, _) = self.color(&key);
                let col = c.put(r, x..end, "██", hex(&value).unwrap_or(DIM), Color::Background, 0);
                c.put(r, col + 1..end, &format!("{} {value}", named(e.from + self.swatch)), Color::Foreground, Color::Background, flags::BOLD);
                r += 2;
                &e.about
            }
            _ => &e.about,
        };
        for line in wrap(about, end - x) {
            if r + 8 >= bottom {
                break;
            }
            c.put(r, x..end, &line, Color::Foreground, Color::Background, 0);
            r += 1;
        }
        r += 1;
        let range = match e.kind {
            Kind::Number { min, max, .. } => format!("{min}~{max} {}", e.unit),
            Kind::Choice { names: choices, .. } => choices.join(" · "),
            Kind::Theme { .. } | Kind::ColorTheme { .. } | Kind::Font { .. } => String::new(),
            Kind::Bool { .. } => t().on_off.join(" · "),
            Kind::Color { .. } | Kind::Colors => "#rrggbb".into(),
            Kind::Keys => t().keys_range.into(),
            Kind::Text { .. } | Kind::Command { .. } => t().text_range.into(),
        };
        if matches!(e.kind, Kind::Theme { .. }) {
            r = self.draw_theme(c, r, (x, end), bottom, e);
        }
        if matches!(e.kind, Kind::ColorTheme { .. }) {
            r = self.draw_color_theme(c, r, (x, end), e);
        }
        if matches!(e.kind, Kind::Color { .. } | Kind::Colors) {
            r = self.draw_color(c, r, (x, end));
        }
        let default = match (e.kind, &self.theme) {
            (Kind::Color { .. } | Kind::Colors, Ok(theme)) => theme.default(&key).unwrap_or_default(),
            _ => self.default_of(e),
        };
        // What is left of the column, while it lasts: a colour's bars may have taken it.
        let default = (t().default_is)(if default.is_empty() { t().automatic } else { &default });
        if r < bottom {
            c.put(r, x..end, &fit(&default, end - x), Color::Foreground, Color::Background, 0);
            r += 1;
        }
        if !matches!(e.kind, Kind::Font { .. } | Kind::Theme { .. } | Kind::ColorTheme { .. }) {
            for line in wrap(&(t().values)(&range), end - x) {
                if r >= bottom {
                    break;
                }
                c.put(r, x..end, &line, DIM, Color::Background, 0);
                r += 1;
            }
        }
        if self.editing.is_none() && !self.recording {
            let mut col = x;
            r += 1;
            for (_, words, hit) in self.buttons() {
                let Some(hit) = hit else { continue };
                if matches!(hit, Hit::Back | Hit::ClearSearch) {
                    continue;
                }
                let button = format!(" {words} ");
                if col + width(&button) > end {
                    r += 1;
                    col = x;
                }
                if r >= bottom {
                    break;
                }
                let last = c.put(r, col..end, &button, ACCENT, SURFACE, flags::BOLD);
                c.hit(r, col..last, H::from(hit));
                col = last + 1;
            }
        }
    }

    /// The prompt theme chosen, as it draws, and how the open sessions took it, from row `r`;
    /// the row after.
    fn draw_theme<H: Copy + From<Hit>>(&self, c: &mut Canvas<H>, mut r: usize, (x, end): (usize, usize), bottom: usize, e: &Entry) -> usize {
        let now = self.shown(e).0;
        let theme = crate::prompt::load(&now);
        let about = if now == "shell" { t().shell_about.to_owned() } else { theme.as_ref().map_or_else(|why| why.clone(), |t| t.about.clone()) };
        for line in wrap(&format!("{now}: {about}"), end - x) {
            c.put(r, x..end, &line, YELLOW, Color::Background, 0);
            r += 1;
        }
        r += 1;
        // The theme as it draws, in the moments the demo shows, as far as there is room.
        if let Ok(t) = theme {
            let t = crate::prompt::Theme { space_before: false, ..t };
            for m in crate::prompt::moments() {
                let shown = crate::prompt::shown(&crate::prompt::render(&t, &m));
                if r + shown.matches('\n').count() + 9 >= bottom {
                    break;
                }
                r = c.put_sgr(r, x..end, &format!("{shown}ls -l"));
            }
            r += 1;
        }
        // The open sessions: drawn again, at their next prompt, or without the integration.
        match &self.redrawn {
            None => {
                c.put(r, x..end, &fit(t().applies_soon, end - x), DIM, Color::Background, 0);
                r += 2;
            }
            Some(done) => {
                let names = |v: &[String]| fit(&v.join(", "), end - x - 4);
                if !done.now.is_empty() {
                    c.put(r, x..end, &fit(&(t().applied_now)(done.now.len()), end - x), crate::tui::GREEN, Color::Background, 0);
                    r += 1;
                }
                if !done.next.is_empty() {
                    c.put(r, x..end, &fit(&(t().applied_next)(done.next.len(), &names(&done.next)), end - x), DIM, Color::Background, 0);
                    r += 1;
                }
                if !done.without.is_empty() {
                    c.put(r, x..end, &fit(&(t().without)(done.without.len(), &names(&done.without)), end - x), YELLOW, Color::Background, 0);
                    r += 1;
                    c.put(r, x..end, &fit(t().without_hint, end - x), DIM, Color::Background, 0);
                    r += 1;
                    c.put(r, x + 2..end, &fit(INTEGRATION, end - x - 2), Color::Foreground, Color::Background, 0);
                    r += 2;
                    if r + 1 < bottom {
                        c.ribbon(r, x..end, t().copy, t().that_line, DIM, Some(H::from(Hit::CopyIntegration)));
                        r += 1;
                    }
                }
                r += 1;
            }
        }
        r
    }

    /// The colour theme chosen, drawn, and how many colours go over it, from row `r`; the row
    /// after.
    fn draw_color_theme<H: Copy + From<Hit>>(&self, c: &mut Canvas<H>, mut r: usize, (x, end): (usize, usize), e: &Entry) -> usize {
        let now = self.shown(e).0;
        let (about, lines) = Listed::Colors.card(&now);
        for line in wrap(&format!("{now}: {about}"), end - x) {
            c.put(r, x..end, &line, YELLOW, Color::Background, 0);
            r += 1;
        }
        r += 1;
        for line in &lines {
            c.put_sgr(r, x..end, line);
            r += 1;
        }
        r += 1;
        let over = self.entries.iter().filter(|o| theme_color(&o.key) && self.item(&o.key).is_some()).count();
        if over > 0 {
            for line in wrap(&(t().over)(over), end - x) {
                c.put(r, x..end, &line, DIM, Color::Background, 0);
                r += 1;
            }
            r += 1;
        }
        r
    }

    /// Where a colour changed goes (a theme of one's own, made now or there already) and the
    /// theme drawn with its colours as they are, from row `r`; the row after.
    fn draw_color<H: Copy + From<Hit>>(&self, c: &mut Canvas<H>, mut r: usize, (x, end): (usize, usize)) -> usize {
        if self.picking().is_some() {
            r = self.draw_bars(c, r, (x, end)) + 1;
        }
        let theme = match &self.theme {
            Ok(theme) => theme,
            Err(why) => {
                for line in wrap(why, end - x) {
                    c.put(r, x..end, &line, RED, Color::Background, 0);
                    r += 1;
                }
                return r + 1;
            }
        };
        let goes = if color_themes::carried(&theme.name) {
            (t().makes_theme)(&theme.name, &color_themes::free_name(&theme.name))
        } else {
            (t().own_theme)(&theme.name, &format!("colors/{}.toml", theme.name))
        };
        for line in wrap(&goes, end - x) {
            c.put(r, x..end, &line, YELLOW, Color::Background, 0);
            r += 1;
        }
        r = c.put_sgr(r + 1, x..end, &theme.color_theme.sample());
        r + 1
    }

    /// Compare effects on the same words, using the active icon and theme.
    fn text_sample<H: Copy>(&self, c: &mut Canvas<H>, row: usize, end: usize, bg: Color, state: State, effect: TextEffect) {
        if end <= 16 {
            return;
        }
        let waiting = state == State::Waiting;
        let (mark, ink) = if waiting { ("?", YELLOW) } else { (self.sample(self.config.ui_activity_style), ACCENT) };
        c.put(row, 14..16, mark, ink, bg, 0);
        let words = fit(t().activity_samples[usize::from(waiting)], end - 16);
        let after = c.put(row, 16..end, &words, ink, bg, 0);
        if let Some(frame) = self.motion.filter(|_| effect != TextEffect::Off && after > 16) {
            self.motion_shown.set(true);
            let offset = row * c.cols;
            crate::activity::tint_cells(&mut c.cells[offset + 16..offset + after], frame.with_text(effect, effect), state, &self.config.palette);
        }
    }

    /// The themes as cards, each drawn as the prompt would be, the chosen one marked and kept in
    /// sight.
    fn draw_gallery<H: Copy + From<Hit>>(&self, c: &mut Canvas<H>, top: usize, g: &Gallery) {
        let (cols, rows) = (c.cols, c.rows);
        let extra_keys = g.what == Listed::Colors && g.naming.is_none() && cols < 44 && rows >= top + 6;
        let bottom = rows - 2 - usize::from(extra_keys);
        c.put(2, 0..cols, &format!("├{}┤", "─".repeat(cols - 2)), DIM, Color::Background, 0);
        if extra_keys {
            c.put(bottom, 0..cols, &format!("├{}┤", "─".repeat(cols - 2)), DIM, Color::Background, 0);
        }
        // Beside the colour themes, when there is room: a scene drawn in the palette's own colours,
        // which the preview (P) shows in the theme chosen.
        let scene = g.what == Listed::Colors && cols >= 100;
        let right = if scene { cols - 50 } else { cols - 1 };
        if scene {
            c.put(2, right..cols, "┬", DIM, Color::Background, 0);
            c.put(bottom, right..cols, "┴", DIM, Color::Background, 0);
            for r in top..bottom {
                c.put(r, right..cols, "│", DIM, Color::Background, 0);
            }
            let state = if g.preview { t().preview_on } else { t().preview_off };
            c.put(top, right + 2..cols - 1, state, if g.preview { crate::tui::GREEN } else { DIM }, Color::Background, flags::BOLD);
            if g.naming.is_none() {
                c.hit(top, right + 1..cols - 1, H::from(Hit::Preview));
            }
            for (n, line) in crate::color_themes::scene().iter().enumerate() {
                if top + 2 + n >= bottom {
                    break;
                }
                c.put_sgr(top + 2 + n, right + 2..cols - 1, line);
            }
        }
        let found = g.found();
        let selected = g.selected.min(found.len().saturating_sub(1));
        let now = self.chosen().map(|e| self.now(e)).unwrap_or_default();
        let text_state = if g.what == Listed::Choice(TextEffect::NAMES) {
            Some(if self.chosen().is_some_and(|e| e.key == "ui.waiting_effect") { State::Waiting } else { State::Working })
        } else {
            None
        };
        let cards: Vec<_> = found.iter().map(|n| g.card(n, right.saturating_sub(4))).collect();
        let font = matches!(g.what, Listed::Fonts | Listed::UiFonts);
        let end = right.saturating_sub(1);
        let room = bottom.saturating_sub(top);
        let mark = if end >= 25 { t().now_mark } else { "●" };
        let title_end = |k: usize| if found[k] == now { end.saturating_sub(width(mark) + 1) } else { end };
        let stacked = |k: usize| !cards[k].0.is_empty() && width(&found[k]) + 2 + width(&cards[k].0) > title_end(k).saturating_sub(3);
        let specimen = |k: usize| g.what == Listed::Fonts && k == selected;
        let height = |k: usize| (1 + usize::from(stacked(k)) + cards[k].1.len() + usize::from(specimen(k))).min(room);
        let first_for = |last: usize| {
            let mut first = last;
            let mut used = height(last);
            while first > 0 && used + 1 + height(first - 1) <= room {
                used += 1 + height(first - 1);
                first -= 1;
            }
            first
        };
        let most = if found.is_empty() { 0 } else { first_for(found.len() - 1) };
        let mut first = g.turned.first.get().min(most);
        if g.turned.follows && !found.is_empty() {
            first = first.clamp(first_for(selected), selected);
        }
        g.turned.first.set(first);
        g.turned.most.set(most);
        let mut r = top;
        let mut last = first;
        for (k, (name, (about, lines))) in found.iter().zip(&cards).enumerate().skip(first) {
            let after = r + height(k);
            if r >= bottom || after > bottom {
                break;
            }
            last = k + 1;
            let candidate = k == selected;
            let bg = if candidate { SURFACE } else { Color::Background };
            c.fill(r, 1..end, bg);
            let name_end = title_end(k);
            let mut start = 3;
            if g.what == Listed::Choice(MotionStyle::NAMES)
                && let Some(style) = MotionStyle::named(name)
            {
                c.put(r, start..name_end, self.sample(style), ACCENT, bg, 0);
                start += 2;
                if name_end >= 30 {
                    let active = self.motion.map(|frame| frame.index());
                    for (i, glyph) in style.frames().into_iter().enumerate() {
                        let x = 14 + i * 2;
                        let (ink, paper) = match active.map(|step| step.abs_diff(i)) {
                            Some(0) => (Color::Background, ACCENT),
                            Some(1) => (Color::Foreground, bg),
                            _ => (DIM, bg),
                        };
                        c.put(r, x..x + 1, glyph, ink, paper, 0);
                    }
                }
            }
            c.put(r, start..name_end, &fit(name, name_end.saturating_sub(start)), Color::Foreground, bg, flags::BOLD);
            if let Some(state) = text_state
                && let Some(effect) = TextEffect::named(name)
            {
                self.text_sample(c, r, name_end, bg, state, effect);
            }
            if *name == now {
                c.put(r, name_end + 1..end, mark, crate::tui::GREEN, bg, flags::BOLD);
            }
            let mut next = r + 1;
            if stacked(k) {
                if next < after {
                    c.put(next, 3..end, &fit(about, end.saturating_sub(3)), Color::Foreground, Color::Background, 0);
                    next += 1;
                }
            } else {
                c.put(r, 5 + width(name)..name_end, about, DIM, bg, 0);
            }
            for line in lines.iter().take(after - next) {
                c.put_sgr(next, 3..end, line);
                next += 1;
            }
            if specimen(k) && next < after {
                c.put(next, 3..end, "Aa 가나 0O 1Il [] {} ->", Color::Foreground, Color::Background, 0);
            }
            for row in r..after {
                if candidate {
                    c.put(row, 1..end, "▌", ACCENT, if row == r { bg } else { Color::Background }, 0);
                }
                c.hit(row, 1..end, H::from(Hit::Theme(k)));
            }
            r = after + 1;
        }
        g.turned.room.set(last - first);
        more_marks(c, (top, bottom), right, first, found.len().saturating_sub(last));
        scrollbar(c, right - 1, (top, bottom), (first, last - first, found.len()));
        if found.is_empty() {
            c.put(top, 3..right, if font { t().no_font } else { t().no_theme }, DIM, Color::Background, 0);
        }
        let mut secondary = Vec::new();
        let mut keys = vec![("Enter", t().this_one, Some(H::from(Hit::Edit))), ("Esc", t().stop, Some(H::from(Hit::Back))), ("↑↓", t().choose, None)];
        let (copy, rename, remove) = (self.short(Local::SettingsThemeCopy), self.short(Local::SettingsThemeRename), self.short(Local::SettingsOff));
        if g.naming.is_some() {
            keys = vec![("Enter", t().this_one, None), ("Esc", t().stop, None)];
        } else if g.what == Listed::Colors {
            keys.insert(2, ("P", t().preview, Some(H::from(Hit::Preview))));
            // A carried theme is copied; one's own is renamed and removed too.
            let own = g.chosen().is_some_and(|n| !color_themes::carried(&n));
            let all = [
                (copy.as_str(), t().copy, Hit::ThemeCopy),
                (rename.as_str(), t().rename_session, Hit::ThemeRename),
                (remove.as_str(), t().remove, Hit::ThemeRemove),
            ];
            for (n, (key, words, what)) in all.into_iter().enumerate() {
                if !key.is_empty() && (n == 0 || own) {
                    secondary.push((key, words, Some(H::from(what))));
                }
            }
            if extra_keys {
                c.fill(rows - 2, 0..cols, Color::Background);
                c.keys(rows - 2, 0..cols, &secondary);
            } else {
                keys.splice(3..3, secondary);
            }
        }
        if g.what == Listed::Fonts {
            keys.insert(2, ("A", if g.all { t().fonts_mono } else { t().fonts_all }, Some(H::from(Hit::AllFonts))));
        }
        c.keys(rows - 1, 0..cols, &keys);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bindings;
    use crate::keys::{Keysym, Modifiers};
    use crate::settings::tests::{choose, key, page, typing};

    #[test]
    fn the_keys_along_the_bottom_are_what_the_chosen_entry_takes() {
        let (mut s, _) = page("");
        let words = |s: &Settings| s.buttons().iter().map(|b| b.1).collect::<Vec<_>>();
        choose(&mut s, "wrap");
        assert_eq!(words(&s), [t().switch, t().default_short, t().clear_search]);
        choose(&mut s, "size");
        assert_eq!(words(&s), [t().less, t().more, t().type_in, t().default_short, t().clear_search]);
        choose(&mut s, "colors.theme");
        assert_eq!(words(&s)[..3], [t().see_all, t().previous, t().next]);
        choose(&mut s, "keys.find");
        assert_eq!(words(&s), [t().record, t().turn_off, t().default_short, t().clear_search]);
        let mut c = Canvas::<Hit>::new(100, 20);
        s.draw(&mut c, 3);
        let bottom: String = c.cells[19 * 100..].iter().filter(|c| c.flags & flags::WIDE_SPACER == 0).map(|c| c.c).collect();
        assert!(bottom.contains(t().turn_off) && bottom.contains(t().choose), "{bottom}");
        assert_eq!(c.at(1, 96), Some(Hit::ClearSearch));
        s.act(Hit::ClearSearch);
        let (_, c) = rows_of(&s, 100, 20);
        assert_eq!(c.at(1, 96), Some(Hit::File), "the file's path opens it");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        assert_eq!(words(&s), [t().stop], "a key is awaited");
    }

    #[test]
    fn the_palette_is_two_lines_of_eight_and_the_arrows_or_a_press_choose_one() {
        let (mut s, _) = page("[colors]\ntheme = \"nord\"\n");
        let nord = color_themes::load("nord").unwrap();
        choose(&mut s, "colors.palette.8-15");
        let mut c = Canvas::<Hit>::new(110, 20);
        s.draw(&mut c, 3);
        let rgb = |text: &str| hex(text).unwrap();
        let row = (0..20).find(|r| (0..110).any(|col| c.at(*r, col) == Some(Hit::Swatch(0, 0)))).expect("the line's swatches");
        let line = &c.cells[row * 110..][..80];
        for i in 0..8 {
            assert!(line.iter().any(|cell| cell.c == '█' && cell.fg == rgb(&nord.palette[8 + i])), "bright colour {i}");
        }
        assert_eq!(line.iter().filter(|cell| cell.c == '▸').count(), 1, "the one chosen marked");
        key(&mut s, Keysym::Left, None, Modifiers::default());
        assert_eq!((s.swatch, s.target(s.chosen().unwrap())), (7, "colors.palette.15".to_owned()), "round to the last");
        assert_eq!(s.act(Hit::Swatch(0, 2)), None);
        assert_eq!(s.shown(s.chosen().unwrap()).0, nord.palette[10]);
        s.act(Hit::Swatch(0, 2));
        assert_eq!(s.editing.as_deref(), Some(nord.palette[10].as_str()), "pressed again, typed anew");
        typing(&mut s, "x");
        key(&mut s, Keysym::BackSpace, None, Modifiers::default());
        key(&mut s, Keysym::Escape, None, Modifiers::default());
        let mut c = Canvas::<Hit>::new(110, 20);
        s.draw(&mut c, 3);
        let text: String = c.cells.iter().map(|c| c.c).collect();
        assert!(text.contains("colors.palette.10") && text.contains("bright green"), "told beside: {text}");
    }

    /// The page drawn 100 × 20, a line a row.
    fn lines(s: &Settings) -> Vec<String> {
        let mut c = Canvas::<Hit>::new(100, 20);
        s.draw(&mut c, 3);
        c.cells.chunks(c.cols).map(|r| r.iter().map(|c| c.c).collect::<String>()).collect::<Vec<_>>()
    }

    /// The row of the scrollbar's thumb.
    fn thumb(rows: &[String]) -> Option<usize> {
        rows.iter().position(|r| r.contains('▐'))
    }

    #[test]
    fn the_list_starts_with_the_chosen_one_in_view_and_the_thumb_at_the_top() {
        let (s, _) = page("");
        let top = lines(&s);
        assert!(top[4].contains('▌') && thumb(&top) == Some(3), "{top:#?}");
    }

    #[test]
    fn the_wheel_turns_the_list_and_the_chosen_one_stays_chosen_out_of_sight() {
        let (mut s, _) = page("");
        lines(&s);
        s.scroll(6.0);
        let turned = lines(&s);
        assert!(!turned.iter().any(|r| r.contains('▌')) && turned[2].contains("↑ +6"), "the chosen one out of sight: {turned:#?}");
        assert_eq!(s.chosen().map(|e| e.key.as_str()), Some("ui.edition"), "and still the chosen one");
    }

    #[test]
    fn the_wheel_held_at_the_end_goes_a_line_back_from_it() {
        let (mut s, _) = page("");
        lines(&s);
        s.scroll(6.0);
        let turned = lines(&s);
        s.scroll(5000.0);
        let end = lines(&s);
        assert!(thumb(&end) > thumb(&turned) && !end[18].contains('↓'), "{end:#?}");
        s.scroll(-1.0);
        assert_ne!(lines(&s), end, "held at the end, a line back from it");
    }

    #[test]
    fn a_key_shows_what_it_chose_after_the_wheel() {
        let (mut s, _) = page("");
        lines(&s);
        s.scroll(5000.0);
        key(&mut s, Keysym::Down, None, Modifiers::default());
        let (rows, canvas) = rows_of(&s, 100, 20);
        assert_eq!(s.chosen().unwrap().key, "ui.style");
        assert!(
            rows.iter().enumerate().any(|(i, r)| r.contains('▌') && canvas.at(i, 3) == Some(Hit::Entry(s.selected))),
            "a key shows what it chose: {rows:#?}"
        );
    }

    #[test]
    fn up_from_further_down_moves_the_list_no_more_than_it_must() {
        let (mut s, _) = page("");
        for _ in 0..40 {
            key(&mut s, Keysym::Down, None, Modifiers::default());
        }
        let below = lines(&s);
        key(&mut s, Keysym::Up, None, Modifiers::default());
        let start = |row: &str| row.chars().take(30).collect::<String>();
        assert_eq!(start(&lines(&s)[3]), start(&below[3]), "the chosen one a line up, the list where it was");
    }

    /// The themes' cards opened over `colors.theme`.
    fn cards() -> Settings {
        let (mut s, _) = page("");
        choose(&mut s, "colors.theme");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        s
    }

    #[test]
    fn the_wheel_turns_the_cards_two_at_a_time() {
        let mut s = cards();
        let top = lines(&s);
        assert!(top[3].contains("catppuccin-mocha") && thumb(&top) == Some(3), "{top:#?}");
        s.scroll(8.0);
        let turned = lines(&s);
        assert!(turned[3].contains("catppuccin-frappe"), "two cards on: {turned:#?}");
    }

    #[test]
    fn the_cards_thumb_at_the_end_is_lower_and_the_chosen_card_stays() {
        let mut s = cards();
        // How far two cards move the bar's thumb depends on how many themes there are.
        lines(&s);
        s.scroll(5000.0);
        assert!(thumb(&lines(&s)) > Some(3), "the thumb at the end is lower");
        assert_eq!(s.gallery.as_ref().unwrap().chosen().as_deref(), Some("catppuccin-mocha"));
    }

    #[test]
    fn a_key_brings_the_chosen_card_back_after_the_wheel() {
        let mut s = cards();
        lines(&s);
        s.scroll(5000.0);
        assert_eq!(key(&mut s, Keysym::Down, None, Modifiers::default()), None);
        assert!(lines(&s).iter().any(|r| r.contains('▌') && r.contains("catppuccin-macchiato")));
    }

    #[test]
    fn the_theme_draws_beside_its_setting_and_follows_the_arrows() {
        let (mut s, _) = page("");
        choose(&mut s, "prompt.theme");
        key(&mut s, Keysym::Right, None, Modifiers::default());
        let drawn = |s: &Settings| {
            let mut c = Canvas::<Hit>::new(110, 40);
            s.draw(&mut c, 0);
            let text: Vec<String> = c.cells.chunks(c.cols).map(|r| r.iter().map(|c| c.c).collect()).collect();
            (text, c.cells)
        };
        let (text, cells) = drawn(&s);
        assert!(text.iter().filter(|r| r.contains("ls -l")).count() >= 2, "{text:#?}");
        assert!(cells.iter().any(|c| c.bg != crate::tui::SURFACE && matches!(c.bg, Color::Indexed(_) | Color::Rgb(..)) && c.c != ' '), "the ribbon's colours");
        key(&mut s, Keysym::Right, None, Modifiers::default());
        let (after, _) = drawn(&s);
        assert_ne!(text, after, "another theme");
    }

    /// The page drawn `cols` wide and `height` high, a line a row.
    fn rows_of(s: &Settings, cols: usize, height: usize) -> (Vec<String>, Canvas<Hit>) {
        let mut c = Canvas::<Hit>::new(cols, height);
        s.draw(&mut c, 3);
        let rows = c.cells.chunks(cols).map(|r| r.iter().filter(|c| c.flags & flags::WIDE_SPACER == 0).map(|c| c.c).collect()).collect();
        (rows, c)
    }

    #[test]
    fn text_galleries_preview_the_same_words_and_write_only_the_chosen_state() {
        use subline_terminal_proto::activity::Motion;

        for (key, waiting, initial) in [("ui.text_effect", false, "highlight"), ("ui.waiting_effect", true, "breathe")] {
            let (mut s, path) = page("");
            choose(&mut s, key);
            s.act(Hit::Edit);
            assert_eq!(s.gallery.as_ref().unwrap().chosen().as_deref(), Some(initial));
            s.begin_frame(Some(Motion::default()));
            let (words, first) = rows_of(&s, 68, 24);
            let sample = t().activity_samples[usize::from(waiting)];
            for (i, effect) in TextEffect::ALL.iter().enumerate() {
                let r = 3 + i * 2;
                assert!(words[r].contains(effect.key()) && words[r].contains(sample), "{}", words[r]);
                assert_eq!(first.at(r, 16), Some(Hit::Theme(i)));
            }
            assert!(s.motion_shown());
            s.begin_frame(Some(Motion::at(std::time::Duration::from_millis(1500))));
            let (_, later) = rows_of(&s, 68, 24);
            assert_eq!(first.hits, later.hits);
            let colours = |c: &Canvas<Hit>| c.cells[3 * c.cols + 16..4 * c.cols].iter().map(|c| c.fg).collect::<Vec<_>>();
            assert_ne!(colours(&first), colours(&later));
            s.act(Hit::Theme(1));
            assert!(!path.exists());
            assert_eq!(s.act(Hit::Edit), Some(crate::settings::Done::Written));
            let saved = config::Config::parse(&std::fs::read_to_string(path).unwrap()).0;
            assert_eq!(saved.ui_text_effect, if waiting { TextEffect::Highlight } else { TextEffect::Aurora });
            assert_eq!(saved.ui_waiting_effect, if waiting { TextEffect::Aurora } else { TextEffect::Breathe });
        }
    }

    #[test]
    fn text_previews_stop_when_motion_is_disabled() {
        let (mut s, _) = page("[ui]\nmotion = false\nwaiting_effect = 'OFF'\n");
        choose(&mut s, "ui.waiting_effect");
        s.act(Hit::Edit);
        assert_eq!(s.gallery.as_ref().unwrap().chosen().as_deref(), Some("off"));
        s.begin_frame(Some(subline_terminal_proto::activity::Motion::default()));
        let _ = rows_of(&s, 38, 16);
        assert!(!s.motion_shown());
    }

    #[test]
    fn working_indicators_animate_in_place_until_one_is_chosen() {
        use subline_terminal_proto::activity::Motion;

        let (mut s, path) = page("");
        choose(&mut s, "ui.activity_style");
        s.act(Hit::Edit);
        for frame in [Motion::default(), Motion::at(crate::view::TICK)] {
            s.begin_frame(Some(frame));
            let (lines, c) = rows_of(&s, 40, 24);
            for (i, style) in MotionStyle::ALL.into_iter().enumerate() {
                let row = 3 + i * 2;
                assert_eq!(width(style.glyph(frame)), 1);
                assert!(lines[row].contains(&format!("{} {}", style.glyph(frame), style.key())), "{lines:#?}");
                assert_eq!(c.at(row, 3), Some(Hit::Theme(i)));
                assert!(lines[row].contains(&style.frames().join(" ")));
                assert_eq!(c.at(row, 14 + frame.index() * 2), Some(Hit::Theme(i)));
            }
            assert!(s.motion_shown());
        }
        assert_eq!(s.act(Hit::Theme(1)), None);
        assert!(!path.exists());
        assert_eq!(s.act(Hit::Edit), Some(crate::settings::Done::Written));
        let saved = config::Config::parse(&std::fs::read_to_string(path).unwrap()).0;
        assert_eq!(saved.ui_activity_style, MotionStyle::ALL[1]);
        let next = Motion::at(crate::view::TICK);
        s.begin_frame(Some(next));
        let sample = format!("{} {}", saved.ui_activity_style.glyph(next), saved.ui_activity_style.key());
        assert!(rows_of(&s, 80, 24).0.iter().any(|line| line.contains(&sample)));
        assert!(s.motion_shown());
        choose(&mut s, "ui.motion");
        s.begin_frame(Some(next));
        rows_of(&s, 80, 24);
        assert!(!s.motion_shown());
    }

    #[test]
    fn disabling_motion_keeps_the_gallery_still_and_the_style_selectable() {
        use subline_terminal_proto::activity::Motion;

        let (mut s, _) = page("[ui]\nmotion = false\nactivity_style = 'Tide'\n");
        choose(&mut s, "ui.activity_style");
        s.act(Hit::Edit);
        assert_eq!(s.gallery.as_ref().unwrap().chosen().as_deref(), Some("tide"));
        s.begin_frame(None);
        let still = rows_of(&s, 40, 24).0;
        s.begin_frame(Some(Motion::at(crate::view::TICK)));
        assert_eq!(still, rows_of(&s, 40, 24).0);
        assert!(!s.motion_shown());
        s.act(Hit::Back);
        s.act(Hit::More);
        assert_eq!(s.config.ui_activity_style, MotionStyle::ALL[2]);
        assert!(!s.config.ui_motion);
    }

    #[test]
    fn narrow_edition_cards_keep_the_saved_mark_apart_from_the_candidate_and_its_sample() {
        let (mut s, _) = page("[editions.editorial]\nfont = 'Family'\nsize = 19\n");
        choose(&mut s, "ui.edition");
        s.edit();
        key(&mut s, Keysym::Down, None, Modifiers::default());
        key(&mut s, Keysym::Down, None, Modifiers::default());
        let (rows, canvas) = rows_of(&s, 24, 32);
        let saved = rows.iter().find(|r| r.contains("custom") && r.contains('●')).expect("saved edition");
        assert!(!saved.contains('▌'));
        let title = rows.iter().position(|r| r.contains("editorial") && r.contains('▌')).expect("candidate");
        assert!(!rows[title].contains('●'));
        assert!(rows[title + 1].contains("Family · 19 px"));
        assert!(rows[title + 2].contains("Aa"));
        assert!(rows[title + 3].contains("editorial · paper"));
        for row in title..=title + 3 {
            assert_eq!(canvas.at(row, 21), Some(Hit::Theme(2)));
            assert_eq!(canvas.at(row, 22), None, "the scrollbar is outside the card");
        }
    }

    #[test]
    fn a_narrow_colour_list_fits_every_swatch_and_keeps_the_buttons_clickable() {
        let s = cards();
        let (rows, c) = rows_of(&s, 24, 14);
        assert!(rows.iter().any(|r| r.matches('█').count() == 16));
        for (row, hit) in [(12, Hit::ThemeCopy), (13, Hit::Edit), (13, Hit::Back), (13, Hit::Preview)] {
            assert!((0..24).any(|col| c.at(row, col) == Some(hit)), "{hit:?}");
        }
    }

    #[test]
    fn the_grid_specimen_belongs_to_the_terminal_font_being_tried() {
        let (mut s, _) = page("");
        choose(&mut s, "font");
        s.edit();
        let (rows, c) = rows_of(&s, 48, 16);
        let sample = rows.iter().position(|r| r.contains("Aa 가나 0O 1Il")).expect("font specimen");
        assert_eq!(c.at(sample, 3), Some(Hit::Theme(s.gallery.as_ref().unwrap().selected)));
        s.close_gallery();
        choose(&mut s, "ui.font");
        s.edit();
        assert!(!rows_of(&s, 48, 16).0.iter().any(|r| r.contains("Aa 가나")));
    }

    #[test]
    fn a_card_taller_than_the_list_still_shows_its_chosen_name() {
        let mut s = cards();
        key(&mut s, Keysym::Down, None, Modifiers::default());
        let (_, c) = rows_of(&s, 24, 8);
        assert_eq!(c.at(3, 3), Some(Hit::Theme(1)));
        assert!(s.gallery.as_ref().unwrap().turned.room.get() > 0);
    }

    #[test]
    fn a_narrow_page_lists_the_headings_in_one_list() {
        let (s, _) = page("");
        let (narrow, _) = rows_of(&s, 100, 24);
        assert!(
            narrow[3].contains(&format!("── {}", t().group_appearance)) && narrow.iter().any(|r| r.contains(&format!("── {}", t().group_start))),
            "headings in one list"
        );
    }

    #[test]
    fn a_wide_page_lists_the_groups_at_the_left_with_the_chosen_groups_entries_alone() {
        let (s, _) = page("");
        let (wide, c) = rows_of(&s, 130, 24);
        assert!(
            wide[3].contains(&format!("▌ {}", t().group_appearance)) && wide[4].trim_start_matches('│').trim_start().starts_with(t().group_start),
            "{wide:#?}"
        );
        assert!(!wide.iter().any(|r| r.contains("── ") || r.contains("line_height")), "the chosen group's entries alone: {wide:#?}");
        assert!(wide[3].contains(&format!(" {} │", super::super::APPEARANCE.len())), "how many it has: {:?}", wide[3]);
        assert_eq!(c.at(6, 4), Some(Hit::Section(Section::Group(Group::Colors))));
    }

    /// A wide page after a press on the colours group.
    fn colors_pressed() -> Settings {
        let (mut s, _) = page("");
        assert_eq!(s.act(Hit::Section(Section::Group(Group::Colors))), None);
        s
    }

    #[test]
    fn a_press_on_a_group_chooses_its_first_entry() {
        let s = colors_pressed();
        assert_eq!(s.chosen().map(|e| e.key.as_str()), Some("colors.theme_light"));
        let (colors, _) = rows_of(&s, 130, 24);
        assert!(colors[6].contains(&format!("▌ {}", t().group_colors)) && colors.iter().any(|r| r.contains("colors.selection")), "{colors:#?}");
    }

    #[test]
    fn down_goes_on_into_the_next_group_and_tab_to_a_groups_first_and_back() {
        let mut s = colors_pressed();
        for _ in 0..8 {
            key(&mut s, Keysym::Down, None, Modifiers::default());
        }
        assert_eq!(s.chosen().map(|e| e.group), Some(Group::Terminal));
        key(&mut s, Keysym::Tab, Some("\t"), Modifiers::default());
        assert_eq!(s.chosen().map(|e| e.group), Some(Group::Window));
        key(&mut s, Keysym::Tab, Some("\t"), Modifiers { shift: true, ..Default::default() });
        key(&mut s, Keysym::ISO_Left_Tab, None, Modifiers { shift: true, ..Default::default() });
        assert_eq!(s.chosen().map(|e| e.key.as_str()), Some("colors.theme_light"));
    }

    #[test]
    fn shift_tab_goes_round_from_the_first_group_to_the_keys_last_category() {
        let mut s = colors_pressed();
        for _ in 0..4 {
            key(&mut s, Keysym::ISO_Left_Tab, None, Modifiers { shift: true, ..Default::default() });
        }
        assert_eq!(s.chosen().map(Entry::section), Some(Section::Keys(Category::Settings)), "round, to the keys' last category");
    }

    #[test]
    fn a_search_lists_what_it_finds_whole_and_the_groups_count_it() {
        let (mut s, _) = page("");
        typing(&mut s, "sidebar");
        let (found, _) = rows_of(&s, 130, 24);
        assert!(found.iter().any(|r| r.contains("sessions.sidebar_width")) && found.iter().any(|r| r.contains("keys.sidebar")), "{found:#?}");
        assert!(found[4].contains(t().group_start) && found[4].contains(" 0 │"), "none of the start's: {:?}", found[3]);
    }

    /// A page whose Keys group is pressed: the first category's first key is chosen.
    fn keys_pressed() -> Settings {
        let (mut s, _) = page("");
        assert_eq!(s.act(Hit::Section(Section::Group(Group::Keys))), None);
        s
    }

    /// The row of the Keys group in the groups' list.
    fn keys_row() -> usize {
        3 + Group::ALL.len() - 1
    }

    #[test]
    fn the_keys_group_is_folded_and_counts_every_key_while_none_is_chosen() {
        let (s, _) = page("");
        let (folded, _) = rows_of(&s, 130, 30);
        assert!(folded[keys_row()].contains(&format!("{} ▸", t().group_keys)), "{:?}", folded[keys_row()]);
        assert!(!folded.iter().any(|r| r.contains(Category::Panes.name())), "folded: {folded:#?}");
        let all = bindings::listed().count().to_string();
        assert!(folded[keys_row()].contains(&format!(" {all} │")), "every key counted: {:?}", folded[keys_row()]);
    }

    #[test]
    fn a_press_on_keys_chooses_the_first_categorys_first_key() {
        let s = keys_pressed();
        assert_eq!(s.chosen().map(Entry::section), Some(Section::Keys(Category::Sessions)));
    }

    #[test]
    fn the_categories_unfold_indented_under_keys_with_the_chosen_one_marked() {
        let s = keys_pressed();
        let (open, c) = rows_of(&s, 130, 30);
        assert!(open[keys_row()].contains(&format!("{} ▾", t().group_keys)), "{:?}", open[keys_row()]);
        for (n, category) in Category::ALL.into_iter().enumerate() {
            let r = keys_row() + 1 + n;
            assert!(open[r].contains(&format!("   {}", category.name())), "indented under Keys: {:?}", open[r]);
            assert_eq!(c.at(r, 6), Some(Hit::Section(Section::Keys(category))));
        }
        assert!(open[keys_row() + 1].contains(&format!("▌   {}", t().keys_sessions)), "the chosen one marked: {:?}", open[keys_row() + 1]);
        assert!(open.iter().any(|r| r.contains("keys.new-session")) && !open.iter().any(|r| r.contains("keys.split")), "its category's keys alone: {open:#?}");
    }

    #[test]
    fn tab_goes_through_the_categories() {
        let mut s = keys_pressed();
        key(&mut s, Keysym::Tab, Some("\t"), Modifiers::default());
        assert_eq!(s.chosen().map(Entry::section), Some(Section::Keys(Category::List)));
        assert_eq!(s.act(Hit::Section(Section::Keys(Category::Line))), None);
        assert_eq!(s.chosen().map(|e| e.key.as_str()), Some("keys.line-start"));
    }

    #[test]
    fn tab_goes_on_from_the_last_category_to_the_first_group_and_the_keys_fold_again() {
        let mut s = keys_pressed();
        s.act(Hit::Section(Section::Keys(Category::Line)));
        key(&mut s, Keysym::Tab, Some("\t"), Modifiers::default());
        key(&mut s, Keysym::Tab, Some("\t"), Modifiers::default());
        assert_eq!(s.chosen().map(Entry::section), Some(Section::Keys(Category::Settings)));
        key(&mut s, Keysym::Tab, Some("\t"), Modifiers::default());
        assert_eq!(s.chosen().map(|e| e.group), Some(Group::Appearance), "round");
        let (folded, _) = rows_of(&s, 130, 30);
        assert!(!folded.iter().any(|r| r.contains(Category::Panes.name())), "folded again: {folded:#?}");
    }

    #[test]
    fn down_goes_on_from_one_category_into_the_next() {
        let mut s = keys_pressed();
        s.act(Hit::Section(Section::Keys(Category::Selection)));
        let first = s.selected;
        let count = s.entries.iter().filter(|e| e.category == Some(Category::Selection)).count();
        for _ in 0..count {
            key(&mut s, Keysym::Down, None, Modifiers::default());
        }
        assert_eq!((s.selected - first, s.chosen().map(Entry::section)), (count, Some(Section::Keys(Category::History))));
    }

    #[test]
    fn a_narrow_page_heads_each_category() {
        let mut s = keys_pressed();
        s.act(Hit::Section(Section::Keys(Category::History)));
        let (narrow, _) = rows_of(&s, 100, 30);
        assert!(narrow.iter().any(|r| r.contains(&format!("── {} › {}", t().group_keys, t().keys_history))), "{narrow:#?}");
    }

    #[test]
    fn find_looks_through_every_category_with_no_headings() {
        let (mut s, _) = page("");
        typing(&mut s, "copy");
        let (found, _) = rows_of(&s, 130, 30);
        assert!(found.iter().any(|r| r.contains("keys.copy")) && found.iter().any(|r| r.contains("keys.history-copy")), "{found:#?}");
        assert!(!found.iter().any(|r| r.contains("── ")), "no headings: {found:#?}");
    }

    #[test]
    fn appearance_starts_with_the_complete_design_then_its_independent_parts() {
        let (mut s, path) = page("");
        assert_eq!(s.chosen().unwrap().key, "ui.edition");
        for (cols, first) in [(130, 3), (82, 4), (40, 4)] {
            let (_, c) = rows_of(&s, cols, 26);
            for (i, wanted) in ["ui.edition", "ui.style", "colors.theme", "font"].iter().enumerate() {
                let hit = (0..cols).find_map(|x| c.at(first + i, x).filter(|h| matches!(h, Hit::Value(_)))).unwrap();
                assert_eq!(s.act(hit), None);
                assert!(s.gallery.is_some());
                assert_eq!(&s.chosen().unwrap().key, wanted);
                s.act(Hit::Back);
            }
        }
        assert!(!path.exists());
    }

    #[test]
    fn a_step_on_an_unselected_number_changes_only_that_setting() {
        let (mut s, path) = page("size = 14");
        let (_, c) = rows_of(&s, 130, 26);
        for (by, size) in [(1, 15), (-1, 14)] {
            let hit = (0..130).find_map(|x| c.at(7, x).filter(|h| matches!(h,Hit::Step(_,d) if *d==by))).unwrap();
            assert_eq!(s.act(hit), Some(super::super::Done::Written));
            assert_eq!(s.chosen().unwrap().key, "size");
            assert_eq!(std::fs::read_to_string(&path).unwrap().trim(), format!("size = {size}"));
        }
    }

    #[test]
    fn a_design_name_finds_all_three_controls_and_clear_keeps_the_choice() {
        let (mut s, _) = page("");
        typing(&mut s, "gameboy");
        assert_eq!(s.found().iter().take(3).map(|&i| s.entries[i].key.as_str()).collect::<Vec<_>>(), ["ui.edition", "ui.style", "colors.theme"]);
        key(&mut s, Keysym::Down, None, Modifiers::default());
        let (_, c) = rows_of(&s, 86, 25);
        assert_eq!(c.at(1, 83), Some(Hit::ClearSearch));
        s.act(Hit::ClearSearch);
        assert!(s.query.is_empty());
        assert_eq!(s.chosen().unwrap().key, "ui.style");
        typing(&mut s, "colors.theme");
        assert_eq!(s.found().len(), 1);
        key(&mut s, Keysym::Escape, None, Modifiers::default());
        assert_eq!(s.chosen().unwrap().key, "colors.theme");
    }

    #[test]
    fn an_empty_search_has_a_way_back() {
        let (mut s, _) = page("");
        typing(&mut s, "qqqqqqqqqqqqqqqqqqq");
        let (lines, c) = rows_of(&s, 48, 12);
        assert!(lines[3].contains(t().no_settings));
        assert_eq!(c.at(4, 4), Some(Hit::ClearSearch));
        s.act(Hit::ClearSearch);
        assert_eq!(s.chosen().unwrap().key, "ui.edition");
    }
}
