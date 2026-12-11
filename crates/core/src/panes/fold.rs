//! The panes folded to their headers: which are, and a border moved past what a pane takes
//! folding and opening them.

use super::{
    arrange::{Lengths, Metrics},
    *,
};

/// What a border moved did to the two children it lies between.
pub(super) enum Moved {
    /// Folded or opened one.
    Folded,
    /// Nothing: one of them is folded, and has no length to change.
    Still,
    /// Both are open, for their shares to change.
    Open,
}

impl<T: Copy + PartialEq> Layout<T> {
    /// The panes to be folded to their headers, the focused one once another has the focus; not
    /// one alone.
    pub(crate) fn fold(&mut self, panes: &[T]) {
        if matches!(self.root, Node::Pane(_)) {
            return;
        }
        for pane in panes {
            if self.holds(*pane).is_ok() && !self.folded.contains(pane) {
                self.folded.push(*pane);
            }
        }
    }

    /// The panes not to be folded any more.
    pub(crate) fn unfold(&mut self, panes: &[T]) {
        self.folded.retain(|p| !panes.contains(p));
    }

    /// The panes to be folded, in front order.
    pub(crate) fn folded(&self) -> Vec<T> {
        self.panes().into_iter().filter(|p| self.folded.contains(p)).collect()
    }

    pub(crate) fn is_folded(&self, pane: T) -> bool {
        self.folded.contains(&pane)
    }

    /// Pane `pane` has the focus: it shows though it is folded.
    pub(crate) fn wake(&mut self, pane: T) {
        self.awake = Some(pane);
    }

    /// Whether pane `pane` shows its header alone.
    pub(crate) fn is_shut(&self, pane: T) -> bool {
        self.shut().contains(&pane)
    }

    /// The panes that show their headers alone.
    pub(super) fn shut(&self) -> Vec<T> {
        if matches!(self.root, Node::Pane(_)) {
            return Vec::new();
        }
        self.folded.iter().copied().filter(|p| self.awake != Some(*p)).collect()
    }

    /// Pane `pane` as it would be arranged with the focus.
    pub(crate) fn tile_awake(&self, pane: T, room: Room) -> Option<Tile> {
        let shut: Vec<T> = self.shut().into_iter().filter(|p| *p != pane).collect();
        arranged(&self.root, &shut, room).tile(pane).copied()
    }

    /// Children `after` and the next one of the split at `node` to be given `lengths`, buffer
    /// pixels along it: a child too short for what it takes folds, when a pane elsewhere is
    /// open, and one folded that has the room for it opens.
    pub(super) fn fold_between(&mut self, node: &[usize], after: usize, lengths: (f32, f32), room: Room) -> Moved {
        let Some(Node::Split { dir, children }) = self.root.at(node) else { return Moved::Still };
        let dir = *dir;
        let shut = self.shut();
        let (with, without) = (Metrics::of(&self.root, &shut, room), Metrics::of(&self.root, &[], room));
        let unit = if dir == Dir::Row { room.cell.0 } else { room.cell.1 };
        let look = |i: usize, length: f32| {
            let child = &children[i].1;
            let (w, h) = child.least((LEAST_COLS, LEAST_ROWS), &without);
            let least = if dir == Dir::Row { w } else { h };
            let mut panes = Vec::new();
            child.collect(&mut panes);
            let folded = child.folded_along(dir, &with).is_some();
            (i, panes, folded, length, least)
        };
        let pair = [look(after, lengths.0), look(after + 1, lengths.1)];
        let opens: Vec<usize> = pair.iter().filter(|(_, _, folded, length, least)| *folded && *length >= least + unit).map(|(i, ..)| *i).collect();
        let folds = pair.iter().find(|(_, _, folded, length, least)| !*folded && *length < least - unit).map(|(i, panes, ..)| (*i, panes.clone()));
        let still = pair.iter().any(|(i, _, folded, ..)| *folded && !opens.contains(i));
        let opened: Vec<T> = pair.iter().filter(|(i, ..)| opens.contains(i)).flat_map(|(_, panes, ..)| panes.clone()).collect();
        if !opens.is_empty() {
            self.open_to(node, &pair.each_ref().map(|(i, .., length, _)| (*i, *length)), &opened, room);
        }
        let others = |l: &Self, panes: &[T]| l.panes().iter().any(|p| !panes.contains(p) && !l.is_folded(*p));
        match folds {
            Some((i, panes)) if others(self, &panes) => {
                self.fold(&panes);
                if self.awake.is_some_and(|p| panes.contains(&p)) {
                    self.awake = None;
                }
                // What it opens to again.
                if let Some(Node::Split { children, .. }) = self.root.at_mut(node) {
                    let share = 1.0 / children.len() as f32;
                    let rest = 1.0 - children[i].0;
                    for (k, (s, _)) in children.iter_mut().enumerate() {
                        *s = if k == i { share } else { *s / rest.max(f32::EPSILON) * (1.0 - share) };
                    }
                }
                Moved::Folded
            }
            _ if !opens.is_empty() => Moved::Folded,
            _ if still => Moved::Still,
            _ => Moved::Open,
        }
    }

    /// `panes` open, the children of the split at `node` named in `lengths` given those, buffer
    /// pixels along it, and the other open ones as long as they are.
    fn open_to(&mut self, node: &[usize], lengths: &[(usize, f32)], panes: &[T], room: Room) {
        let a = self.arrange(room);
        let Some(Node::Split { dir, children }) = self.root.at(node) else { return };
        let (dir, count) = (*dir, children.len());
        let along = |i: usize| {
            let named = lengths.iter().find(|(k, _)| *k == i).map(|(_, length)| *length);
            named.or_else(|| self.span(&a, &[node, &[i]].concat()).map(|r| if dir == Dir::Row { r.w } else { r.h })).unwrap_or_default()
        };
        let wanted: Vec<f32> = (0..count).map(along).collect();
        self.unfold(panes);
        let shut = self.shut();
        let m = Metrics::of(&self.root, &shut, room);
        let Some(Node::Split { children, .. }) = self.root.at(node) else { return };
        let open: Vec<usize> = (0..count).filter(|i| children[*i].1.folded_along(dir, &m).is_none()).collect();
        let kept: f32 = (0..count).filter(|i| !open.contains(i)).map(|i| children[i].0).sum();
        let total: f32 = open.iter().map(|i| wanted[*i]).sum();
        if total <= 0.0 {
            return;
        }
        if let Some(Node::Split { children, .. }) = self.root.at_mut(node) {
            for i in open {
                children[i].0 = wanted[i] / total * (1.0 - kept);
            }
        }
    }

    /// The share of the split at `node` that has its child `after` end at `at`, buffer pixels
    /// along it.
    pub(super) fn share_at(&self, node: &[usize], after: usize, at: f32, room: Room) -> f32 {
        let a = self.arrange(room);
        let (Some(Node::Split { dir, children }), Some(whole)) = (self.root.at(node), self.span(&a, node)) else { return 0.0 };
        let (start, length) = if *dir == Dir::Row { (whole.x, whole.w) } else { (whole.y, whole.h) };
        let shut = self.shut();
        let lengths = Lengths::of(*dir, children, length, &Metrics::of(&self.root, &shut, room));
        if lengths.scale <= 0.0 {
            return 0.0;
        }
        let before: f32 = children[..after].iter().zip(&lengths.fixed).map(|((s, _), fixed)| fixed.unwrap_or(s * lengths.scale)).sum();
        (at - start - before) / lengths.scale
    }
}
