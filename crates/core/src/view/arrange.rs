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

    /// `retile-panes`: the panes in their mode's shape, in auto arranged. In even also while the window is narrow,
    /// when the line laid out along the terminal area now fits it.
    pub(super) fn retile(&mut self) {
        if self.panes.tree.mode() == panes::Mode::Auto {
            let _ = self.arrange();
            return;
        }
        let (room, tiling) = (self.room(), self.shared.config.tiling);
        if self.panes.tree.mode() == panes::Mode::Even && self.narrow() {
            let mut lined = self.panes.tree.clone();
            if lined.retile(room, tiling).is_ok() && lined.fits(room) {
                *self.tree_mut() = lined;
                return self.rearranged();
            }
        }
        self.rearrange(|tree, _, room, tiling| tree.retile(room, tiling));
    }

    /// The layout changed by `change` (given the focused pane, the room and the tiling as the
    /// settings have it), every pane shown again and resized; or why not, said. Not while the
    /// window is narrow.
    pub(super) fn rearrange(&mut self, change: impl FnOnce(&mut panes::Layout<PaneId>, PaneId, panes::Room, panes::Tiling) -> Result<(), panes::Refusal>) {
        let _ = self.try_rearrange(change);
    }

    /// As `rearrange`, and why not also given.
    pub(super) fn try_rearrange(
        &mut self,
        change: impl FnOnce(&mut panes::Layout<PaneId>, PaneId, panes::Room, panes::Tiling) -> Result<(), panes::Refusal>,
    ) -> Result<(), &'static str> {
        if self.refused_narrow() {
            return Err(lang::t().narrow);
        }
        let (focus, room, tiling) = (self.panes.focus, self.room(), self.shared.config.tiling);
        match change(self.tree_mut(), focus, room, tiling) {
            Ok(()) => {
                self.rearranged();
                Ok(())
            }
            Err(refusal) => {
                let too_small = lang::t().too_small;
                Err(self.refuse(refusal, too_small).unwrap_or(too_small))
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
