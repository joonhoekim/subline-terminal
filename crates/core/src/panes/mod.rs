//! How a window's terminal area is shared among its panes: the layout mode, the tree of rows and
//! columns, and the rectangles it comes to. Knows nothing of the window.

pub(crate) use subline_terminal_proto::layout::{Dir, Mode};
use subline_terminal_proto::{self as proto, layout};

use crate::rect::Rect;

mod arrange;
mod dock;
mod route;
mod saved;

use arrange::arranged;
pub(crate) use arrange::{Arranged, Border, Tile};
#[cfg(test)]
pub(crate) use dock::Dock;
pub(crate) use dock::Zone;
pub(crate) use saved::{read_args, write_args};

/// A pane is never made smaller than this, cells, its header aside.
pub(crate) const MIN_COLS: u16 = 20;
pub(crate) const MIN_ROWS: u16 = 5;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Node<T> {
    Pane(T),
    /// Two children or more, each with its share of the split's length along `dir`; the shares
    /// add up to 1, and no child is a split of the same `dir`.
    Split {
        dir: Dir,
        children: Vec<(f32, Node<T>)>,
    },
}

/// A window's panes as a tree: rows of columns of rows, and so on.
#[derive(Debug, Clone)]
pub(crate) struct Layout<T> {
    mode: Mode,
    root: Node<T>,
}

/// What the panes share, buffer pixels: the terminal area, a cell, and the margin inside each
/// pane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Room {
    pub(crate) area: Rect,
    pub(crate) cell: (f32, f32),
    pub(crate) pad: f32,
}

crate::config::choice! {
    /// Where master stack has the stack, from the master.
    pub(crate) enum Stack {
        /// One above another at the master's right.
        #[default]
        Right = "right",
        /// Side by side below the master.
        Below = "below",
    }
}

impl Stack {
    /// The split of the master and the stack.
    pub(crate) fn dir(self) -> Dir {
        match self {
            Self::Right => Dir::Row,
            Self::Below => Dir::Column,
        }
    }
}

/// The master as the settings have it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Master {
    /// Its share of the root split.
    pub(crate) share: f32,
    /// Where the stack goes while the tree does not say: a window's first split, and the panes
    /// changed to master stack.
    pub(crate) stack: Stack,
}

/// A side of a pane, or the way toward it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    /// The split that puts something on this side, and whether it goes after.
    fn split(self) -> (Dir, bool) {
        match self {
            Self::Left => (Dir::Row, false),
            Self::Right => (Dir::Row, true),
            Self::Top => (Dir::Column, false),
            Self::Bottom => (Dir::Column, true),
        }
    }
}

impl From<layout::Side> for Side {
    fn from(side: layout::Side) -> Self {
        match side {
            layout::Side::Right => Self::Right,
            layout::Side::Left => Self::Left,
            layout::Side::Below => Self::Bottom,
            layout::Side::Above => Self::Top,
        }
    }
}

/// Why a change to the layout was not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// A pane would have less than `MIN_COLS` × `MIN_ROWS`.
    TooSmall,
    /// Only a tree of master stack's shape, in master stack, has a master.
    NotMasterStack,
    /// The pane is not in the layout.
    NoPane,
}

impl<T: Copy + PartialEq> Layout<T> {
    /// One pane, alone.
    pub(crate) fn new(mode: Mode, pane: T) -> Self {
        Self { mode, root: Node::Pane(pane) }
    }

    /// The panes as `root` has them.
    #[cfg(test)]
    pub(crate) fn with_root(mode: Mode, root: Node<T>) -> Self {
        Self { mode, root }
    }

    pub(crate) fn mode(&self) -> Mode {
        self.mode
    }

    pub(crate) fn root(&self) -> &Node<T> {
        &self.root
    }

    /// The panes in front order: left to right and top to bottom through the tree.
    pub(crate) fn panes(&self) -> Vec<T> {
        let mut out = Vec::new();
        self.root.collect(&mut out);
        out
    }

    /// The master, in master stack while the tree is of its shape: a split of two whose first
    /// is a pane. The second is the stack, at the master's right in a `row` and below it in a
    /// `column`. BSP has none, whatever the tree's shape.
    pub(crate) fn master(&self) -> Option<T> {
        (self.mode == Mode::MasterStack).then(|| self.root.master()).flatten()
    }

    /// The pane after `pane` in front order, round to the first.
    pub(crate) fn next(&self, pane: T) -> T {
        self.step(pane, 1)
    }

    /// The pane before `pane` in front order, round to the last.
    pub(crate) fn previous(&self, pane: T) -> T {
        self.step(pane, self.root.count() - 1)
    }

    fn step(&self, pane: T, by: usize) -> T {
        let order = self.panes();
        let at = order.iter().position(|p| *p == pane).unwrap_or_default();
        order[(at + by) % order.len()]
    }

    /// `new` where the mode puts a new pane: at the end of the stack (as `master` says when the
    /// stack begins), or halving `focus` along its longer side.
    pub(crate) fn add(&mut self, new: T, focus: T, room: Room, master: Master) -> Result<(), Refusal> {
        self.holds(focus)?;
        match self.mode {
            Mode::MasterStack => self.change(room, |root| root.push_on_stack(new, master)),
            Mode::Bsp => {
                let side = match self.arrange(room).tile(focus) {
                    Some(t) if u32::from(t.cols) > 2 * u32::from(t.rows) => Side::Right,
                    _ => Side::Bottom,
                };
                self.split(focus, new, side, room)
            }
        }
    }

    /// `new` at `side` of `at`, the two halving its place.
    pub(crate) fn split(&mut self, at: T, new: T, side: Side, room: Room) -> Result<(), Refusal> {
        self.split_by(at, new, side, None, room)
    }

    /// `new` at `side` of `at`, taking `share` of its place: a percent of its length, or so many
    /// cells along the split inside the new pane's margins and header; half when none.
    pub(crate) fn split_by(&mut self, at: T, new: T, side: Side, share: Option<layout::Share>, room: Room) -> Result<(), Refusal> {
        self.holds(at)?;
        let part = match share {
            None => 0.5,
            Some(layout::Share::Percent(p)) => f32::from(p) / 100.0,
            Some(layout::Share::Cells(n)) => {
                // The least part that gives `new` its cells, as the tree rounds them.
                let cells = |part: f32| {
                    let mut root = self.root.clone();
                    root.split(at, new, side, part);
                    root.normalise();
                    let tile = arranged(&root, room).tile(new).copied();
                    tile.map_or(0, |t| if side.split().0 == Dir::Row { t.cols } else { t.rows })
                };
                let (mut short, mut enough) = (0.0, 0.999);
                if cells(enough) < n {
                    return Err(Refusal::TooSmall);
                }
                for _ in 0..24 {
                    let mid = (short + enough) / 2.0;
                    if cells(mid) >= n {
                        enough = mid;
                    } else {
                        short = mid;
                    }
                }
                enough
            }
        };
        self.change(room, |root| root.split(at, new, side, part))
    }

    /// Takes `pane` out, its siblings sharing its length in proportion to theirs; false when it
    /// is the only pane, or not one. The master is the exception: the stack's first pane takes
    /// its place and its share.
    pub(crate) fn close(&mut self, pane: T) -> bool {
        if matches!(self.root, Node::Pane(_)) {
            return false;
        }
        if self.master() == Some(pane) {
            let heir = self.root.stack_first();
            self.root.remove(heir);
            self.root.normalise();
            self.root.swap(pane, heir);
        } else if self.root.remove(pane) {
            self.root.normalise();
        } else {
            return false;
        }
        true
    }

    /// Each in the other's place.
    pub(crate) fn swap(&mut self, a: T, b: T) -> Result<(), Refusal> {
        self.holds(a)?;
        self.holds(b)?;
        self.root.swap(a, b);
        Ok(())
    }

    /// `pane` and the master swap places; the master swaps with the stack's first pane.
    pub(crate) fn promote(&mut self, pane: T) -> Result<(), Refusal> {
        self.holds(pane)?;
        let master = self.master().ok_or(Refusal::NotMasterStack)?;
        let other = if pane == master { self.root.stack_first() } else { master };
        self.swap(pane, other)
    }

    fn holds(&self, pane: T) -> Result<(), Refusal> {
        if self.panes().contains(&pane) { Ok(()) } else { Err(Refusal::NoPane) }
    }

    /// Every split's children even; when there is a master, its share is `master`'s.
    pub(crate) fn equalize(&mut self, room: Room, master: Master) -> Result<(), Refusal> {
        let shaped = self.master().is_some();
        self.change(room, |root| {
            root.even_all();
            if shaped {
                root.set_master_share(master.share);
            }
        })
    }

    /// The children of the split at `node` (as `Border::node` says) even; the root's, when there
    /// is a master, the master's share `master`'s.
    pub(crate) fn equalize_node(&mut self, node: &[usize], room: Room, master: Master) -> Result<(), Refusal> {
        let shaped = node.is_empty() && self.master().is_some();
        self.change(room, |root| {
            if let Some(Node::Split { children, .. }) = root.at_mut(node) {
                even(children);
            }
            if shaped {
                root.set_master_share(master.share);
            }
        })
    }

    /// The panes in their mode's shape. Master stack: the first in front order the master
    /// (`master` its share), the others the stack in that order, on the side the root split has
    /// it now. BSP: as `equalize`.
    pub(crate) fn retile(&mut self, room: Room, master: Master) -> Result<(), Refusal> {
        match self.mode {
            Mode::MasterStack => {
                let dir = self.root.dir().unwrap_or(master.stack.dir());
                self.stacked(dir, room, master.share)
            }
            Mode::Bsp => self.equalize(room, master),
        }
    }

    /// Master stack lays the panes out in its shape with the stack where `master` has it, and
    /// is refused when they do not fit it; BSP keeps the tree.
    pub(crate) fn set_mode(&mut self, mode: Mode, room: Room, master: Master) -> Result<(), Refusal> {
        if mode == Mode::MasterStack {
            self.stacked(master.stack.dir(), room, master.share)?;
        }
        self.mode = mode;
        Ok(())
    }

    /// The first pane in front order and the others in a split along `dir`, the first with
    /// `share` of it.
    fn stacked(&mut self, dir: Dir, room: Room, share: f32) -> Result<(), Refusal> {
        let panes = self.panes();
        self.change(room, |root| *root = master_stack(&panes, dir, share))
    }

    /// Every `row` a `column` and every `column` a `row`, the shares kept: the stack at the
    /// master's right goes below it, and back.
    pub(crate) fn transpose(&mut self, room: Room) -> Result<(), Refusal> {
        self.change(room, Node::transpose)
    }

    /// `change` made to a copy of the tree, which is kept, in normal form, unless it leaves a
    /// pane smaller than `MIN_COLS` × `MIN_ROWS` that was not already as small: a pane the
    /// window shrank does not stop changes elsewhere.
    fn change(&mut self, room: Room, change: impl FnOnce(&mut Node<T>)) -> Result<(), Refusal> {
        let mut root = self.root.clone();
        change(&mut root);
        root.normalise();
        self.check(&root, room)?;
        self.root = root;
        Ok(())
    }

    /// Whether `root` may take the tree's place: no pane smaller than `MIN_COLS` × `MIN_ROWS`
    /// that is not already as small.
    fn check(&self, root: &Node<T>, room: Room) -> Result<(), Refusal> {
        let (before, after) = (arranged(&self.root, room), arranged(root, room));
        let shrunk = after.tiles.iter().any(|(pane, t)| {
            let small = t.cols < MIN_COLS || t.rows < MIN_ROWS;
            small && before.tile(*pane).is_none_or(|was| t.cols < was.cols.min(MIN_COLS) || t.rows < was.rows.min(MIN_ROWS))
        });
        if shrunk { Err(Refusal::TooSmall) } else { Ok(()) }
    }
}

impl<T: Copy + PartialEq> Node<T> {
    fn collect(&self, out: &mut Vec<T>) {
        match self {
            Self::Pane(pane) => out.push(*pane),
            Self::Split { children, .. } => children.iter().for_each(|(_, c)| c.collect(out)),
        }
    }

    fn count(&self) -> usize {
        match self {
            Self::Pane(_) => 1,
            Self::Split { children, .. } => children.iter().map(|(_, c)| c.count()).sum(),
        }
    }

    fn first(&self) -> T {
        match self {
            Self::Pane(pane) => *pane,
            Self::Split { children, .. } => children[0].1.first(),
        }
    }

    /// The direction of the split this is.
    fn dir(&self) -> Option<Dir> {
        match self {
            Self::Pane(_) => None,
            Self::Split { dir, .. } => Some(*dir),
        }
    }

    fn master(&self) -> Option<T> {
        match self {
            Self::Split { children, .. } if children.len() == 2 => match children[0].1 {
                Self::Pane(pane) => Some(pane),
                Self::Split { .. } => None,
            },
            _ => None,
        }
    }

    /// The first pane of the stack, of a tree of master stack's shape.
    fn stack_first(&self) -> T {
        match self {
            Self::Split { children, .. } => children[1].1.first(),
            Self::Pane(pane) => *pane,
        }
    }

    fn set_master_share(&mut self, master: f32) {
        if let Self::Split { children, .. } = self {
            children[0].0 = master;
            children[1].0 = 1.0 - master;
        }
    }

    /// At the end of the root split's last child, a split across the root whose children share
    /// its length evenly; a pane alone is the master, and `new` the stack where `master` has it.
    fn push_on_stack(&mut self, new: T, master: Master) {
        let Self::Split { dir, children } = self else {
            let old = std::mem::replace(self, Self::Pane(new));
            *self = Self::Split { dir: master.stack.dir(), children: vec![(master.share, old), (1.0 - master.share, Self::Pane(new))] };
            return;
        };
        let (_, last) = children.last_mut().expect("a split has children");
        match last {
            Self::Split { children: stack, .. } => {
                stack.push((0.0, Self::Pane(new)));
                even(stack);
            }
            Self::Pane(_) => {
                let old = std::mem::replace(last, Self::Pane(new));
                *last = Self::Split { dir: dir.across(), children: vec![(0.5, old), (0.5, Self::Pane(new))] };
            }
        }
    }

    fn transpose(&mut self) {
        if let Self::Split { dir, children } = self {
            *dir = dir.across();
            children.iter_mut().for_each(|(_, c)| c.transpose());
        }
    }

    /// The leaf `at` split for `new` at `side`, `new` taking `part` of it.
    fn split(&mut self, at: T, new: T, side: Side, part: f32) {
        let Some(leaf) = self.leaf_mut(at) else { return };
        let (dir, after) = side.split();
        let (at, new) = ((1.0 - part, Self::Pane(at)), (part, Self::Pane(new)));
        let children = if after { vec![at, new] } else { vec![new, at] };
        *leaf = Self::Split { dir, children };
    }

    fn leaf_mut(&mut self, pane: T) -> Option<&mut Self> {
        match self {
            Self::Pane(p) if *p == pane => Some(self),
            Self::Pane(_) => None,
            Self::Split { children, .. } => children.iter_mut().find_map(|(_, c)| c.leaf_mut(pane)),
        }
    }

    /// Takes the leaf `pane` out of its split, leaving the tree to be put in normal form.
    fn remove(&mut self, pane: T) -> bool {
        let Self::Split { children, .. } = self else { return false };
        if let Some(at) = children.iter().position(|(_, c)| matches!(c, Self::Pane(p) if *p == pane)) {
            children.remove(at);
            return true;
        }
        children.iter_mut().any(|(_, c)| c.remove(pane))
    }

    fn swap(&mut self, a: T, b: T) {
        match self {
            Self::Pane(p) if *p == a => *p = b,
            Self::Pane(p) if *p == b => *p = a,
            Self::Pane(_) => {}
            Self::Split { children, .. } => children.iter_mut().for_each(|(_, c)| c.swap(a, b)),
        }
    }

    /// The node at `path`: the children's places taken from here down.
    pub(crate) fn at(&self, path: &[usize]) -> Option<&Self> {
        match (path, self) {
            ([], _) => Some(self),
            ([first, rest @ ..], Self::Split { children, .. }) => children.get(*first)?.1.at(rest),
            (_, Self::Pane(_)) => None,
        }
    }

    fn at_mut(&mut self, path: &[usize]) -> Option<&mut Self> {
        match (path, self) {
            ([], node) => Some(node),
            ([first, rest @ ..], Self::Split { children, .. }) => children.get_mut(*first)?.1.at_mut(rest),
            (_, Self::Pane(_)) => None,
        }
    }

    fn even_all(&mut self) {
        if let Self::Split { children, .. } = self {
            even(children);
            children.iter_mut().for_each(|(_, c)| c.even_all());
        }
    }

    /// Splits of one child become that child, a split of its parent's `dir` gives the parent
    /// its children (their shares times its own), and every split's shares add up to 1, kept in
    /// proportion: the normal form a tree handed on has too.
    fn normalise(&mut self) {
        layout::normalise(self);
    }
}

impl<T> layout::Tree for Node<T> {
    type Share = f32;

    fn split_mut(&mut self) -> Option<(Dir, &mut Vec<(f32, Self)>)> {
        match self {
            Self::Pane(_) => None,
            Self::Split { dir, children } => Some((*dir, children)),
        }
    }

    fn weight(share: f32) -> f64 {
        f64::from(share.max(0.0))
    }

    /// Adding up to 1; even when the weights add up to nothing.
    fn shares(weights: &[f64]) -> Vec<f32> {
        let total: f64 = weights.iter().sum();
        let even = 1.0 / weights.len() as f32;
        weights.iter().map(|w| if total > 0.0 && total.is_finite() { (w / total) as f32 } else { even }).collect()
    }
}

fn even<T>(children: &mut [(f32, Node<T>)]) {
    let share = 1.0 / children.len() as f32;
    children.iter_mut().for_each(|(s, _)| *s = share);
}

/// The first of `panes` the master with `share` of a split along `dir`, the others the stack
/// across it.
fn master_stack<T: Copy>(panes: &[T], dir: Dir, share: f32) -> Node<T> {
    match panes {
        [] => unreachable!("a layout has a pane"),
        [one] => Node::Pane(*one),
        [first, rest @ ..] => {
            let stack = match rest {
                [one] => Node::Pane(*one),
                _ => Node::Split { dir: dir.across(), children: rest.iter().map(|p| (1.0 / rest.len() as f32, Node::Pane(*p))).collect() },
            };
            Node::Split { dir, children: vec![(share, Node::Pane(*first)), (1.0 - share, stack)] }
        }
    }
}

#[cfg(test)]
mod tests;
