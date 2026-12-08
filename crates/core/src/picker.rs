//! The sessions to choose from, drawn in cells as a framed list in the manner of Zellij's
//! session manager: a search line, the sessions (two rows each, for fingers), the chosen one's
//! details with buttons, and the keys as ribbons along the bottom. It is the first screen when
//! there are sessions, and comes over the session shown (Ctrl+Shift+L), which stays attached
//! until another is chosen.
//!
//! Typing searches; the actions are Ctrl's (^N new, ^R rename, ^X twice ends) unless `[keys]`
//! says otherwise. A tap chooses a row and a tap on the chosen one takes it up; the buttons and
//! ribbons can be tapped.

use std::time::{SystemTime, UNIX_EPOCH};

use subline_terminal_proto::{Activity, Color, Cursor, CursorShape, Modes, Screen, SessionInfo, flags};

use crate::bindings::{Keymap, Local, Place};
use crate::keys::{self, Key, Keysym, Modifiers};
use crate::lang::t;
use crate::settings::{self, Settings};
use crate::tui::{self, ACCENT, Canvas, DIM, GREEN, RAISED, RED, SURFACE, YELLOW, fit, fit_title, fuzzy, width};

/// What a choice asks the window to do.
#[derive(Debug, PartialEq)]
pub(crate) enum Choice {
    New(Option<String>),
    /// This window shows it.
    Attach(String),
    /// A new window shows it.
    Open(String),
    /// A new pane of this window shows it.
    Beside(String),
    Kill(String),
    /// These sessions: every one but this window's, or those that ended.
    KillAll(Vec<String>),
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
    /// The window in these colours for now (a colour being changed), or in its own again.
    Colors(Option<crate::color_themes::Scheme>),
    /// The text in this family for now (empty: the system's), or (none) in the settings' again.
    Font(Option<String>),
    /// The settings over the window.
    Settings,
    /// The help page over the window.
    Help,
    /// The keys to the sidebar's search.
    Find,
}

#[derive(Default)]
pub(crate) struct Picker {
    pub(crate) sessions: Vec<SessionInfo>,
    /// The session this window shows, when the list is over it: the focused pane's.
    pub(crate) current: Option<String>,
    /// The sessions the window's other panes show, and those of them that rang or asked for
    /// a notification while another pane had the keys.
    pub(crate) shown: Vec<String>,
    pub(crate) alerted: Vec<String>,
    query: String,
    /// Into the sessions found.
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
    pub(crate) tab: Tab,
    settings: Option<Settings>,
    /// The help page's first row shown, and how far it could go when last drawn.
    help_top: usize,
    help_most: std::cell::Cell<usize>,
    help_room: std::cell::Cell<usize>,
    /// What the wheel turned short of a whole item.
    wheel: f64,
    /// The sidebar's first item shown, as the wheel left it; none: as the chosen one needs.
    side_top: Option<usize>,
    /// The first item the sidebar last showed, and whether it had the keys then: a press is
    /// on what was drawn.
    pub(crate) side_first: std::cell::Cell<usize>,
    /// How many items it had room for.
    side_room: std::cell::Cell<usize>,
    side_focused: std::cell::Cell<bool>,
    /// A session dragged to another place among the running ones.
    moving: Option<Moving>,
    /// The sessions marked in the sidebar, to end together, and their end asked once.
    marked: Vec<String>,
    confirm_marked: bool,
    /// The session a range marked with Shift starts from: the one pressed last without it;
    /// none, the session shown.
    anchor: Option<String>,
    /// The keys the sidebar shows, as the keymap has them.
    pub(crate) keys: SideKeys,
    /// How many of a session's last lines the sidebar shows under it.
    pub(crate) preview: usize,
    /// The sidebar shows a session in one row: its name and when it last wrote.
    pub(crate) simple: bool,
    /// The list's and the settings' own keys.
    keymap: Keymap,
    /// What the pointer is over, and whether it is held pressed: drawn lifted.
    pub(crate) lit: Option<(Hit, bool)>,
}

/// How a session in the sidebar is pressed: alone, to be shown; with Shift, marking all from
/// the one pressed or shown before to it; with Ctrl or Cmd, marking it beside those marked,
/// or taking its mark off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Press {
    Plain,
    Range,
    Toggle,
}

/// A session dragged in the sidebar: its name, the place among the running ones it would take,
/// and the sidebar's row it was last dragged over.
struct Moving {
    name: String,
    to: usize,
    row: Option<isize>,
}

/// The keys the sidebar shows: none when unbound.
#[derive(Default)]
pub(crate) struct SideKeys {
    pub(crate) new: Option<String>,
    pub(crate) find: Option<String>,
    pub(crate) help: Option<String>,
    pub(crate) settings: Option<String>,
}

impl SideKeys {
    pub(crate) fn of(keymap: &crate::bindings::Keymap) -> Self {
        use crate::bindings::Action;
        let key = |action| keymap.short_of(action);
        Self { new: key(Action::NewSession), find: key(Action::Sessions), help: key(Action::Help), settings: key(Action::OpenConfig) }
    }
}

/// What the list says along the pane's bottom: a refusal or a question, a name being typed and
/// why it cannot be, or its keys.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Say {
    Alarm(String),
    Typing { label: &'static str, text: String, why: Option<String> },
    Keys(String),
}

/// What a press on a cell does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Hit {
    Tab(Tab),
    Settings(settings::Hit),
    Item(usize),
    New,
    Find,
    ClearEnded,
    Simple,
}

impl From<settings::Hit> for Hit {
    fn from(h: settings::Hit) -> Self {
        Hit::Settings(h)
    }
}

/// The list's pages.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) enum Tab {
    #[default]
    Sessions,
    Settings,
    Help,
}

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
    /// The list over the session `current` shows, which comes first chosen.
    pub(crate) fn over(current: &str) -> Self {
        Self { current: Some(current.to_owned()), ..Self::default() }
    }

    /// The keys from now on, as the settings have them.
    pub(crate) fn set_keymap(&mut self, keymap: &Keymap) {
        self.keys = SideKeys::of(keymap);
        self.keymap = keymap.clone();
        if let Some(page) = &mut self.settings {
            page.keymap = keymap.clone();
        }
    }

    pub(crate) fn set_sessions(&mut self, sessions: Vec<SessionInfo>) {
        let mut chosen = self.chosen_name();
        // The one chosen ended or went: the one that comes into its place is chosen, not
        // wherever it went among the ended.
        let ran = |list: &[SessionInfo], name: &str| list.iter().any(|s| s.name == name && s.ended.is_none());
        let left = chosen.as_ref().is_some_and(|name| ran(&self.sessions, name) && !ran(&sessions, name)).then_some(self.selected);
        self.sessions = sessions;
        self.moving.take_if(|m| !ran(&self.sessions, &m.name));
        // The rename sent went through: the one chosen is the session by its new name, and so
        // is one marked.
        let renamed = self.sent_rename.clone().filter(|(_, to)| self.taken(to));
        if let Some((from, to)) = &renamed {
            self.sent_rename = None;
            for name in chosen.iter_mut().chain(&mut self.marked).chain(&mut self.anchor).filter(|name| *name == from) {
                name.clone_from(to);
            }
        }
        // Fewer marked than were asked about: they are asked about again.
        let marked = self.marked.len();
        self.marked.retain(|name| self.sessions.iter().any(|s| s.name == *name));
        if self.marked.len() < marked {
            self.confirm_marked = false;
        }
        let items = self.items();
        let first = match (chosen, std::mem::replace(&mut self.seeded, true)) {
            (Some(name), true) => Some(name),
            _ => self.current.clone().or_else(|| self.sessions.iter().find(|s| s.ended.is_none() && s.attached == 0).map(|s| s.name.clone())),
        };
        let running = items.iter().filter(|&&i| self.sessions[i].ended.is_none()).count();
        self.selected = match left.filter(|_| renamed.is_none() && running > 0) {
            Some(at) => at.min(running - 1),
            None => first.and_then(|name| items.iter().position(|&i| self.sessions[i].name == name)).unwrap_or(0).min(items.len().saturating_sub(1)),
        };
    }

    /// What a refused request said: a rename comes back as it was typed, to be mended; anything
    /// else is shown until the next key.
    pub(crate) fn error(&mut self, text: String) {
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
        tui::query(&self.query)
    }

    /// The sessions the search finds, best first; with no search, those running before those
    /// ended, each as they were made.
    fn items(&self) -> Vec<usize> {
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
        let mut items: Vec<usize> = found.into_iter().map(|(_, i)| i).collect();
        // The one dragged is shown where it would go.
        if let Some(m) = &self.moving
            && let Some(from) = items.iter().position(|&i| self.sessions[i].name == m.name)
        {
            let i = items.remove(from);
            let running = items.iter().filter(|&&i| self.sessions[i].ended.is_none()).count();
            items.insert(m.to.min(running), i);
        }
        items
    }

    /// What moves the running session `name` to be the `to`th of them: its id and the id of the
    /// one it then comes before, none when it is the last. None when it is there already.
    fn placed(&self, name: &str, to: usize) -> Option<(u64, Option<u64>)> {
        let mut running: Vec<&SessionInfo> = self.sessions.iter().filter(|s| s.ended.is_none()).collect();
        let at = running.iter().position(|s| s.name == name)?;
        let to = to.min(running.len() - 1);
        if to == at {
            return None;
        }
        let session = running.remove(at);
        running.insert(to, session);
        Some((session.id, running.get(to + 1).map(|next| next.id)))
    }

    /// The list in the order the daemon is asked for, until it tells it; the one chosen stays
    /// chosen.
    fn place(&mut self, (id, before): (u64, Option<u64>)) {
        let chosen = self.chosen_name();
        let Some(from) = self.sessions.iter().position(|s| s.id == id) else { return };
        let session = self.sessions.remove(from);
        let to = before.and_then(|b| self.sessions.iter().position(|s| s.id == b)).unwrap_or(self.sessions.len());
        self.sessions.insert(to, session);
        if let Some(k) = chosen.and_then(|name| self.items().iter().position(|&i| self.sessions[i].name == name)) {
            self.selected = k;
        }
    }

    /// The running session `name` moved `by` places down the running ones (less than 0: up),
    /// while nothing is searched for: what to ask the daemon, the list already so. None past
    /// either end.
    pub(crate) fn move_by(&mut self, name: &str, by: isize) -> Option<(u64, Option<u64>)> {
        if !self.query.is_empty() {
            return None;
        }
        let at = self.running().iter().position(|n| n == name)?;
        let moved = self.placed(name, at.checked_add_signed(by)?)?;
        self.place(moved);
        Some(moved)
    }

    /// The running session `name` is dragged from its place; false while the list is searched
    /// or when it is not running.
    pub(crate) fn move_start(&mut self, name: &str) -> bool {
        let at = self.running().iter().position(|n| n == name).filter(|_| self.query.is_empty());
        self.moving = at.map(|to| Moving { name: name.to_owned(), to, row: None });
        self.moving.is_some()
    }

    /// The one dragged is over the sidebar's `row` (less than 0: above it): it takes the place
    /// of the item there. Past the items shown, the list turns one item that way for each row
    /// the pointer goes on.
    pub(crate) fn move_over(&mut self, row: isize) {
        let running = self.running().len() as isize;
        let (each, first, room) = (self.item_rows() as isize, self.side_first.get() as isize, self.side_room.get() as isize);
        let Some(m) = self.moving.as_mut().filter(|m| m.row != Some(row)) else { return };
        m.row = Some(row);
        let to = (first + (row - (SEARCH_ROW as isize + 2)).div_euclid(each)).clamp(0, running - 1);
        m.to = to as usize;
        if to < first {
            self.side_top = Some(to as usize);
        } else if to >= first + room {
            self.side_top = Some((to + 1 - room) as usize);
        }
    }

    /// The one dragged let go: what to ask the daemon, the list already so. None when it is
    /// where it was.
    pub(crate) fn move_done(&mut self) -> Option<(u64, Option<u64>)> {
        let m = self.moving.take()?;
        let moved = self.placed(&m.name, m.to)?;
        self.place(moved);
        Some(moved)
    }

    /// The one dragged goes back where it was.
    pub(crate) fn move_cancel(&mut self) {
        self.moving = None;
    }

    #[cfg(test)]
    pub(crate) fn moving(&self) -> bool {
        self.moving.is_some()
    }

    /// The session chosen; none when the search finds none.
    fn chosen_session(&self) -> Option<&SessionInfo> {
        let items = self.items();
        items.get(self.selected.min(items.len().saturating_sub(1))).and_then(|&i| self.sessions.get(i))
    }

    pub(crate) fn chosen_name(&self) -> Option<String> {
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

    /// The chosen session taken up: here, in a new window (`Choice::Open`) or in a new pane
    /// (`Choice::Beside`). When the search finds none, a new session of the name searched for,
    /// here.
    fn take(&mut self, how: fn(String) -> Choice) -> Option<Choice> {
        self.confirm = None;
        match self.chosen_session().map(|s| (s.ended.is_some(), s.name.clone())) {
            None => self.new_session(),
            Some((true, _)) => None,
            Some((false, name)) => Some(how(name)),
        }
    }

    /// The end of the chosen session asked: the second ask ends it.
    pub(crate) fn end(&mut self) -> Option<Choice> {
        if !self.marked.is_empty() {
            if std::mem::take(&mut self.confirm_marked) {
                return Some(Choice::KillAll(std::mem::take(&mut self.marked)));
            }
            self.confirm_marked = true;
            return None;
        }
        let name = self.chosen_name()?;
        if self.confirm.as_ref() == Some(&name) {
            self.confirm = None;
            return Some(Choice::Kill(name));
        }
        self.confirm = Some(name);
        None
    }

    /// The sessions the window does not show.
    fn others(&self) -> Vec<String> {
        self.sessions.iter().filter(|s| self.current.as_ref() != Some(&s.name) && !self.shown.contains(&s.name)).map(|s| s.name.clone()).collect()
    }

    /// The end of every other session asked: the second ask ends them.
    fn end_others(&mut self) -> Option<Choice> {
        let others = self.others();
        if others.is_empty() {
            return None;
        }
        if std::mem::take(&mut self.confirm_all) {
            return Some(Choice::KillAll(others));
        }
        self.confirm_all = true;
        None
    }

    fn start_rename(&mut self) {
        if let Some(name) = self.chosen_name() {
            self.renaming = Some((name.clone(), name));
        }
    }

    /// The end of session `name` asked once, as the list's key on it does.
    pub(crate) fn ask_end(&mut self, name: &str) {
        if let Some(i) = self.items().iter().position(|&i| self.sessions[i].name == name) {
            self.selected = i;
            (self.confirm, self.confirm_all) = (Some(name.to_owned()), false);
        }
    }

    /// Starts renaming a session, as the list's key on it does.
    pub(crate) fn rename(&mut self, name: &str) {
        if let Some(i) = self.items().iter().position(|&i| self.sessions[i].name == name) {
            self.selected = i;
        }
        self.renaming = Some((name.to_owned(), name.to_owned()));
    }

    fn search(&mut self, text: &str) {
        self.query.push_str(text);
        self.searched();
    }

    /// What is searched for changed: the best found is chosen, and what was marked, asked or
    /// dragged among the sessions shown before is let go.
    fn searched(&mut self) {
        (self.selected, self.line_error, self.confirm, self.anchor, self.moving) = (0, None, None, None, None);
        self.unmark();
    }

    pub(crate) fn redrawn(&mut self, done: subline_terminal_proto::Redrawn) {
        if let Some(page) = &mut self.settings {
            page.redrawn = Some(done);
        }
    }

    /// Shows a page; the settings as the file has them now.
    pub(crate) fn show(&mut self, tab: Tab) {
        if tab == Tab::Settings {
            let mut page = Settings::load();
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

    /// A key on the help page: it scrolls, and Esc or the settings' key for the sessions
    /// leaves it.
    fn help_key(&mut self, event: &Key, m: &Modifiers) -> Option<Choice> {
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

    fn settings_done(done: Option<settings::Done>) -> Option<Choice> {
        Some(match done? {
            settings::Done::Written => Choice::Reload,
            settings::Done::Prompt => Choice::Prompt,
            settings::Done::Copy(text) => Choice::Copy(text),
            settings::Done::Preview(name) => Choice::Preview(name),
            settings::Done::Colors(scheme) => Choice::Colors(scheme),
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
            Hit::Simple => {
                self.simple = !self.simple;
                self.side_top = None;
                None
            }
            Hit::ClearEnded => Some(Choice::KillAll(self.ended())),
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

    /// What a press on cell (row, col) of the sidebar, `cols` × `rows`, would do.
    pub(crate) fn side_hit_at(&self, row: usize, col: usize, cols: u16, rows: u16) -> Option<Hit> {
        self.side(cols, rows, self.side_focused.get()).at(row, col)
    }

    pub(crate) fn key(&mut self, event: &Key, m: &Modifiers) -> Option<Choice> {
        if self.tab == Tab::Help {
            return self.help_key(event, m);
        }
        if self.tab == Tab::Settings
            && let Some(page) = &mut self.settings
        {
            if !page.recording() && self.keymap.local(Place::Settings, event.keysym, m) == Some(Local::SettingsSessions) {
                self.show(Tab::Sessions);
                return None;
            }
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
                    if let Some(t) = keys::line_text(event, m) {
                        text.push_str(t);
                        self.line_error = None;
                    }
                }
            }
            return None;
        }
        let last = self.items().len().saturating_sub(1);
        let sym = event.keysym;
        let local = self.keymap.local(Place::List, sym, m);
        // A modifier pressed on the way to the key asked again calls nothing off.
        if local != Some(Local::ListEnd) && !sym.is_modifier_key() {
            self.confirm = None;
            self.confirm_marked = false;
        }
        if local != Some(Local::ListEndOthers) && !sym.is_modifier_key() {
            self.confirm_all = false;
        }
        match local {
            Some(Local::ListNew) => return self.new_session(),
            Some(Local::ListRename) => {
                self.start_rename();
                return None;
            }
            Some(Local::ListEnd) => return self.end(),
            Some(Local::ListEndOthers) => return self.end_others(),
            Some(Local::ListOpenWindow) => return self.take(Choice::Open),
            Some(Local::ListOpenBeside) => return self.take(Choice::Beside),
            _ => {}
        }
        match sym {
            // With Shift the arrows mark from where they began to where they come.
            Keysym::Home | Keysym::End if !self.query.is_empty() => {}
            Keysym::Up | Keysym::Down | Keysym::Page_Up | Keysym::Page_Down | Keysym::Home | Keysym::End => {
                let from = self.chosen_name();
                self.selected = match sym {
                    Keysym::Up => self.selected.saturating_sub(1),
                    Keysym::Down => (self.selected + 1).min(last),
                    Keysym::Page_Up => self.selected.saturating_sub(crate::tui::page_of(self.side_room.get())),
                    Keysym::Page_Down => (self.selected + crate::tui::page_of(self.side_room.get())).min(last),
                    Keysym::Home => 0,
                    _ => last,
                };
                if !m.shift {
                    self.unmark();
                    self.anchor = None;
                } else if from.is_some() {
                    if self.marked.is_empty() {
                        self.anchor = from;
                    }
                    self.mark_to(self.selected);
                }
            }
            Keysym::Return | Keysym::KP_Enter => return self.take(Choice::Attach),
            Keysym::Escape if !self.query.is_empty() => {
                self.query.clear();
                self.searched();
            }
            Keysym::Escape if !self.marked.is_empty() => self.unmark(),
            Keysym::Escape => return Some(Choice::Close),
            Keysym::BackSpace => {
                if self.query.pop().is_some() {
                    self.searched();
                }
            }
            // The search filled in to the best found.
            Keysym::Tab => {
                if let Some(name) = self.items().first().map(|&i| self.sessions[i].name.clone()).filter(|name| *name != self.query) {
                    self.query = name;
                    self.searched();
                }
            }
            _ => {
                if let Some(t) = keys::search_text(event, m) {
                    self.search(t);
                }
            }
        }
        None
    }

    /// Typed text (an input method's commit): into the name being edited, or the search.
    pub(crate) fn typed(&mut self, text: &str) -> Option<Choice> {
        if self.tab == Tab::Help {
            return None;
        }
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
    pub(crate) fn previewing(&self) -> bool {
        self.tab == Tab::Settings && self.settings.as_ref().is_some_and(Settings::previewing)
    }

    #[cfg(test)]
    pub(crate) fn query(&self) -> &str {
        &self.query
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

    /// The chosen item the session this window shows, the search and what was being typed or
    /// asked put away: the sidebar as it is while the terminal has the keys.
    pub(crate) fn choose_current(&mut self) {
        (self.renaming, self.confirm, self.confirm_all, self.line_error) = (None, None, false, None);
        self.unmark();
        self.anchor = None;
        self.query.clear();
        let items = self.items();
        if let Some(i) = items.iter().position(|&i| self.current.as_ref() == Some(&self.sessions[i].name)) {
            self.selected = i;
        }
    }

    /// The sessions marked in the sidebar.
    pub(crate) fn marked(&self) -> &[String] {
        &self.marked
    }

    pub(crate) fn unmark(&mut self) {
        self.marked.clear();
        self.confirm_marked = false;
    }

    /// Where marking starts from, when it is still on the list.
    fn anchor(&self) -> Option<String> {
        self.anchor.clone().or_else(|| self.current.clone()).filter(|name| self.taken(name))
    }

    /// Every item from where marking starts to item `to` marked, and no other.
    fn mark_to(&mut self, to: usize) {
        let items = self.items();
        let name = |k: usize| self.sessions[items[k]].name.clone();
        let from = self.anchor().and_then(|a| items.iter().position(|&i| self.sessions[i].name == a)).unwrap_or(to);
        self.anchor = Some(name(from));
        self.marked = (from.min(to)..=from.max(to)).map(name).collect();
        self.confirm_marked = false;
    }

    /// The item's mark put on or taken off; the first marked so takes with it the one marking
    /// starts from, the session shown.
    fn mark_one(&mut self, name: String) {
        if self.marked.is_empty()
            && let Some(first) = self.anchor().filter(|first| *first != name)
        {
            self.marked.push(first);
        }
        match self.marked.iter().position(|n| *n == name) {
            Some(at) => drop(self.marked.remove(at)),
            None => self.marked.push(name.clone()),
        }
        self.anchor = Some(name);
        self.confirm_marked = false;
    }

    /// The sessions running, in the list's order.
    pub(crate) fn running(&self) -> Vec<String> {
        self.sessions.iter().filter(|s| s.ended.is_none()).map(|s| s.name.clone()).collect()
    }

    /// The session that most wants looking at, from the one after `name` round the list: one
    /// that waits, else one finished or failed, else one that rang, else one with output not seen.
    pub(crate) fn waiting_after(&self, name: &str) -> Option<String> {
        let running: Vec<&SessionInfo> = self.sessions.iter().filter(|s| s.ended.is_none()).collect();
        let from = running.iter().position(|s| s.name == name).map_or(0, |i| i + 1);
        let wants = |s: &SessionInfo| match crate::activity::shown(s) {
            Some((Activity::Waiting, _)) => Some(0),
            Some((Activity::Done | Activity::Error, _)) => Some(1),
            _ if s.bell => Some(2),
            _ if s.unseen => Some(3),
            _ => None,
        };
        let round = running.iter().cycle().skip(from).take(running.len()).filter(|s| s.name != name);
        round.filter_map(|s| wants(s).map(|rank| (rank, s))).min_by_key(|(rank, _)| *rank).map(|(_, s)| s.name.clone())
    }

    /// The rows a session takes in the sidebar: its name alone, or its name, what it is
    /// doing, its last lines and the line under them.
    fn item_rows(&self) -> usize {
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

    /// The sessions whose program ended, as the list has them.
    pub(crate) fn ended(&self) -> Vec<String> {
        self.sessions.iter().filter(|s| s.ended.is_some()).map(|s| s.name.clone()).collect()
    }

    /// The session at cell (row, col) of the sidebar, `cols` × `rows`.
    pub(crate) fn side_session_at(&self, row: usize, col: usize, cols: u16, rows: u16) -> Option<&SessionInfo> {
        match self.side_hit_at(row, col, cols, rows)? {
            Hit::Item(k) => self.sessions.get(*self.items().get(k)?),
            _ => None,
        }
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

    fn side(&self, cols: u16, rows: u16, focused: bool) -> Canvas<Hit> {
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

    /// What the list says along the pane's bottom while it has the keys.
    pub(crate) fn say(&self) -> Say {
        if let Some(error) = &self.error {
            return Say::Alarm(error.clone());
        }
        if self.confirm.is_some() {
            return Say::Alarm(t().sure.into());
        }
        if self.confirm_marked {
            let hint = (t().end_others_hint)(&self.keymap.short_of_local(Local::ListEnd).unwrap_or_default());
            return Say::Alarm(format!("{}{hint}", (t().end_marked_sure)(self.marked.len())));
        }
        if self.confirm_all {
            let n = self.others().len();
            let what = if self.current.is_some() { (t().end_others)(n) } else { (t().end_all)(n) };
            return Say::Alarm(format!("{what}{}", (t().end_others_hint)(&self.keymap.short_of_local(Local::ListEndOthers).unwrap_or_default())));
        }
        if let Some((_, typed)) = &self.renaming {
            return Say::Typing { label: t().new_name, text: typed.clone(), why: self.line_error.clone() };
        }
        match &self.line_error {
            Some(why) => Say::Alarm(format!("⚠ {why}")),
            None => Say::Keys(self.side_keys()),
        }
    }

    /// The list's keys as its hint says them.
    pub(crate) fn side_keys(&self) -> String {
        let key = |local| self.keymap.short_of_local(local);
        let (new, name, end) = (key(Local::ListNew), key(Local::ListRename), key(Local::ListEnd));
        crate::lang::hints(&[(Some("Esc"), t().to_terminal), (new.as_deref(), t().side_new), (name.as_deref(), t().side_name), (end.as_deref(), t().side_end)])
    }

    fn draw(&self, cols: u16, rows: u16) -> Canvas<Hit> {
        let (cols, rows) = (cols.max(24) as usize, rows.max(8) as usize);
        let mut c = Canvas::new(cols, rows);
        let bottom = rows - 2;
        let line = |n: usize| "─".repeat(n);
        c.put(0, 0..cols, &format!("╭{}╮", line(cols - 2)), DIM, Color::Background, 0);
        // The pages as tabs on the frame's top.
        let mut col = 2;
        for (tab, name) in [(Tab::Sessions, t().tab_sessions), (Tab::Settings, t().tab_settings), (Tab::Help, t().tab_help)] {
            let start = col;
            col = if tab == self.tab {
                c.put(0, col..cols, name, Color::Background, ACCENT, flags::BOLD)
            } else {
                c.put(0, col..cols, name, DIM, Color::Background, 0)
            };
            c.hit(0, start..col, Hit::Tab(tab));
            col += 1;
        }
        for r in 1..bottom {
            c.put(r, 0..cols, "│", DIM, Color::Background, 0);
            c.put(r, cols - 1..cols, "│", DIM, Color::Background, 0);
        }
        c.put(bottom, 0..cols, &format!("╰{}╯", line(cols - 2)), DIM, Color::Background, 0);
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

/// The sidebar's rows under its title: the new session's button, then the search.
const NEW_ROW: usize = 1;
const SEARCH_ROW: usize = 2;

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

#[cfg(test)]
mod tests {
    use super::*;

    fn session(name: &str, attached: u32, ended: Option<Option<i32>>) -> SessionInfo {
        SessionInfo {
            name: name.into(),
            title: format!("{name}'s title"),
            attached,
            ended,
            active_ms: 0,
            used_ms: 0,
            unseen: false,
            bell: false,
            cwd: None,
            program: None,
            id: 0,
            status: None,
            notified_ms: 0,
            progress: None,
            beside: None,
            tail: Vec::new(),
        }
    }

    fn key(p: &mut Picker, sym: Keysym, text: Option<&str>, ctrl: bool, shift: bool) -> Option<Choice> {
        let event = Key { keysym: sym, utf8: text.map(str::to_owned) };
        p.key(&event, &Modifiers { ctrl, shift, ..Default::default() })
    }

    fn typing(p: &mut Picker, text: &str) {
        for c in text.chars() {
            key(p, Keysym::new(c as u32), Some(&c.to_string()), false, false);
        }
    }

    fn picker() -> Picker {
        let mut p = Picker::over("main");
        p.set_sessions(vec![session("old", 0, Some(Some(0))), session("main", 1, None), session("build", 0, None)]);
        p
    }

    fn side(p: &Picker) -> Vec<String> {
        p.side_screen(30, 20, true).text()
    }

    #[test]
    fn page_keys_go_a_screen_of_the_list() {
        let mut p = Picker::over("s00");
        p.set_sessions((0..40).map(|i| session(&format!("s{i:02}"), 0, None)).collect());
        let shown = |p: &Picker, rows: u16| {
            p.side_screen(30, rows, true);
            p.side_room.get()
        };
        for rows in [20, 40] {
            p.selected = 0;
            let room = shown(&p, rows);
            assert!(room > 2, "{room}");
            key(&mut p, Keysym::Page_Down, None, false, false);
            assert_eq!(p.selected, room - 1, "the last one seen is the first of the next screen ({rows} rows)");
            key(&mut p, Keysym::Page_Down, None, false, false);
            shown(&p, rows);
            key(&mut p, Keysym::Page_Up, None, false, false);
            assert_eq!(p.selected, room - 1, "and back");
        }
    }

    /// The (row, col) of the first cell of `text` on the list.
    fn find(p: &Picker, text: &str) -> (usize, usize) {
        let lines = side(p);
        let row = lines.iter().position(|l| l.contains(text)).unwrap_or_else(|| panic!("no {text:?} in {lines:#?}"));
        (row, width(&lines[row][..lines[row].find(text).unwrap()]))
    }

    #[test]
    fn the_session_shown_comes_first_chosen_and_typing_searches() {
        let mut p = picker();
        let text = side(&p).join("\n");
        assert!(text.contains("● main") && text.contains("✕ old") && text.contains("설정"), "{text}");
        assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, false), Some(Choice::Attach("main".into())));
        typing(&mut p, "bu");
        assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, true), Some(Choice::Open("build".into())), "found, in a new window");
        typing(&mut p, "z");
        assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, false), Some(Choice::New(Some("buz".into()))), "nothing found: a new one of that name");
        assert_eq!(key(&mut p, Keysym::Escape, None, false, false), None, "Esc clears the search first");
        assert_eq!(key(&mut p, Keysym::Escape, None, false, false), Some(Choice::Close));
    }

    #[test]
    fn ending_is_asked_twice_and_renaming_edits_the_name() {
        let mut p = picker();
        assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None);
        assert_eq!(p.say(), Say::Alarm("정말? 한 번 더".into()));
        assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), Some(Choice::Kill("main".into())));
        key(&mut p, Keysym::r, Some("\u{12}"), true, false);
        key(&mut p, Keysym::BackSpace, None, false, false);
        key(&mut p, Keysym::X, Some("X"), false, false);
        assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, false), Some(Choice::Rename { from: "main".into(), to: "maiX".into() }));
        assert_eq!(key(&mut p, Keysym::n, Some("\u{e}"), true, false), Some(Choice::New(None)));
    }

    #[test]
    fn the_lists_keys_are_the_keymaps_and_its_hint_says_them() {
        use crate::bindings::Combo;
        let mut p = picker();
        let mut keymap = Keymap::default();
        keymap.set_local(Local::ListEnd, vec![Combo::parse("Alt+K").unwrap()]);
        keymap.set_local(Local::ListRename, vec![]);
        p.set_keymap(&keymap);
        assert_eq!(p.side_keys(), "Esc 터미널로 · ^N 새로 · ⌥K 끝내기", "the one unbound left out");
        assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None);
        assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None, "Ctrl+X ends nothing now");
        assert_eq!(key(&mut p, Keysym::Delete, None, false, false), None);
        assert_eq!(p.say(), Say::Keys(p.side_keys()), "nor Delete");
        let alt = Modifiers { alt: true, ..Default::default() };
        let k = Key { keysym: Keysym::k, utf8: Some("k".into()) };
        assert_eq!(p.key(&k, &alt), None);
        p.key(&Key { keysym: Keysym::Alt_L, utf8: None }, &alt);
        assert_eq!(p.key(&k, &alt), Some(Choice::Kill("main".into())), "a modifier between calls nothing off");
        key(&mut p, Keysym::r, Some("\u{12}"), true, false);
        assert_eq!(p.say(), Say::Keys(p.side_keys()), "renaming has no key");
    }

    #[test]
    fn an_end_asked_from_outside_is_ended_by_the_lists_key() {
        let mut p = picker();
        p.ask_end("build");
        assert_eq!(p.say(), Say::Alarm("정말? 한 번 더".into()));
        assert_eq!(p.end(), Some(Choice::Kill("build".into())));
        p.ask_end("build");
        key(&mut p, Keysym::Down, None, false, false);
        assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None, "another key called it off");
    }

    #[test]
    fn ending_all_the_others_is_asked_twice_and_any_other_key_calls_it_off() {
        let mut p = picker();
        assert_eq!(key(&mut p, Keysym::d, Some("\u{4}"), true, false), None);
        assert!(matches!(p.say(), Say::Alarm(a) if a.contains("세션 2개")), "{:?}", p.say());
        key(&mut p, Keysym::Down, None, false, false);
        assert_eq!(key(&mut p, Keysym::d, Some("\u{4}"), true, false), None, "asked again after Down");
        assert_eq!(key(&mut p, Keysym::d, Some("\u{4}"), true, false), Some(Choice::KillAll(vec!["old".into(), "build".into()])));
    }

    #[test]
    fn the_sessions_other_panes_show_are_marked_and_not_ended_with_the_others() {
        let mut p = picker();
        p.shown = vec!["build".into()];
        let rows = side(&p);
        let row = |name: &str| rows.iter().find(|l| l.contains(&format!("● {name}")) || l.contains(&format!("✕ {name}"))).unwrap().clone();
        assert!(row("main").starts_with('▌') && row("build").starts_with('▌'), "{rows:#?}");
        assert!(!row("old").starts_with('▌'));
        key(&mut p, Keysym::d, Some("\u{4}"), true, false);
        assert_eq!(key(&mut p, Keysym::d, Some("\u{4}"), true, false), Some(Choice::KillAll(vec!["old".into()])), "the one shown beside kept");
    }

    #[test]
    fn ctrl_enter_opens_the_chosen_session_beside() {
        let mut p = picker();
        typing(&mut p, "bu");
        assert_eq!(key(&mut p, Keysym::Return, Some("\r"), true, false), Some(Choice::Beside("build".into())));
    }

    #[test]
    fn the_sidebars_buttons_have_the_keymaps_keys_and_the_count_follows_the_title() {
        let mut p = picker();
        let mut keymap = crate::bindings::Keymap::default();
        keymap.set(crate::bindings::Action::NewSession, vec![]);
        p.set_keymap(&keymap);
        let lines = p.side_screen(30, 20, false).text();
        assert!(lines[0].starts_with(" 세션 · 3"), "{:?}", lines[0]);
        let button = |row: usize| lines[row].trim_end().trim_end_matches('│').trim().to_owned();
        assert_eq!(button(1).trim_matches(['\u{e0b6}', '\u{e0b4}']).trim(), "+ 새 세션", "the unbound one without a key");
        let key = if cfg!(target_os = "macos") { "⌘L" } else { "^⇧L" };
        assert!(button(2).starts_with("\u{e0b6}찾기 ") && button(2).ends_with(&format!("{key}\u{e0b4}")), "{:?}", lines[2]);
        assert!(!lines.join("\n").contains("숨기기"), "the topbar's button hides the sidebar");
        assert_eq!(p.side_tap(1, 2, 30, 20, Press::Plain), Some(Choice::New(None)));
        assert_eq!(p.side_tap(2, 2, 30, 20, Press::Plain), Some(Choice::Find));
        assert_eq!(p.side_tap(2, 27, 30, 20, Press::Plain), Some(Choice::Find), "the whole row is the button");
        let narrow = p.side_screen(10, 20, false).text();
        assert!(narrow[2].contains("찾기") && !narrow[2].contains(key), "narrow: the key goes: {:?}", narrow[2]);
        p.side_screen(30, 20, true);
        assert_ne!(p.side_tap(2, 2, 30, 20, Press::Plain), Some(Choice::Find), "with the keys the line is the search's");
    }

    #[test]
    fn the_new_sessions_button_takes_the_name_searched_for_and_says_the_key_that_does_it() {
        let mut p = picker();
        assert!(side(&p)[1].contains("+ 새 세션") && side(&p)[1].contains("^N"), "with the keys, the list's key: {:?}", side(&p)[1]);
        typing(&mut p, "bu");
        assert!(side(&p)[1].contains("+ 새 세션 \"bu\""), "{:?}", side(&p)[1]);
        assert_eq!(p.side_tap(1, 3, 30, 20, Press::Plain), Some(Choice::New(Some("bu".into()))));
        typing(&mut p, "z");
        let lines = side(&p);
        assert!(lines[1].contains('⏎'), "nothing found: Enter starts it: {:?}", lines[1]);
        assert!(lines[4].contains("없음"), "{:?}", lines[4]);
        assert_eq!(p.side_session_at(4, 2, 30, 20), None);
        assert_eq!(key(&mut p, Keysym::Down, None, false, false), None, "nothing to choose");
        assert_eq!(key(&mut p, Keysym::Tab, Some("\t"), false, false), None, "nor to fill in");
        assert_eq!(p.query(), "buz");
        p.scroll_side(3.0);
        side(&p);
    }

    #[test]
    fn a_session_shows_its_last_lines_under_it_and_its_title_for_a_name_that_is_a_number() {
        let mut p = picker();
        let build = SessionInfo { tail: vec!["a".into(), "Compiling x".into(), "Finished dev".into()], ..session("build", 0, None) };
        let three = SessionInfo { cwd: Some("/srv/www".into()), ..session("3", 0, None) };
        let bare = SessionInfo { title: String::new(), ..session("4", 0, None) };
        p.set_sessions(vec![session("main", 1, None), build, three, bare]);
        let tall = |p: &Picker| p.side_screen(30, 40, true).text();
        let row = |p: &Picker, text: &str| tall(p).iter().position(|l| l.contains(text)).unwrap_or_else(|| panic!("no {text:?} in {:#?}", tall(p)));
        let at = row(&p, "○ build");
        assert!(
            tall(&p)[at + 2].starts_with("────") && tall(&p)[at + 3].contains("○ 3"),
            "no lines asked for: two rows and a line under them: {:#?}",
            tall(&p)
        );
        p.preview = 2;
        let lines = tall(&p);
        let at = row(&p, "○ build");
        assert!(lines[at + 2].contains("▏Compiling x") && lines[at + 3].contains("▏Finished dev"), "the last two: {lines:#?}");
        assert_eq!(p.side_session_at(at + 3, 3, 30, 40).map(|s| s.name.as_str()), Some("build"), "its rows are the session's");
        assert_eq!(p.side_tap(at + 4, 3, 30, 40, Press::Plain), None, "the line between two sessions is neither's");
        assert_eq!(p.side_tap(at + 3, 3, 30, 40, Press::Plain), Some(Choice::Attach("build".into())));
        let at = row(&p, "3's title");
        assert!(lines[at].contains("○ 3's title") && lines[at + 1].contains("/srv/www"), "the title, and the folder under it: {lines:#?}");
        assert!(lines[at + 5].contains("○ 4"), "no title to show: the number: {lines:#?}");
        typing(&mut p, "3");
        assert_eq!(p.chosen_name().as_deref(), Some("3"), "found by the number all the same");
    }

    #[test]
    fn simple_shows_each_session_in_a_row_and_its_button_switches_it() {
        let mut p = picker();
        p.preview = 2;
        let (top, col) = find(&p, "간단히");
        assert_eq!(top, 0);
        let (row, _) = find(&p, "● main");
        assert!(side(&p)[row + 4].starts_with("────"), "a line under each: {:#?}", side(&p));
        assert_eq!(p.side_tap(0, col, 30, 20, Press::Plain), None);
        assert!(p.simple);
        let lines = side(&p);
        assert!(lines[row].contains("● main") && lines[row + 1].contains("○ build") && lines[row + 2].contains("✕ old"), "a row each: {lines:#?}");
        assert!(!lines.join("\n").contains("main's title"));
        assert_eq!(p.side_tap(row + 1, 3, 30, 20, Press::Plain), Some(Choice::Attach("build".into())));
        p.side_tap(0, col, 30, 20, Press::Plain);
        assert!(!p.simple);
    }

    #[test]
    fn the_one_chosen_ending_or_going_leaves_the_next_chosen() {
        let names = ["a", "b", "c", "d"];
        let all = |ended: &str| names.iter().map(|n| session(n, 0, (*n == ended).then_some(None))).collect::<Vec<_>>();
        let mut p = Picker::default();
        p.set_sessions(all(""));
        key(&mut p, Keysym::Down, None, false, false);
        assert_eq!(p.chosen_name().as_deref(), Some("b"));
        p.set_sessions(all("b"));
        assert_eq!(p.chosen_name().as_deref(), Some("c"), "b ended and went under the running ones: the next");
        p.set_sessions(all("b"));
        assert_eq!(p.chosen_name().as_deref(), Some("c"), "and stays");
        key(&mut p, Keysym::Down, None, false, false);
        p.set_sessions(names[..3].iter().map(|n| session(n, 0, None)).collect());
        assert_eq!(p.chosen_name().as_deref(), Some("c"), "d, the last, went: the one before");
    }

    /// `main`, `build` and `more` running and `old` ended, their ids 1 to 4.
    fn numbered() -> Picker {
        let mut p = Picker::default();
        let list = [("main", None), ("build", None), ("old", Some(None)), ("more", None)];
        p.set_sessions(list.iter().zip(1..).map(|((name, ended), id)| SessionInfo { id, ..session(name, 0, *ended) }).collect());
        p
    }

    #[test]
    fn a_session_moves_a_place_among_the_running_ones_by_a_key() {
        let mut p = numbered();
        assert_eq!(p.move_by("build", -1), Some((2, Some(1))), "before main");
        assert_eq!(p.running(), ["build", "main", "more"], "the list is so before the daemon tells it");
        assert_eq!(p.move_by("build", -1), None, "the first stays");
        assert_eq!(p.move_by("main", 1), Some((1, None)), "over the ended one, to the end");
        assert_eq!(p.running(), ["build", "more", "main"]);
        assert_eq!(p.move_by("main", 1), None, "the last stays");
        assert_eq!(p.move_by("old", -1), None, "one ended does not move");
        key(&mut p, Keysym::Up, None, false, false);
        assert_eq!(p.chosen_name().as_deref(), Some("more"), "main was chosen, and stayed so as it moved");
        assert_eq!(p.move_by("more", 1), Some((4, None)));
        assert_eq!(p.chosen_name().as_deref(), Some("more"), "the one chosen goes with it");
        typing(&mut p, "m");
        assert_eq!(p.move_by("more", -1), None, "not among what a search found");
    }

    #[test]
    fn a_session_dragged_is_shown_where_it_would_go_and_let_go_stays() {
        let mut p = numbered();
        p.simple = true;
        let (top, _) = find(&p, "main");
        assert!(!p.move_start("old") && !p.moving(), "one ended is not dragged");
        assert!(p.move_start("main"));
        p.move_over(top as isize + 2);
        let lines = side(&p);
        assert!(lines[top].contains("build") && lines[top + 1].contains("more") && lines[top + 2].contains("main"), "{lines:#?}");
        assert!(lines[top + 3].contains("old"), "the ended stay under them: {lines:#?}");
        p.move_over(top as isize + 9);
        assert!(side(&p)[top + 2].contains("main"), "no further than the last running one");
        p.move_over(-3);
        assert!(side(&p)[top].contains("main"), "nor than the first");
        assert_eq!(p.move_done(), None, "let go where it was");
        assert!(p.move_start("main"));
        p.move_over(top as isize + 1);
        p.move_cancel();
        assert_eq!(p.running(), ["main", "build", "more"], "called off");
        assert!(p.move_start("more"));
        p.move_over(top as isize);
        assert_eq!(p.move_done(), Some((4, Some(1))));
        assert_eq!(p.running(), ["more", "main", "build"]);
        p.simple = false;
        assert!(p.move_start("more"));
        let each = p.item_rows() as isize;
        p.move_over(top as isize + each + each - 1);
        assert_eq!(p.move_done(), Some((4, Some(2))), "a session's rows are its place, the line under it too");
        assert!(p.move_start("build"));
        p.set_sessions(vec![SessionInfo { id: 1, ..session("main", 0, None) }]);
        assert!(!p.moving(), "the one dragged went");
    }

    #[test]
    fn shift_marks_a_range_and_ctrl_one_more_to_end_together() {
        let mut p = numbered();
        (p.simple, p.current) = (true, Some("main".into()));
        let (top, _) = find(&p, "main");
        let press = |p: &mut Picker, k: usize, how| p.side_tap(top + k, 3, 30, 20, how);
        assert_eq!(press(&mut p, 2, Press::Range), None, "marked, not shown");
        assert_eq!(p.marked(), ["main", "build", "more"], "from the one shown to the one pressed");
        assert_eq!(press(&mut p, 1, Press::Range), None);
        assert_eq!(p.marked(), ["main", "build"], "from the same one again");
        press(&mut p, 3, Press::Toggle);
        press(&mut p, 0, Press::Toggle);
        assert_eq!(p.marked(), ["build", "old"], "one more, and one less");
        let (lines, canvas) = (side(&p), p.side(30, 20, false));
        assert!(lines[top + 1].contains("✓ build") && lines[top + 3].contains("✓ old") && !lines[top].contains('✓'), "{lines:#?}");
        let shade = |row: usize| canvas.cells[row * canvas.cols + 5].bg;
        assert_eq!((shade(top), shade(top + 1), shade(top + 3)), (Color::Background, tui::PRESSED, tui::PRESSED), "and shaded");

        assert_eq!(press(&mut p, 1, Press::Plain), Some(Choice::Attach("build".into())));
        assert!(p.marked().is_empty(), "a press alone takes the marks off");
        press(&mut p, 3, Press::Range);
        assert_eq!(p.marked(), ["build", "more", "old"], "from the one pressed alone");
        assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None);
        assert!(matches!(p.say(), Say::Alarm(a) if a.contains("세션 3개")), "{:?}", p.say());
        assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), Some(Choice::KillAll(vec!["build".into(), "more".into(), "old".into()])));
        assert!(p.marked().is_empty());

        p.choose_current();
        press(&mut p, 2, Press::Toggle);
        assert_eq!(p.marked(), ["main", "more"], "the first marked takes the one shown with it");
        assert_eq!(key(&mut p, Keysym::Escape, None, false, false), None, "Esc takes the marks off first");
        assert!(p.marked().is_empty());
        key(&mut p, Keysym::Up, None, false, true);
        assert_eq!(p.marked(), ["build", "more"], "Shift and an arrow, from the one chosen");
        key(&mut p, Keysym::Up, None, false, true);
        assert_eq!(p.marked(), ["main", "build", "more"]);
        key(&mut p, Keysym::Down, None, false, false);
        assert!(p.marked().is_empty(), "an arrow alone takes them off");
        press(&mut p, 1, Press::Toggle);
        p.set_sessions(vec![SessionInfo { id: 1, ..session("main", 0, None) }]);
        assert_eq!(p.marked(), ["main"], "one that went is not marked");
    }

    #[test]
    fn what_is_marked_or_asked_does_not_outlast_a_search_or_another_mark() {
        let mut p = numbered();
        (p.simple, p.current) = (true, Some("main".into()));
        let (top, _) = find(&p, "main");
        p.side_tap(top + 2, 3, 30, 20, Press::Range);
        typing(&mut p, "ol");
        assert!(p.marked().is_empty(), "those marked are out of sight: not marked");
        assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None);
        assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), Some(Choice::Kill("old".into())), "the one found alone");
        key(&mut p, Keysym::Escape, None, false, false);

        key(&mut p, Keysym::Down, None, false, false);
        assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None, "build's end asked once");
        p.side_tap(top + 2, 3, 30, 20, Press::Toggle);
        assert!(matches!(p.say(), Say::Keys(_)), "a mark calls it off: {:?}", p.say());
        assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None, "and those marked are asked afresh");
        p.set_sessions(vec![SessionInfo { id: 3, ..session("old", 0, Some(None)) }]);
        assert!(matches!(p.say(), Say::Keys(_)), "none marked left, nothing asked: {:?}", p.say());
    }

    #[test]
    fn a_list_longer_than_its_room_shows_where_it_is_down_its_edge() {
        let mut p = Picker { simple: true, ..Default::default() };
        p.set_sessions((0..40).map(|n| session(&format!("s{n}"), 0, None)).collect());
        let thumb = |p: &Picker| side(p).iter().enumerate().filter(|(_, l)| l.ends_with('▐')).map(|(row, _)| row).collect::<Vec<_>>();
        let top = thumb(&p);
        assert!(!top.is_empty() && top[0] == find(&p, "s0").0, "at the top: {top:?}");
        p.scroll_side(500.0);
        let bottom = thumb(&p);
        assert!(bottom[0] > top[0] && side(&p).iter().any(|l| l.contains("s39")), "at the end: {bottom:?}");
        p.scroll_side(-1.0);
        assert!(!side(&p).iter().any(|l| l.contains("s39")), "a notch back from the end goes back");
        p.set_sessions(vec![session("one", 0, None)]);
        assert!(thumb(&p).is_empty(), "none when all are shown");
    }

    #[test]
    fn the_time_is_short_and_in_a_badge() {
        let mut p = picker();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
        p.set_sessions(vec![SessionInfo { active_ms: now - 600_000, ..session("main", 1, None) }, SessionInfo { active_ms: now, ..session("b", 0, None) }]);
        let lines = side(&p);
        assert!(lines.iter().any(|l| l.contains("\u{e0b6}10분\u{e0b4}")) && lines.iter().any(|l| l.contains("\u{e0b6}방금\u{e0b4}")), "{lines:#?}");
    }

    #[test]
    fn the_help_page_scrolls_and_esc_leaves_it() {
        let mut p = picker();
        let (row, col) = find(&p, "? 도움말");
        assert_eq!(row, 18, "over the settings");
        assert_eq!(p.side_tap(row, col, 30, 20, Press::Plain), Some(Choice::Help));
        p.show(Tab::Help);
        let page = p.screen(80, 12);
        assert!(page.text()[0].contains(" 도움말 ") && !page.cursor.visible, "{:?}", page.text()[0]);
        let first = page.text()[3].clone();
        typing(&mut p, "x");
        assert_eq!(p.typed("y"), None);
        assert_eq!(p.query(), "", "nothing is typed into it");
        key(&mut p, Keysym::Down, None, false, false);
        assert_ne!(p.screen(80, 12).text()[3], first, "a row down");
        key(&mut p, Keysym::End, None, false, false);
        p.scroll(500.0);
        let end = p.screen(80, 12).text();
        p.scroll(-1.0);
        assert_ne!(p.screen(80, 12).text(), end, "held at the end, a row back from it");
        p.show(Tab::Settings);
        let settings = p.screen(80, 12).text();
        p.scroll(3.0);
        assert_ne!(p.screen(80, 12).text(), settings, "the settings' list turns too");
        p.show(Tab::Help);
        key(&mut p, Keysym::End, None, false, false);
        key(&mut p, Keysym::Home, None, false, false);
        assert_eq!(p.screen(80, 12).text()[3], first);
        assert_eq!(key(&mut p, Keysym::Escape, None, false, false), Some(Choice::Close));
        assert_eq!(key(&mut p, Keysym::Tab, Some("\t"), true, false), None);
        assert_eq!(p.tab, Tab::Sessions, "the settings' key for the sessions");
    }

    #[test]
    fn a_press_on_a_session_takes_it_up_and_the_settings_button_is_at_the_bottom() {
        let mut p = picker();
        let (row, col) = find(&p, "build");
        assert_eq!(p.side_tap(row, col, 30, 20, Press::Plain), Some(Choice::Attach("build".into())), "at once");
        let (row, col) = find(&p, "old");
        assert_eq!(p.side_tap(row, col, 30, 20, Press::Plain), None, "an ended one cannot be taken up");
        let (row, col) = find(&p, "⚙ 설정");
        assert_eq!(row, 19, "the bottom row");
        assert_eq!(p.side_tap(row, col, 30, 20, Press::Plain), Some(Choice::Settings));
        assert_eq!(p.side_tap(row, 27, 30, 20, Press::Plain), Some(Choice::Settings), "the whole row is the button");
        assert!(!side(&p)[19].contains("^⇧,"), "no key, none shown");
        p.keys.settings = Some("^⇧,".into());
        assert!(side(&p)[19].trim_end().ends_with("^⇧,\u{e0b4} │"), "{:?}", side(&p)[19]);
        assert!(side(&p)[3].ends_with("─┤"), "the line under the search meets the edge");
    }

    #[test]
    fn the_ended_sessions_go_at_once_by_a_button_beside_the_settings_or_above_them() {
        let mut p = picker();
        p.keys.settings = Some("^⇧,".into());
        let wide = p.side_screen(50, 20, true).text();
        assert!(wide[19].contains("⚙ 설정") && wide[19].contains("✕ 끝난 세션 정리 1"), "beside: {:?}", wide[19]);
        let at = width(&wide[19][..wide[19].find('✕').unwrap()]);
        assert_eq!(p.side_tap(19, at, 50, 20, Press::Plain), Some(Choice::KillAll(vec!["old".into()])));
        assert_eq!(p.side_tap(19, 2, 50, 20, Press::Plain), Some(Choice::Settings));
        let narrow = side(&p);
        assert!(narrow[17].contains("✕ 끝난 세션 정리 1") && narrow[18].contains("? 도움말") && narrow[19].contains("⚙ 설정"), "stacked: {narrow:#?}");
        assert!(narrow[19].trim_end().ends_with("^⇧,\u{e0b4} │"), "the settings keep their key: {:?}", narrow[19]);
        assert_eq!(p.side_tap(17, 3, 30, 20, Press::Plain), Some(Choice::KillAll(vec!["old".into()])));
        p.set_sessions(vec![session("main", 1, None)]);
        let none = side(&p);
        assert!(!none.join("\n").contains('✕'), "none ended, no button: {none:#?}");
        assert!(none[19].contains("⚙ 설정"));
    }

    #[test]
    fn a_sessions_second_row_says_what_it_is_doing_before_its_title() {
        let mut p = picker();
        let said = |state, note: &str| Some(subline_terminal_proto::Status { state, note: note.into(), since_ms: 0 });
        let mut build = session("build", 0, None);
        build.status = said(Activity::Waiting, "permission");
        p.set_sessions(vec![session("main", 1, None), build.clone()]);
        let (row, _) = find(&p, "build");
        assert!(side(&p)[row + 1].contains("? permission"), "{:?}", side(&p)[row + 1]);
        build.status = said(Activity::Done, "");
        p.set_sessions(vec![session("main", 1, None), build.clone()]);
        assert!(side(&p)[row + 1].contains("✓ build's title"), "no note, the title: {:?}", side(&p)[row + 1]);
        build.status = said(Activity::Idle, "edited a.rs");
        p.set_sessions(vec![session("main", 1, None), build]);
        assert!(side(&p)[row + 1].trim_start_matches(['│', ' ']).starts_with("build's title"), "idle shows nothing: {:?}", side(&p)[row + 1]);
    }

    #[test]
    fn the_session_that_waits_comes_before_one_finished_one_that_rang_and_one_unseen() {
        let mut p = picker();
        let said = |name: &str, state| SessionInfo {
            status: Some(subline_terminal_proto::Status { state, note: String::new(), since_ms: 0 }),
            ..session(name, 0, None)
        };
        let all = |more: Vec<SessionInfo>| [vec![session("main", 1, None)], more].concat();
        p.set_sessions(all(vec![session("a", 0, None), session("b", 0, None)]));
        assert_eq!(p.waiting_after("main"), None, "none wants looking at");
        p.set_sessions(all(vec![SessionInfo { unseen: true, ..session("a", 0, None) }, SessionInfo { bell: true, ..session("b", 0, None) }]));
        assert_eq!(p.waiting_after("main").as_deref(), Some("b"), "a bell before output");
        p.set_sessions(all(vec![
            said("a", Activity::Done),
            SessionInfo { bell: true, ..session("b", 0, None) },
            said("c", Activity::Waiting),
            said("d", Activity::Waiting),
        ]));
        assert_eq!(p.waiting_after("main").as_deref(), Some("c"));
        assert_eq!(p.waiting_after("c").as_deref(), Some("d"), "the next of them round the list");
        assert_eq!(p.waiting_after("d").as_deref(), Some("c"));
        p.set_sessions(all(vec![said("a", Activity::Busy), SessionInfo { ended: Some(Some(0)), bell: true, ..session("b", 0, None) }]));
        assert_eq!(p.waiting_after("main"), None, "not one at work nor one that ended");
    }

    #[test]
    fn a_session_in_the_sidebar_is_found_by_its_cell() {
        let p = picker();
        let (row, col) = find(&p, "build");
        assert_eq!(p.side_session_at(row, col, 30, 20).map(|s| s.name.as_str()), Some("build"));
        assert_eq!(p.side_session_at(row + 1, col, 30, 20).map(|s| s.name.as_str()), Some("build"), "its second row too");
        let (row, col) = find(&p, "새 세션");
        assert_eq!(p.side_session_at(row, col, 30, 20), None, "the button is no session");
        assert_eq!(p.side_session_at(0, 1, 30, 20), None);
    }

    #[test]
    fn a_long_list_follows_the_chosen_one_and_the_wheel_turns_it() {
        let mut p = Picker::default();
        p.set_sessions((0..30).map(|i| session(&format!("s{i}"), 0, None)).collect());
        for _ in 0..20 {
            key(&mut p, Keysym::Down, None, false, false);
        }
        let text = side(&p).join("\n");
        assert!(text.contains("s20") && !text.contains("s1 "), "{text}");
        p.side_follow();
        p.scroll_side(-200.0);
        let text = side(&p).join("\n");
        assert!(text.contains("s0 ") || text.contains("s0\n") || text.contains("○ s0"), "turned back to the top: {text}");
    }

    #[test]
    fn fuzzy_finds_letters_apart_best_first_and_running_before_ended() {
        let mut p = Picker::default();
        p.set_sessions(vec![session("x-old", 0, Some(None)), session("claude-work", 0, None), session("cargo-build", 0, None), session("misc", 0, None)]);
        let names = |p: &Picker| p.items().iter().map(|&i| p.sessions[i].name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&p), ["claude-work", "cargo-build", "misc", "x-old"], "running first, as made");
        assert_eq!(p.running(), ["claude-work", "cargo-build", "misc"]);
        typing(&mut p, "cw");
        assert_eq!(names(&p), ["claude-work"], "c…w, at words' starts");
        key(&mut p, Keysym::BackSpace, None, false, false);
        assert_eq!(names(&p)[..2], ["claude-work", "cargo-build"]);
        key(&mut p, Keysym::Tab, Some("\t"), false, false);
        assert_eq!(p.query(), "claude-work", "filled in");
        assert_eq!(fuzzy(&['b', 'd'], "cargo-build").map(|f| f.1), Some(vec![6, 10]));
        assert_eq!(fuzzy(&['z'], "cargo"), None);
        let q = |t: &str| tui::query(t);
        assert_eq!(fuzzy(&q("web 3000"), "3000 web").map(|f| f.1), Some(vec![0, 1, 2, 3, 5, 6, 7]), "words in any order");
        assert_eq!(fuzzy(&q("web zz"), "3000 web"), None, "every word");
        assert_eq!(fuzzy(&q("ab"), "a-x-ab").map(|f| f.1), Some(vec![4, 5]), "together, though later");
        let score = |query: &str, text: &str| fuzzy(&q(query), text).unwrap().0;
        assert!(score("build", "cargo-build") > score("build", "b-u-i-l-d"));
    }

    #[test]
    fn a_session_renamed_stays_chosen_by_its_new_name() {
        let mut p = picker();
        p.rename("build");
        typing(&mut p, "d");
        let choice = key(&mut p, Keysym::Return, None, false, false);
        assert_eq!(choice, Some(Choice::Rename { from: "build".into(), to: "buildd".into() }));
        p.set_sessions(vec![session("old", 0, Some(Some(0))), session("main", 1, None), session("buildd", 0, None)]);
        assert_eq!(p.chosen_name().as_deref(), Some("buildd"), "not the first one");
    }

    #[test]
    fn a_refusal_shows_until_the_next_key() {
        let mut p = Picker::default();
        p.set_sessions((0..3).map(|i| session(&format!("s{i}"), 0, None)).collect());
        p.error("the name \"s1\" is taken".into());
        assert!(matches!(p.say(), Say::Alarm(a) if a.contains("is taken")));
        assert_eq!(key(&mut p, Keysym::Down, None, false, false), None);
        assert!(matches!(p.say(), Say::Keys(_)));
        assert_eq!(p.selected, 0, "the key only put it away");
    }

    #[test]
    fn a_name_refused_stays_as_typed_to_be_mended() {
        let mut p = picker();
        key(&mut p, Keysym::r, Some("\u{12}"), true, false);
        for _ in 0.."main".len() {
            key(&mut p, Keysym::BackSpace, None, false, false);
        }
        typing(&mut p, "build");
        assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, false), None, "taken, refused here");
        let Say::Typing { text, why, .. } = p.say() else { panic!("{:?}", p.say()) };
        assert!(text == "build" && why.is_some_and(|w| w.contains("같은 이")));
        typing(&mut p, "2");
        assert!(matches!(p.say(), Say::Typing { why: None, .. }), "gone as it is mended");
        assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, false), Some(Choice::Rename { from: "main".into(), to: "build2".into() }));
        // The daemon refuses it after all: back as typed.
        p.error("the name \"build2\" is taken or empty".into());
        assert!(matches!(p.say(), Say::Typing { text, .. } if text == "build2"));
        key(&mut p, Keysym::Escape, None, false, false);
        // A new session of a name taken is refused beside the search, which stays.
        typing(&mut p, "old");
        assert_eq!(key(&mut p, Keysym::n, Some("\u{e}"), true, false), None);
        assert!(side(&p)[2].contains("찾기 › old"));
        assert!(matches!(p.say(), Say::Alarm(a) if a.starts_with("⚠")));
    }
}
