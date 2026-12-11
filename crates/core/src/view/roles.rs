//! What each pane is for, and the panes arranged by it (`panes::Layout::arrange_by_role`): when
//! the window is asked to, and in mode auto by themselves as panes open, close and come to show
//! agents.

use super::*;

/// What a pane's session is to the arrangement.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) enum Part {
    /// The list has not told of it since its pane came to show it.
    #[default]
    Unlisted,
    /// The list has not told of it either, and its pane was placed among the agents, as one
    /// opened beside another is most often an agent's: a pane put elsewhere would move, and be
    /// sized twice, once the list tells.
    Awaited,
    Other,
    /// An agent's, as long as the pane shows it: a pane does not move as its program ends.
    Agent,
    /// Its pane is to show another session, not attached yet; whether the pane's place is among
    /// the agents until then.
    Switching {
        agent: bool,
    },
}

impl Part {
    /// Whether its pane goes among the agents.
    pub(super) fn is_agent(self) -> bool {
        matches!(self, Self::Agent | Self::Awaited | Self::Switching { agent: true })
    }
}

impl View {
    /// What session `name` is to the arrangement as the list has it; none when it is not there.
    pub(super) fn part_of(&self, name: &str) -> Option<Part> {
        let s = self.sidebar.list.by_name(name)?;
        Some(if crate::activity::at_work(s) { Part::Agent } else { Part::Other })
    }

    /// Whether pane `id` goes among the agents.
    pub(super) fn is_agent(&self, id: PaneId) -> bool {
        self.panes.all.get(&id).is_some_and(|p| p.part.is_agent())
    }

    /// Whether the panes arrange themselves.
    pub(super) fn arranges_itself(&self) -> bool {
        self.shared.config.auto_arrange && self.panes.tree.mode() == panes::Mode::Auto
    }

    /// Each pane's part as the list tells it: whether the panes are to be arranged again, one
    /// having come to show an agent, or having been taken as one and being none.
    pub(super) fn parts_listed(&mut self) -> bool {
        let mut moved = false;
        for id in self.panes.tree.panes() {
            let Some(pane) = self.panes.all.get(&id) else { continue };
            if matches!(pane.part, Part::Agent | Part::Switching { .. }) {
                continue;
            }
            let Some(now) = self.part_of(&pane.name).filter(|now| *now != pane.part) else { continue };
            moved |= matches!((pane.part, now), (Part::Other, Part::Agent) | (Part::Awaited, Part::Other));
            if let Some(pane) = self.panes.all.get_mut(&id) {
                pane.part = now;
            }
        }
        moved
    }

    /// The daemon showed pane `id` a session it asked for, or refused it. After the last of
    /// those a pane that was to switch asked for, its part is as the list tells it; one that
    /// showed an agent has its place among them already.
    pub(super) fn session_answered(&mut self, id: PaneId) {
        let Some(pane) = self.panes.all.get_mut(&id) else { return };
        pane.awaited = pane.awaited.saturating_sub(1);
        if pane.awaited > 0 {
            return;
        }
        let Part::Switching { agent } = pane.part else { return };
        pane.part = if agent { Part::Unlisted } else { Part::Other };
        if self.parts_listed() {
            self.arrange_itself();
            self.resized();
        }
    }

    /// `tree` with its panes arranged by what they show, `main` the main one; `new`, a pane the
    /// window does not have yet, an agent's or not.
    pub(super) fn by_parts(&self, mut tree: panes::Layout<PaneId>, main: PaneId, new: Option<(PaneId, bool)>) -> Result<panes::Layout<PaneId>, panes::Refusal> {
        let agent = |id| match new {
            Some((new, agent)) if new == id => agent,
            _ => self.is_agent(id),
        };
        tree.arrange_by_role(main, agent, self.room())?;
        Ok(tree)
    }

    /// The main pane as the panes arrange themselves: the master, which the user may have put
    /// there; with none, the pane with the most sessions under it, else the first in front
    /// order, wherever the keys are.
    pub(super) fn main_kept(&self) -> PaneId {
        self.panes.tree.master().unwrap_or_else(|| self.most_under(self.panes.tree.panes()[0]))
    }

    /// In mode auto, unless the settings say not to, the panes arranged by what they show; the
    /// caller resizes them. Where they do not fit they are left as they are. A pane zoomed stays
    /// so.
    pub(super) fn arrange_itself(&mut self) {
        if !self.arranges_itself() {
            return;
        }
        match self.by_parts(self.panes.tree.clone(), self.main_kept(), None) {
            Ok(tree) if tree.root() != self.panes.tree.root() => {
                *self.tree_mut() = tree;
                self.changed();
            }
            _ => {}
        }
    }

    /// `arrange-panes`: the panes arranged by what they show, in any mode; or why not, said.
    pub(super) fn arrange(&mut self) -> Result<(), &'static str> {
        self.arrange_in(self.panes.tree.mode())
    }

    /// The layout in mode auto, its panes arranged; where they do not fit it stays in its own.
    pub(super) fn change_to_auto(&mut self) {
        let _ = self.arrange_in(panes::Mode::Auto);
    }

    /// The panes arranged and the layout's mode `mode`.
    fn arrange_in(&mut self, mode: panes::Mode) -> Result<(), &'static str> {
        let arranged = self.by_parts(self.panes.tree.clone(), self.main_by_tree(), None).and_then(|mut tree| {
            if tree.mode() != mode {
                tree.set_mode(mode, self.room(), self.shared.config.tiling)?;
            }
            Ok(tree)
        });
        self.lay_out(arranged)
    }

    /// The main pane when the panes are asked to be arranged: the one with the most sessions
    /// under it, else the one that is the root's first child, else the focused one.
    pub(super) fn main_by_tree(&self) -> PaneId {
        self.most_under(self.panes.tree.root().first_child().unwrap_or(self.panes.focus))
    }

    /// The pane whose session has the most of the other panes' under it in the list; `or` when
    /// none has more than its own.
    fn most_under(&self, or: PaneId) -> PaneId {
        let order = self.panes.tree.panes();
        let under = |id: PaneId| order.iter().filter(|other| **other != id && self.is_under(**other, id)).count();
        let (mut main, mut most) = (or, under(or));
        for id in &order {
            let count = under(*id);
            if count > most {
                (main, most) = (*id, count);
            }
        }
        main
    }

    /// Whether pane `id`'s session is under pane `above`'s in the list, a child of it or of one
    /// under it.
    fn is_under(&self, id: PaneId, above: PaneId) -> bool {
        let list = &self.sidebar.list;
        let mut at = list.parent_name(&self.panes.all[&id].name);
        for _ in 0..list.sessions.len() {
            match at {
                Some(name) if name == self.panes.all[&above].name => return true,
                Some(name) => at = list.parent_name(&name),
                None => break,
            }
        }
        false
    }

    /// A client asked, through pane `from`'s connection, for the panes to be arranged: they are
    /// told there with `ticket` as they are then, or why they were not.
    pub(super) fn arrange_asked(&mut self, from: PaneId, ticket: Ticket) {
        let result = self.arrange().map(|()| self.window_layout()).map_err(str::to_owned);
        if let Some(pane) = self.panes.all.get_mut(&from) {
            pane.send(Request::Layout { ticket, result });
        }
    }
}
