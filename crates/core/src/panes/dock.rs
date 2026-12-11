//! A pane dragged by its header: where letting it go at a point would put it, and putting it
//! there.

use super::*;

/// Where a pane dragged by its header, or a session dragged in from the list, goes when it is
/// let go.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Dock<T> {
    /// At a side of another pane, the two halving its place.
    Beside(T, Side),
    /// In another pane's place, and that pane in its; a session dragged in is shown by it.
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

impl<T: Copy + PartialEq> Layout<T> {
    /// What letting `pane` go at `at` would do, judged on the rectangles the panes have now
    /// (buffer pixels): along the terminal area's side within `band` of it, else beside the pane
    /// there at the side of the triangle its diagonals cut that `at` is in, or in its place in
    /// the middle half of its width and height. None where nothing would change: outside the
    /// area, over `pane` itself, or where the tree would keep its shape.
    pub(crate) fn drop_zone(&self, pane: T, at: (f32, f32), band: f32, room: Room) -> Option<Zone<T>> {
        if self.root.count() < 2 || self.holds(pane).is_err() {
            return None;
        }
        let dock = self.dock_at(at, band, room).filter(|d| !matches!(d, Dock::Beside(over, _) | Dock::Swap(over) if *over == pane))?;
        let root = self.root.docked(pane, dock);
        if root.same_shape(&self.root) {
            return None;
        }
        let place = self.check(&root, room).map(|()| arranged(&root, &self.shut(), room).tile(pane).expect("the pane docked is in the tree").rect);
        Some(Zone { dock, place })
    }

    /// What letting a session dragged in from the list go at `at` would do, as `drop_zone` judges
    /// it, `new` standing for its pane: beside a pane or along a side, a new pane; in a pane's
    /// middle, that pane shows it. None outside the area.
    pub(crate) fn drop_in_zone(&self, new: T, at: (f32, f32), band: f32, room: Room) -> Option<Zone<T>> {
        let dock = self.dock_at(at, band, room)?;
        let place = match dock {
            Dock::Swap(over) => Ok(self.arrange(room).tile(over).expect("the pane under the point is in the tree").rect),
            _ => {
                let mut root = self.root.clone();
                root.dropped_in(new, dock);
                root.normalise();
                self.check(&root, room).map(|()| arranged(&root, &self.shut(), room).tile(new).expect("the pane dropped in is in the tree").rect)
            }
        };
        Some(Zone { dock, place })
    }

    /// `new` along the whole of the area's `side`, taking a third of it.
    pub(crate) fn edge(&mut self, new: T, side: Side, room: Room) -> Result<(), Refusal> {
        self.change(room, |root| root.dropped_in(new, Dock::Edge(side)))
    }

    /// Where something let go at `at` would go, on the rectangles the panes have now: along the
    /// area's side within `band` of it, else at the side of the triangle of the pane there that
    /// `at` is in, or in its place in the middle half of its width and height. None outside the
    /// area.
    fn dock_at(&self, (x, y): (f32, f32), band: f32, room: Room) -> Option<Dock<T>> {
        let area = room.area;
        if x < area.x || x >= area.right() || y < area.y || y >= area.bottom() {
            return None;
        }
        let edges = [(Side::Left, x - area.x), (Side::Right, area.right() - x), (Side::Top, y - area.y), (Side::Bottom, area.bottom() - y)];
        if let Some((side, _)) = edges.into_iter().filter(|(_, d)| *d < band).min_by(|a, b| a.1.total_cmp(&b.1)) {
            return Some(Dock::Edge(side));
        }
        let a = self.arrange(room);
        let (over, tile) = a.tiles.iter().find(|(_, t)| x >= t.rect.x && x < t.rect.right() && y >= t.rect.y && y < t.rect.bottom())?;
        let r = tile.rect;
        let (dx, dy) = ((x - r.x) / r.w - 0.5, (y - r.y) / r.h - 0.5);
        Some(match (dx.abs() < 0.25 && dy.abs() < 0.25, dx.abs() > dy.abs()) {
            (true, _) => Dock::Swap(*over),
            (false, true) => Dock::Beside(*over, if dx < 0.0 { Side::Left } else { Side::Right }),
            (false, false) => Dock::Beside(*over, if dy < 0.0 { Side::Top } else { Side::Bottom }),
        })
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
}

impl<T: Copy + PartialEq> Node<T> {
    /// The tree, in normal form, with `pane` taken out and put where `dock` says; swapped, each
    /// pane in the other's place.
    fn docked(&self, pane: T, dock: Dock<T>) -> Self {
        let mut root = self.clone();
        if let Dock::Swap(other) = dock {
            root.swap(pane, other);
            return root;
        }
        if !root.remove(pane, false) {
            // Alone, or not in the tree: there is nowhere else to put it.
            return root;
        }
        root.normalise();
        root.dropped_in(pane, dock);
        root.normalise();
        root
    }

    /// `pane`, not in the tree, put where `dock` says, leaving the tree to be put in normal
    /// form; a swap is no place for one not there.
    fn dropped_in(&mut self, pane: T, dock: Dock<T>) {
        match dock {
            Dock::Beside(other, side) => self.split(other, pane, side, 0.5),
            Dock::Edge(side) => {
                let (dir, after) = side.split();
                let rest = std::mem::replace(self, Self::Pane(pane));
                let (third, rest) = ((1.0 / 3.0, Self::Pane(pane)), (2.0 / 3.0, rest));
                *self = Self::Split { dir, children: if after { vec![rest, third] } else { vec![third, rest] } };
            }
            Dock::Swap(_) => {}
        }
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
}
