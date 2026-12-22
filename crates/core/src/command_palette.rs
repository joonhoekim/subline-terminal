//! The command palette (Ctrl+Shift+P, the topbar's ⋯): what the terminal does, the other
//! sessions, the settings, the colour themes and the machines to open a window on, found by
//! typing and done with Enter.

use crate::{
    bindings::{self, Action},
    config,
    edition::Edition,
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
    Edition(Edition),
    /// A window on this machine's daemon, the window being on another's.
    Local,
    /// The machine the window is on tried again now, not being attached to.
    Reconnect,
    /// This window, on another machine's daemon, closed for one on this machine's, the
    /// connection let go.
    CloseRemote,
    /// A window on another machine's daemon: an ssh destination.
    Machine(String),
}

/// An entry as listed: its words, what is said at the right (the key, or what kind it is), and
/// another name it is found by (an action's in `[keys]`); `alarm` when the right says what went
/// wrong.
#[derive(Debug, Clone)]
pub(crate) struct Item {
    pub(crate) entry: Entry,
    pub(crate) words: String,
    pub(crate) side: String,
    also: &'static str,
    pub(crate) alarm: bool,
}

/// What the palette lists: everything, or the machines alone (the remote dialog).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    All,
    Remote,
}

/// The machine the window is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum On {
    This,
    Another,
    /// Another, not attached to now.
    Lost,
}

/// How the machine chosen in the remote dialog stands: being reached, or not reached, why.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Reach {
    Going(String),
    Failed(String, String),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Done {
    Run(Entry),
    Close,
}

#[derive(Debug)]
pub(crate) struct Commands {
    pub(crate) kind: Kind,
    pub(crate) query: String,
    items: Vec<Item>,
    /// Into what is found.
    pub(crate) selected: usize,
    /// The machine chosen, said on its row.
    pub(crate) reach: Option<Reach>,
}

impl Commands {
    /// The entries: `machines` to open a window on, and this machine when the window is on
    /// another (`on`).
    pub(crate) fn new(keymap: &bindings::Keymap, sessions: &[String], themes: Vec<String>, machines: &[String], on: On) -> Self {
        let actions = bindings::ACTIONS.iter().filter(|b| !matches!(b.action, Action::GoTo(_) | Action::Palette)).map(|b| Item {
            entry: Entry::Action(b.action),
            words: (t().action)(b.action).to_owned(),
            side: keymap.short_of(b.action).unwrap_or_default(),
            also: b.name,
            alarm: false,
        });
        let layouts = crate::panes::Mode::ALL.into_iter().map(|mode| Item {
            entry: Entry::Layout(mode),
            words: (t().layout_named)(crate::panes::title(mode)),
            side: t().kind_layout.into(),
            also: mode.name(),
            alarm: false,
        });
        let sessions = sessions.iter().flat_map(|s| {
            [
                Item { entry: Entry::Session(s.clone()), words: s.clone(), side: t().kind_session.into(), also: "", alarm: false },
                Item { entry: Entry::Beside(s.clone()), words: s.clone(), side: t().open_beside.into(), also: "", alarm: false },
            ]
        });
        let settings =
            config::KNOBS.iter().map(|k| Item { entry: Entry::Setting(k.key), words: k.key.to_owned(), side: t().kind_setting.into(), also: "", alarm: false });
        let editions = Edition::ALL.iter().copied().map(|edition| Item {
            entry: Entry::Edition(edition),
            words: edition.name().to_owned(),
            side: (t().setting)("ui.edition").into(),
            also: "edition",
            alarm: false,
        });
        let themes =
            themes.into_iter().map(|name| Item { entry: Entry::Theme(name.clone()), words: name, side: t().kind_theme.into(), also: "", alarm: false });
        let kind = t().kind_remote;
        let machines = machines.iter().map(|host| machine(host));
        let items =
            actions.chain(layouts).chain(sessions).chain(this_machine(on, kind)).chain(machines).chain(settings).chain(editions).chain(themes).collect();
        Self { kind: Kind::All, query: String::new(), items, selected: 0, reach: None }
    }

    /// The remote dialog: `machines` to open a window on, and this machine when the window
    /// is on another (`on`), first.
    pub(crate) fn machines(machines: &[String], on: On) -> Self {
        let kind = "";
        let items = this_machine(on, kind).chain(machines.iter().map(|host| Item { side: String::new(), ..machine(host) })).collect();
        Self { kind: Kind::Remote, query: String::new(), items, selected: 0, reach: None }
    }

    /// What the query finds, best first (in the list's order while it is empty), with the
    /// characters of the words it matched; last, a window on the machine the query names, when
    /// it can be an ssh destination that is not listed.
    pub(crate) fn found(&self) -> Vec<(Item, Vec<usize>)> {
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
        let mut found: Vec<(Item, Vec<usize>)> = found.into_iter().map(|(_, i, at)| (self.said(self.items[i].clone()), at)).collect();
        let host = self.query.trim();
        let listed = self.items.iter().any(|item| item.entry == Entry::Machine(host.to_owned()));
        // A Host of ssh's settings, `user@host`, or `ssh://user@host:port`.
        let destination = host.chars().all(|c| c.is_ascii_alphanumeric() || "._-@:[]%/".contains(c));
        // A word alone would add a window on that machine to what any word finds, but in the
        // remote dialog a word is a machine.
        let meant = self.kind == Kind::Remote || host.contains(['@', '.', ':']) || found.is_empty();
        if !host.is_empty() && !listed && destination && meant {
            let typed = if self.kind == Kind::Remote { Item { side: t().kind_new_host.into(), ..machine(host) } } else { machine(host) };
            found.push((self.said(typed), Vec::new()));
        }
        found
    }

    /// `item`, the machine chosen saying how it stands at its right.
    fn said(&self, item: Item) -> Item {
        match (&self.reach, &item.entry) {
            (Some(Reach::Going(host)), Entry::Machine(h)) if h == host => Item { side: t().reaching_side.into(), ..item },
            (Some(Reach::Failed(host, why)), Entry::Machine(h)) if h == host => Item { side: why.clone(), alarm: true, ..item },
            _ => item,
        }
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
                self.reach = None;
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
        self.reach = None;
    }

    /// A row of what is found pressed: it is done.
    pub(crate) fn press(&mut self, row: usize) -> Option<Done> {
        self.selected = row;
        self.chosen().map(Done::Run)
    }
}

/// What a window on another machine has of its own, `side` at the right of each.
fn this_machine(on: On, side: &'static str) -> impl Iterator<Item = Item> {
    let item = move |entry, words: &str| Item { entry, words: words.into(), side: side.into(), also: "", alarm: false };
    let again = (on == On::Lost).then(|| item(Entry::Reconnect, t().reconnect_now));
    let own = (on != On::This).then(|| [item(Entry::CloseRemote, t().close_remote), item(Entry::Local, t().open_local)]);
    again.into_iter().chain(own.into_iter().flatten())
}

/// The entry that opens a window on `host`, its words holding the name it is found by.
fn machine(host: &str) -> Item {
    Item { entry: Entry::Machine(host.to_owned()), words: (t().open_machine)(host), side: t().kind_remote.into(), also: "", alarm: false }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commands() -> Commands {
        crate::lang::set(crate::lang::Lang::Ko);
        Commands::new(&bindings::Keymap::default(), &["build".into()], vec!["nord".into(), "dracula".into()], &[], On::This)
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

    #[test]
    fn the_machines_are_offered_and_a_destination_typed_is_one_too() {
        crate::lang::set(crate::lang::Lang::Ko);
        let machine = |h: &str| Entry::Machine(h.into());
        let mut c = Commands::new(&bindings::Keymap::default(), &[], Vec::new(), &["box".into()], On::Another);
        let all = c.found();
        assert!(all.iter().any(|(i, _)| i.entry == machine("box")));
        assert!(all.iter().any(|(i, _)| i.entry == Entry::Local), "the window is on another machine");
        c.typed("box");
        assert_eq!(c.chosen(), Some(machine("box")), "by the machine's name");
        assert_eq!(c.found().iter().filter(|(i, _)| i.entry == machine("box")).count(), 1, "listed once");
        c.query.clear();
        c.typed("me@new.lan");
        assert_eq!(c.found().last().map(|(i, _)| i.entry.clone()), Some(machine("me@new.lan")), "one not listed");
        c.query.clear();
        c.typed("copy");
        assert!(c.found().iter().all(|(i, _)| i.entry != machine("copy")), "a word alone that finds other things");
        let here = Commands::new(&bindings::Keymap::default(), &[], Vec::new(), &[], On::This);
        assert!(here.found().iter().all(|(i, _)| i.entry != Entry::Local), "the window is on this machine");
    }
}
