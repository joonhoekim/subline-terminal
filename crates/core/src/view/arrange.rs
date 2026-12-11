//! The panes laid out again as a whole: retiled in their mode's shape, changed by a rule of the
//! layout, even's line following the terminal area, and why a change was refused, said.

use super::*;

impl View {
    /// Why the panes were left as they were, on the window's line; `small` when a pane would
    /// have been too small. The words said, if any.
    pub(super) fn refuse(&mut self, refusal: panes::Refusal, small: &'static str) -> Option<&'static str> {
        let words = match refusal {
            panes::Refusal::TooSmall => small,
            panes::Refusal::NotMasterStack => lang::t().not_master_stack,
            panes::Refusal::NoPane => return None,
        };
        self.tell(words.to_owned(), Tone::Alarm, TOLD_FOR);
        Some(words)
    }

    /// Even's `auto` line turned to follow the terminal area, when the area's size changed since
    /// it was last looked at (`panes::Layout::follow`).
    pub(super) fn follow_area(&mut self) {
        let room = self.room();
        let size = Some((room.area.w, room.area.h));
        if self.panes.seen == size {
            return;
        }
        self.panes.seen = size;
        let mut tree = self.panes.tree.clone();
        if tree.follow(room, self.shared.config.tiling) {
            *self.tree_mut() = tree;
            self.changed();
        }
    }

    /// `retile-panes`: the panes in their mode's shape, in auto arranged.
    pub(super) fn retile(&mut self) {
        match self.panes.tree.mode() {
            panes::Mode::Auto => drop(self.arrange()),
            panes::Mode::Even => {
                let mut tree = self.panes.tree.clone();
                let lined = tree.retile(self.room(), self.shared.config.tiling).map(|()| tree);
                let _ = self.lay_out(lined);
            }
            panes::Mode::MasterStack | panes::Mode::Bsp => self.rearrange(|tree, _, room, tiling| tree.retile(room, tiling)),
        }
    }

    /// The layout laid out anew, every pane shown again and resized; or why not, said and given.
    /// Also while the window is narrow, when `laid` fits it.
    pub(super) fn lay_out(&mut self, laid: Result<panes::Layout<PaneId>, panes::Refusal>) -> Result<(), &'static str> {
        let room = self.room();
        if !laid.as_ref().is_ok_and(|tree| tree.fits(room)) && self.refused_narrow() {
            return Err(lang::t().narrow);
        }
        match laid {
            Ok(tree) => {
                *self.tree_mut() = tree;
                self.rearranged();
                Ok(())
            }
            Err(refusal) => {
                let too_small = lang::t().too_small;
                Err(self.refuse(refusal, too_small).unwrap_or(too_small))
            }
        }
    }

    /// The layout changed by `change` (given the focused pane, the room and the tiling as the
    /// settings have it), every pane shown again and resized; or why not, said. Not while the
    /// window is narrow.
    pub(super) fn rearrange(&mut self, change: impl FnOnce(&mut panes::Layout<PaneId>, PaneId, panes::Room, panes::Tiling) -> Result<(), panes::Refusal>) {
        if self.refused_narrow() {
            return;
        }
        let (focus, room, tiling) = (self.panes.focus, self.room(), self.shared.config.tiling);
        match change(self.tree_mut(), focus, room, tiling) {
            Ok(()) => self.rearranged(),
            Err(refusal) => {
                self.refuse(refusal, lang::t().too_small);
            }
        }
    }

    /// The layout changed as a whole: a pane zoomed shows the others again, and every pane is
    /// resized.
    fn rearranged(&mut self) {
        self.panes.zoomed = false;
        self.resized();
        self.changed();
    }
}
