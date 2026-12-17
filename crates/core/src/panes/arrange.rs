//! The rectangles a tree of panes comes to in the terminal area: each pane's tile and grid, the
//! borders between them, the least room they take, and a border moved.

use super::{fold::Moved, *};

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
    /// It shows its header alone: what `cols` and `rows` hold is no grid for its session.
    pub(crate) folded: bool,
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
    /// takes what is left. Panes have a header when there is more than one.
    pub(crate) fn arrange(&self, room: Room) -> Arranged<T> {
        arranged(&self.root, &self.shut(), room)
    }

    /// `pane` alone over the whole area, with no header; the others hidden, with the tiles they
    /// have in the tree in the room grown to the least it takes (`least_room`).
    pub(crate) fn arrange_alone(&self, pane: T, room: Room) -> Arranged<T> {
        let mut out = arranged(&Node::Pane(pane), &[], room);
        out.hidden = arranged(&self.root, &self.shut(), self.least_room(room)).tiles.into_iter().filter(|(p, _)| *p != pane).collect();
        out
    }

    /// `pane` over the area but for the panes' headers, its own too, along the top in front
    /// order: one under another, or side by side in as few columns as keep them to a quarter
    /// of the height. None when that leaves `pane` less than `MIN_ROWS`. The panes are hidden
    /// as `arrange_alone` has them.
    pub(crate) fn arrange_titled(&self, pane: T, room: Room) -> Option<Arranged<T>> {
        let panes = self.panes();
        let (area, header) = (room.area, room.header);
        let most = (area.w / (f32::from(FOLDED_COLS) * room.cell.0 + 2.0 * room.pad)).floor().max(1.0) as usize;
        let rows = |columns: usize| panes.len().div_ceil(columns);
        let columns = (1..most).find(|c| rows(*c) as f32 * header <= area.h / 4.0).unwrap_or(most);
        let top = rows(columns) as f32 * header;
        if area.h - top < f32::from(MIN_ROWS) * room.cell.1 + 2.0 * room.pad {
            return None;
        }
        let mut out = self.arrange_alone(pane, Room { area: Rect { y: area.y + top, h: area.h - top, ..area }, ..room });
        let m = Metrics { cell: room.cell, pad: room.pad, header, shut: &[] as &[T] };
        let w = (area.w / columns as f32).floor();
        let (_, shown) = out.tiles.pop()?;
        for (i, id) in panes.into_iter().enumerate() {
            let x = area.x + (i % columns) as f32 * w;
            let end = if i % columns + 1 == columns { area.right() } else { x + w };
            let title = Rect { x, y: area.y + (i / columns) as f32 * header, w: end - x, h: header };
            let tile = if id == pane { Tile { header: Some(title), ..shown } } else { Tile { folded: true, ..tile(title, (None, None), &m) } };
            out.tiles.push((id, tile));
        }
        out.hidden = self.arrange_alone(pane, room).hidden;
        Some(out)
    }

    /// The least the panes take across and down, buffer pixels: `MIN_COLS` × `MIN_ROWS` in
    /// each, inside its margins and under its header; a folded one its header.
    pub(crate) fn least(&self, cell: (f32, f32), pad: f32, header: f32) -> (f32, f32) {
        let header = if self.root.count() > 1 { header } else { 0.0 };
        let m = Metrics { cell, pad, header, shut: &self.shut() };
        self.root.least((MIN_COLS, MIN_ROWS), &m)
    }

    /// Whether the area holds the least the panes take (`least`): the shares are not looked at,
    /// so a pane may still be smaller than `MIN_COLS` × `MIN_ROWS` where its share is.
    pub(crate) fn fits(&self, room: Room) -> bool {
        let (w, h) = self.least(room.cell, room.pad, room.header);
        room.area.w + 0.01 >= w && room.area.h + 0.01 >= h
    }

    /// The room, its area grown to the least the panes take where it is smaller.
    pub(crate) fn least_room(&self, room: Room) -> Room {
        let (w, h) = self.least(room.cell, room.pad, room.header);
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
    /// change. A child it would leave less than `LEAST_COLS` × `LEAST_ROWS` folds, its panes
    /// all, when another pane stays open, and else the border stops there; a folded one given
    /// that room opens. Whether it moved.
    pub(crate) fn move_border(&mut self, node: &[usize], after: usize, at: f32, room: Room) -> bool {
        let Some(Node::Split { dir, children }) = self.root.at(node) else { return false };
        let (Some((one, _)), Some((two, _))) = (children.get(after), children.get(after + 1)) else { return false };
        let (dir, pair, now) = (*dir, one + two, *one);
        let a = self.arrange(room);
        let child = |i: usize| [node, &[i]].concat();
        let (Some(first), Some(second)) = (self.span(&a, &child(after)), self.span(&a, &child(after + 1))) else { return false };
        let (start, end, unit) = match dir {
            Dir::Row => (first.x, second.right(), room.cell.0),
            Dir::Column => (first.y, second.bottom(), room.cell.1),
        };
        if end <= start {
            return false;
        }
        let one = (at - start + unit / 2.0).clamp(0.0, end - start);
        match self.fold_between(node, after, (one, end - start - one), room) {
            Moved::Folded => return true,
            Moved::Still => return false,
            Moved::Open => {}
        }
        let shares = |share: f32| {
            move |root: &mut Node<T>| {
                if let Some(Node::Split { children, .. }) = root.at_mut(node) {
                    (children[after].0, children[after + 1].0) = (share, pair - share);
                }
            }
        };
        let wanted = self.share_at(node, after, at + unit / 2.0, room).clamp(0.0, pair);
        let moved = |l: &Self| l.arrange(room).tiles != a.tiles;
        let mut tried = self.root.clone();
        shares(wanted)(&mut tried);
        if self.check_least(&tried, room, (LEAST_COLS, LEAST_ROWS)).is_ok() {
            self.root = tried;
            return moved(self);
        }
        // The share is kept while it fits: halved toward the one wanted, to well under a pixel.
        let (mut fits, mut not) = (now, wanted);
        for _ in 0..24 {
            let mid = (fits + not) / 2.0;
            let mut tried = self.root.clone();
            shares(mid)(&mut tried);
            if self.check_least(&tried, room, (LEAST_COLS, LEAST_ROWS)).is_ok() {
                fits = mid;
            } else {
                not = mid;
            }
        }
        if fits == now {
            return false;
        }
        shares(fits)(&mut self.root);
        moved(self)
    }

    /// The rectangle the split at `node` takes in `a`: its panes' together.
    pub(super) fn span(&self, a: &Arranged<T>, node: &[usize]) -> Option<Rect> {
        let mut panes = Vec::new();
        self.root.at(node)?.collect(&mut panes);
        panes.iter().filter_map(|p| a.tile(*p)).map(|t| t.rect).reduce(|r, t| {
            let (x, y) = (r.x.min(t.x), r.y.min(t.y));
            Rect { x, y, w: r.right().max(t.right()) - x, h: r.bottom().max(t.bottom()) - y }
        })
    }
}

impl<T: Copy + PartialEq> Node<T> {
    /// The least it takes across and down, buffer pixels, each pane `pane` cells inside its
    /// margins and header or, folded, its header: side by side the sum, else the most.
    pub(super) fn least(&self, pane: (u16, u16), m: &Metrics<T>) -> (f32, f32) {
        match self {
            Self::Pane(p) if m.shut.contains(p) => (m.folded_width(), m.header),
            Self::Pane(_) => (f32::from(pane.0) * m.cell.0 + 2.0 * m.pad, f32::from(pane.1) * m.cell.1 + 2.0 * m.pad + m.header),
            Self::Split { dir, children } => children.iter().map(|(_, c)| c.least(pane, m)).fold((0.0, 0.0), |(w, h), (cw, ch)| match dir {
                Dir::Row => (w + cw, h.max(ch)),
                Dir::Column => (w.max(cw), h + ch),
            }),
        }
    }

    /// Its length along `dir` when it is folded whole: every pane in it folded.
    pub(super) fn folded_along(&self, dir: Dir, m: &Metrics<T>) -> Option<f32> {
        let mut panes = Vec::new();
        self.collect(&mut panes);
        let (w, h) = panes.iter().all(|p| m.shut.contains(p)).then(|| self.least((0, 0), m))?;
        Some(if dir == Dir::Row { w } else { h })
    }
}

/// The rectangles of the panes of `root` in the room, those of `shut` folded.
pub(super) fn arranged<T: Copy + PartialEq>(root: &Node<T>, shut: &[T], room: Room) -> Arranged<T> {
    let mut out = Arranged { tiles: Vec::new(), borders: Vec::new(), hidden: Vec::new() };
    arrange(root, room.area, (None, None), &Metrics::of(root, shut, room), &mut Vec::new(), &mut out);
    out
}

pub(super) struct Metrics<'a, T> {
    cell: (f32, f32),
    pad: f32,
    header: f32,
    /// The panes folded.
    shut: &'a [T],
}

impl<'a, T: Copy + PartialEq> Metrics<'a, T> {
    pub(super) fn of(root: &Node<T>, shut: &'a [T], room: Room) -> Self {
        let header = if root.count() > 1 { room.header } else { 0.0 };
        Self { cell: room.cell, pad: room.pad, header, shut }
    }

    fn folded_width(&self) -> f32 {
        f32::from(FOLDED_COLS) * self.cell.0 + 2.0 * self.pad
    }
}

/// `cells` is the columns and rows a split already gave `rect` the room of, when it did: a
/// length counted back from them in floats may fall a hair short of the last cell.
fn arrange<T: Copy + PartialEq>(node: &Node<T>, rect: Rect, cells: (Option<u16>, Option<u16>), m: &Metrics<T>, path: &mut Vec<usize>, out: &mut Arranged<T>) {
    let (dir, children) = match node {
        Node::Pane(pane) => return out.tiles.push((*pane, Tile { folded: m.shut.contains(pane), ..tile(rect, cells, m) })),
        Node::Split { dir, children } => (*dir, children),
    };
    let (start, length, unit, over) = match dir {
        Dir::Row => (rect.x, rect.w, m.cell.0, 2.0 * m.pad),
        Dir::Column => (rect.y, rect.h, m.cell.1, 2.0 * m.pad + m.header),
    };
    let lengths = Lengths::of(dir, children, length, m);
    let (mut at, mut ideal) = (start, start);
    for (i, (share, child)) in children.iter().enumerate() {
        let (size, given) = match lengths.fixed[i] {
            Some(fixed) => {
                ideal += fixed;
                (fixed.min((start + length - at).max(0.0)), None)
            }
            None => {
                ideal += share * lengths.scale;
                if lengths.last == Some(i) {
                    let after: f32 = lengths.fixed[i + 1..].iter().flatten().sum();
                    ((start + length - after - at).max(0.0), None)
                } else {
                    // Whole cells up to where the shares so far end: a border moved leaves the
                    // others be.
                    let k = ((ideal - at - over) / unit + 1e-3).floor().max(0.0);
                    (over + k * unit, Some(k as u16))
                }
            }
        };
        let (part, cells) = match dir {
            Dir::Row => (Rect { x: at, w: size, ..rect }, (given, cells.1)),
            Dir::Column => (Rect { y: at, h: size, ..rect }, (cells.0, given)),
        };
        path.push(i);
        arrange(child, part, cells, m, path, out);
        path.pop();
        at += size;
        if i + 1 < children.len() {
            let line = match dir {
                Dir::Row => Rect { x: at.floor(), y: rect.y, w: 1.0, h: rect.h },
                Dir::Column => Rect { x: rect.x, y: at.floor(), w: rect.w, h: 1.0 },
            };
            out.borders.push(Border { node: path.clone(), after: i, line });
        }
    }
}

/// How a split's length goes to its children: those folded whole take what their headers take,
/// and the others the rest by their shares. Folded all, side by side they share the length, and
/// one above another they leave what is under them empty.
pub(super) struct Lengths {
    /// Each child's length, of those folded.
    pub(super) fixed: Vec<Option<f32>>,
    /// The length a share of 1 comes to, of those not folded.
    pub(super) scale: f32,
    /// The last of those not folded, which takes the pixels left over.
    last: Option<usize>,
}

impl Lengths {
    pub(super) fn of<T: Copy + PartialEq>(dir: Dir, children: &[(f32, Node<T>)], length: f32, m: &Metrics<T>) -> Self {
        let mut fixed: Vec<Option<f32>> = children.iter().map(|(_, c)| c.folded_along(dir, m)).collect();
        if dir == Dir::Row && fixed.iter().all(Option::is_some) {
            fixed.fill(None);
        }
        let rest = (length - fixed.iter().flatten().sum::<f32>()).max(0.0);
        let open: f32 = children.iter().zip(&fixed).filter(|(_, f)| f.is_none()).map(|((s, _), _)| s).sum();
        let scale = if fixed.iter().all(Option::is_none) || open <= 0.0 { rest } else { rest / open };
        let last = fixed.iter().rposition(Option::is_none);
        Self { fixed, scale, last }
    }
}

fn tile<T>(rect: Rect, cells: (Option<u16>, Option<u16>), m: &Metrics<T>) -> Tile {
    let header = (m.header > 0.0).then_some(Rect { h: m.header.min(rect.h), ..rect });
    let body = Rect { y: rect.y + m.header, h: (rect.h - m.header).max(0.0), ..rect };
    let text = body.inset(m.pad);
    let cols = cells.0.unwrap_or_else(|| (text.w / m.cell.0).floor() as u16).max(2);
    let rows = cells.1.unwrap_or_else(|| (text.h / m.cell.1).floor() as u16).max(1);
    Tile { rect, header, body, text, cols, rows, folded: false }
}
