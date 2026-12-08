//! The rectangles a tree of panes comes to in the terminal area: each pane's tile and grid, the
//! borders between them, the least room they take, and a border moved.

use super::*;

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
}

impl<T: Copy + PartialEq> Node<T> {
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
}

pub(super) fn arranged<T: Copy + PartialEq>(root: &Node<T>, room: Room) -> Arranged<T> {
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
