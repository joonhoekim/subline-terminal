//! How a window's terminal area is shared among its panes: the layout mode, the tree of rows and
//! columns, and the rectangles it comes to. Knows nothing of the window.

/// A rectangle, buffer pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    /// `by` in from every side.
    pub fn inset(self, by: f32) -> Self {
        Self { x: self.x + by, y: self.y + by, w: (self.w - 2.0 * by).max(0.0), h: (self.h - 2.0 * by).max(0.0) }
    }

    /// Whether the two share more than an edge.
    pub fn meets(&self, other: &Self) -> bool {
        self.x < other.right() && other.x < self.right() && self.y < other.bottom() && other.y < self.bottom()
    }

    /// Left, top, width and height.
    pub fn tuple(self) -> (f32, f32, f32, f32) {
        (self.x, self.y, self.w, self.h)
    }
}

/// Where a new pane goes, and the shape the panes are tiled back into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// A big pane at the left, the others stacked at its right.
    #[default]
    MasterStack,
    /// The focused pane halved along its longer side.
    #[expect(dead_code, reason = "chosen from the settings and the palette once panes can be added")]
    Bsp,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Self::MasterStack => "master-stack",
            Self::Bsp => "bsp",
        }
    }
}

/// How a split lays its children out: side by side, or stacked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(test), expect(dead_code, reason = "split once panes can be added"))]
pub enum Dir {
    Row,
    Column,
}

impl Dir {
    pub fn name(self) -> &'static str {
        match self {
            Self::Row => "row",
            Self::Column => "column",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(test), expect(dead_code, reason = "split once panes can be added"))]
pub enum Node<T> {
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
pub struct Layout<T> {
    mode: Mode,
    root: Node<T>,
}

/// Where a pane is, buffer pixels, and the grid that fits it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tile {
    /// The pane's share of the terminal area.
    pub rect: Rect,
    /// The row along its top that names it, when the window has more than one pane.
    pub header: Option<Rect>,
    /// Below the header: what the pane's screen, bars and lines lie in.
    pub body: Rect,
    /// Inside the margin: where its cells go, from the top left.
    pub text: Rect,
    pub cols: u16,
    pub rows: u16,
}

/// Where two neighbouring children of a split meet.
#[derive(Debug, Clone, PartialEq)]
pub struct Border {
    /// The split: the children's places taken from the root down.
    pub node: Vec<usize>,
    /// Between child `after` and the next one.
    pub after: usize,
    /// The line drawn there, a pixel across.
    pub line: Rect,
}

/// The rectangles a layout comes to in an area.
#[derive(Debug, Clone)]
pub struct Arranged<T> {
    /// Each pane's, in front order: left to right and top to bottom through the tree.
    pub tiles: Vec<(T, Tile)>,
    pub borders: Vec<Border>,
}

impl<T: Copy + PartialEq> Arranged<T> {
    pub fn tile(&self, pane: T) -> Option<&Tile> {
        self.tiles.iter().find(|(p, _)| *p == pane).map(|(_, t)| t)
    }
}

impl<T: Copy + PartialEq> Layout<T> {
    /// One pane, alone.
    pub fn new(mode: Mode, pane: T) -> Self {
        Self { mode, root: Node::Pane(pane) }
    }

    /// The panes as `root` has them.
    #[cfg(test)]
    pub fn with_root(mode: Mode, root: Node<T>) -> Self {
        Self { mode, root }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn root(&self) -> &Node<T> {
        &self.root
    }

    /// The panes in front order: left to right and top to bottom through the tree.
    pub fn panes(&self) -> Vec<T> {
        let mut out = Vec::new();
        self.root.collect(&mut out);
        out
    }

    /// The panes in `area`: each pane's length along a split is its share of the split's,
    /// rounded down so that whole cells fill it inside its margins (`pad`) and header; the last
    /// child takes what is left. Panes have a header a row high when there is more than one.
    pub fn arrange(&self, area: Rect, cell: (f32, f32), pad: f32) -> Arranged<T> {
        let header = if self.root.panes() > 1 { cell.1 } else { 0.0 };
        let mut out = Arranged { tiles: Vec::new(), borders: Vec::new() };
        arrange(&self.root, area, (None, None), &Metrics { cell, pad, header }, &mut Vec::new(), &mut out);
        out
    }
}

impl<T: Copy> Node<T> {
    fn collect(&self, out: &mut Vec<T>) {
        match self {
            Self::Pane(pane) => out.push(*pane),
            Self::Split { children, .. } => children.iter().for_each(|(_, c)| c.collect(out)),
        }
    }

    fn panes(&self) -> usize {
        match self {
            Self::Pane(_) => 1,
            Self::Split { children, .. } => children.iter().map(|(_, c)| c.panes()).sum(),
        }
    }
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
    let mut at = start;
    for (i, (share, child)) in children.iter().enumerate() {
        let last = i + 1 == children.len();
        let (size, given) = if last {
            ((start + length - at).max(0.0), None)
        } else {
            let k = ((share * length - over) / unit).floor().max(0.0);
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

    fn split(dir: Dir, children: Vec<(f32, Node<u32>)>) -> Node<u32> {
        Node::Split { dir, children }
    }

    fn arranged(root: Node<u32>) -> Arranged<u32> {
        Layout { mode: Mode::MasterStack, root }.arrange(AREA, CELL, PAD)
    }

    fn rect(a: &Arranged<u32>, pane: u32) -> Rect {
        a.tile(pane).unwrap().rect
    }

    #[test]
    fn one_pane_takes_the_area_without_a_header() {
        let a = Layout::new(Mode::MasterStack, 7).arrange(AREA, CELL, PAD);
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
        let a = Layout { mode: Mode::MasterStack, root }.arrange(Rect { x: 0.0, y: 0.0, w: 1040.0, h: 600.0 }, (10.0, 20.0), pad);
        assert_eq!(a.tile(1).unwrap().cols, 50);
        let (two, three) = (a.tile(2).unwrap(), a.tile(3).unwrap());
        assert_eq!(two.rows, ((300.0 - 2.0 * pad - 20.0) / 20.0).floor() as u16);
        assert_eq!(two.cols, three.cols, "the column's width is counted once");
    }
}
