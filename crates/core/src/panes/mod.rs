//! How a window's terminal area is shared among its panes: the layout mode, the tree of rows and
//! columns, and the rectangles it comes to. Knows nothing of the window.

/// A rectangle, buffer pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Rect {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) w: f32,
    pub(crate) h: f32,
}

impl Rect {
    pub(crate) const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub(crate) fn right(&self) -> f32 {
        self.x + self.w
    }

    pub(crate) fn bottom(&self) -> f32 {
        self.y + self.h
    }

    /// `by` in from every side.
    pub(crate) fn inset(self, by: f32) -> Self {
        Self { x: self.x + by, y: self.y + by, w: (self.w - 2.0 * by).max(0.0), h: (self.h - 2.0 * by).max(0.0) }
    }

    /// Whether the two share more than an edge.
    pub(crate) fn meets(&self, other: &Self) -> bool {
        self.x < other.right() && other.x < self.right() && self.y < other.bottom() && other.y < self.bottom()
    }

    /// Left, top, width and height.
    pub(crate) fn tuple(self) -> (f32, f32, f32, f32) {
        (self.x, self.y, self.w, self.h)
    }
}

pub(crate) use subline_terminal_proto::layout::{Dir, Mode};
use subline_terminal_proto::{self as proto, layout};

mod arrange;
mod dock;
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

    /// The master, in master stack while the tree is of its shape: a `row` of two whose first
    /// is a pane. The second is the stack. BSP has none, whatever the tree's shape.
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

    /// `new` where the mode puts a new pane: at the end of the stack (`master` the master's
    /// share when the stack begins), or halving `focus` along its longer side.
    pub(crate) fn add(&mut self, new: T, focus: T, room: Room, master: f32) -> Result<(), Refusal> {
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
        self.holds(at)?;
        self.change(room, |root| root.split(at, new, side))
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

    /// Every split's children even; when there is a master, its share is `master`.
    pub(crate) fn equalize(&mut self, room: Room, master: f32) -> Result<(), Refusal> {
        let shaped = self.master().is_some();
        self.change(room, |root| {
            root.even_all();
            if shaped {
                root.set_master_share(master);
            }
        })
    }

    /// The children of the split at `node` (as `Border::node` says) even; the root's, when there
    /// is a master, the master's share `master`.
    pub(crate) fn equalize_node(&mut self, node: &[usize], room: Room, master: f32) -> Result<(), Refusal> {
        let shaped = node.is_empty() && self.master().is_some();
        self.change(room, |root| {
            if let Some(Node::Split { children, .. }) = root.at_mut(node) {
                even(children);
            }
            if shaped {
                root.set_master_share(master);
            }
        })
    }

    /// The panes in their mode's shape. Master stack: the first in front order the master
    /// (`master` its share), the others stacked at its right in that order. BSP: as `equalize`.
    pub(crate) fn retile(&mut self, room: Room, master: f32) -> Result<(), Refusal> {
        match self.mode {
            Mode::MasterStack => {
                let panes = self.panes();
                self.change(room, |root| *root = master_stack(&panes, master))
            }
            Mode::Bsp => self.equalize(room, master),
        }
    }

    /// Master stack retiles the panes into its shape, and is refused when they do not fit it;
    /// BSP keeps the tree.
    pub(crate) fn set_mode(&mut self, mode: Mode, room: Room, master: f32) -> Result<(), Refusal> {
        let before = std::mem::replace(&mut self.mode, mode);
        if mode == Mode::MasterStack
            && let Err(refusal) = self.retile(room, master)
        {
            self.mode = before;
            return Err(refusal);
        }
        Ok(())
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

    fn master(&self) -> Option<T> {
        match self {
            Self::Split { dir: Dir::Row, children } if children.len() == 2 => match children[0].1 {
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

    /// At the end of the root `row`'s last child, a `column` whose children share its height
    /// evenly; with no root `row`, the root at the left and `new` at its right.
    fn push_on_stack(&mut self, new: T, master: f32) {
        let Self::Split { dir: Dir::Row, children } = self else {
            let old = std::mem::replace(self, Self::Pane(new));
            *self = Self::Split { dir: Dir::Row, children: vec![(master, old), (1.0 - master, Self::Pane(new))] };
            return;
        };
        let (_, last) = children.last_mut().expect("a split has children");
        match last {
            Self::Split { dir: Dir::Column, children: stack } => {
                stack.push((0.0, Self::Pane(new)));
                even(stack);
            }
            _ => {
                let old = std::mem::replace(last, Self::Pane(new));
                *last = Self::Split { dir: Dir::Column, children: vec![(0.5, old), (0.5, Self::Pane(new))] };
            }
        }
    }

    fn split(&mut self, at: T, new: T, side: Side) {
        let Some(leaf) = self.leaf_mut(at) else { return };
        let (dir, after) = side.split();
        let (one, two) = if after { (at, new) } else { (new, at) };
        *leaf = Self::Split { dir, children: vec![(0.5, Self::Pane(one)), (0.5, Self::Pane(two))] };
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
    /// proportion.
    fn normalise(&mut self) {
        let Self::Split { dir, children } = self else { return };
        let dir = *dir;
        let mut out = Vec::with_capacity(children.len());
        for (share, mut child) in std::mem::take(children) {
            child.normalise();
            match child {
                Self::Split { dir: inner, children: grand } if inner == dir => out.extend(grand.into_iter().map(|(s, c)| (share * s, c))),
                child => out.push((share, child)),
            }
        }
        scale(&mut out);
        if out.len() == 1 {
            *self = out.pop().expect("one child").1;
        } else {
            *children = out;
        }
    }
}

fn even<T>(children: &mut [(f32, Node<T>)]) {
    let share = 1.0 / children.len() as f32;
    children.iter_mut().for_each(|(s, _)| *s = share);
}

/// The shares in proportion, adding up to 1; even when they add up to nothing.
fn scale<T>(children: &mut [(f32, Node<T>)]) {
    let total: f32 = children.iter().map(|(s, _)| s.max(0.0)).sum();
    if total > 0.0 && total.is_finite() {
        children.iter_mut().for_each(|(s, _)| *s = s.max(0.0) / total);
    } else {
        even(children);
    }
}

/// The first of `panes` the master, the others stacked at its right.
fn master_stack<T: Copy>(panes: &[T], master: f32) -> Node<T> {
    match panes {
        [] => unreachable!("a layout has a pane"),
        [one] => Node::Pane(*one),
        [first, rest @ ..] => {
            let stack = match rest {
                [one] => Node::Pane(*one),
                _ => Node::Split { dir: Dir::Column, children: rest.iter().map(|p| (1.0 / rest.len() as f32, Node::Pane(*p))).collect() },
            };
            Node::Split { dir: Dir::Row, children: vec![(master, Node::Pane(*first)), (1.0 - master, stack)] }
        }
    }
}

#[cfg(test)]
mod tests;
