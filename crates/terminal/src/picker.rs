//! The sessions to choose from, drawn in cells as a framed list in the manner of Zellij's
//! session manager: a search line, the sessions (two rows each, for fingers), the chosen one's
//! details with buttons, and the keys as ribbons along the bottom. It is the first screen when
//! there are sessions, and comes over the session shown (Ctrl+Shift+L), which stays attached
//! until another is chosen.
//!
//! Typing searches; the actions are Ctrl's (^N new, ^R rename, ^X twice ends). A tap chooses a
//! row and a tap on the chosen one takes it up; the buttons and ribbons can be tapped.

use std::time::{SystemTime, UNIX_EPOCH};

use subline_terminal_proto::{Color, Cursor, CursorShape, Modes, Screen, SessionInfo, flags};

/// The fewest rows the chosen session's screen is shown in.
const PEEK_ROWS: usize = 3;
/// The list and the pane beside it, in cells at the least.
const LIST_COLS: usize = 20;
const PANE_COLS: usize = 30;
/// How far Alt+←→ moves the line between them, percent.
const SPLIT_STEP: f32 = 2.5;

use crate::keys::{Key, Keysym, Modifiers};
use crate::lang::t;
use crate::settings::{self, Settings};
use crate::tui::{ACCENT, Canvas, DIM, GREEN, RED, SURFACE, YELLOW, fit, fuzzy, width};

/// What a choice asks the window to do.
#[derive(Debug, PartialEq)]
pub enum Choice {
    New(Option<String>),
    /// This window shows it.
    Attach(String),
    /// A new window shows it.
    Open(String),
    Kill(String),
    /// Every session but this window's, the ended ones too.
    KillOthers(Vec<String>),
    Rename {
        from: String,
        to: String,
    },
    Close,
    /// The settings file was written: read it again.
    Reload,
    /// The prompt's theme written: read the settings again and have the prompts drawn again.
    Prompt,
    OpenConfig,
    Copy(String),
    /// The window in this colour theme for now, or in its own again.
    Preview(Option<String>),
    /// The settings over the window.
    Settings,
    /// The sidebar collapsed.
    Collapse,
    /// The line between the list and the pane moved there (percent of the width): to be written
    /// down.
    Split(f32),
}

#[derive(Default)]
pub struct Picker {
    pub sessions: Vec<SessionInfo>,
    /// The session this window shows, when the list is over it.
    pub current: Option<String>,
    query: String,
    /// Into the items shown (the sessions found, then a new one).
    selected: usize,
    /// A session being renamed, and the name typed so far.
    renaming: Option<(String, String)>,
    /// The session whose end was asked once.
    confirm: Option<String>,
    /// The end of all the others asked once.
    confirm_all: bool,
    seeded: bool,
    /// What the daemon refused that was not typed, until the next key.
    error: Option<String>,
    /// Why what is being typed (a name, the search for a new one) was refused: shown beside it
    /// while it is mended, and gone once it changes.
    line_error: Option<String>,
    /// A rename sent, to come back to as it was typed if the daemon refuses it.
    sent_rename: Option<(String, String)>,
    pub tab: Tab,
    settings: Option<Settings>,
    /// The chosen session's screen as the daemon last showed it.
    peeked: Option<(String, Screen)>,
    /// How far up a session's screen is looked at: another chosen starts at the bottom.
    looking: (String, usize),
    /// What the wheel or a finger turned short of a whole line.
    wheel: f64,
    /// Where the list ends, percent of the width (`sessions.split`); none: the default.
    pub split: Option<f32>,
    /// The sidebar's first item shown, as the wheel left it; none: as the chosen one needs.
    side_top: Option<usize>,
    /// The first item the sidebar last showed.
    pub side_first: std::cell::Cell<usize>,
}

/// What is being typed on the search line: the new name, or the search.
fn editing_now(p: &Picker) -> &str {
    p.renaming.as_ref().map_or(&p.query, |(_, t)| t)
}

/// Said of a name another session has.

#[derive(Debug, Clone, Copy, PartialEq)]
enum Item {
    Session(usize),
    New,
}

/// What a press on a cell does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Hit {
    Tab(Tab),
    Settings(settings::Hit),
    Item(usize),
    Here,
    Open,
    Rename,
    End,
    EndOthers,
    Collapse,
    New,
    Back,
}

impl From<settings::Hit> for Hit {
    fn from(h: settings::Hit) -> Self {
        Hit::Settings(h)
    }
}

/// The list's pages.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Tab {
    #[default]
    Sessions,
    Settings,
}

fn ago(ms: u64) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let s = now.saturating_sub(ms) / 1000;
    match s {
        0..60 => t().just_now.into(),
        60..3600 => (t().minutes_ago)(s / 60),
        3600..86400 => (t().hours_ago)(s / 3600),
        _ => (t().days_ago)(s / 86400),
    }
}

impl Picker {
    /// The list over the session `current` shows, which comes first chosen.
    pub fn over(current: &str) -> Self {
        Self { current: Some(current.to_owned()), ..Self::default() }
    }

    pub fn set_sessions(&mut self, sessions: Vec<SessionInfo>) {
        let chosen = self.chosen_name();
        self.sessions = sessions;
        if self.sent_rename.as_ref().is_some_and(|(_, to)| self.taken(to)) {
            self.sent_rename = None;
        }
        let items = self.items();
        let first = match (chosen, std::mem::replace(&mut self.seeded, true)) {
            (Some(name), true) => Some(name),
            _ => self.current.clone().or_else(|| self.sessions.iter().find(|s| s.ended.is_none() && s.attached == 0).map(|s| s.name.clone())),
        };
        self.selected =
            first.and_then(|name| items.iter().position(|i| matches!(i, Item::Session(s) if self.sessions[*s].name == name))).unwrap_or(0).min(items.len() - 1);
    }

    /// Whether there is anything to choose besides a new session.
    pub fn worth_showing(&self) -> bool {
        !self.sessions.is_empty()
    }

    /// What a refused request said: a rename comes back as it was typed, to be mended; anything
    /// else is shown until the next key.
    pub fn error(&mut self, text: String) {
        match self.sent_rename.take() {
            Some(typed) => {
                self.renaming = Some(typed);
                self.line_error = Some(text);
            }
            None => self.error = Some(text),
        }
    }

    fn taken(&self, name: &str) -> bool {
        self.sessions.iter().any(|s| s.name == name)
    }

    fn query_chars(&self) -> Vec<char> {
        self.query.trim().chars().flat_map(char::to_lowercase).collect()
    }

    /// The sessions the search finds, best first, then a new one; with no search, those
    /// running before those ended, each as they were made.
    fn items(&self) -> Vec<Item> {
        let q = self.query_chars();
        let mut found: Vec<(i32, usize)> = self
            .sessions
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                let name = fuzzy(&q, &s.name).map(|(score, _)| score + 10);
                let title = fuzzy(&q, &s.title).map(|(score, _)| score);
                name.max(title).map(|score| (score, i))
            })
            .collect();
        let ended = |i: usize| self.sessions[i].ended.is_some();
        found.sort_by_key(|&(score, i)| (-score, ended(i), i));
        found.into_iter().map(|(_, i)| Item::Session(i)).chain([Item::New]).collect()
    }

    /// What Enter does now, for the search line.
    fn enter_does(&self) -> String {
        match self.chosen_item() {
            Item::New => t().enter_new.into(),
            Item::Session(i) if self.sessions[i].ended.is_some() => t().enter_ended.into(),
            Item::Session(i) if self.current.as_ref() == Some(&self.sessions[i].name) => t().enter_back.into(),
            Item::Session(i) => (t().enter_view)(&self.sessions[i].name),
        }
    }

    fn chosen_item(&self) -> Item {
        let items = self.items();
        items[self.selected.min(items.len() - 1)]
    }

    fn chosen_session(&self) -> Option<&SessionInfo> {
        match self.chosen_item() {
            Item::Session(i) => self.sessions.get(i),
            Item::New => None,
        }
    }

    pub fn chosen_name(&self) -> Option<String> {
        self.chosen_session().map(|s| s.name.clone())
    }

    /// A new session of the name searched for; one taken is refused beside the search, to be
    /// mended there.
    fn new_session(&mut self) -> Option<Choice> {
        let name = Some(self.query.trim().to_owned()).filter(|n| !n.is_empty());
        if name.as_deref().is_some_and(|n| self.taken(n)) {
            self.line_error = Some(t().taken.into());
            return None;
        }
        Some(Choice::New(name))
    }

    /// The chosen item taken up: here, or in a new window.
    fn take(&mut self, new_window: bool) -> Option<Choice> {
        self.confirm = None;
        match self.chosen_item() {
            Item::New => self.new_session(),
            Item::Session(i) => {
                let s = &self.sessions[i];
                if s.ended.is_some() {
                    return None;
                }
                Some(if new_window { Choice::Open(s.name.clone()) } else { Choice::Attach(s.name.clone()) })
            }
        }
    }

    /// The end of the chosen session asked: the second ask ends it.
    fn end(&mut self) -> Option<Choice> {
        let name = self.chosen_name()?;
        if self.confirm.as_ref() == Some(&name) {
            self.confirm = None;
            return Some(Choice::Kill(name));
        }
        self.confirm = Some(name);
        None
    }

    fn others(&self) -> Vec<String> {
        self.sessions.iter().filter(|s| self.current.as_ref() != Some(&s.name)).map(|s| s.name.clone()).collect()
    }

    /// The end of every other session asked: the second ask ends them.
    fn end_others(&mut self) -> Option<Choice> {
        let others = self.others();
        if others.is_empty() {
            return None;
        }
        if std::mem::take(&mut self.confirm_all) {
            return Some(Choice::KillOthers(others));
        }
        self.confirm_all = true;
        None
    }

    fn start_rename(&mut self) {
        if let Some(name) = self.chosen_name() {
            self.renaming = Some((name.clone(), name));
        }
    }

    /// Starts renaming a session, as ^R on it does.
    pub fn rename(&mut self, name: &str) {
        if let Some(i) = self.items().iter().position(|i| matches!(i, Item::Session(s) if self.sessions[*s].name == name)) {
            self.selected = i;
        }
        self.renaming = Some((name.to_owned(), name.to_owned()));
    }

    fn search(&mut self, text: &str) {
        self.line_error = None;
        self.query.push_str(text);
        self.selected = 0;
        self.confirm = None;
    }

    pub fn redrawn(&mut self, done: subline_terminal_proto::Redrawn) {
        if let Some(page) = &mut self.settings {
            page.redrawn = Some(done);
        }
    }

    /// Shows a page; the settings as the file has them now.
    pub fn show(&mut self, tab: Tab) {
        if tab == Tab::Settings {
            self.settings = Some(Settings::load());
        }
        self.tab = tab;
    }

    fn settings_done(done: Option<settings::Done>) -> Option<Choice> {
        Some(match done? {
            settings::Done::Written => Choice::Reload,
            settings::Done::Prompt => Choice::Prompt,
            settings::Done::Copy(text) => Choice::Copy(text),
            settings::Done::Preview(name) => Choice::Preview(name),
            settings::Done::OpenFile => Choice::OpenConfig,
            settings::Done::Close => Choice::Close,
        })
    }

    /// The chosen session's buttons.
    fn buttons(&self, s: &SessionInfo) -> Vec<(&'static str, &'static str, Color, Hit)> {
        let here = self.current.as_ref() == Some(&s.name);
        let confirming = self.confirm.as_ref() == Some(&s.name);
        let mut buttons = Vec::new();
        if s.ended.is_none() {
            buttons.push(("Enter", if here { t().continue_here } else { t().view_here }, ACCENT, Hit::Here));
            buttons.push(("⇧Enter", t().to_new_window, ACCENT, Hit::Open));
            buttons.push(("^R", t().rename, ACCENT, Hit::Rename));
        }
        let end_words = match (confirming, s.ended.is_some()) {
            (true, _) => t().sure,
            (false, true) => t().remove_from_list,
            (false, false) => t().end,
        };
        buttons.push(("^X", end_words, if confirming { RED } else { ACCENT }, Hit::End));
        buttons
    }

    /// The buttons laid along from (`row`, `x`) before `end`, a row between rows of them: where
    /// each goes, and the row after them.
    fn flow(buttons: &[(&str, &str, Color, Hit)], row: usize, x: usize, end: usize) -> (Vec<(usize, usize)>, usize) {
        let (mut r, mut col, mut at) = (row, x, Vec::new());
        for (key, words, ..) in buttons {
            let w = width(key) + width(words) + 5;
            if col > x && col + w > end {
                (r, col) = (r + 2, x);
            }
            at.push((r, col));
            col += w + 1;
        }
        (at, r + 2)
    }

    /// Where the chosen session's screen goes on a list of `cols` × `rows`: the first row, how
    /// many, and the columns; none when the list is narrow or short, or no session is chosen.
    fn peek_area(&self, cols: u16, rows: u16) -> Option<(usize, usize, usize, usize)> {
        let (cols, rows) = (cols.max(24) as usize, rows.max(8) as usize);
        if self.tab != Tab::Sessions || cols < 72 {
            return None;
        }
        let s = self.chosen_session()?;
        let split = self.split_at(cols);
        let (_, after) = Self::flow(&self.buttons(s), 3 + 4, split + 2, cols - 2);
        let n = (rows - 2).checked_sub(after + 1)?;
        (n >= PEEK_ROWS).then_some((after + 1, n, split + 1, cols - 1))
    }

    fn percent(&self) -> f32 {
        self.split.unwrap_or(45.0)
    }

    /// The column of the line between the list and the pane, `cols` wide (72 or more).
    fn split_at(&self, cols: usize) -> usize {
        ((cols as f32 * self.percent() / 100.0).round() as usize).clamp(LIST_COLS, cols - PANE_COLS)
    }

    /// Whether cell (row, col) of a list of `cols` × `rows` is on the line between the list and
    /// the pane, or `slop` columns from it.
    pub fn on_split(&self, row: usize, col: usize, cols: u16, rows: u16, slop: usize) -> bool {
        let (cols, rows) = (cols.max(24) as usize, rows.max(8) as usize);
        self.tab == Tab::Sessions && cols >= 72 && (3..rows - 2).contains(&row) && self.split_at(cols).abs_diff(col) <= slop
    }

    /// The line between the list and the pane moved to column `col` (a fraction of one too) of
    /// `cols`; the percent it is at.
    pub fn split_to(&mut self, col: f64, cols: u16) -> f32 {
        let percent = (col as f32 / cols.max(24) as f32 * 100.0).clamp(20.0, 80.0);
        self.split = Some(percent);
        percent
    }

    fn nudge_split(&mut self, by: f32) -> Option<Choice> {
        let percent = if by == 0.0 { 45.0 } else { ((self.percent() + by) / SPLIT_STEP).round() * SPLIT_STEP };
        let percent = percent.clamp(20.0, 80.0);
        self.split = Some(percent);
        Some(Choice::Split(percent))
    }

    /// What to ask the daemon for to show the chosen session's screen on a list of `cols` ×
    /// `rows`: its name, how far up and how many rows.
    pub fn peek_wanted(&self, cols: u16, rows: u16) -> Option<(String, usize, u16)> {
        let (_, n, ..) = self.peek_area(cols, rows)?;
        let name = self.chosen_name()?;
        let offset = if self.looking.0 == name { self.looking.1 } else { 0 };
        Some((name, offset, n as u16))
    }

    /// A session's screen as the daemon showed it.
    pub fn peeked(&mut self, name: String, screen: Option<Screen>) {
        let Some(screen) = screen else {
            self.peeked = None;
            return;
        };
        // Looked further up than there is: back to the top there is, and not again.
        if self.looking.0 == name {
            self.looking.1 = self.looking.1.min(screen.history);
        }
        self.peeked = Some((name, screen));
    }

    /// Whether cell (row, col) of a list of `cols` × `rows` is on the chosen session's screen.
    pub fn on_peek(&self, row: usize, col: usize, cols: u16, rows: u16) -> bool {
        self.peek_area(cols, rows).is_some_and(|(top, n, x, end)| (top..top + n).contains(&row) && (x..end).contains(&col))
    }

    /// The chosen session's screen looked at `lines` further up (down when less than 0).
    pub fn scroll_peek(&mut self, lines: f64) {
        let Some(name) = self.chosen_name() else { return };
        if self.looking.0 != name {
            self.looking = (name.clone(), 0);
            self.wheel = 0.0;
        }
        self.wheel += lines;
        let whole = self.wheel.trunc();
        self.wheel -= whole;
        let most = self.peeked.as_ref().filter(|(n, _)| *n == name).map_or(0, |(_, s)| s.history);
        self.looking.1 = (self.looking.1 as f64 + whole).clamp(0.0, most as f64) as usize;
    }

    fn act(&mut self, what: Hit, shift: bool) -> Option<Choice> {
        if what != Hit::EndOthers {
            self.confirm_all = false;
        }
        match what {
            Hit::Tab(tab) => {
                self.show(tab);
                None
            }
            Hit::Settings(h) => Self::settings_done(self.settings.as_mut()?.act(h)),
            Hit::Item(i) if i == self.selected => self.take(shift),
            Hit::Item(i) => {
                self.selected = i;
                self.confirm = None;
                None
            }
            Hit::Here => self.take(false),
            Hit::Open => self.take(true),
            Hit::Rename => {
                self.start_rename();
                None
            }
            Hit::End => self.end(),
            Hit::EndOthers => self.end_others(),
            Hit::New => self.new_session(),
            Hit::Back => Some(Choice::Close),
            Hit::Collapse => Some(Choice::Collapse),
        }
    }

    /// A press on cell (row, col) of a list of `cols` × `rows`, with Shift held or not.
    pub fn tap(&mut self, row: usize, col: usize, cols: u16, rows: u16, shift: bool) -> Option<Choice> {
        if self.error.take().is_some() {
            return None;
        }
        let canvas = self.draw(cols, rows);
        let what = canvas.hits.iter().rev().find(|(r, a, z, _)| *r == row && (*a..*z).contains(&col)).map(|h| h.3)?;
        self.act(what, shift)
    }

    pub fn key(&mut self, event: &Key, m: &Modifiers) -> Option<Choice> {
        // ^Tab and ^PageUp/Down go between the pages.
        if m.ctrl && matches!(event.keysym, Keysym::Tab | Keysym::ISO_Left_Tab | Keysym::Page_Up | Keysym::Page_Down) {
            self.show(if self.tab == Tab::Sessions { Tab::Settings } else { Tab::Sessions });
            return None;
        }
        if self.tab == Tab::Settings
            && let Some(page) = &mut self.settings
        {
            return Self::settings_done(page.key(event, m));
        }
        // A refusal shown is put away by the next key, which does nothing else.
        if self.error.take().is_some() && !matches!(event.keysym, Keysym::Shift_L | Keysym::Shift_R | Keysym::Control_L | Keysym::Control_R) {
            return None;
        }
        if let Some((from, text)) = &mut self.renaming {
            match event.keysym {
                Keysym::Return | Keysym::KP_Enter => {
                    let (from, to) = (from.clone(), text.trim().to_owned());
                    if to == from {
                        self.renaming = None;
                        self.line_error = None;
                        return None;
                    }
                    // Refused here, the name stays to be mended.
                    if to.is_empty() {
                        self.line_error = Some(t().name_empty.into());
                        return None;
                    }
                    if self.taken(&to) {
                        self.line_error = Some(t().taken.into());
                        return None;
                    }
                    self.renaming = None;
                    self.line_error = None;
                    self.sent_rename = Some((from.clone(), to.clone()));
                    return Some(Choice::Rename { from, to });
                }
                Keysym::Escape => {
                    self.renaming = None;
                    self.line_error = None;
                }
                Keysym::BackSpace => {
                    text.pop();
                    self.line_error = None;
                }
                _ => {
                    if let Some(t) = event.utf8.as_deref().filter(|t| !m.ctrl && t.chars().all(|c| !c.is_control())) {
                        text.push_str(t);
                        self.line_error = None;
                    }
                }
            }
            return None;
        }
        let last = self.items().len() - 1;
        let sym = event.keysym;
        if !(m.ctrl && matches!(sym, Keysym::x | Keysym::X)) && sym != Keysym::Delete {
            self.confirm = None;
        }
        if !(m.ctrl && matches!(sym, Keysym::d | Keysym::D)) && !matches!(sym, Keysym::Control_L | Keysym::Control_R) {
            self.confirm_all = false;
        }
        let page = self.peeked.as_ref().map_or(1, |(_, s)| s.rows.saturating_sub(1).max(1)) as f64;
        match sym {
            // Alt's arrows move the line between the list and the pane; Alt+0 puts it back.
            Keysym::Left if m.alt => return self.nudge_split(-SPLIT_STEP),
            Keysym::Right if m.alt => return self.nudge_split(SPLIT_STEP),
            Keysym::_0 if m.alt => return self.nudge_split(0.0),
            // Shift's arrows and pages look up and down the chosen session's screen.
            Keysym::Up if m.shift => self.scroll_peek(1.0),
            Keysym::Down if m.shift => self.scroll_peek(-1.0),
            Keysym::Page_Up if m.shift => self.scroll_peek(page),
            Keysym::Page_Down if m.shift => self.scroll_peek(-page),
            Keysym::Home if m.shift => self.scroll_peek(f64::from(u32::MAX)),
            Keysym::End if m.shift => self.scroll_peek(-f64::from(u32::MAX)),
            Keysym::Up => self.selected = self.selected.saturating_sub(1),
            Keysym::Down => self.selected = (self.selected + 1).min(last),
            Keysym::Page_Up => self.selected = self.selected.saturating_sub(5),
            Keysym::Page_Down => self.selected = (self.selected + 5).min(last),
            Keysym::Home if self.query.is_empty() => self.selected = 0,
            Keysym::End if self.query.is_empty() => self.selected = last,
            Keysym::Return | Keysym::KP_Enter => return self.take(m.shift),
            Keysym::Escape if !self.query.is_empty() => {
                self.query.clear();
                self.selected = 0;
                self.line_error = None;
            }
            Keysym::Escape => return Some(Choice::Close),
            Keysym::BackSpace => {
                self.query.pop();
                self.selected = 0;
                self.line_error = None;
            }
            Keysym::Delete => return self.end(),
            // The search filled in to the best found.
            Keysym::Tab => {
                if let Item::Session(i) = self.items()[0] {
                    self.query = self.sessions[i].name.clone();
                    self.selected = 0;
                }
            }
            Keysym::n | Keysym::N if m.ctrl => return self.new_session(),
            Keysym::r | Keysym::R if m.ctrl => self.start_rename(),
            Keysym::x | Keysym::X if m.ctrl => return self.end(),
            Keysym::d | Keysym::D if m.ctrl => return self.end_others(),
            _ => {
                if let Some(t) = event.utf8.as_deref().filter(|t| !m.ctrl && !m.alt && !t.is_empty() && t.chars().all(|c| !c.is_control())) {
                    self.search(t);
                }
            }
        }
        None
    }

    /// Typed text (an input method's commit): into the name being edited, or the search.
    pub fn typed(&mut self, text: &str) -> Option<Choice> {
        if self.tab == Tab::Settings
            && let Some(page) = &mut self.settings
        {
            return Self::settings_done(page.typed(text));
        }
        match &mut self.renaming {
            Some((_, name)) => {
                name.push_str(text);
                self.line_error = None;
            }
            None => self.search(text),
        }
        None
    }

    /// The window shows a colour theme it has not written yet.
    pub fn previewing(&self) -> bool {
        self.tab == Tab::Settings && self.settings.as_ref().is_some_and(Settings::previewing)
    }

    #[cfg(test)]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// The settings await a key to write down: every key goes to them.
    pub fn recording(&self) -> bool {
        self.tab == Tab::Settings && self.settings.as_ref().is_some_and(Settings::recording)
    }

    pub fn screen(&self, cols: u16, rows: u16) -> Screen {
        let canvas = self.draw(cols, rows);
        let (cols, rows) = (canvas.cols, canvas.rows);
        let editing = self.renaming.as_ref().map_or(&self.query, |(_, t)| t);
        let label = if self.renaming.is_some() { t().new_name } else { t().search };
        let at = match (&self.settings, self.tab) {
            (Some(page), Tab::Settings) => page.line().1,
            _ => 2 + width(label) + width(editing),
        };
        let cursor = Cursor { col: at.min(cols - 2) as u16, row: 1, shape: CursorShape::Beam, visible: true, blinking: false };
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
        }
    }

    /// The chosen item the session this window shows, the search and what was being typed or
    /// asked put away: the sidebar as it is while the terminal has the keys.
    pub fn choose_current(&mut self) {
        (self.renaming, self.confirm, self.confirm_all, self.line_error) = (None, None, false, None);
        self.query.clear();
        let items = self.items();
        if let Some(i) = items.iter().position(|i| matches!(i, Item::Session(s) if self.current.as_ref() == Some(&self.sessions[*s].name))) {
            self.selected = i;
        }
    }

    /// The sessions running, in the list's order.
    pub fn running(&self) -> Vec<String> {
        let mut running: Vec<&SessionInfo> = self.sessions.iter().filter(|s| s.ended.is_none()).collect();
        running.sort_by_key(|s| self.sessions.iter().position(|o| o.name == s.name));
        running.into_iter().map(|s| s.name.clone()).collect()
    }

    /// The sidebar turned `lines` down (less than 0: up) by the wheel, two rows an item.
    pub fn scroll_side(&mut self, lines: f64) {
        self.wheel += lines / 2.0;
        let whole = self.wheel.trunc();
        self.wheel -= whole;
        let top = self.side_top.unwrap_or(self.side_first.get()) as f64 + whole;
        self.side_top = Some(top.clamp(0.0, (self.items().len() - 1) as f64) as usize);
    }

    /// The sidebar scrolled to keep the chosen item in sight again.
    pub fn side_follow(&mut self) {
        self.side_top = None;
    }

    /// A press on cell (row, col) of the sidebar, `cols` × `rows`: a session pressed is taken up
    /// at once.
    pub fn side_tap(&mut self, row: usize, col: usize, cols: u16, rows: u16, shift: bool) -> Option<Choice> {
        self.error = None;
        let canvas = self.side(cols, rows, true);
        let what = canvas.hits.iter().rev().find(|(r, a, z, _)| *r == row && (*a..*z).contains(&col)).map(|h| h.3)?;
        match what {
            Hit::Item(k) => {
                self.selected = k;
                self.take(shift)
            }
            Hit::Tab(Tab::Settings) => Some(Choice::Settings),
            Hit::Collapse => Some(Choice::Collapse),
            _ => None,
        }
    }

    /// The sessions beside the terminal, `cols` × `rows`, the chosen one marked while `focused`
    /// (the keys come to it).
    pub fn side_screen(&self, cols: u16, rows: u16, focused: bool) -> Screen {
        let canvas = self.side(cols, rows, focused);
        let editing = editing_now(self);
        let label = if self.renaming.is_some() { t().new_name } else { t().search };
        let cursor = Cursor {
            col: (1 + width(label) + width(editing)).min(canvas.cols - 2) as u16,
            row: 1,
            shape: CursorShape::Beam,
            visible: focused,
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
        }
    }

    fn side(&self, cols: u16, rows: u16, focused: bool) -> Canvas<Hit> {
        let (cols, rows) = (cols.max(8) as usize, rows.max(6) as usize);
        let mut c = Canvas::new(cols, rows);
        let end = cols - 1;
        for r in 0..rows {
            c.put(r, end, cols, "│", DIM, Color::Background, 0);
        }
        let col = c.put(0, 1, end, t().tab_sessions, if focused { ACCENT } else { Color::Foreground }, Color::Background, flags::BOLD);
        let at = col + 2;
        let col = c.put(0, at, end, t().tab_settings, DIM, Color::Background, 0);
        c.hit(0, at, col, Hit::Tab(Tab::Settings));
        // The collapse button, at the right.
        let button = "«";
        c.put(0, end - 2, end, button, DIM, Color::Background, flags::BOLD);
        c.hit(0, end - 3, end, Hit::Collapse);
        let count = self.sessions.len().to_string();
        if col + 2 + width(&count) < end - 3 {
            c.put(0, end - 4 - width(&count), end, &count, DIM, Color::Background, 0);
        }
        let editing = editing_now(self);
        if let Some(error) = &self.error {
            c.put(1, 1, end, &fit(error, end - 2), RED, Color::Background, flags::BOLD);
        } else if self.confirm.is_some() {
            c.put(1, 1, end, &fit(t().sure, end - 2), RED, Color::Background, flags::BOLD);
        } else if focused || !editing.is_empty() {
            let label = if self.renaming.is_some() { t().new_name } else { t().search };
            let col = c.put(1, 1, end, label, if self.renaming.is_some() { YELLOW } else { ACCENT }, Color::Background, flags::BOLD);
            let col = c.put(1, col, end, editing, Color::Foreground, Color::Background, 0);
            if let Some(why) = &self.line_error {
                c.put(1, col + 1, end, &fit(&format!("⚠ {why}"), end.saturating_sub(col + 2)), RED, Color::Background, 0);
            }
        } else {
            c.put(1, 1, end, &fit(t().side_hint, end - 2), DIM, Color::Background, 0);
        }
        c.put(2, 0, end, &"─".repeat(end), DIM, Color::Background, 0);
        let items = self.items();
        let selected = self.selected.min(items.len() - 1);
        let (top, bottom) = (3, rows - 1);
        let room = ((bottom - top) / 2).max(1);
        let first = match self.side_top {
            Some(t) => t.min(items.len().saturating_sub(room)),
            None => selected.saturating_sub(room - 1),
        };
        self.side_first.set(first);
        for (k, &item) in items.iter().enumerate().skip(first).take(room) {
            let r = top + 2 * (k - first);
            let chosen = focused && k == selected;
            let bg = if chosen { SURFACE } else { Color::Background };
            c.fill(r, 0, end, bg);
            c.fill(r + 1, 0, end, bg);
            match item {
                Item::Session(i) => {
                    let s = &self.sessions[i];
                    let here = self.current.as_ref() == Some(&s.name);
                    if here {
                        c.put(r, 0, end, "▌", ACCENT, bg, 0);
                        c.put(r + 1, 0, end, "▌", ACCENT, bg, 0);
                    }
                    let (dot, colour) = match (s.ended, here, s.attached) {
                        (Some(_), ..) => ("✕", RED),
                        (None, true, _) => ("●", GREEN),
                        (None, false, 0) => ("○", Color::Foreground),
                        (None, false, _) => ("●", YELLOW),
                    };
                    c.put(r, 1, end, dot, colour, bg, 0);
                    let when = ago(s.active_ms);
                    let name_end = end.saturating_sub(width(&when) + 2).max(4);
                    let fg = match (s.ended.is_some(), here || chosen) {
                        (true, _) => DIM,
                        (false, true) => ACCENT,
                        (false, false) => Color::Foreground,
                    };
                    c.put(r, 3, name_end, &fit(&s.name, name_end.saturating_sub(3)), fg, bg, if here || chosen { flags::BOLD } else { 0 });
                    if name_end + 1 + width(&when) <= end {
                        c.put(r, end - 1 - width(&when), end, &when, DIM, bg, 0);
                    }
                    c.put(r + 1, 3, end, &fit(&s.title, end.saturating_sub(4)), DIM, bg, 0);
                }
                Item::New => {
                    let words = if self.query.trim().is_empty() { t().new_session.to_owned() } else { (t().new_session_named)(self.query.trim()) };
                    c.put(r, 1, end, "＋", ACCENT, bg, 0);
                    c.put(r, 3, end, &fit(&words, end.saturating_sub(4)), if chosen { ACCENT } else { DIM }, bg, 0);
                }
            }
            c.hit(r, 0, end, Hit::Item(k));
            c.hit(r + 1, 0, end, Hit::Item(k));
        }
        let hint = if focused { t().side_keys } else { "" };
        c.put(rows - 1, 1, end, &fit(hint, end - 2), DIM, Color::Background, 0);
        c
    }

    /// The chosen session's screen in `area` under a line across the pane from `split`, as much
    /// of it as fits from its left; a press on it takes the session up.
    fn draw_peek(&self, c: &mut Canvas<Hit>, (top, n, x, end): (usize, usize, usize, usize), split: usize, name: &str) {
        let cols = c.cols;
        c.put(top - 1, split, cols, &format!("├{}┤", "─".repeat(cols - split - 2)), DIM, Color::Background, 0);
        let screen = self.peeked.as_ref().filter(|(n, _)| n == name).map(|(_, s)| s);
        let offset = screen.map_or(0, |s| s.offset);
        let label = if offset > 0 { format!(" {} · {} ", t().peek, (t().peek_up)(offset)) } else { format!(" {} ", t().peek) };
        let col = c.put(top - 1, split + 2, end, &label, if offset > 0 { YELLOW } else { DIM }, Color::Background, 0);
        let keys = format!(" {} ", t().peek_keys);
        if col + width(&keys) + 1 < end {
            c.put(top - 1, end - 1 - width(&keys), end, &keys, DIM, Color::Background, 0);
        }
        for r in top..top + n {
            c.hit(r, x, end, Hit::Here);
        }
        let Some(screen) = screen else { return };
        let (w, scols) = (end - x, screen.cols as usize);
        for i in 0..n.min(screen.rows as usize) {
            for j in 0..w.min(scols) {
                let mut cell = screen.cells[i * scols + j].clone();
                cell.link = None;
                if cell.flags & flags::WIDE != 0 && j + 1 == w {
                    cell = Canvas::<Hit>::blank();
                }
                if screen.cursor.visible && (i, j) == (screen.cursor.row as usize, screen.cursor.col as usize) {
                    cell.flags ^= flags::INVERSE;
                }
                c.cells[(top + i) * cols + x + j] = cell;
            }
        }
    }

    fn draw(&self, cols: u16, rows: u16) -> Canvas<Hit> {
        let (cols, rows) = (cols.max(24) as usize, rows.max(8) as usize);
        let mut c = Canvas::new(cols, rows);
        let items = self.items();
        let selected = self.selected.min(items.len() - 1);
        // The frame: the list on the left, the chosen one's details on the right when it fits.
        let pane = cols >= 72;
        let split = if pane { self.split_at(cols) } else { cols - 1 };
        let bottom = rows - 2;
        let line = |n: usize| "─".repeat(n);
        let count = (t().count)(self.sessions.len());
        c.put(0, 0, cols, &format!("╭{}╮", line(cols - 2)), DIM, Color::Background, 0);
        // The pages as tabs on the frame's top.
        let mut col = 2;
        for (tab, name) in [(Tab::Sessions, t().tab_sessions), (Tab::Settings, t().tab_settings)] {
            let start = col;
            col = if tab == self.tab {
                c.put(0, col, cols, name, Color::Background, ACCENT, flags::BOLD)
            } else {
                c.put(0, col, cols, name, DIM, Color::Background, 0)
            };
            c.hit(0, start, col, Hit::Tab(tab));
            col += 1;
        }
        if self.tab == Tab::Sessions {
            c.put(0, cols - 2 - width(&count), cols, &count, DIM, Color::Background, 0);
        }
        for r in 1..bottom {
            c.put(r, 0, cols, "│", DIM, Color::Background, 0);
            c.put(r, cols - 1, cols, "│", DIM, Color::Background, 0);
        }
        c.put(bottom, 0, cols, &format!("╰{}╯", line(cols - 2)), DIM, Color::Background, 0);
        if self.tab == Tab::Settings
            && let Some(page) = &self.settings
        {
            page.draw(&mut c, 3);
            return c;
        }
        let middle = if pane { format!("├{}┬{}┤", line(split - 1), line(cols - split - 2)) } else { format!("├{}┤", line(cols - 2)) };
        c.put(2, 0, cols, &middle, DIM, Color::Background, 0);
        if pane {
            c.put(bottom, split, cols, "┴", DIM, Color::Background, 0);
            for r in 3..bottom {
                c.put(r, split, cols, "│", DIM, Color::Background, 0);
            }
        }
        // The search line, or the new name being typed.
        match &self.renaming {
            Some((from, text)) => {
                let col = c.put(1, 2, cols - 1, t().new_name, YELLOW, Color::Background, flags::BOLD);
                let col = c.put(1, col, cols - 1, text, Color::Foreground, Color::Background, 0);
                c.put(1, col + 2, cols - 1, &(t().rename_hint)(from), DIM, Color::Background, 0);
            }
            None => {
                let col = c.put(1, 2, cols - 1, t().search, ACCENT, Color::Background, flags::BOLD);
                let col = c.put(1, col, cols - 1, &self.query, Color::Foreground, Color::Background, 0);
                let does = format!("Enter → {}", self.enter_does());
                let right = cols.saturating_sub(2 + width(&does));
                if self.query.is_empty() && col + 2 + width(t().search_hint) < right {
                    c.put(1, col + 1, right, t().search_hint, DIM, Color::Background, 0);
                }
                if right > col + 2 {
                    c.put(1, right, cols - 1, &does, DIM, Color::Background, 0);
                }
            }
        }
        if let Some(error) = &self.line_error {
            let said = format!("⚠ {error}");
            let at = cols.saturating_sub(2 + width(&said)).max(2 + width(editing_now(self)) + 12);
            c.fill(1, at.saturating_sub(1), cols - 1, Color::Background);
            c.put(1, at, cols - 1, &said, RED, Color::Background, flags::BOLD);
        }
        if self.confirm_all {
            let n = self.others().len();
            let what = if self.current.is_some() { (t().end_others)(n) } else { (t().end_all)(n) };
            c.fill(1, 1, cols - 1, RED);
            c.put(1, 2, cols - 1, &fit(&format!("{what}{}", t().end_others_hint), cols - 4), Color::Background, RED, flags::BOLD);
        }
        if let Some(error) = &self.error {
            c.fill(1, 1, cols - 1, RED);
            c.put(1, 2, cols - 1, &fit(&format!("{error}{}", t().any_key), cols - 4), Color::Background, RED, flags::BOLD);
        }
        // The list, two rows an item, scrolled to keep the chosen one in sight.
        let (top, left_end) = (3, split);
        let room = (bottom - top) / 2;
        let first = selected.saturating_sub(room.saturating_sub(1));
        for (k, &item) in items.iter().enumerate().skip(first).take(room) {
            let r = top + 2 * (k - first);
            let chosen = k == selected;
            let bg = if chosen { SURFACE } else { Color::Background };
            c.fill(r, 1, left_end, bg);
            c.fill(r + 1, 1, left_end, bg);
            if chosen {
                c.put(r, 1, left_end, "▌", ACCENT, bg, 0);
                c.put(r + 1, 1, left_end, "▌", ACCENT, bg, 0);
            }
            match item {
                Item::Session(i) => {
                    let s = &self.sessions[i];
                    let here = self.current.as_ref() == Some(&s.name);
                    let (dot, colour) = match (s.ended, here, s.attached) {
                        (Some(_), ..) => ("✕", RED),
                        (None, true, _) => ("●", GREEN),
                        (None, false, 0) => ("○", Color::Foreground),
                        (None, false, _) => ("●", YELLOW),
                    };
                    c.put(r, 3, left_end, dot, colour, bg, 0);
                    let when = ago(s.active_ms);
                    let name_end = left_end.saturating_sub(width(&when) + 2);
                    let fg = if s.ended.is_some() { DIM } else { Color::Foreground };
                    let name = fit(&s.name, name_end.saturating_sub(6));
                    let marks = fuzzy(&self.query_chars(), &s.name).map(|(_, m)| m).unwrap_or_default();
                    let mut col = 5;
                    for (k, ch) in name.chars().enumerate() {
                        let (fg, f) = match (marks.contains(&k), chosen) {
                            (true, _) => (YELLOW, flags::BOLD | flags::UNDERLINE),
                            (false, true) => (ACCENT, flags::BOLD),
                            (false, false) => (fg, 0),
                        };
                        col = c.put(r, col, name_end, &ch.to_string(), fg, bg, f);
                    }
                    c.put(r, left_end - 1 - width(&when), left_end, &when, DIM, bg, 0);
                    let under = match (here, s.title.is_empty()) {
                        (true, true) => t().this_window.to_owned(),
                        (true, false) => format!("{} · {}", t().this_window, s.title),
                        (false, _) => s.title.clone(),
                    };
                    c.put(r + 1, 5, left_end - 1, &fit(&under, left_end.saturating_sub(7)), DIM, bg, 0);
                }
                Item::New => {
                    let words = if self.query.trim().is_empty() { t().new_session.to_owned() } else { (t().new_session_named)(self.query.trim()) };
                    c.put(r, 3, left_end, "＋", ACCENT, bg, 0);
                    c.put(
                        r,
                        6,
                        left_end - 1,
                        &fit(&words, left_end.saturating_sub(8)),
                        if chosen { ACCENT } else { Color::Foreground },
                        bg,
                        if chosen { flags::BOLD } else { 0 },
                    );
                    c.put(r + 1, 6, left_end - 1, t().enter_to_make, DIM, bg, 0);
                }
            }
            c.hit(r, 1, left_end, Hit::Item(k));
            c.hit(r + 1, 1, left_end, Hit::Item(k));
        }
        if first > 0 {
            let more = format!(" ↑ +{first} ");
            c.put(top - 1, left_end.saturating_sub(width(&more) + 1), left_end, &more, DIM, Color::Background, 0);
        }
        let below = items.len().saturating_sub(first + room);
        if below > 0 {
            let more = format!(" ↓ +{below} ");
            c.put(bottom, left_end.saturating_sub(width(&more) + 1), left_end, &more, DIM, Color::Background, 0);
        }
        // The chosen one's details and buttons.
        if pane {
            let (x, end) = (split + 2, cols - 2);
            let mut r = top;
            match items[selected] {
                Item::Session(i) => {
                    let s = &self.sessions[i];
                    let here = self.current.as_ref() == Some(&s.name);
                    c.put(r, x, end, &fit(&s.name, end - x), ACCENT, Color::Background, flags::BOLD);
                    r += 1;
                    let (state, colour) = match (s.ended, here, s.attached) {
                        (Some(Some(code)), ..) => ((t().ended_code)(code), RED),
                        (Some(None), ..) => (t().ended.to_owned(), RED),
                        (None, true, _) => (t().attached_here.to_owned(), GREEN),
                        (None, false, 0) => (t().detached.to_owned(), Color::Foreground),
                        (None, false, n) => ((t().attached_other)(n), YELLOW),
                    };
                    let col = c.put(r, x, end, &state, colour, Color::Background, 0);
                    c.put(r, col, end, &format!(" · {}", ago(s.active_ms)), DIM, Color::Background, 0);
                    r += 1;
                    if !s.title.is_empty() {
                        c.put(r, x, end, &fit(&s.title, end - x), DIM, Color::Background, 0);
                    }
                    r += 2;
                    let buttons = self.buttons(s);
                    let (at, _) = Self::flow(&buttons, r, x, end);
                    for ((key, words, colour, what), (r, col)) in buttons.into_iter().zip(at) {
                        if r + 1 >= bottom {
                            break;
                        }
                        c.ribbon(r, col, end, key, words, colour, Some(what));
                    }
                    if let Some(area) = self.peek_area(cols as u16, rows as u16) {
                        self.draw_peek(&mut c, area, split, &s.name);
                    }
                }
                Item::New => {
                    c.put(r, x, end, t().new_session, ACCENT, Color::Background, flags::BOLD);
                    r += 1;
                    let name = if self.query.trim().is_empty() { t().name_by_number.to_owned() } else { (t().name_is)(self.query.trim()) };
                    c.put(r, x, end, &name, DIM, Color::Background, 0);
                    r += 3;
                    c.ribbon(r, x, end, "Enter", t().make, ACCENT, Some(Hit::New));
                }
            }
        }
        // The keys, as ribbons along the bottom: with their words when they fit, else the keys
        // alone.
        let back = if self.current.is_some() { t().back } else { t().close };
        let keys = [
            ("↑↓", t().choose, None),
            ("Enter", t().this_window, Some(Hit::Here)),
            ("⇧Enter", t().new_window, Some(Hit::Open)),
            ("Tab", t().fill, None),
            ("^Tab", t().settings, Some(Hit::Tab(Tab::Settings))),
            ("^N", t().new_short, Some(Hit::New)),
            ("^R", t().name_short, Some(Hit::Rename)),
            ("^X", t().end, Some(Hit::End)),
            ("^D", t().all_short, Some(Hit::EndOthers)),
            ("Esc", back, Some(Hit::Back)),
        ];
        // All with their words; else without the two the screen tells otherwise; else keys alone.
        let wide = |list: &mut dyn Iterator<Item = &(&str, &str, Option<Hit>)>| list.map(|(k, w, _)| width(k) + width(w) + 5).sum::<usize>();
        let spare = |k: &str| k == "↑↓" || k == "Tab" || k == "^Tab" || k == "^D";
        let (skip, words_too) = if wide(&mut keys.iter()) <= cols {
            (false, true)
        } else if wide(&mut keys.iter().filter(|(k, ..)| !spare(k))) <= cols {
            (true, true)
        } else {
            (true, false)
        };
        let mut col = 0;
        for (key, words, what) in keys {
            if skip && spare(key) {
                continue;
            }
            let words = if words_too { words } else { "" };
            let w = width(key) + width(words) + 5;
            if col + w > cols {
                break;
            }
            col = if words.is_empty() { c.key_ribbon(rows - 1, col, cols, key, what) } else { c.ribbon(rows - 1, col, cols, key, words, DIM, what) };
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(name: &str, attached: u32, ended: Option<Option<i32>>) -> SessionInfo {
        SessionInfo { name: name.into(), title: format!("{name}'s title"), attached, ended, active_ms: 0 }
    }

    fn key(p: &mut Picker, sym: Keysym, text: Option<&str>, ctrl: bool, shift: bool) -> Option<Choice> {
        let event = Key { keysym: sym, utf8: text.map(str::to_owned) };
        p.key(&event, &Modifiers { ctrl, shift, ..Default::default() })
    }

    fn picker() -> Picker {
        let mut p = Picker::over("main");
        p.set_sessions(vec![session("old", 0, Some(Some(0))), session("main", 1, None), session("build", 0, None)]);
        p
    }

    /// The (row, col) of the first cell of `text` on the drawn list.
    fn find(p: &Picker, text: &str) -> (usize, usize) {
        let s = p.screen(100, 30);
        let lines = s.text();
        let row = lines.iter().position(|l| l.contains(text)).unwrap_or_else(|| panic!("no {text:?} in {lines:#?}"));
        (row, width(&lines[row][..lines[row].find(text).unwrap()]))
    }

    #[test]
    fn the_session_shown_comes_first_chosen_and_typing_searches() {
        let mut p = picker();
        let text = p.screen(100, 30).text().join("\n");
        assert!(text.contains("이 창에 붙어 있음") && text.contains("╭─ 세션 ─ 설정"), "{text}");
        assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, false), Some(Choice::Attach("main".into())));
        key(&mut p, Keysym::b, Some("b"), false, false);
        key(&mut p, Keysym::u, Some("u"), false, false);
        assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, true), Some(Choice::Open("build".into())), "found, in a new window");
        key(&mut p, Keysym::z, Some("z"), false, false);
        assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, false), Some(Choice::New(Some("buz".into()))), "nothing found: a new one of that name");
        assert_eq!(key(&mut p, Keysym::Escape, None, false, false), None, "Esc clears the search first");
        assert_eq!(key(&mut p, Keysym::Escape, None, false, false), Some(Choice::Close));
    }

    #[test]
    fn ending_is_asked_twice_and_renaming_edits_the_name() {
        let mut p = picker();
        assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None);
        assert!(p.screen(100, 30).text().join("\n").contains("정말? 한 번 더"));
        assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), Some(Choice::Kill("main".into())));
        key(&mut p, Keysym::r, Some("\u{12}"), true, false);
        key(&mut p, Keysym::BackSpace, None, false, false);
        key(&mut p, Keysym::X, Some("X"), false, false);
        assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, false), Some(Choice::Rename { from: "main".into(), to: "maiX".into() }));
        assert_eq!(key(&mut p, Keysym::n, Some("\u{e}"), true, false), Some(Choice::New(None)));
    }

    #[test]
    fn ending_all_the_others_is_asked_twice_and_any_other_key_calls_it_off() {
        let mut p = picker();
        assert_eq!(key(&mut p, Keysym::d, Some("\u{4}"), true, false), None);
        assert!(p.screen(100, 30).text().join("\n").contains("이 창 말고 세션 2개를 모두 끝낸다"));
        key(&mut p, Keysym::Down, None, false, false);
        assert_eq!(key(&mut p, Keysym::d, Some("\u{4}"), true, false), None, "asked again after Down");
        assert_eq!(key(&mut p, Keysym::d, Some("\u{4}"), true, false), Some(Choice::KillOthers(vec!["old".into(), "build".into()])));
    }

    #[test]
    fn a_tap_chooses_a_row_a_second_takes_it_up_and_the_buttons_do_what_they_say() {
        let mut p = picker();
        let (row, col) = find(&p, "build");
        assert_eq!(p.tap(row, col, 100, 30, false), None, "chosen");
        assert_eq!(p.tap(row + 1, col, 100, 30, false), Some(Choice::Attach("build".into())), "taken up");
        let (row, col) = find(&p, "새 창으로");
        assert_eq!(p.tap(row, col, 100, 30, false), Some(Choice::Open("build".into())));
        let (row, col) = find(&p, "끝내기 ");
        assert_eq!(p.tap(row, col, 100, 30, false), None);
        let (row, col) = find(&p, "정말?");
        assert_eq!(p.tap(row, col, 100, 30, false), Some(Choice::Kill("build".into())));
        let (row, col) = find(&p, "돌아가기");
        assert_eq!(p.tap(row, col, 100, 30, false), Some(Choice::Close));
        let (row, col) = find(&p, "old");
        p.tap(row, col, 100, 30, false);
        assert_eq!(p.tap(row, col, 100, 30, false), None, "an ended one cannot be taken up");
        assert!(p.screen(100, 30).text().join("\n").contains("목록에서 지우기"));
    }

    #[test]
    fn a_narrow_window_has_no_details_and_long_lists_scroll() {
        let mut p = Picker::default();
        p.set_sessions((0..30).map(|i| session(&format!("s{i}"), 0, None)).collect());
        let narrow = p.screen(50, 12).text().join("\n");
        assert!(!narrow.contains("┬"), "{narrow}");
        for _ in 0..20 {
            key(&mut p, Keysym::Down, None, false, false);
        }
        let text = p.screen(50, 12).text().join("\n");
        assert!(text.contains("s20") && !text.contains("s1 ") && text.contains("↑ +"), "{text}");
    }

    #[test]
    fn fuzzy_finds_letters_apart_best_first_and_running_before_ended() {
        let mut p = Picker::default();
        p.set_sessions(vec![session("x-old", 0, Some(None)), session("claude-work", 0, None), session("cargo-build", 0, None), session("misc", 0, None)]);
        let names = |p: &Picker| {
            p.items()
                .iter()
                .filter_map(|i| match i {
                    Item::Session(s) => Some(p.sessions[*s].name.clone()),
                    Item::New => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&p), ["claude-work", "cargo-build", "misc", "x-old"], "running first, as made");
        for c in "cw".chars() {
            key(&mut p, Keysym::new(c as u32), Some(&c.to_string()), false, false);
        }
        assert_eq!(names(&p), ["claude-work"], "c…w, at words' starts");
        assert!(p.screen(100, 30).text()[1].contains("Enter → claude-work 보기"));
        key(&mut p, Keysym::BackSpace, None, false, false);
        assert_eq!(names(&p)[..2], ["claude-work", "cargo-build"]);
        key(&mut p, Keysym::Tab, Some("\t"), false, false);
        assert!(p.screen(100, 30).text()[1].contains("찾기 › claude-work"), "filled in");
        assert_eq!(fuzzy(&['b', 'd'], "cargo-build").map(|f| f.1), Some(vec![6, 10]));
        assert_eq!(fuzzy(&['z'], "cargo"), None);
    }

    #[test]
    fn a_refusal_shows_until_the_next_key_and_overflow_is_counted() {
        let mut p = Picker::default();
        p.set_sessions((0..30).map(|i| session(&format!("s{i}"), 0, None)).collect());
        p.error("the name \"s1\" is taken".into());
        assert!(p.screen(100, 30).text()[1].contains("is taken"));
        assert_eq!(key(&mut p, Keysym::Down, None, false, false), None);
        assert!(!p.screen(100, 30).text()[1].contains("is taken"));
        assert_eq!(p.selected, 0, "the key only put it away");
        let text = p.screen(100, 12).text().join("\n");
        assert!(text.contains("↓ +28"), "{text}");
        let narrow = p.screen(60, 12).text();
        assert!(narrow.last().unwrap().contains("Esc") && !narrow.last().unwrap().contains("고르기"), "keys alone: {narrow:?}");
    }

    #[test]
    fn a_name_refused_stays_as_typed_to_be_mended() {
        let mut p = picker();
        let typing = |p: &mut Picker, text: &str| {
            for c in text.chars() {
                key(p, Keysym::new(c as u32), Some(&c.to_string()), false, false);
            }
        };
        key(&mut p, Keysym::r, Some("\u{12}"), true, false);
        for _ in 0.."main".len() {
            key(&mut p, Keysym::BackSpace, None, false, false);
        }
        typing(&mut p, "build");
        assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, false), None, "taken, refused here");
        let line = p.screen(100, 30).text()[1].clone();
        assert!(line.contains("새 이름 › build") && line.contains("같은 이름"), "{line}");
        typing(&mut p, "2");
        assert!(!p.screen(100, 30).text()[1].contains("같은 이름"), "gone as it is mended");
        assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, false), Some(Choice::Rename { from: "main".into(), to: "build2".into() }));
        // The daemon refuses it after all: back as typed.
        p.error("the name \"build2\" is taken or empty".into());
        let line = p.screen(100, 30).text()[1].clone();
        assert!(line.contains("새 이름 › build2") && line.contains("is taken"), "{line}");
        key(&mut p, Keysym::Escape, None, false, false);
        // A new session of a name taken is refused beside the search, which stays.
        typing(&mut p, "old");
        assert_eq!(key(&mut p, Keysym::n, Some("\u{e}"), true, false), None);
        assert!(p.screen(100, 30).text()[1].contains("찾기 › old") && p.screen(100, 30).text()[1].contains("같은 이름"));
    }

    fn screen_of(lines: &[&str], offset: usize, history: usize) -> Screen {
        let cols = 120;
        let cells = lines
            .iter()
            .flat_map(|l| format!("{l:<cols$}").chars().map(|c| subline_terminal_proto::Cell { c, ..Canvas::<Hit>::blank() }).collect::<Vec<_>>())
            .collect();
        let cursor = Cursor { col: 2, row: lines.len() as u16 - 1, shape: CursorShape::Block, visible: offset == 0, blinking: false };
        Screen { cols: cols as u16, rows: lines.len() as u16, cells, cursor, modes: Modes::default(), offset, history, above: 0, links: vec![], scrolled: 0 }
    }

    #[test]
    fn the_chosen_sessions_screen_shows_beside_the_list_and_shift_looks_up_it() {
        let mut p = picker();
        let (name, offset, rows) = p.peek_wanted(100, 30).expect("room for it");
        assert_eq!((name.as_str(), offset), ("main", 0));
        assert!(rows >= 10, "most of the pane: {rows}");
        assert_eq!(p.peek_wanted(60, 30), None, "narrow: no pane");
        p.peeked("main".into(), Some(screen_of(&["line-1", "line-2", "$ ls"], 0, 40)));
        let text = p.screen(100, 30).text().join("\n");
        assert!(text.contains("line-2") && text.contains("$ ls") && text.contains("화면"), "{text}");
        key(&mut p, Keysym::Up, None, false, true);
        assert_eq!(p.peek_wanted(100, 30).unwrap().1, 1, "Shift+Up: a line up");
        key(&mut p, Keysym::Page_Up, None, false, true);
        assert_eq!(p.peek_wanted(100, 30).unwrap().1, 3, "Shift+PageUp: a page (of the rows shown) up");
        key(&mut p, Keysym::Home, None, false, true);
        assert_eq!(p.peek_wanted(100, 30).unwrap().1, 40, "Shift+Home: as far up as there is");
        p.peeked("main".into(), Some(screen_of(&["line-1", "line-2", "line-3"], 40, 40)));
        assert!(p.screen(100, 30).text().join("\n").contains("↑ 40줄 위"));
        p.scroll_peek(-2.5);
        assert_eq!(p.peek_wanted(100, 30).unwrap().1, 38, "the wheel, by whole lines");
        key(&mut p, Keysym::End, None, false, true);
        assert_eq!(p.peek_wanted(100, 30).unwrap().1, 0);
        key(&mut p, Keysym::Up, None, false, true);
        key(&mut p, Keysym::Down, None, false, false);
        assert_eq!(p.peek_wanted(100, 30), Some(("build".into(), 0, rows)), "another chosen: from its bottom");
        let (top, _, x, _) = p.peek_area(100, 30).unwrap();
        assert!(p.on_peek(top, x, 100, 30) && !p.on_peek(top - 1, x, 100, 30));
        assert_eq!(p.tap(top, x, 100, 30, false), Some(Choice::Attach("build".into())), "a press on the screen takes it up");
    }

    #[test]
    fn the_line_between_the_list_and_the_pane_moves_by_alt_and_by_dragging() {
        let mut p = picker();
        let line = |p: &Picker| p.screen(100, 30).text()[2].chars().position(|c| c == '┬').unwrap();
        assert_eq!(line(&p), 45);
        assert!(p.on_split(5, 45, 100, 30, 0) && !p.on_split(5, 44, 100, 30, 0) && p.on_split(5, 44, 100, 30, 1));
        let alt = |p: &mut Picker, sym| p.key(&Key { keysym: sym, utf8: None }, &Modifiers { alt: true, ..Default::default() });
        assert_eq!(alt(&mut p, Keysym::Right), Some(Choice::Split(47.5)));
        assert_eq!(line(&p), 48);
        assert_eq!(p.split_to(30.4, 100), 30.4);
        assert_eq!(line(&p), 30);
        assert_eq!(p.split_to(95.0, 100), 80.0, "kept from the side");
        assert_eq!(line(&p), 70, "and room left for the pane");
        assert_eq!(alt(&mut p, Keysym::_0), Some(Choice::Split(45.0)));
        assert_eq!(line(&p), 45);
        let (_, n, x, end) = p.peek_area(100, 30).unwrap();
        p.split_to(60.0, 100);
        let (_, n2, x2, end2) = p.peek_area(100, 30).unwrap();
        assert!(x2 == 61 && end2 == end && x == 46 && n2 <= n + 2, "the screen follows the line");
    }
}
