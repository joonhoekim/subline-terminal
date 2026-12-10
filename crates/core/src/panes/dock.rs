//! A pane dragged by its header: where letting it go at a point would put it, and putting it
//! there.

use super::*;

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

impl<T: Copy + PartialEq> Layout<T> {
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
        if !root.remove(pane) {
            // Alone, or not in the tree: there is nowhere else to put it.
            return root;
        }
        root.normalise();
        match dock {
            Dock::Beside(other, side) => root.split(other, pane, side, 0.5),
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
}
