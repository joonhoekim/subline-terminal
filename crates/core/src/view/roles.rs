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
}

impl View {
    /// What session `name` is to the arrangement as the list has it; none when it is not there.
    pub(super) fn part_of(&self, name: &str) -> Option<Part> {
        let s = self.sidebar.list.by_name(name)?;
        Some(if crate::activity::at_work(s) { Part::Agent } else { Part::Other })
    }

    /// Whether pane `id` goes among the agents.
    pub(super) fn is_agent(&self, id: PaneId) -> bool {
        self.panes.all.get(&id).is_some_and(|p| matches!(p.part, Part::Agent | Part::Awaited))
    }

    /// Whether the panes arrange themselves.
    pub(super) fn arranges_itself(&self) -> bool {
        self.shared.config.auto_arrange && self.panes.tree.mode() == panes::Mode::Auto
    }

    /// The list came anew: each pane's part as it tells, and the panes arranged again when one
    /// came to show an agent, or was taken as one and is none.
    pub(super) fn parts_listed(&mut self) {
        let mut moved = false;
        for id in self.panes.tree.panes() {
            let Some(pane) = self.panes.all.get(&id) else { continue };
            let Some(now) = self.part_of(&pane.name).filter(|now| pane.part != Part::Agent && *now != pane.part) else { continue };
            moved |= matches!((pane.part, now), (Part::Other, Part::Agent) | (Part::Awaited, Part::Other));
            if let Some(pane) = self.panes.all.get_mut(&id) {
                pane.part = now;
            }
        }
        if moved && self.arrange_itself() {
            self.resized();
        }
    }

    /// In mode auto, unless the settings say not to, the panes arranged by what they show, the
    /// first in front order the main one: true when that changed the layout, whose panes are to
    /// be resized. Where they do not fit they are left as they are. A pane zoomed stays so.
    pub(super) fn arrange_itself(&mut self) -> bool {
        if !self.arranges_itself() {
            return false;
        }
        let mut tree = self.panes.tree.clone();
        let main = tree.panes()[0];
        if tree.arrange_by_role(main, |p| self.is_agent(p), self.room()).is_err() || tree.root() == self.panes.tree.root() {
            return false;
        }
        *self.tree_mut() = tree;
        self.changed();
        true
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
        let main = self.main_by_tree();
        let agents: Vec<PaneId> = self.panes.tree.panes().into_iter().filter(|p| self.is_agent(*p)).collect();
        self.try_rearrange(|tree, _, room, tiling| {
            tree.arrange_by_role(main, |p| agents.contains(&p), room)?;
            if tree.mode() == mode { Ok(()) } else { tree.set_mode(mode, room, tiling) }
        })
    }

    /// The pane whose session has the most of the other panes' under it in the list, the master
    /// or else the focused pane, of those with as many; with none under any, that one.
    fn main_by_tree(&self) -> PaneId {
        let order = self.panes.tree.panes();
        let under = |id: PaneId| order.iter().filter(|other| **other != id && self.is_under(**other, id)).count();
        let mut main = self.main_pane();
        let mut most = under(main);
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
