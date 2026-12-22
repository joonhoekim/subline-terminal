//! The pages over the window (the settings, the help): which is shown, its keys and presses,
//! and its screen. The sessions' tab leaves the page for the sidebar's list.

use super::*;

/// The tabs on a page's frame: the settings and the help are pages, the sessions are the
/// sidebar's list.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) enum Tab {
    #[default]
    Sessions,
    Settings,
    Help,
}

impl Picker {
    /// Shows a page; the settings as the file has them now.
    pub(crate) fn show(&mut self, tab: Tab) {
        if tab == Tab::Settings {
            let mut page = Settings::load(self.appearance);
            page.keymap = self.keymap.clone();
            self.settings = Some(page);
        }
        self.tab = tab;
        self.help_top = 0;
    }

    /// The page turned `lines` down (less than 0: up): the settings' list, or the help page,
    /// kept within what it has.
    pub(crate) fn scroll(&mut self, lines: f64) {
        if let Some(page) = self.settings.as_mut().filter(|_| self.tab == Tab::Settings) {
            return page.scroll(lines);
        }
        if self.tab != Tab::Help {
            return;
        }
        self.wheel += lines;
        let whole = self.wheel.trunc();
        self.wheel -= whole;
        self.help_top = (self.help_top as f64 + whole).clamp(0.0, self.help_most.get() as f64) as usize;
    }

    pub(crate) fn redrawn(&mut self, done: subline_terminal_proto::Redrawn) {
        if let Some(page) = &mut self.settings {
            page.redrawn = Some(done);
        }
    }

    /// A key on the help page: it scrolls, and Esc or the settings' key for the sessions
    /// leaves it.
    pub(super) fn help_key(&mut self, event: &Key, m: &Modifiers) -> Option<Choice> {
        if self.keymap.local(Place::Settings, event.keysym, m) == Some(Local::SettingsSessions) {
            self.show(Tab::Sessions);
            return None;
        }
        let page = crate::tui::page_of(self.help_room.get()) as f64;
        match event.keysym {
            Keysym::Escape => return Some(Choice::Close),
            Keysym::Up => self.scroll(-1.0),
            Keysym::Down => self.scroll(1.0),
            Keysym::Page_Up => self.scroll(-page),
            Keysym::Page_Down | Keysym::space => self.scroll(page),
            Keysym::Home => self.help_top = 0,
            Keysym::End => self.help_top = self.help_most.get(),
            _ => {}
        }
        None
    }

    /// Bar `bar` of the colour being chosen in the settings dragged to column `col` of a page
    /// of `cols` × `rows`: its cell there, or at its end nearer.
    pub(crate) fn drag_bar(&mut self, bar: usize, col: usize, cols: u16, rows: u16) -> Option<Choice> {
        let canvas = self.draw(cols, rows);
        let cells: Vec<(usize, usize, usize)> = (canvas.hits.iter())
            .filter_map(|&(_, from, _, hit)| match hit {
                Hit::Settings(settings::Hit::Bar(b, cell, n)) if b == bar => Some((from, cell, n)),
                _ => None,
            })
            .collect();
        let &(_, cell, n) = cells.iter().min_by_key(|(from, ..)| from.abs_diff(col))?;
        Self::settings_done(self.settings.as_mut()?.act(settings::Hit::Bar(bar, cell, n)))
    }

    pub(super) fn settings_done(done: Option<settings::Done>) -> Option<Choice> {
        Some(match done? {
            settings::Done::Written => Choice::Reload,
            settings::Done::Prompt => Choice::Prompt,
            settings::Done::Copy(text) => Choice::Copy(text),
            settings::Done::Preview(name) => Choice::Preview(name),
            settings::Done::Colors(color_theme) => Choice::Colors(color_theme),
            settings::Done::Font(name) => Choice::Font(name),
            settings::Done::OpenFile => Choice::OpenConfig,
            settings::Done::Close => Choice::Close,
        })
    }

    fn act(&mut self, what: Hit, shift: bool) -> Option<Choice> {
        self.confirm_all = false;
        match what {
            Hit::Tab(tab) => {
                self.show(tab);
                None
            }
            Hit::Settings(h) => Self::settings_done(self.settings.as_mut()?.act(h)),
            Hit::Item(i) if i == self.selected => self.take(if shift { Choice::Open } else { Choice::Attach }),
            Hit::Item(i) => {
                self.selected = i;
                self.confirm = None;
                None
            }
            Hit::New => self.new_session(),
            Hit::Find => Some(Choice::Find),
            Hit::Remote => Some(Choice::Remote),
            Hit::Simple => {
                self.simple = !self.simple;
                None
            }
            Hit::Fold(_) => None,
        }
    }

    /// A press on cell (row, col) of a list of `cols` × `rows`, with Shift held or not.
    pub(crate) fn tap(&mut self, row: usize, col: usize, cols: u16, rows: u16, shift: bool) -> Option<Choice> {
        if self.error.take().is_some() {
            return None;
        }
        let what = self.hit_at(row, col, cols, rows)?;
        self.act(what, shift)
    }

    /// What a press on cell (row, col) of a list of `cols` × `rows` would do.
    pub(crate) fn hit_at(&self, row: usize, col: usize, cols: u16, rows: u16) -> Option<Hit> {
        self.draw(cols, rows).at(row, col)
    }

    pub(crate) fn edition_preview(&self) -> Option<&crate::config::Config> {
        self.settings.as_ref().filter(|_| self.tab == Tab::Settings)?.edition_preview()
    }

    /// As [`Settings::preview_again`].
    pub(crate) fn preview_again(&self) -> Option<Choice> {
        Self::settings_done(self.settings.as_ref().filter(|_| self.tab == Tab::Settings)?.preview_again())
    }

    /// The window shows a colour theme it has not written yet.
    pub(crate) fn previewing(&self) -> bool {
        self.tab == Tab::Settings && self.settings.as_ref().is_some_and(Settings::previewing)
    }

    /// The settings await a key to write down: every key goes to them.
    pub(crate) fn recording(&self) -> bool {
        self.tab == Tab::Settings && self.settings.as_ref().is_some_and(Settings::recording)
    }

    pub(crate) fn screen(&self, cols: u16, rows: u16) -> Screen {
        let mut canvas = self.draw(cols, rows);
        if let Some((hit, pressed)) = self.lit {
            canvas.lift(hit, pressed);
        }
        let (cols, rows) = (canvas.cols, canvas.rows);
        let editing = self.renaming.as_ref().map_or(&self.query, |(_, t)| t);
        let label = if self.renaming.is_some() { t().new_name } else { t().search };
        let at = match (&self.settings, self.tab) {
            (Some(page), Tab::Settings) => page.line().1,
            _ => 2 + width(label) + width(editing),
        };
        let cursor = Cursor { col: at.min(cols - 2) as u16, row: 1, shape: CursorShape::Beam, visible: self.tab != Tab::Help, blinking: false };
        Screen {
            cols: cols as u16,
            rows: rows as u16,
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

    pub(crate) fn draw(&self, cols: u16, rows: u16) -> Canvas<Hit> {
        let (cols, rows) = (cols.max(24) as usize, rows.max(8) as usize);
        let mut c = Canvas::new(cols, rows);
        let bottom = rows - 2;
        let line = |n: usize| {
            match self.style {
                Style::Silence => " ",
                Style::Gameboy => "═",
                _ => "─",
            }
            .repeat(n)
        };
        use crate::config::Style;
        let (corners, accent) = match self.style {
            Style::Classic => (['╭', '╮', '╰', '╯'], ACCENT),
            Style::Silence => ([' '; 4], ACCENT),
            Style::Garden => (['╭', '╮', '╰', '╯'], crate::tui::GREEN),
            Style::Instrument => (['┏', '┓', '┗', '┛'], ACCENT),
            Style::Gameboy => (['╔', '╗', '╚', '╝'], ACCENT),
            Style::Editorial => ([' ', ' ', ' ', ' '], RED),
            Style::Workstation => (['┌', '┐', '└', '┘'], ACCENT),
        };
        let [tl, tr, bl, br] = corners;
        c.put(0, 0..cols, &format!("{tl}{}{tr}", line(cols - 2)), DIM, Color::Background, 0);
        // The pages as tabs on the frame's top.
        let tabs = [(Tab::Sessions, t().tab_sessions), (Tab::Settings, t().tab_settings), (Tab::Help, t().tab_help)].map(|(tab, name)| {
            let label = match self.style {
                Style::Workstation => format!("[{}]", name.trim().to_uppercase()),
                Style::Editorial => format!(" {} ", name.trim()),
                Style::Silence => name.trim().to_owned(),
                Style::Garden => format!(" · {} · ", name.trim()),
                Style::Instrument => format!(" {} ", name.trim().to_uppercase()),
                Style::Gameboy => format!("◂ {} ▸", name.trim()),
                Style::Classic => name.to_owned(),
            };
            (tab, name.trim(), label)
        });
        let compact = tabs.iter().map(|(_, _, label)| tui::width(label) + 1).sum::<usize>() + 2 > cols;
        let mut col = if compact { 1 } else { 2 };
        for (tab, plain, label) in tabs {
            let start = col;
            let name = if compact { plain } else { &label };
            col = if tab == self.tab && matches!(self.style, Style::Editorial | Style::Silence) {
                c.put(0, col..cols, name, accent, Color::Background, flags::BOLD)
            } else if tab == self.tab {
                c.put(0, col..cols, name, Color::Background, accent, flags::BOLD)
            } else {
                c.put(0, col..cols, name, DIM, Color::Background, 0)
            };
            c.hit(0, start..col, Hit::Tab(tab));
            col += 1;
        }
        if !matches!(self.style, Style::Editorial | Style::Silence) {
            let wall = if self.style == Style::Gameboy { "║" } else { "│" };
            for r in 1..bottom {
                c.put(r, 0..cols, wall, DIM, Color::Background, 0);
                c.put(r, cols - 1..cols, wall, DIM, Color::Background, 0);
            }
        }
        c.put(bottom, 0..cols, &format!("{bl}{}{br}", line(cols - 2)), DIM, Color::Background, 0);
        if let Some(page) = self.settings.as_ref().filter(|_| self.tab == Tab::Settings) {
            page.draw(&mut c, 3);
        }
        if self.tab == Tab::Help {
            let (most, room) = crate::help::draw(&mut c, &self.keymap, self.help_top);
            self.help_most.set(most);
            self.help_room.set(room);
        }
        c
    }
}
