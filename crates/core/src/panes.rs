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

/// Where a pane dragged by its header goes when it is let go.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Dock<T> {
    /// At a side of another pane, the two halving its place.
    Beside(T, Side),
    /// In another pane's place, and that pane in its.
    Swap(T),
    /// Along a whole side of the terminal area, taking a third of it.
    Edge(Side),
}

/// What letting a dragged pane go at a point would do: where it docks, and the rectangle it
/// would have there, or why it cannot go there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Zone<T> {
    pub(crate) dock: Dock<T>,
    pub(crate) place: Result<Rect, Refusal>,
}

/// A layout made again from a `proto::Layout`.
#[derive(Debug, Clone)]
pub(crate) struct Restored<T> {
    pub(crate) layout: Layout<T>,
    pub(crate) focus: T,
    pub(crate) zoom: bool,
}

/// Where a pane is, buffer pixels, and the grid that fits it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Tile {
    /// The pane's share of the terminal area.
    pub(crate) rect: Rect,
    /// The row along its top that names it, when the window has more than one pane.
    pub(crate) header: Option<Rect>,
    /// Below the header: what the pane's screen, bars and lines lie in.
    pub(crate) body: Rect,
    /// Inside the margin: where its cells go, from the top left.
    pub(crate) text: Rect,
    pub(crate) cols: u16,
    pub(crate) rows: u16,
}

/// Where two neighbouring children of a split meet.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Border {
    /// The split: the children's places taken from the root down.
    pub(crate) node: Vec<usize>,
    /// Between child `after` and the next one.
    pub(crate) after: usize,
    /// The line drawn there, a pixel across.
    pub(crate) line: Rect,
}

/// The rectangles a layout comes to in an area.
#[derive(Debug, Clone)]
pub(crate) struct Arranged<T> {
    /// Each pane's shown, in front order: left to right and top to bottom through the tree.
    pub(crate) tiles: Vec<(T, Tile)>,
    pub(crate) borders: Vec<Border>,
    /// While one pane is shown alone, the others with the tiles they have in the tree.
    pub(crate) hidden: Vec<(T, Tile)>,
}

impl<T: Copy + PartialEq> Arranged<T> {
    /// The pane's tile, shown or not.
    pub(crate) fn tile(&self, pane: T) -> Option<&Tile> {
        self.tiles.iter().chain(&self.hidden).find(|(p, _)| *p == pane).map(|(_, t)| t)
    }

    /// Whether every pane has `MIN_COLS` × `MIN_ROWS` or more.
    #[cfg(test)]
    pub(crate) fn fits(&self) -> bool {
        self.tiles.iter().all(|(_, t)| t.cols >= MIN_COLS && t.rows >= MIN_ROWS)
    }

    /// The pane toward `side` of `from`: of those whose edge meets that one of `from` along some
    /// length, the one focused last by `recent` (the latest first), else the first in front
    /// order.
    pub(crate) fn neighbour(&self, from: T, side: Side, recent: &[T]) -> Option<T> {
        const NEAR: f32 = 0.5;
        let r = self.tile(from)?.rect;
        let along = |a: f32, a_end: f32, b: f32, b_end: f32| a < b_end - NEAR && b < a_end - NEAR;
        let meets = |c: Rect| match side {
            Side::Left => (c.right() - r.x).abs() < NEAR && along(c.y, c.bottom(), r.y, r.bottom()),
            Side::Right => (c.x - r.right()).abs() < NEAR && along(c.y, c.bottom(), r.y, r.bottom()),
            Side::Top => (c.bottom() - r.y).abs() < NEAR && along(c.x, c.right(), r.x, r.right()),
            Side::Bottom => (c.y - r.bottom()).abs() < NEAR && along(c.x, c.right(), r.x, r.right()),
        };
        self.tiles
            .iter()
            .enumerate()
            .filter(|(_, (p, t))| *p != from && meets(t.rect))
            .min_by_key(|(i, (p, _))| (recent.iter().position(|q| q == p).unwrap_or(usize::MAX), *i))
            .map(|(_, (p, _))| *p)
    }

    /// The border nearest a point within `reach` of its line across, and along it.
    pub(crate) fn border_at(&self, (x, y): (f32, f32), reach: f32) -> Option<&Border> {
        let off = |b: &Border| {
            let l = b.line;
            let (across, along) = if l.h > l.w { (x - l.x - 0.5, (l.y..=l.bottom()).contains(&y)) } else { (y - l.y - 0.5, (l.x..=l.right()).contains(&x)) };
            along.then_some(across.abs()).filter(|d| *d <= reach)
        };
        self.borders.iter().filter_map(|b| off(b).map(|d| (d, b))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, b)| b)
    }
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

    /// The panes in the room: each pane's length along a split is its share of the split's,
    /// rounded down so that whole cells fill it inside its margins and header; the last child
    /// takes what is left. Panes have a header a row high when there is more than one.
    pub(crate) fn arrange(&self, room: Room) -> Arranged<T> {
        arranged(&self.root, room)
    }

    /// `pane` alone over the whole area, with no header; the others hidden, with the tiles they
    /// have in the tree in the room grown to the least it takes (`least_room`).
    pub(crate) fn arrange_alone(&self, pane: T, room: Room) -> Arranged<T> {
        let mut out = arranged(&Node::Pane(pane), room);
        out.hidden = arranged(&self.root, self.least_room(room)).tiles.into_iter().filter(|(p, _)| *p != pane).collect();
        out
    }

    /// The least the panes take across and down, buffer pixels: `MIN_COLS` × `MIN_ROWS` in
    /// each, inside its margins and under its header.
    pub(crate) fn least(&self, cell: (f32, f32), pad: f32) -> (f32, f32) {
        let header = if self.root.count() > 1 { cell.1 } else { 0.0 };
        let pane = (f32::from(MIN_COLS) * cell.0 + 2.0 * pad, f32::from(MIN_ROWS) * cell.1 + 2.0 * pad + header);
        self.root.least(pane)
    }

    /// Whether the area holds the least the panes take (`least`): the shares are not looked at,
    /// so a pane may still be smaller than `MIN_COLS` × `MIN_ROWS` where its share is.
    pub(crate) fn fits(&self, room: Room) -> bool {
        let (w, h) = self.least(room.cell, room.pad);
        room.area.w + 0.01 >= w && room.area.h + 0.01 >= h
    }

    /// The room, its area grown to the least the panes take where it is smaller.
    pub(crate) fn least_room(&self, room: Room) -> Room {
        let (w, h) = self.least(room.cell, room.pad);
        Room { area: Rect { w: room.area.w.max(w), h: room.area.h.max(h), ..room.area }, ..room }
    }

    /// The border between `pane` and what is toward `side` of it, at the level of the tree where
    /// the two meet: its split, the child before it, and where it is along the split (buffer
    /// pixels, the end of that child).
    pub(crate) fn border_beside(&self, pane: T, side: Side, room: Room) -> Option<(Vec<usize>, usize, f32)> {
        let a = self.arrange(room);
        let r = a.tile(pane)?.rect;
        let (dir, _) = side.split();
        let at = match side {
            Side::Left => r.x,
            Side::Right => r.right(),
            Side::Top => r.y,
            Side::Bottom => r.bottom(),
        };
        a.borders
            .iter()
            .find(|b| {
                let l = b.line;
                let ours = matches!(self.root.at(&b.node), Some(Node::Split { dir: d, .. }) if *d == dir);
                let (on, along) = match dir {
                    Dir::Row => (l.x == at.floor(), l.y <= r.y + 0.5 && l.bottom() >= r.bottom() - 0.5),
                    Dir::Column => (l.y == at.floor(), l.x <= r.x + 0.5 && l.right() >= r.right() - 0.5),
                };
                ours && on && along
            })
            .map(|b| (b.node.clone(), b.after, at))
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

    /// The border between child `after` of the split at `node` and the next one moved to `at`,
    /// buffer pixels along the split, to the nearest cell: only those two children's shares
    /// change, and the border stops where a pane would become smaller than `MIN_COLS` ×
    /// `MIN_ROWS`. Whether it moved.
    pub(crate) fn move_border(&mut self, node: &[usize], after: usize, at: f32, room: Room) -> bool {
        let Some(Node::Split { dir, children }) = self.root.at(node) else { return false };
        let (Some((one, _)), Some((two, _))) = (children.get(after), children.get(after + 1)) else { return false };
        let (dir, pair, now) = (*dir, one + two, *one);
        let before: f32 = children[..after].iter().map(|(s, _)| s).sum();
        let a = self.arrange(room);
        let Some(whole) = self.span(&a, node) else { return false };
        let (start, length, unit) = match dir {
            Dir::Row => (whole.x, whole.w, room.cell.0),
            Dir::Column => (whole.y, whole.h, room.cell.1),
        };
        if length <= 0.0 {
            return false;
        }
        let shares = |share: f32| {
            move |root: &mut Node<T>| {
                if let Some(Node::Split { children, .. }) = root.at_mut(node) {
                    (children[after].0, children[after + 1].0) = (share, pair - share);
                }
            }
        };
        let wanted = ((at - start + unit / 2.0) / length - before).clamp(0.0, pair);
        let moved = |l: &Self| l.arrange(room).tiles != a.tiles;
        if self.change(room, shares(wanted)).is_ok() {
            return moved(self);
        }
        // The share is kept while it fits: halved toward the one wanted, to well under a pixel.
        let (mut fits, mut not) = (now, wanted);
        for _ in 0..24 {
            let mid = (fits + not) / 2.0;
            let mut tried = self.root.clone();
            shares(mid)(&mut tried);
            if self.check(&tried, room).is_ok() {
                fits = mid;
            } else {
                not = mid;
            }
        }
        fits != now && self.change(room, shares(fits)).is_ok() && moved(self)
    }

    /// The rectangle the split at `node` takes in `a`: its panes' together.
    fn span(&self, a: &Arranged<T>, node: &[usize]) -> Option<Rect> {
        let mut panes = Vec::new();
        self.root.at(node)?.collect(&mut panes);
        panes.iter().filter_map(|p| a.tile(*p)).map(|t| t.rect).reduce(|r, t| {
            let (x, y) = (r.x.min(t.x), r.y.min(t.y));
            Rect { x, y, w: r.right().max(t.right()) - x, h: r.bottom().max(t.bottom()) - y }
        })
    }

    /// What letting `pane` go at `at` would do, judged on the rectangles the panes have now
    /// (buffer pixels): along the terminal area's side within `band` of it, else beside the pane
    /// there at the side of the triangle its diagonals cut that `at` is in, or in its place in
    /// the middle half of its width and height. None where nothing would change: outside the
    /// area, over `pane` itself, or where the tree would keep its shape.
    pub(crate) fn drop_zone(&self, pane: T, at: (f32, f32), band: f32, room: Room) -> Option<Zone<T>> {
        let area = room.area;
        let (x, y) = at;
        if self.root.count() < 2 || self.holds(pane).is_err() || x < area.x || x >= area.right() || y < area.y || y >= area.bottom() {
            return None;
        }
        let edges = [(Side::Left, x - area.x), (Side::Right, area.right() - x), (Side::Top, y - area.y), (Side::Bottom, area.bottom() - y)];
        let edge = edges.into_iter().filter(|(_, d)| *d < band).min_by(|a, b| a.1.total_cmp(&b.1));
        let dock = match edge {
            Some((side, _)) => Dock::Edge(side),
            None => {
                let a = self.arrange(room);
                let (over, tile) = a.tiles.iter().find(|(_, t)| x >= t.rect.x && x < t.rect.right() && y >= t.rect.y && y < t.rect.bottom())?;
                if *over == pane {
                    return None;
                }
                let r = tile.rect;
                let (dx, dy) = ((x - r.x) / r.w - 0.5, (y - r.y) / r.h - 0.5);
                match (dx.abs() < 0.25 && dy.abs() < 0.25, dx.abs() > dy.abs()) {
                    (true, _) => Dock::Swap(*over),
                    (false, true) => Dock::Beside(*over, if dx < 0.0 { Side::Left } else { Side::Right }),
                    (false, false) => Dock::Beside(*over, if dy < 0.0 { Side::Top } else { Side::Bottom }),
                }
            }
        };
        let root = self.root.docked(pane, dock);
        if root.same_shape(&self.root) {
            return None;
        }
        let place = self.check(&root, room).map(|()| arranged(&root, room).tile(pane).expect("the pane docked is in the tree").rect);
        Some(Zone { dock, place })
    }

    /// `pane` taken out of the tree and put where `dock` says, or swapped with the pane named.
    pub(crate) fn dock(&mut self, pane: T, dock: Dock<T>, room: Room) -> Result<(), Refusal> {
        self.holds(pane)?;
        if let Dock::Beside(other, _) | Dock::Swap(other) = dock
            && (other == pane || self.holds(other).is_err())
        {
            return Err(Refusal::NoPane);
        }
        self.change(room, |root| *root = root.docked(pane, dock))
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

    /// The layout as it is handed on, each pane by the name of its session.
    pub(crate) fn to_proto(&self, focus: T, zoom: bool, name: impl Fn(T) -> String) -> proto::Layout {
        let focus = self.panes().iter().position(|p| *p == focus).unwrap_or_default();
        proto::Layout { mode: self.mode, root: self.root.to_proto(&name), focus: focus as u32, zoom }
    }

    /// The layout `saved` was made from; none when no pane is left. `open` gives each session's
    /// pane, in front order, or none for one not to be shown: that pane is taken out as
    /// `proto::Layout::retain` takes it out (as `close` closes it), as is a session's second pane.
    pub(crate) fn from_proto(saved: &proto::Layout, mut open: impl FnMut(&str) -> Option<T>) -> Option<Restored<T>> {
        let mut saved = saved.clone();
        let mut opened: Vec<(String, T)> = Vec::new();
        let kept = saved.retain(|name| {
            if opened.iter().any(|(n, _)| n == name) {
                return false;
            }
            open(name).map(|pane| opened.push((name.to_owned(), pane))).is_some()
        });
        if !kept {
            return None;
        }
        let mut names = Vec::new();
        let mut root = indexed(&saved.root, &mut names)?;
        root.normalise();
        let pane = |i: usize| opened.iter().find(|(n, _)| *n == names[i]).expect("a pane kept was opened").1;
        Some(Restored { layout: Layout { mode: saved.mode, root }.map(pane), focus: pane(saved.focus as usize), zoom: saved.zoom })
    }

    fn map<U>(self, f: impl Fn(T) -> U) -> Layout<U> {
        Layout { mode: self.mode, root: self.root.map(&f) }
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

    /// Across and down, with each pane taking `pane`: side by side the sum, else the most.
    fn least(&self, pane: (f32, f32)) -> (f32, f32) {
        match self {
            Self::Pane(_) => pane,
            Self::Split { dir, children } => children.iter().map(|(_, c)| c.least(pane)).fold((0.0, 0.0), |(w, h), (cw, ch)| match dir {
                Dir::Row => (w + cw, h.max(ch)),
                Dir::Column => (w.max(cw), h + ch),
            }),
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

    /// The tree, in normal form, with `pane` taken out and put where `dock` says; swapped, each
    /// pane in the other's place.
    fn docked(&self, pane: T, dock: Dock<T>) -> Self {
        let mut root = self.clone();
        if let Dock::Swap(other) = dock {
            root.swap(pane, other);
            return root;
        }
        if !root.remove(pane) {
            // Alone, or not in the tree: there is nowhere else to put it.
            return root;
        }
        root.normalise();
        match dock {
            Dock::Beside(other, side) => root.split(other, pane, side),
            Dock::Edge(side) => {
                let (dir, after) = side.split();
                let rest = std::mem::replace(&mut root, Self::Pane(pane));
                let (third, rest) = ((1.0 / 3.0, Self::Pane(pane)), (2.0 / 3.0, rest));
                root = Self::Split { dir, children: if after { vec![rest, third] } else { vec![third, rest] } };
            }
            Dock::Swap(_) => unreachable!("swapped above"),
        }
        root.normalise();
        root
    }

    /// Whether the two have the same splits with the same panes in them, whatever their shares.
    fn same_shape(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Pane(a), Self::Pane(b)) => a == b,
            (Self::Split { dir, children }, Self::Split { dir: d, children: c }) => {
                dir == d && children.len() == c.len() && children.iter().zip(c).all(|((_, a), (_, b))| a.same_shape(b))
            }
            _ => false,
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

    fn to_proto(&self, name: &impl Fn(T) -> String) -> layout::Node {
        match self {
            Self::Pane(pane) => layout::Node::Pane(name(*pane)),
            Self::Split { dir, children } => layout::Node::Split {
                dir: *dir,
                children: permille(children.iter().map(|(s, _)| *s)).into_iter().zip(children).map(|(p, (_, c))| (p, c.to_proto(name))).collect(),
            },
        }
    }

    fn map<U>(self, f: &impl Fn(T) -> U) -> Node<U> {
        match self {
            Self::Pane(pane) => Node::Pane(f(pane)),
            Self::Split { dir, children } => Node::Split { dir, children: children.into_iter().map(|(s, c)| (s, c.map(f))).collect() },
        }
    }
}

/// `node` with each pane its place in front order, the names in that order in `names`; splits
/// with no children left out.
fn indexed(node: &layout::Node, names: &mut Vec<String>) -> Option<Node<usize>> {
    match node {
        layout::Node::Pane(name) => {
            names.push(name.clone());
            Some(Node::Pane(names.len() - 1))
        }
        layout::Node::Split { dir, children } => {
            let children: Vec<_> = children.iter().filter_map(|(p, c)| Some((f32::from((*p).max(1)), indexed(c, names)?))).collect();
            (!children.is_empty()).then_some(Node::Split { dir: *dir, children })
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

/// Shares adding up to 1 as permille adding up to 1000: each the difference of the running
/// totals rounded.
fn permille(shares: impl ExactSizeIterator<Item = f32>) -> Vec<u16> {
    let count = shares.len();
    let (mut total, mut before) = (0.0_f64, 0_u16);
    shares
        .enumerate()
        .map(|(i, share)| {
            total += f64::from(share);
            let upto = if i + 1 == count { 1000 } else { ((total * 1000.0).round() as u16).clamp(before, 1000) };
            let part = upto - before;
            before = upto;
            part
        })
        .collect()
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

/// `restore MODE NODE [focus N] [zoom]`: a node is `pane NAME`, or a split's `row` or `column`,
/// the count of its children, and each child's share in permille before it. A name is always
/// one word, whatever is in it.
pub(crate) fn write_args(saved: &proto::Layout) -> Vec<String> {
    let mut out = vec!["restore".to_owned(), saved.mode.name().to_owned()];
    write_node(&saved.root, &mut out);
    if saved.focus != 0 {
        out.extend(["focus".to_owned(), saved.focus.to_string()]);
    }
    if saved.zoom {
        out.push("zoom".to_owned());
    }
    out
}

fn write_node(node: &layout::Node, out: &mut Vec<String>) {
    match node {
        layout::Node::Pane(name) => out.extend(["pane".to_owned(), name.clone()]),
        layout::Node::Split { dir, children } => {
            out.extend([dir.name().to_owned(), children.len().to_string()]);
            for (share, child) in children {
                out.push(share.to_string());
                write_node(child, out);
            }
        }
    }
}

/// What `write_args` wrote; none when the words are not all of one layout.
pub(crate) fn read_args(words: &[&str]) -> Option<proto::Layout> {
    let ["restore", mode, rest @ ..] = words else { return None };
    let mode = Mode::named(mode)?;
    let (root, rest) = read_node(rest)?;
    let (focus, rest) = match rest {
        ["focus", n, rest @ ..] => (n.parse().ok()?, rest),
        _ => (0, rest),
    };
    let zoom = match rest {
        [] => false,
        ["zoom"] => true,
        _ => return None,
    };
    Some(proto::Layout { mode, root, focus, zoom })
}

fn read_node<'a, 'w>(words: &'a [&'w str]) -> Option<(layout::Node, &'a [&'w str])> {
    match words {
        ["pane", name, rest @ ..] => Some((layout::Node::Pane(name.to_string()), rest)),
        [dir, count, rest @ ..] => {
            let dir = Dir::named(dir)?;
            let count: usize = count.parse().ok()?;
            if count == 0 || count > rest.len() {
                return None;
            }
            let mut rest = rest;
            let mut children = Vec::with_capacity(count);
            for _ in 0..count {
                let (share, more) = rest.split_first()?;
                let (child, more) = read_node(more)?;
                children.push((share.parse().ok()?, child));
                rest = more;
            }
            Some((layout::Node::Split { dir, children }, rest))
        }
        _ => None,
    }
}

fn arranged<T: Copy + PartialEq>(root: &Node<T>, room: Room) -> Arranged<T> {
    let header = if root.count() > 1 { room.cell.1 } else { 0.0 };
    let mut out = Arranged { tiles: Vec::new(), borders: Vec::new(), hidden: Vec::new() };
    arrange(root, room.area, (None, None), &Metrics { cell: room.cell, pad: room.pad, header }, &mut Vec::new(), &mut out);
    out
}

struct Metrics {
    cell: (f32, f32),
    pad: f32,
    header: f32,
}

/// `cells` is the columns and rows a split already gave `rect` the room of, when it did: a
/// length counted back from them in floats may fall a hair short of the last cell.
fn arrange<T: Copy>(node: &Node<T>, rect: Rect, cells: (Option<u16>, Option<u16>), m: &Metrics, path: &mut Vec<usize>, out: &mut Arranged<T>) {
    let (dir, children) = match node {
        Node::Pane(pane) => return out.tiles.push((*pane, tile(rect, cells, m))),
        Node::Split { dir, children } => (*dir, children),
    };
    let (start, length, unit, over) = match dir {
        Dir::Row => (rect.x, rect.w, m.cell.0, 2.0 * m.pad),
        Dir::Column => (rect.y, rect.h, m.cell.1, 2.0 * m.pad + m.header),
    };
    let (mut at, mut ideal) = (start, start);
    for (i, (share, child)) in children.iter().enumerate() {
        let last = i + 1 == children.len();
        ideal += share * length;
        let (size, given) = if last {
            ((start + length - at).max(0.0), None)
        } else {
            // Whole cells up to where the shares so far end: a border moved leaves the others be.
            let k = ((ideal - at - over) / unit + 1e-3).floor().max(0.0);
            (over + k * unit, Some(k as u16))
        };
        let (part, cells) = match dir {
            Dir::Row => (Rect { x: at, w: size, ..rect }, (given, cells.1)),
            Dir::Column => (Rect { y: at, h: size, ..rect }, (cells.0, given)),
        };
        path.push(i);
        arrange(child, part, cells, m, path, out);
        path.pop();
        at += size;
        if !last {
            let line = match dir {
                Dir::Row => Rect { x: at.floor(), y: rect.y, w: 1.0, h: rect.h },
                Dir::Column => Rect { x: rect.x, y: at.floor(), w: rect.w, h: 1.0 },
            };
            out.borders.push(Border { node: path.clone(), after: i, line });
        }
    }
}

fn tile(rect: Rect, cells: (Option<u16>, Option<u16>), m: &Metrics) -> Tile {
    let header = (m.header > 0.0).then_some(Rect { h: m.header.min(rect.h), ..rect });
    let body = Rect { y: rect.y + m.header, h: (rect.h - m.header).max(0.0), ..rect };
    let text = body.inset(m.pad);
    let cols = cells.0.unwrap_or_else(|| (text.w / m.cell.0).floor() as u16).max(2);
    let rows = cells.1.unwrap_or_else(|| (text.h / m.cell.1).floor() as u16).max(1);
    Tile { rect, header, body, text, cols, rows }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: (f32, f32) = (10.0, 20.0);
    const PAD: f32 = 4.0;
    const AREA: Rect = Rect { x: 30.0, y: 40.0, w: 1003.0, h: 611.0 };
    const ROOM: Room = Room { area: AREA, cell: CELL, pad: PAD };

    fn split(dir: Dir, children: Vec<(f32, Node<u32>)>) -> Node<u32> {
        Node::Split { dir, children }
    }

    fn arranged(root: Node<u32>) -> Arranged<u32> {
        Layout { mode: Mode::MasterStack, root }.arrange(ROOM)
    }

    fn rect(a: &Arranged<u32>, pane: u32) -> Rect {
        a.tile(pane).unwrap().rect
    }

    #[test]
    fn one_pane_takes_the_area_without_a_header() {
        let a = Layout::new(Mode::MasterStack, 7).arrange(ROOM);
        let t = a.tile(7).unwrap();
        assert_eq!((t.rect, t.body, t.header), (AREA, AREA, None));
        assert_eq!(t.text, Rect { x: 34.0, y: 44.0, w: 995.0, h: 603.0 });
        assert_eq!((t.cols, t.rows), (99, 30), "whole cells inside the margins");
        assert!(a.borders.is_empty());
    }

    #[test]
    fn children_take_their_shares_rounded_down_to_whole_cells() {
        let a = arranged(split(Dir::Row, vec![(0.5, Node::Pane(1)), (0.25, Node::Pane(2)), (0.25, Node::Pane(3))]));
        // 501.5 and 250.75 of 1003, less the margins, down to whole cells: 49 and 24 cells.
        assert_eq!([1, 2, 3].map(|p| rect(&a, p).w), [498.0, 248.0, 257.0]);
        assert_eq!([1, 2, 3].map(|p| a.tile(p).unwrap().cols), [49, 24, 24]);
        for p in [1, 2] {
            let t = a.tile(p).unwrap();
            assert_eq!(t.text.w, t.cols as f32 * CELL.0, "no pixel to spare in pane {p}");
        }
        assert_eq!([1, 2, 3].map(|p| rect(&a, p).x), [30.0, 528.0, 776.0], "each right after the one before");
        assert!([1, 2, 3].iter().all(|&p| rect(&a, p).y == AREA.y && rect(&a, p).h == AREA.h), "the whole height");
    }

    #[test]
    fn the_last_child_takes_the_pixels_left_over() {
        let a = arranged(split(Dir::Row, vec![(0.5, Node::Pane(1)), (0.5, Node::Pane(2))]));
        let (one, two) = (a.tile(1).unwrap(), a.tile(2).unwrap());
        assert_eq!(one.rect.w + two.rect.w, AREA.w);
        assert_eq!(two.rect.right(), AREA.right());
        assert_eq!((one.rect.w, two.rect.w), (498.0, 505.0));
        assert_eq!((one.cols, two.cols), (49, 49));
        assert_eq!(two.text.w - two.cols as f32 * CELL.0, 7.0, "beyond its whole cells");
    }

    #[test]
    fn with_more_than_one_pane_each_has_a_header_a_row_high() {
        let a = arranged(split(Dir::Column, vec![(0.5, Node::Pane(1)), (0.5, Node::Pane(2))]));
        let (one, two) = (a.tile(1).unwrap(), a.tile(2).unwrap());
        assert_eq!(one.header, Some(Rect { h: CELL.1, ..one.rect }));
        assert_eq!(two.header, Some(Rect { h: CELL.1, ..two.rect }));
        assert_eq!((one.body.y, one.body.h), (one.rect.y + CELL.1, one.rect.h - CELL.1));
        assert_eq!(one.text.y, one.rect.y + CELL.1 + PAD, "the margin below the header");
        // 305.5 less the header and the margins: 13 rows, and the header kept out of them.
        assert_eq!((one.rect.h, one.rows), (288.0, 13));
        assert_eq!(one.text.h, 13.0 * CELL.1);
        assert_eq!((two.rect.y, two.rect.h, two.rows), (328.0, 323.0, 14));
    }

    #[test]
    fn splits_nest_and_their_borders_are_where_children_meet() {
        // A master at the left, two stacked at its right, the lower split in two across.
        let stack = split(Dir::Column, vec![(0.5, Node::Pane(2)), (0.5, split(Dir::Row, vec![(0.5, Node::Pane(3)), (0.5, Node::Pane(4))]))]);
        let root = split(Dir::Row, vec![(0.6, Node::Pane(1)), (0.4, stack)]);
        assert_eq!(Layout { mode: Mode::MasterStack, root: root.clone() }.panes(), [1, 2, 3, 4], "front order");
        let a = arranged(root);
        assert_eq!(a.tiles.iter().map(|(p, _)| *p).collect::<Vec<_>>(), [1, 2, 3, 4], "tiles in front order");
        let (one, two, three, four) = (rect(&a, 1), rect(&a, 2), rect(&a, 3), rect(&a, 4));
        assert_eq!((one.w, one.h), (598.0, AREA.h));
        assert_eq!((two.x, two.w, two.y, two.h), (628.0, 405.0, 40.0, 288.0));
        assert_eq!((three.x, three.y, three.w), (628.0, 328.0, 198.0));
        assert_eq!((four.x, four.right(), four.bottom()), (826.0, AREA.right(), AREA.bottom()));
        assert_eq!(three.h, four.h);
        let borders: Vec<_> = a.borders.iter().map(|b| (b.node.clone(), b.after, b.line)).collect();
        assert_eq!(
            borders,
            [
                (vec![], 0, Rect { x: 628.0, y: 40.0, w: 1.0, h: AREA.h }),
                (vec![1], 0, Rect { x: 628.0, y: 328.0, w: 405.0, h: 1.0 }),
                (vec![1, 1], 0, Rect { x: 826.0, y: 328.0, w: 1.0, h: 323.0 }),
            ]
        );
    }

    #[test]
    fn a_split_child_has_every_cell_it_was_given_with_a_margin_floats_do_not_hold() {
        let pad = 8.0 * 130.0 / 120.0;
        let root = split(Dir::Row, vec![(0.5, Node::Pane(1)), (0.5, split(Dir::Column, vec![(0.5, Node::Pane(2)), (0.5, Node::Pane(3))]))]);
        let a = Layout { mode: Mode::MasterStack, root }.arrange(Room { area: Rect { x: 0.0, y: 0.0, w: 1040.0, h: 600.0 }, cell: (10.0, 20.0), pad });
        assert_eq!(a.tile(1).unwrap().cols, 50);
        let (two, three) = (a.tile(2).unwrap(), a.tile(3).unwrap());
        assert_eq!(two.rows, ((300.0 - 2.0 * pad - 20.0) / 20.0).floor() as u16);
        assert_eq!(two.cols, three.cols, "the column's width is counted once");
    }

    const MASTER: f32 = 0.667;

    fn pane(p: u32) -> Node<u32> {
        Node::Pane(p)
    }

    /// The tree written out, each share in permille: `row(667:1 333:2)`.
    fn shape(node: &Node<u32>) -> String {
        match node {
            Node::Pane(p) => p.to_string(),
            Node::Split { dir, children } => {
                let shares = permille(children.iter().map(|(s, _)| *s));
                let parts: Vec<String> = shares.iter().zip(children).map(|(p, (_, c))| format!("{p}:{}", shape(c))).collect();
                format!("{}({})", dir.name(), parts.join(" "))
            }
        }
    }

    fn stacked(count: u32) -> Layout<u32> {
        let mut l = Layout::new(Mode::MasterStack, 1);
        for p in 2..=count {
            l.add(p, 1, ROOM, MASTER).unwrap();
        }
        l
    }

    #[test]
    fn master_stack_puts_each_new_pane_at_the_end_of_the_stack() {
        let mut l = Layout::new(Mode::MasterStack, 1);
        l.add(2, 1, ROOM, MASTER).unwrap();
        assert_eq!(shape(l.root()), "row(667:1 333:2)");
        l.add(3, 2, ROOM, MASTER).unwrap();
        assert_eq!(shape(l.root()), "row(667:1 333:column(500:2 500:3))");
        l.add(4, 1, ROOM, MASTER).unwrap();
        l.add(5, 1, ROOM, MASTER).unwrap();
        assert_eq!(shape(l.root()), "row(667:1 333:column(250:2 250:3 250:4 250:5))", "four added, the stack's heights even");
        assert_eq!((l.master(), l.panes()), (Some(1), vec![1, 2, 3, 4, 5]));
        assert_eq!(l.add(6, 1, ROOM, MASTER), Err(Refusal::TooSmall), "a stack of five has less than five rows each");
        assert_eq!(l.panes(), [1, 2, 3, 4, 5], "left as it was");
    }

    #[test]
    fn a_new_pane_goes_into_the_last_child_of_a_root_row_and_beside_any_other_root() {
        let mut l = Layout::with_root(Mode::MasterStack, split(Dir::Column, vec![(0.5, pane(1)), (0.5, pane(2))]));
        l.add(3, 1, ROOM, MASTER).unwrap();
        assert_eq!(shape(l.root()), "row(667:column(500:1 500:2) 333:3)", "the old root takes the master's share");
        let mut l = Layout::with_root(Mode::MasterStack, split(Dir::Row, vec![(0.4, pane(1)), (0.3, pane(2)), (0.3, pane(3))]));
        l.add(4, 1, ROOM, MASTER).unwrap();
        assert_eq!(shape(l.root()), "row(400:1 300:2 300:column(500:3 500:4))");
    }

    #[test]
    fn closing_the_master_promotes_the_first_of_the_stack() {
        let mut l = stacked(5);
        assert!(l.close(1));
        assert_eq!(shape(l.root()), "row(667:2 333:column(333:3 334:4 333:5))");
        assert!(l.close(4), "one of the stack");
        assert_eq!(shape(l.root()), "row(667:2 333:column(500:3 500:5))");
        assert!(l.close(2));
        assert_eq!(shape(l.root()), "row(667:3 333:5)");
        assert!(l.close(3));
        assert_eq!(shape(l.root()), "5");
        assert!(!l.close(5), "the last pane stays");
        assert!(!l.close(9));
    }

    #[test]
    fn a_master_whose_stack_begins_with_a_split_takes_the_splits_first_pane() {
        let stack = split(Dir::Column, vec![(0.5, split(Dir::Row, vec![(0.5, pane(2)), (0.5, pane(3))])), (0.5, pane(4))]);
        let mut l = Layout::with_root(Mode::MasterStack, split(Dir::Row, vec![(0.6, pane(1)), (0.4, stack)]));
        assert!(l.close(1));
        assert_eq!(shape(l.root()), "row(600:2 400:column(500:3 500:4))");
    }

    #[test]
    fn out_of_master_stack_shape_closing_shares_in_proportion_and_there_is_no_master() {
        let root = split(Dir::Column, vec![(0.7, split(Dir::Row, vec![(0.6, pane(1)), (0.4, pane(2))])), (0.3, pane(3))]);
        let mut l = Layout::with_root(Mode::MasterStack, root.clone());
        assert_eq!(l.master(), None);
        assert_eq!(l.promote(2), Err(Refusal::NotMasterStack));
        assert_eq!(l.root(), &root, "promote changed nothing");
        l.equalize(ROOM, MASTER).unwrap();
        assert_eq!(shape(l.root()), "column(500:row(500:1 500:2) 500:3)", "no master's share");
        let mut l = Layout::with_root(Mode::MasterStack, root);
        assert!(l.close(1));
        assert_eq!(shape(l.root()), "column(700:2 300:3)");
        let mut l = Layout::with_root(Mode::MasterStack, split(Dir::Row, vec![(0.5, pane(1)), (0.3, pane(2)), (0.2, pane(3))]));
        assert_eq!(l.promote(2), Err(Refusal::NotMasterStack), "a row of three");
        assert!(l.close(1), "not a master: no promotion");
        assert_eq!(shape(l.root()), "row(600:2 400:3)");
    }

    #[test]
    fn promote_swaps_with_the_master_and_the_master_with_the_stacks_first() {
        let mut l = stacked(4);
        l.promote(3).unwrap();
        assert_eq!(l.panes(), [3, 2, 1, 4]);
        l.promote(3).unwrap();
        assert_eq!(l.panes(), [2, 3, 1, 4]);
        assert_eq!(shape(l.root()), "row(667:2 333:column(333:3 334:1 333:4))", "the shares stay");
    }

    #[test]
    fn equalize_gives_the_master_its_share_and_evens_the_rest() {
        let wide = Room { area: Rect { w: 3000.0, ..AREA }, ..ROOM };
        let stack = split(Dir::Column, vec![(0.7, pane(2)), (0.3, split(Dir::Row, vec![(0.6, pane(3)), (0.4, pane(4))]))]);
        let root = split(Dir::Row, vec![(0.5, pane(1)), (0.5, stack)]);
        let mut l = Layout::with_root(Mode::MasterStack, root.clone());
        l.equalize(wide, MASTER).unwrap();
        assert_eq!(shape(l.root()), "row(667:1 333:column(500:2 500:row(500:3 500:4)))");
        let mut l = Layout::with_root(Mode::MasterStack, root.clone());
        l.equalize_node(&[1], wide, MASTER).unwrap();
        assert_eq!(shape(l.root()), "row(500:1 500:column(500:2 500:row(600:3 400:4)))", "that split alone");
        let mut l = Layout::with_root(Mode::MasterStack, root.clone());
        l.equalize_node(&[], wide, MASTER).unwrap();
        assert_eq!(shape(l.root()), "row(667:1 333:column(700:2 300:row(600:3 400:4)))", "the root's border: the master's share");
        let mut l = Layout::with_root(Mode::Bsp, root.clone());
        l.equalize_node(&[], wide, MASTER).unwrap();
        assert_eq!(shape(l.root()), "row(500:1 500:column(700:2 300:row(600:3 400:4)))", "BSP has no master");
        let mut l = Layout::with_root(Mode::MasterStack, root.clone());
        assert_eq!(l.equalize(ROOM, MASTER), Err(Refusal::TooSmall), "15 columns each in the stack's row");
        assert_eq!(l.root(), &root);
    }

    #[test]
    fn bsp_halves_the_focused_pane_along_its_longer_side() {
        let mut l = Layout::new(Mode::Bsp, 1);
        l.add(2, 1, ROOM, MASTER).unwrap();
        assert_eq!(shape(l.root()), "row(500:1 500:2)", "99 columns are more than twice 30 rows");
        l.add(3, 2, ROOM, MASTER).unwrap();
        assert_eq!(shape(l.root()), "row(500:1 500:column(500:2 500:3))", "49 columns are not more than twice 29 rows");
        l.split(1, 4, Side::Right, ROOM).unwrap();
        assert_eq!(shape(l.root()), "row(250:1 250:4 500:column(500:2 500:3))", "the halves join the row they are in");
        l.split(2, 5, Side::Top, ROOM).unwrap();
        assert_eq!(shape(l.root()), "row(250:1 250:4 500:column(250:5 250:2 500:3))");
        assert_eq!(l.split(4, 6, Side::Left, ROOM), Err(Refusal::TooSmall), "12 columns each");
        l.split(3, 6, Side::Left, ROOM).unwrap();
        assert_eq!(shape(l.root()), "row(250:1 250:4 500:column(250:5 250:2 500:row(500:6 500:3)))");
    }

    #[test]
    fn nothing_is_split_below_the_smallest_pane() {
        let room = Room { area: Rect { x: 0.0, y: 0.0, w: 400.0, h: 300.0 }, ..ROOM };
        let mut l = Layout::new(Mode::Bsp, 1);
        assert_eq!(l.split(1, 2, Side::Right, room), Err(Refusal::TooSmall), "19 columns each");
        assert_eq!(l.root(), &pane(1));
        l.split(1, 2, Side::Bottom, room).unwrap();
        assert_eq!(l.split(2, 3, Side::Bottom, room), Err(Refusal::TooSmall));
        assert!(l.arrange(room).fits());
    }

    #[test]
    fn the_tree_is_kept_in_normal_form() {
        let inner = split(Dir::Column, vec![(0.5, pane(3)), (0.5, split(Dir::Column, vec![(0.5, pane(4)), (0.5, pane(5))]))]);
        let mut node = split(Dir::Row, vec![(0.5, split(Dir::Column, vec![(1.0, pane(1))])), (0.5, split(Dir::Row, vec![(0.5, pane(2)), (0.5, inner)]))]);
        node.normalise();
        assert_eq!(shape(&node), "row(500:1 250:2 250:column(500:3 250:4 250:5))");
        let mut l = Layout::with_root(
            Mode::Bsp,
            split(
                Dir::Row,
                vec![(0.5, pane(1)), (0.5, split(Dir::Column, vec![(0.5, pane(2)), (0.5, split(Dir::Row, vec![(0.5, pane(3)), (0.5, pane(4))]))]))],
            ),
        );
        assert!(l.close(2));
        assert_eq!(shape(l.root()), "row(500:1 250:3 250:4)", "a split left with one child gives its parent the children");
    }

    #[test]
    fn retiling_and_master_stack_put_the_panes_in_its_shape_and_bsp_keeps_the_tree() {
        let grid = split(Dir::Row, vec![(0.5, split(Dir::Column, vec![(0.4, pane(1)), (0.6, pane(2))])), (0.5, pane(3))]);
        let mut l = Layout::with_root(Mode::Bsp, grid.clone());
        l.retile(ROOM, MASTER).unwrap();
        assert_eq!(shape(l.root()), "row(500:column(500:1 500:2) 500:3)", "BSP: even");
        l.set_mode(Mode::MasterStack, ROOM, MASTER).unwrap();
        assert_eq!((l.mode(), shape(l.root())), (Mode::MasterStack, "row(667:1 333:column(500:2 500:3))".to_owned()));
        l.swap(1, 3).unwrap();
        l.set_mode(Mode::Bsp, ROOM, MASTER).unwrap();
        assert_eq!((l.mode(), l.panes()), (Mode::Bsp, vec![3, 2, 1]), "the tree kept");
        let three = |p: u32| split(Dir::Column, (p..p + 3).map(|p| (1.0 / 3.0, pane(p))).collect());
        let mut l = Layout::with_root(Mode::Bsp, split(Dir::Row, vec![(0.5, three(1)), (0.5, three(4))]));
        assert!(l.arrange(ROOM).fits());
        assert_eq!(l.set_mode(Mode::MasterStack, ROOM, MASTER), Err(Refusal::TooSmall), "a stack of five");
        assert_eq!((l.mode(), l.panes()), (Mode::Bsp, vec![1, 2, 3, 4, 5, 6]));
    }

    #[test]
    fn a_neighbour_is_across_the_edge_the_one_focused_last_first() {
        let l = stacked(5);
        let a = l.arrange(ROOM);
        assert_eq!(a.neighbour(1, Side::Right, &[4, 1, 2]), Some(4));
        assert_eq!(a.neighbour(1, Side::Right, &[]), Some(2), "none focused: the first in front order");
        assert_eq!(a.neighbour(3, Side::Left, &[]), Some(1));
        assert_eq!((a.neighbour(3, Side::Top, &[]), a.neighbour(3, Side::Bottom, &[])), (Some(2), Some(4)));
        assert_eq!((a.neighbour(2, Side::Top, &[]), a.neighbour(3, Side::Right, &[]), a.neighbour(1, Side::Left, &[])), (None, None, None));
        let l = Layout::with_root(Mode::Bsp, split(Dir::Column, vec![(0.5, split(Dir::Row, vec![(0.5, pane(1)), (0.5, pane(2))])), (0.5, pane(3))]));
        let a = l.arrange(ROOM);
        assert_eq!(a.neighbour(3, Side::Top, &[2]), Some(2));
        assert_eq!(a.neighbour(1, Side::Bottom, &[]), Some(3), "along a part of its edge");
    }

    #[test]
    fn next_and_previous_go_round_in_front_order() {
        let l = stacked(3);
        assert_eq!([1, 2, 3].map(|p| l.next(p)), [2, 3, 1]);
        assert_eq!([1, 2, 3].map(|p| l.previous(p)), [3, 1, 2]);
        let one = Layout::new(Mode::MasterStack, 7);
        assert_eq!((one.next(7), one.previous(7)), (7, 7));
    }

    fn named(p: u32) -> String {
        format!("s{p}")
    }

    #[test]
    fn handed_on_and_back_the_layout_is_the_same() {
        let mut l = stacked(4);
        l.split(1, 5, Side::Bottom, ROOM).unwrap();
        let saved = l.to_proto(3, true, named);
        assert_eq!((saved.mode, saved.focus, saved.zoom), (Mode::MasterStack, 3, true));
        let back = Layout::from_proto(&saved, |name| name[1..].parse().ok()).unwrap();
        assert_eq!(shape(back.layout.root()), shape(l.root()));
        assert_eq!((back.focus, back.zoom), (3, true));
    }

    #[test]
    fn permille_that_do_not_add_up_are_taken_in_proportion() {
        use layout::Node as Saved;
        let saved = |children: Vec<(u16, Saved)>| proto::Layout { mode: Mode::Bsp, root: Saved::Split { dir: Dir::Row, children }, focus: 0, zoom: false };
        let back = Layout::<u32>::from_proto(&saved(vec![(500, Saved::Pane("1".into())), (250, Saved::Pane("2".into()))]), |n| n.parse().ok()).unwrap();
        let Node::Split { children, .. } = back.layout.root() else { panic!("a split") };
        assert!((children[0].0 - 2.0 / 3.0).abs() < 1e-6 && (children[1].0 - 1.0 / 3.0).abs() < 1e-6, "{children:?}");
        let back = Layout::<u32>::from_proto(&saved(vec![(0, Saved::Pane("1".into())), (0, Saved::Pane("2".into()))]), |n| n.parse().ok()).unwrap();
        assert_eq!(shape(back.layout.root()), "row(500:1 500:2)", "nothing: even");
        let thirds = Layout::with_root(Mode::Bsp, split(Dir::Row, (1..=3).map(|p| (1.0 / 3.0, pane(p))).collect()));
        let layout::Node::Split { children, .. } = thirds.to_proto(1, false, named).root else { panic!("a split") };
        assert_eq!(children.iter().map(|(p, _)| *p).collect::<Vec<_>>(), [333, 334, 333]);
        assert_eq!(permille([0.1, 0.2, 0.3, 0.4].into_iter()).iter().sum::<u16>(), 1000);
    }

    #[test]
    fn panes_of_sessions_not_opened_are_closed_and_the_nearest_takes_the_focus() {
        let saved = stacked(4).to_proto(1, true, named);
        let without = |gone: &'static [&'static str]| move |name: &str| (!gone.contains(&name)).then(|| name[1..].parse::<u32>().unwrap());
        let back = Layout::from_proto(&saved, without(&["s1"])).unwrap();
        assert_eq!(shape(back.layout.root()), "row(667:2 333:column(501:3 499:4))", "the master gone: the stack's first promoted");
        assert_eq!((back.focus, back.zoom), (2, false), "the nearest in front order, not zoomed");
        let back = Layout::from_proto(&stacked(4).to_proto(3, true, named), without(&["s3"])).unwrap();
        assert_eq!((back.focus, back.zoom), (2, false), "of two as near, the one before");
        let back = Layout::from_proto(&saved, without(&["s3"])).unwrap();
        assert_eq!((back.focus, back.zoom), (1, true), "the focused one kept");
        assert!(Layout::from_proto(&saved, without(&["s1", "s2", "s3", "s4"])).is_none());
    }

    #[test]
    fn a_layout_is_written_as_arguments_and_read_back_whatever_its_names() {
        let names = ["with space", "tab\there", "new\nline", "--name", "", "focus", "zoom", "pane", "row", "2"];
        let mut l = Layout::new(Mode::MasterStack, 0);
        for p in 1..names.len() as u32 {
            l.root.split(l.panes()[p as usize - 1], p, if p % 2 == 0 { Side::Right } else { Side::Bottom });
        }
        let saved = l.to_proto(4, true, |p| names[p as usize].to_owned());
        let args = write_args(&saved);
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        assert_eq!(read_args(&words).as_ref(), Some(&saved));
        let unzoomed = proto::Layout { focus: 0, zoom: false, ..saved };
        let plain = write_args(&unzoomed);
        assert_eq!(plain, args[..args.len() - 3], "focus 0 and no zoom left unwritten");
        assert_eq!(read_args(&plain.iter().map(String::as_str).collect::<Vec<_>>()), Some(unzoomed));

        let example = "restore master-stack row 2 667 pane A 333 column 2 500 pane B 500 pane C focus 2 zoom";
        let read = read_args(&example.split(' ').collect::<Vec<_>>()).unwrap();
        assert_eq!((read.mode, read.focus, read.zoom), (Mode::MasterStack, 2, true));
        assert_eq!(write_args(&read).join(" "), example);
        let back = Layout::from_proto(&read, |n| Some(n.as_bytes()[0] as u32)).unwrap();
        assert_eq!(back.layout.panes(), [b'A' as u32, b'B' as u32, b'C' as u32]);
        for wrong in [
            "restore",
            "restore tabs pane A",
            "restore bsp pane",
            "restore bsp row 0",
            "restore bsp row 2 500 pane A",
            "restore bsp pane A extra",
            "restore bsp pane A zoom focus 1",
            "attach A",
        ] {
            assert_eq!(read_args(&wrong.split(' ').collect::<Vec<_>>()), None, "{wrong}");
        }
    }

    #[test]
    fn bsp_has_no_master_whatever_the_trees_shape() {
        let mut l = Layout::with_root(Mode::Bsp, split(Dir::Row, vec![(0.5, pane(1)), (0.5, split(Dir::Column, vec![(0.5, pane(2)), (0.5, pane(3))]))]));
        assert_eq!(l.master(), None);
        assert_eq!(l.promote(2), Err(Refusal::NotMasterStack));
        l.equalize(ROOM, MASTER).unwrap();
        assert_eq!(shape(l.root()), "row(500:1 500:column(500:2 500:3))", "even, no master's share");
        assert!(l.close(1));
        assert_eq!(shape(l.root()), "column(500:2 500:3)", "its place shared, nothing promoted");
    }

    #[test]
    fn a_pane_already_too_small_does_not_stop_changes_that_leave_it_be() {
        let mut l = Layout::with_root(Mode::Bsp, split(Dir::Row, vec![(0.8, pane(1)), (0.2, pane(2))]));
        assert!(l.arrange(ROOM).tile(2).unwrap().cols < MIN_COLS, "the window shrank it");
        assert_eq!(l.split(1, 3, Side::Bottom, ROOM), Ok(()));
        assert_eq!(l.split(2, 4, Side::Bottom, ROOM), Err(Refusal::TooSmall), "it would be smaller still");
    }

    #[test]
    fn a_pane_not_in_the_layout_is_refused() {
        let mut l = stacked(3);
        let before = shape(l.root());
        assert_eq!(l.add(4, 9, ROOM, MASTER), Err(Refusal::NoPane));
        assert_eq!(l.split(9, 4, Side::Right, ROOM), Err(Refusal::NoPane));
        assert_eq!(l.promote(9), Err(Refusal::NoPane));
        assert_eq!(l.swap(1, 9), Err(Refusal::NoPane));
        assert_eq!(shape(l.root()), before);
    }

    /// A point in pane `p`'s rectangle, `fx` and `fy` of its width and height in.
    fn into(l: &Layout<u32>, p: u32, fx: f32, fy: f32) -> (f32, f32) {
        let r = l.arrange(ROOM).tile(p).unwrap().rect;
        (r.x + fx * r.w, r.y + fy * r.h)
    }

    const BAND: f32 = 12.0;

    #[test]
    fn a_pane_dropped_on_another_goes_to_the_side_of_the_triangle_under_it_or_swaps_in_the_middle() {
        let l = stacked(3);
        let zone = |fx, fy| l.drop_zone(3, into(&l, 1, fx, fy), BAND, ROOM).map(|z| z.dock);
        assert_eq!(zone(0.1, 0.5), Some(Dock::Beside(1, Side::Left)));
        assert_eq!(zone(0.3, 0.1), Some(Dock::Beside(1, Side::Top)), "nearer the top than the side, for its size");
        assert_eq!(zone(0.2, 0.9), Some(Dock::Beside(1, Side::Bottom)));
        assert_eq!(zone(0.8, 0.45), Some(Dock::Beside(1, Side::Right)));
        assert_eq!(zone(0.3, 0.3), Some(Dock::Swap(1)), "in the middle half across and down");
        assert_eq!(zone(0.7, 0.7), Some(Dock::Swap(1)));
        assert_eq!(zone(0.76, 0.5), Some(Dock::Beside(1, Side::Right)), "out of the middle half");

        let one = l.arrange(ROOM).tile(1).unwrap().rect;
        let swap = l.drop_zone(3, into(&l, 1, 0.5, 0.5), BAND, ROOM).unwrap();
        assert_eq!(swap.place, Ok(one), "swapped, it takes the other's rectangle");
        let left = l.drop_zone(3, into(&l, 1, 0.1, 0.5), BAND, ROOM).unwrap();
        let Ok(place) = left.place else { panic!("{left:?}") };
        assert_eq!((place.x, place.y, place.h), (AREA.x, AREA.y, AREA.h), "the left half of the master's place");
        assert!((place.w - one.w / 2.0).abs() <= CELL.0, "{place:?} of {one:?}");

        let mut docked = l.clone();
        docked.dock(3, Dock::Beside(1, Side::Left), ROOM).unwrap();
        assert_eq!(shape(docked.root()), "row(333:3 334:1 333:2)", "the master's place halved, joining the root's row");
    }

    #[test]
    fn the_areas_edge_takes_a_third_and_comes_before_the_pane_under_it() {
        let l = stacked(3);
        let (x, y) = into(&l, 1, 0.5, 0.5);
        let at_left = |dx: f32| l.drop_zone(2, (AREA.x + dx, y), BAND, ROOM).map(|z| z.dock);
        assert_eq!(at_left(BAND - 1.0), Some(Dock::Edge(Side::Left)), "the master's own side lies in the band");
        assert_eq!(at_left(BAND + 1.0), Some(Dock::Beside(1, Side::Left)));
        assert_eq!(l.drop_zone(2, (x, AREA.bottom() - 2.0), BAND, ROOM).map(|z| z.dock), Some(Dock::Edge(Side::Bottom)));
        assert_eq!(l.drop_zone(2, (AREA.x + 1.0, AREA.bottom() - 5.0), BAND, ROOM).map(|z| z.dock), Some(Dock::Edge(Side::Left)), "the nearer edge");
        assert_eq!(l.drop_zone(2, (x, AREA.y - 1.0), BAND, ROOM), None, "outside the area");
        let zone = l.drop_zone(3, (AREA.x + 1.0, y), BAND, ROOM).unwrap();
        let Ok(place) = zone.place else { panic!("{zone:?}") };
        assert_eq!((place.x, place.h), (AREA.x, AREA.h));
        assert!((place.w - AREA.w / 3.0).abs() <= CELL.0, "a third: {place:?}");
        let mut l = l;
        l.dock(3, Dock::Edge(Side::Left), ROOM).unwrap();
        assert_eq!(shape(l.root()), "row(333:3 445:1 222:2)", "the rest keep their shares of what is left");
    }

    #[test]
    fn nothing_is_dropped_on_the_pane_itself_or_where_the_shape_stays() {
        let l = stacked(3);
        assert_eq!(l.drop_zone(2, into(&l, 2, 0.5, 0.5), BAND, ROOM), None, "on itself");
        assert_eq!(l.drop_zone(2, into(&l, 2, 0.1, 0.5), BAND, ROOM), None, "at its own side");
        assert_eq!(l.drop_zone(3, into(&l, 2, 0.5, 0.9), BAND, ROOM), None, "under the pane it is under already");
        let two = stacked(2);
        assert_eq!(two.drop_zone(2, into(&two, 1, 0.9, 0.5), BAND, ROOM), None, "at the right of the pane it is right of");
        assert_eq!(two.drop_zone(2, (AREA.right() - 1.0, AREA.y + 100.0), BAND, ROOM), None, "the right edge it is at");
        assert_eq!(two.drop_zone(1, (AREA.right() - 1.0, AREA.y + 100.0), BAND, ROOM).map(|z| z.dock), Some(Dock::Edge(Side::Right)));
        assert_eq!(Layout::new(Mode::Bsp, 1).drop_zone(1, (AREA.x + 1.0, AREA.y + 100.0), BAND, ROOM), None, "one pane");
    }

    #[test]
    fn a_drop_that_leaves_a_pane_too_small_is_refused_and_the_tree_kept() {
        let room = Room { area: Rect { x: 0.0, y: 0.0, w: 500.0, h: 600.0 }, ..ROOM };
        let mut l = Layout::with_root(Mode::Bsp, split(Dir::Row, vec![(0.5, pane(1)), (0.5, split(Dir::Column, vec![(0.5, pane(2)), (0.5, pane(3))]))]));
        let r = l.arrange(room).tile(1).unwrap().rect;
        let zone = l.drop_zone(3, (r.x + r.w * 0.9, r.y + r.h * 0.5), BAND, room).unwrap();
        assert_eq!(zone, Zone { dock: Dock::Beside(1, Side::Right), place: Err(Refusal::TooSmall) }, "12 columns each");
        let below = l.drop_zone(3, (r.x + r.w * 0.5, r.y + r.h * 0.9), BAND, room).unwrap();
        assert!(below.place.is_ok(), "below it there is room: {below:?}");
        let before = shape(l.root());
        assert_eq!(l.dock(3, zone.dock, room), Err(Refusal::TooSmall));
        assert_eq!(shape(l.root()), before);
    }

    #[test]
    fn a_border_moves_its_two_childrens_shares_to_the_nearest_cell() {
        let mut l = Layout::with_root(Mode::Bsp, split(Dir::Row, (1..=3).map(|p| (1.0 / 3.0, pane(p))).collect()));
        let three = rect(&l.arrange(ROOM), 3);
        assert!(l.move_border(&[], 0, 434.0, ROOM));
        let a = l.arrange(ROOM);
        assert_eq!(a.borders[0].line.x, 438.0, "where its cells end nearest");
        assert_eq!((rect(&a, 1).w, a.tile(1).unwrap().cols), (408.0, 40));
        assert_eq!(rect(&a, 2).x, 438.0);
        assert_eq!(rect(&a, 3), three, "the third left exactly as it was");
        assert!(!l.move_border(&[], 0, 434.0, ROOM), "already there");
        assert!(!l.move_border(&[], 2, 434.0, ROOM), "no border after the last");
        assert!(!l.move_border(&[0], 0, 434.0, ROOM), "no split there");
    }

    #[test]
    fn a_border_dragged_a_pixel_at_a_time_leaves_the_pane_beyond_it_be() {
        let mut l = Layout::with_root(Mode::Bsp, split(Dir::Row, (1..=3).map(|p| (1.0 / 3.0, pane(p))).collect()));
        let (three, start) = (rect(&l.arrange(ROOM), 3), l.arrange(ROOM).borders[0].line.x);
        let mut seen = Vec::new();
        for step in 0..=80 {
            l.move_border(&[], 0, start + step as f32, ROOM);
            let a = l.arrange(ROOM);
            assert_eq!(rect(&a, 3), three, "at {step} pixels");
            assert_eq!(a.borders[1].line.x, three.x, "the second border stays");
            seen.push(a.borders[0].line.x);
        }
        seen.dedup();
        assert_eq!(
            seen,
            [start, start + 10.0, start + 20.0, start + 30.0, start + 40.0, start + 50.0, start + 60.0, start + 70.0, start + 80.0],
            "a cell at a time"
        );
        for step in (0..=80).rev() {
            l.move_border(&[], 0, start + step as f32, ROOM);
            assert_eq!(rect(&l.arrange(ROOM), 3), three, "back at {step} pixels");
        }
        assert_eq!(l.arrange(ROOM).borders[0].line.x, start, "back where it was");
    }

    #[test]
    fn a_lone_pane_docked_stays_as_it_is() {
        let mut l = Layout::new(Mode::Bsp, 1);
        assert_eq!(l.dock(1, Dock::Edge(Side::Left), ROOM), Ok(()));
        assert_eq!(l.root(), &pane(1), "not beside itself");
    }

    #[test]
    fn a_border_dragged_too_far_stops_at_the_smallest_pane() {
        let mut l = stacked(3);
        assert!(l.move_border(&[], 0, AREA.x + 50.0, ROOM));
        assert_eq!(l.arrange(ROOM).tile(1).unwrap().cols, MIN_COLS, "the master stops at 20 columns");
        assert!(l.move_border(&[], 0, AREA.right(), ROOM));
        let a = l.arrange(ROOM);
        assert_eq!((a.tile(2).unwrap().cols, a.tile(3).unwrap().cols), (MIN_COLS, MIN_COLS), "the stack does too");
        let before = rect(&a, 1);
        assert!(l.move_border(&[1], 0, AREA.y, ROOM), "the stack's own border");
        let a = l.arrange(ROOM);
        assert_eq!(a.tile(2).unwrap().rows, MIN_ROWS);
        assert_eq!(rect(&a, 1), before, "the master's left alone");
        assert!(!l.move_border(&[1], 0, AREA.y, ROOM), "no further");
    }

    #[test]
    fn the_border_nearest_a_point_within_reach_is_found() {
        let a = stacked(3).arrange(ROOM);
        let (root, stack) = (a.borders[0].line, a.borders[1].line);
        assert_eq!(a.border_at((root.x + 3.0, AREA.y + 100.0), 4.0).map(|b| b.node.clone()), Some(vec![]));
        assert_eq!(a.border_at((root.x + 6.0, AREA.y + 100.0), 4.0), None, "out of reach");
        assert_eq!(a.border_at((root.x - 10.0, AREA.y + 100.0), 12.0).map(|b| b.after), Some(0), "a finger's reach");
        assert_eq!(a.border_at((stack.x + 50.0, stack.y - 2.0), 4.0).map(|b| b.node.clone()), Some(vec![1]));
        assert_eq!(a.border_at((root.x - 2.0, stack.y), 4.0).map(|b| b.node.clone()), Some(vec![]), "beside both: the nearer");
        assert_eq!(a.border_at((root.x - 50.0, stack.y), 4.0), None, "the stack's border does not reach into the master");
    }

    #[test]
    fn restoring_shows_a_session_once_and_gives_a_share_of_none_some_room() {
        let saved = read_args(&["restore", "bsp", "row", "3", "0", "pane", "a", "500", "pane", "b", "500", "pane", "a", "focus", "2", "zoom"]).unwrap();
        let mut next = 0;
        let restored = Layout::from_proto(&saved, |_| {
            next += 1;
            Some(next)
        })
        .unwrap();
        assert_eq!(restored.layout.panes(), [1, 2], "the second pane of a left out");
        assert!(restored.layout.arrange(ROOM).tile(1).unwrap().cols > 0);
        assert_eq!((restored.focus, restored.zoom), (2, false), "the nearest kept; not the one zoomed");
    }

    #[test]
    fn the_least_the_panes_take_adds_up_side_by_side_and_takes_the_most_across() {
        let pane_w = 20.0 * CELL.0 + 2.0 * PAD;
        let pane_h = 5.0 * CELL.1 + 2.0 * PAD;
        assert_eq!(Layout::new(Mode::MasterStack, 1).least(CELL, PAD), (pane_w, pane_h), "alone, no header");
        assert_eq!(stacked(3).least(CELL, PAD), (2.0 * pane_w, 2.0 * (pane_h + CELL.1)), "the master beside a stack of two, each with a header");
        let l = stacked(3);
        let (w, h) = l.least(CELL, PAD);
        assert!(l.fits(Room { area: Rect { w, h, ..AREA }, ..ROOM }));
        assert!(!l.fits(Room { area: Rect { w: w - 1.0, h, ..AREA }, ..ROOM }), "a pixel too narrow");
        assert!(!l.fits(Room { area: Rect { w, h: h - 1.0, ..AREA }, ..ROOM }), "a pixel too short");
        let small = Room { area: Rect { w: 100.0, h: 50.0, ..AREA }, ..ROOM };
        assert_eq!(l.least_room(small).area, Rect { w, h, ..AREA }, "grown to it");
        assert_eq!(l.least_room(ROOM), ROOM, "kept where it holds it");
    }

    #[test]
    fn a_pane_alone_takes_the_whole_area_and_the_others_keep_their_tiles() {
        let l = stacked(3);
        let a = l.arrange_alone(2, ROOM);
        let one = Layout::new(Mode::MasterStack, 2).arrange(ROOM);
        assert_eq!(a.tiles, one.tiles, "as if it were the only one: no header");
        assert!(a.borders.is_empty());
        let tree = l.arrange(ROOM);
        assert_eq!(a.hidden, vec![(1, *tree.tile(1).unwrap()), (3, *tree.tile(3).unwrap())]);
        assert_eq!(a.tile(3), tree.tile(3), "a hidden pane's tile is found too");
        assert_eq!(a.neighbour(2, Side::Left, &[]), None, "no pane shown beside it");
        let small = Room { area: Rect { w: 100.0, h: 50.0, ..AREA }, ..ROOM };
        let hidden = l.arrange_alone(2, small).tile(1).copied().unwrap();
        assert!(hidden.cols >= MIN_COLS && hidden.rows >= MIN_ROWS, "hidden in a room too small, as big as the least: {hidden:?}");
    }

    #[test]
    fn the_border_beside_a_pane_is_the_one_at_the_level_where_they_meet() {
        let l = stacked(3);
        let a = l.arrange(ROOM);
        let (master, top) = (rect(&a, 1), rect(&a, 2));
        assert_eq!(l.border_beside(1, Side::Right, ROOM), Some((vec![], 0, master.right())));
        assert_eq!(l.border_beside(1, Side::Left, ROOM), None, "the area's edge");
        assert_eq!(l.border_beside(1, Side::Bottom, ROOM), None);
        assert_eq!(l.border_beside(3, Side::Left, ROOM), Some((vec![], 0, master.right())), "the root's, along the whole stack");
        assert_eq!(l.border_beside(2, Side::Bottom, ROOM), Some((vec![1], 0, top.bottom())));
        assert_eq!(l.border_beside(3, Side::Top, ROOM), Some((vec![1], 0, top.bottom())));
        assert_eq!(l.border_beside(2, Side::Top, ROOM), None);
        let mut nested = Layout::with_root(
            Mode::Bsp,
            split(
                Dir::Row,
                vec![(0.5, pane(1)), (0.5, split(Dir::Column, vec![(0.5, pane(2)), (0.5, split(Dir::Row, vec![(0.5, pane(3)), (0.5, pane(4))]))]))],
            ),
        );
        let three = rect(&nested.arrange(ROOM), 3);
        assert_eq!(nested.border_beside(3, Side::Right, ROOM), Some((vec![1, 1], 0, three.right())), "the innermost row's");
        assert_eq!(nested.border_beside(3, Side::Left, ROOM).map(|b| b.0), Some(vec![]), "the root's");
        let (node, after, at) = nested.border_beside(3, Side::Right, ROOM).unwrap();
        assert!(nested.move_border(&node, after, at + 4.0 * CELL.0, ROOM));
        assert_eq!(nested.arrange(ROOM).tile(3).unwrap().cols, nested.arrange(ROOM).tile(4).unwrap().cols + 8, "four cells from one to the other");
    }
}
