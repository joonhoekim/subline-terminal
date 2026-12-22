//! The sessions to choose from, and the pages that cover the window.
//!
//! A [`Picker`] is drawn in cells in one of two places. In the sidebar it is the list of
//! sessions (`side`): a search line, the sessions (two rows each, for fingers, or one when
//! `simple`), and buttons for a new session, the help and the settings. While the list has the
//! keys, typing searches and the actions are Ctrl's (^N new, ^R rename, ^X twice ends) unless
//! `[keys]` says otherwise; a session is taken up, renamed, ended, marked to end with others
//! (`marks`) and moved among its siblings or under another (`reorder`). The sessions are drawn
//! as a tree ([`crate::tree`]), a session under its parent and a group folded to its parent's
//! row, except while a search ranks them. What it asks or refuses, and a name
//! being typed, it says for the line along the window's bottom ([`Say`]).
//!
//! Over the window it is a framed page (`pages`): the settings ([`crate::settings`]) or the
//! help ([`crate::help`]), with a tab that gives the keys back to the sidebar's list.
//!
//! What a key or a press comes to is a [`Choice`], which the view does.

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use subline_terminal_proto::{
    Color, Cursor, CursorShape, Modes, Screen, SessionId, SessionInfo,
    activity::{Motion, State, TextEffect},
    flags,
};

use crate::bindings::{Keymap, Local, Place};
use crate::keys::{self, Key, Keysym, Modifiers};
use crate::lang::t;
use crate::settings::{self, Settings};
use crate::tui::{self, ACCENT, Canvas, DIM, Edit, GREEN, RAISED, RED, SURFACE, YELLOW, fit, fit_title, fuzzy, width};

mod fold;
mod locks;
mod marks;
mod pages;
mod reorder;
mod side;

pub(crate) use marks::Press;
pub(crate) use pages::Tab;
pub(crate) use reorder::Moved;
use reorder::Moving;
use side::SEARCH_ROW;
pub(crate) use side::panel;

/// What a choice asks the window to do.
#[derive(Debug, PartialEq)]
pub(crate) enum Choice {
    New(Option<String>),
    /// This window shows it.
    Attach(String),
    /// A new window shows it.
    Open(String),
    /// A new window shows them, in master stack in this order.
    OpenAll(Vec<String>),
    /// A new pane of this window shows it.
    Beside(String),
    /// Its group folded to its row, or unfolded.
    Fold(String, bool),
    Kill(String),
    /// The remote dialog.
    Remote,
    /// The marked sessions or every session outside this window.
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
    Colors(Option<crate::color_themes::ColorTheme>),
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
    indicators: HashMap<SessionId, crate::activity::Indicator>,
    motion: Option<Motion>,
    palette: crate::palette::Palette,
    work_shown: std::cell::Cell<bool>,
    /// The machine whose sessions these are, when it is another: on the remote button.
    pub(crate) machine: Option<String>,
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
    pub(crate) style: crate::config::Style,
    settings: Option<Settings>,
    /// The help page's first row shown, and how far it could go when last drawn.
    help_top: usize,
    help_most: std::cell::Cell<usize>,
    help_room: std::cell::Cell<usize>,
    /// What the wheel turned short of a whole item.
    wheel: f64,
    /// The chosen item is to be brought in sight as the sidebar is next drawn.
    side_reveal: std::cell::Cell<bool>,
    /// The first item the sidebar shows, and whether it had the keys when last drawn: a press
    /// is on what was drawn. It stays where it is but for what turns the list.
    pub(crate) side_first: std::cell::Cell<usize>,
    /// How many items it had room for.
    side_room: std::cell::Cell<usize>,
    side_focused: std::cell::Cell<bool>,
    /// A session dragged to another place in the tree.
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
    /// The OS's mode, which chooses the colour theme the settings' colours are of.
    appearance: crate::config::Appearance,
    /// What the pointer is over, and whether it is held pressed: drawn lifted.
    pub(crate) lit: Option<(Hit, bool)>,
}

/// The keys the sidebar shows: none when unbound.
#[derive(Default)]
pub(crate) struct SideKeys {
    pub(crate) new: Option<String>,
    pub(crate) find: Option<String>,
    pub(crate) help: Option<String>,
    pub(crate) settings: Option<String>,
    pub(crate) remote: Option<String>,
}

impl SideKeys {
    pub(crate) fn of(keymap: &crate::bindings::Keymap) -> Self {
        use crate::bindings::Action;
        let key = |action| keymap.short_of(action);
        Self {
            new: key(Action::NewSession),
            find: key(Action::Sessions),
            help: key(Action::Help),
            settings: key(Action::OpenConfig),
            remote: key(Action::Remote),
        }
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
    /// The count of an item's descendants, which folds and unfolds its group.
    Fold(usize),
    New,
    Find,
    Simple,
    Remote,
}

impl From<settings::Hit> for Hit {
    fn from(h: settings::Hit) -> Self {
        Hit::Settings(h)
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

    pub(crate) fn sync_edition(&mut self, edition: crate::edition::Edition) {
        if let Some(page) = &mut self.settings {
            page.sync_edition(edition);
        }
    }

    /// The OS's mode from now on.
    pub(crate) fn set_appearance(&mut self, appearance: crate::config::Appearance) {
        self.appearance = appearance;
        if let Some(page) = &mut self.settings {
            page.set_appearance(appearance);
        }
    }

    pub(crate) fn indicator(&self, session: &SessionInfo) -> Option<&crate::activity::Indicator> {
        self.indicators.get(&session.id)
    }

    pub(crate) fn set_palette(&mut self, palette: &crate::palette::Palette) {
        self.palette.clone_from(palette);
    }

    /// The list, pane titles and meters share one phase. Only a visible moving mark
    /// or label needs another frame.
    pub(crate) fn begin_frame(&mut self, motion: Option<Motion>) {
        self.motion = motion;
        if let Some(page) = &mut self.settings {
            page.begin_frame(motion);
        }
        self.work_shown.set(false);
    }

    pub(crate) fn work_visible(&self) -> bool {
        let preview = self.tab == Tab::Settings && self.settings.as_ref().is_some_and(Settings::motion_shown);
        (self.work_shown.get() || preview) && self.motion.is_some()
    }

    pub(crate) fn work_changed(&self, next: Motion) -> bool {
        self.work_visible() && self.motion != Some(next)
    }

    fn work_motion(&self, state: State) -> Option<Motion> {
        if state != State::Working {
            return None;
        }
        let motion = self.motion?;
        self.work_shown.set(true);
        Some(motion)
    }

    fn text_motion(&self, state: State) -> Option<(Motion, State)> {
        let motion = self.motion.filter(|m| m.effect(state) != TextEffect::Off)?;
        self.work_shown.set(true);
        Some((motion, state))
    }

    pub(crate) fn mark(&self, status: &crate::activity::Indicator) -> &'static str {
        self.work_motion(status.state).map_or(status.mark, |motion| motion.glyph())
    }

    pub(crate) fn lamp(&self, state: State) -> f32 {
        self.work_motion(state).map_or(1.0, |motion| motion.intensity())
    }

    /// Counts and navigation use a session's own activity. A child that waits counts once
    /// even when its mark also appears on several ancestors.
    pub(crate) fn own_activity(&self, session: &SessionInfo) -> Option<State> {
        self.indicator(session)?.own
    }

    fn update_indicators(&mut self) {
        self.indicators = crate::activity::indicators(&self.sessions);
    }

    pub(crate) fn set_sessions(&mut self, sessions: Vec<SessionInfo>) {
        let mut chosen = self.chosen_name();
        // The one chosen ended or went: the one that comes into its place is chosen, not
        // wherever it went among the ended.
        let ran = |list: &[SessionInfo], name: &str| list.iter().any(|s| s.name == name && s.ended.is_none());
        let left = chosen.as_ref().is_some_and(|name| ran(&self.sessions, name) && !ran(&sessions, name)).then_some(self.selected);
        self.sessions = sessions;
        // An older daemon can still send raw, truncated placeholder rows.
        for session in &mut self.sessions {
            if session.tail.iter().any(|line| line.contains(subline_terminal_proto::IMAGE_CELL)) {
                let text = session.tail.join("\n");
                session.tail = subline_terminal_proto::image::preview(&text).lines().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect();
            }
        }
        self.update_indicators();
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

    /// Session `name`, as the list has it.
    pub(crate) fn by_name(&self, name: &str) -> Option<&SessionInfo> {
        self.sessions.iter().find(|s| s.name == name)
    }

    fn taken(&self, name: &str) -> bool {
        self.sessions.iter().any(|s| s.name == name)
    }

    fn query_chars(&self) -> Vec<char> {
        tui::query(&self.query)
    }

    /// The rows drawn: with no search, the tree, a folded session's descendants left out; with
    /// one, the sessions it finds, best first, none indented.
    pub(super) fn rows(&self) -> Vec<crate::tree::Row> {
        if self.query.is_empty() {
            return crate::tree::rows(&self.sessions, true);
        }
        self.found().into_iter().map(|index| crate::tree::Row { index, depth: 0 }).collect()
    }

    /// The sessions as their rows are drawn.
    fn items(&self) -> Vec<usize> {
        self.rows().into_iter().map(|r| r.index).collect()
    }

    /// The sessions the search finds, best first, those running before those ended.
    fn found(&self) -> Vec<usize> {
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
        found.into_iter().map(|(_, i)| i).collect()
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
        self.side_follow();
        self.unmark();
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
        if !event.keysym.is_modifier_key() {
            self.side_follow();
        }
        // A refusal shown is put away by the next key, which does nothing else.
        if self.error.take().is_some() && !matches!(event.keysym, Keysym::Shift_L | Keysym::Shift_R | Keysym::Control_L | Keysym::Control_R) {
            return None;
        }
        if let Some((from, text)) = &mut self.renaming {
            match tui::edit_line(text, event, m) {
                Edit::Commit => {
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
                Edit::Cancel => {
                    self.renaming = None;
                    self.line_error = None;
                }
                Edit::Changed => self.line_error = None,
                Edit::Ignored => {}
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
            Some(Local::ListOpenWindow) if !self.marked.is_empty() => {
                let names = self.marked_running();
                self.unmark();
                return (!names.is_empty()).then_some(Choice::OpenAll(names));
            }
            Some(Local::ListOpenWindow) => return self.take(Choice::Open),
            Some(Local::ListOpenBeside) => return self.take(Choice::Beside),
            _ => {}
        }
        match sym {
            // With Shift the arrows mark from where they began to where they come.
            Keysym::Home | Keysym::End if !self.query.is_empty() => {}
            Keysym::Up | Keysym::Down | Keysym::Page_Up | Keysym::Page_Down | Keysym::Home | Keysym::End => {
                let from = self.chosen_name();
                // Marking stops at the ends: going round would mark every session between.
                self.selected = match sym {
                    Keysym::Up if m.shift => self.selected.saturating_sub(1),
                    Keysym::Down if m.shift => (self.selected + 1).min(last),
                    Keysym::Home => 0,
                    Keysym::End => last,
                    _ => crate::tui::moved(sym, self.selected, self.items().len(), crate::tui::page_of(self.side_room.get())).unwrap_or(self.selected),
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
            Keysym::Left if self.query.is_empty() => return self.fold_or_up(),
            Keysym::Right if self.query.is_empty() => return self.unfold_or_down(),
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

    #[cfg(test)]
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    /// The chosen item the session this window shows, the search and what was being typed or
    /// asked put away: the sidebar as it is while the terminal has the keys.
    pub(crate) fn choose_current(&mut self) {
        (self.renaming, self.confirm, self.confirm_all, self.line_error) = (None, None, false, None);
        self.unmark();
        self.anchor = None;
        if !self.query.is_empty() {
            // The list found was another: where it was turned to says nothing of this one.
            self.query.clear();
            self.side_follow();
        }
        let items = self.items();
        if let Some(i) = items.iter().position(|&i| self.current.as_ref() == Some(&self.sessions[i].name)) {
            self.selected = i;
        }
    }

    /// The sessions running, in the tree's order, those in folded groups too.
    pub(crate) fn running(&self) -> Vec<String> {
        self.running_in(&crate::tree::rows(&self.sessions, false))
    }

    /// The sessions running whose rows are drawn, in their order: the nth of them is the nth
    /// the eye counts, whatever is searched for.
    pub(crate) fn running_drawn(&self) -> Vec<String> {
        self.running_in(&crate::tree::rows(&self.sessions, true))
    }

    fn running_in(&self, rows: &[crate::tree::Row]) -> Vec<String> {
        rows.iter().map(|r| &self.sessions[r.index]).filter(|s| s.ended.is_none()).map(|s| s.name.clone()).collect()
    }

    /// The session that most wants looking at, from the one after `name` round the list, into
    /// folded groups: one that waits, else one finished or failed, else one that rang, else
    /// one with output not seen.
    pub(crate) fn waiting_after(&self, name: &str) -> Option<String> {
        let rows = crate::tree::rows(&self.sessions, false);
        let running: Vec<&SessionInfo> = rows.iter().map(|r| &self.sessions[r.index]).filter(|s| s.ended.is_none()).collect();
        let from = running.iter().position(|s| s.name == name).map_or(0, |i| i + 1);
        let wants = |s: &SessionInfo| match self.own_activity(s) {
            Some(State::Waiting) => Some(0),
            Some(State::Done | State::Error) => Some(1),
            _ if s.bell => Some(2),
            _ if s.unseen => Some(3),
            _ => None,
        };
        let round = running.iter().cycle().skip(from).take(running.len()).filter(|s| s.name != name);
        round.filter_map(|s| wants(s).map(|rank| (rank, s))).min_by_key(|(rank, _)| *rank).map(|(_, s)| s.name.clone())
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
}

#[cfg(test)]
mod tests;
