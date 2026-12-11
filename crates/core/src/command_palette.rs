//! The command palette (Ctrl+Shift+P, the topbar's ⋯): what the terminal does, the other
//! sessions, the settings and the colour themes, found by typing and done with Enter.

use crate::{
    bindings::{self, Action},
    config,
    keys::{self, Key, Keysym, Modifiers},
    lang::t,
    tui::{self, fuzzy},
};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Entry {
    Action(Action),
    /// The window's panes laid out in this mode.
    Layout(crate::panes::Mode),
    Session(String),
    /// A session shown in a new pane of the window.
    Beside(String),
    Setting(&'static str),
    Theme(String),
}

/// An entry as listed: its words, what is said at the right (the key, or what kind it is), and
/// another name it is found by (an action's in `[keys]`).
#[derive(Debug, Clone)]
pub(crate) struct Item {
    pub(crate) entry: Entry,
    pub(crate) words: String,
    pub(crate) side: String,
    also: &'static str,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Done {
    Run(Entry),
    Close,
}

#[derive(Debug)]
pub(crate) struct Commands {
    pub(crate) query: String,
    items: Vec<Item>,
    /// Into what is found.
    pub(crate) selected: usize,
}

impl Commands {
    pub(crate) fn new(keymap: &bindings::Keymap, sessions: &[String], themes: Vec<String>) -> Self {
        let actions = bindings::ACTIONS.iter().filter(|b| !matches!(b.action, Action::GoTo(_) | Action::Palette)).map(|b| Item {
            entry: Entry::Action(b.action),
            words: (t().action)(b.action).to_owned(),
            side: keymap.short_of(b.action).unwrap_or_default(),
            also: b.name,
        });
        let layouts = crate::panes::Mode::ALL.into_iter().map(|mode| Item {
            entry: Entry::Layout(mode),
            words: (t().layout_named)(crate::panes::title(mode)),
            side: t().kind_layout.into(),
            also: mode.name(),
        });
        let sessions = sessions.iter().flat_map(|s| {
            [
                Item { entry: Entry::Session(s.clone()), words: s.clone(), side: t().kind_session.into(), also: "" },
                Item { entry: Entry::Beside(s.clone()), words: s.clone(), side: t().open_beside.into(), also: "" },
            ]
        });
        let settings = config::KNOBS.iter().map(|k| Item { entry: Entry::Setting(k.key), words: k.key.to_owned(), side: t().kind_setting.into(), also: "" });
        let themes = themes.into_iter().map(|name| Item { entry: Entry::Theme(name.clone()), words: name, side: t().kind_theme.into(), also: "" });
        Self { query: String::new(), items: actions.chain(layouts).chain(sessions).chain(settings).chain(themes).collect(), selected: 0 }
    }

    /// What the query finds, best first (in the list's order while it is empty), with the
    /// characters of the words it matched.
    pub(crate) fn found(&self) -> Vec<(&Item, Vec<usize>)> {
        let q = tui::query(&self.query);
        let mut found: Vec<(i32, usize, Vec<usize>)> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| {
                let words = fuzzy(&q, &item.words).map(|(score, at)| (score + 1, at));
                let also = fuzzy(&q, item.also).map(|(score, _)| (score, Vec::new()));
                words.into_iter().chain(also).max_by_key(|(score, _)| *score).map(|(score, at)| (score, i, at))
            })
            .collect();
        found.sort_by_key(|(score, i, _)| (-score, *i));
        found.into_iter().map(|(_, i, at)| (&self.items[i], at)).collect()
    }

    pub(crate) fn chosen(&self) -> Option<Entry> {
        self.found().get(self.selected).map(|(item, _)| item.entry.clone())
    }

    pub(crate) fn key(&mut self, event: &Key, m: &Modifiers) -> Option<Done> {
        let n = self.found().len();
        match event.keysym {
            Keysym::Escape if !self.query.is_empty() => {
                self.query.clear();
                self.selected = 0;
            }
            Keysym::Escape => return Some(Done::Close),
            Keysym::Return | Keysym::KP_Enter => return self.chosen().map(Done::Run),
            Keysym::Up => self.selected = crate::tui::step(self.selected, n, false),
            Keysym::Down | Keysym::Tab => self.selected = crate::tui::step(self.selected, n, true),
            Keysym::BackSpace => {
                self.query.pop();
                self.selected = 0;
            }
            _ if !m.ctrl && !m.alt && !m.logo => {
                if let Some(text) = keys::search_text(event, m) {
                    self.typed(text);
                }
            }
            _ => {}
        }
        None
    }

    /// Text typed in as it is: an input method's, or pasted.
    pub(crate) fn typed(&mut self, text: &str) {
        self.query.push_str(text);
        self.selected = 0;
    }

    /// A row of what is found pressed: it is done.
    pub(crate) fn press(&mut self, row: usize) -> Option<Done> {
        self.selected = row;
        self.chosen().map(Done::Run)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commands() -> Commands {
        crate::lang::set(crate::lang::Lang::Ko);
        Commands::new(&bindings::Keymap::default(), &["build".into()], vec!["nord".into(), "dracula".into()])
    }

    fn key(c: &mut Commands, sym: Keysym, text: Option<&str>) -> Option<Done> {
        c.key(&Key { keysym: sym, utf8: text.map(str::to_owned) }, &Modifiers::default())
    }

    #[test]
    fn typing_finds_actions_in_their_words_or_names_and_the_rest_and_enter_does_it() {
        let mut c = commands();
        let all = c.found();
        assert_eq!(all[0].0.entry, Entry::Action(Action::Copy), "the actions first, in order");
        assert!(all.iter().any(|(i, _)| i.entry == Entry::Session("build".into())));
        assert!(all.iter().any(|(i, _)| i.entry == Entry::Beside("build".into())), "or beside");
        assert!(all.iter().any(|(i, _)| i.entry == Entry::Layout(crate::panes::Mode::Bsp)));
        assert!(all.iter().any(|(i, _)| i.entry == Entry::Layout(crate::panes::Mode::Even) && i.also == "even"));
        let words = |mode| all.iter().find(|(i, _)| i.entry == Entry::Layout(mode)).map(|(i, _)| i.words.clone());
        let modes = crate::panes::Mode::ALL.map(words);
        assert_eq!(
            modes,
            [Some("배치: master stack".into()), Some("배치: BSP".into()), Some("배치: even".into()), Some("배치: auto".into())],
            "the modes' names are terms, in English"
        );
        assert!(all.iter().any(|(i, _)| i.entry == Entry::Setting("window.topbar")));
        assert!(all.iter().any(|(i, _)| i.entry == Entry::Theme("nord".into())));
        c.typed("찾기");
        assert_eq!(c.chosen(), Some(Entry::Action(Action::Find)));
        assert_eq!(c.found()[0].0.side, if cfg!(target_os = "macos") { "⌘F" } else { "^⇧F" });
        key(&mut c, Keysym::Escape, None);
        assert!(c.query.is_empty(), "Esc clears what is typed first");
        for ch in "toggle-wr".chars() {
            key(&mut c, Keysym::new(ch as u32), Some(&ch.to_string()));
        }
        assert_eq!(key(&mut c, Keysym::Return, Some("\r")), Some(Done::Run(Entry::Action(Action::ToggleWrap))), "by its name in [keys]");
        c.query.clear();
        c.typed("drac");
        assert_eq!(c.chosen(), Some(Entry::Theme("dracula".into())));
        c.query.clear();
        assert_eq!(key(&mut c, Keysym::Escape, None), Some(Done::Close));
    }

    #[test]
    fn up_and_down_go_round_what_is_found() {
        let mut c = commands();
        c.typed("topbar");
        let n = c.found().len();
        assert!(n >= 1);
        key(&mut c, Keysym::Up, None);
        assert_eq!(c.selected, n - 1);
        key(&mut c, Keysym::Down, None);
        assert_eq!(c.selected, 0);
        assert_eq!(c.press(0), Some(Done::Run(Entry::Setting("window.topbar"))));
    }
}
