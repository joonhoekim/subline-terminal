//! A window's panes as the window hands them on: to the daemon when it closes, and to the
//! program that takes its place on a hot restart.

use serde::{Deserialize, Serialize};

/// Where a new pane goes, and the shape the panes are tiled back into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Mode {
    /// A big pane, the master, and the others in a line beside it, the stack: one above another
    /// at its right, or side by side below it.
    #[default]
    MasterStack,
    /// The focused pane halved along its longer side.
    Bsp,
    /// All the panes in one line, side by side or one above another, at the same size.
    Even,
    /// By what their sessions are: the main one big as the master, the other agents in a grid
    /// beside it, and what is neither in a low strip under the grid.
    Auto,
}

impl Mode {
    pub const ALL: [Self; 4] = [Self::MasterStack, Self::Bsp, Self::Even, Self::Auto];

    pub fn name(self) -> &'static str {
        match self {
            Self::MasterStack => "master-stack",
            Self::Bsp => "bsp",
            Self::Even => "even",
            Self::Auto => "auto",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.name() == name)
    }

    /// Whether the first of a root split's `children`, when it is a pane, is the master. In auto
    /// the columns of a grid with no strip under it are the root's children themselves.
    pub fn has_master_of(self, children: usize) -> bool {
        match self {
            Self::MasterStack => children == 2,
            Self::Auto => children >= 2,
            Self::Bsp | Self::Even => false,
        }
    }
}

/// How a split lays its children out: side by side, or stacked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

    pub fn named(name: &str) -> Option<Self> {
        [Self::Row, Self::Column].into_iter().find(|d| d.name() == name)
    }

    /// The other one.
    pub fn across(self) -> Self {
        match self {
            Self::Row => Self::Column,
            Self::Column => Self::Row,
        }
    }
}

/// A window's tree of panes as it is handed on, each pane by its session's name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedNode {
    /// A pane, by the name of the session it shows.
    Pane(String),
    /// Each child with its share of the split's length, permille; shares that do not add up to
    /// 1000 are taken in proportion.
    Split { dir: Dir, children: Vec<(u16, SavedNode)> },
}

/// A window's panes as it hands them on: the tree, how it was tiled, and the pane in front.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedLayout {
    pub mode: Mode,
    pub root: SavedNode,
    /// The focused pane, its place in front order (left to right and top to bottom through
    /// the tree) from 0.
    pub focus: u32,
    /// The focused pane alone fills the terminal area.
    pub zoom: bool,
}

/// The side of a pane a new pane is put at when that pane is split for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    Right,
    Left,
    Below,
    Above,
}

impl Side {
    pub const ALL: [Self; 4] = [Self::Right, Self::Left, Self::Below, Self::Above];

    pub fn name(self) -> &'static str {
        match self {
            Self::Right => "right",
            Self::Left => "left",
            Self::Below => "below",
            Self::Above => "above",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.name() == name)
    }

    /// The split that puts a pane at this side: a `row` for right and left, a `column` for
    /// below and above.
    pub fn dir(self) -> Dir {
        match self {
            Self::Right | Self::Left => Dir::Row,
            Self::Below | Self::Above => Dir::Column,
        }
    }
}

/// The new pane's share of the pane split for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Share {
    /// Percent of the split pane's length, 1 to 99.
    Percent(u8),
    /// Cells along the split: columns at the right or left, rows below or above; the new pane's
    /// header and margins come on top.
    Cells(u16),
}

/// Where a session shown beside another goes: at `side` of the other's pane, which is split
/// for it, taking `size` of it (half when none).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub side: Side,
    pub size: Option<Share>,
}

impl Place {
    /// The place `--side SIDE [--size SIZE]` asks for: SIZE is `N%`, `Nc` (columns, at the right
    /// or left) or `Nr` (rows, below or above). Why not, when a word cannot be read or the unit
    /// is not of the side's split.
    pub fn read(side: &str, size: Option<&str>) -> Result<Self, String> {
        let side = Side::named(side).ok_or_else(|| format!("no side {side}: right, left, below or above"))?;
        let Some(size) = size else { return Ok(Self { side, size: None }) };
        let bad = || format!("no size {size}: N% (1 to 99), Nc (columns) or Nr (rows)");
        let unit_at = size.char_indices().last().map_or(0, |(at, _)| at);
        let (number, unit) = size.split_at(unit_at);
        let share = match unit {
            "%" => Share::Percent(number.parse().ok().filter(|n| (1..=99).contains(n)).ok_or_else(bad)?),
            "c" | "r" => {
                let n: u16 = number.parse().ok().filter(|n| *n > 0).ok_or_else(bad)?;
                let (dir, what, sides) = if unit == "c" { (Dir::Row, "columns", "right or left") } else { (Dir::Column, "rows", "below or above") };
                if side.dir() != dir {
                    return Err(format!("--size {size} is {what}, for --side {sides}, not {}", side.name()));
                }
                Share::Cells(n)
            }
            _ => return Err(bad()),
        };
        Ok(Self { side, size: Some(share) })
    }
}

/// A window's panes as they are now, for a client that asked ([`crate::Act::Layout`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowLayout {
    pub mode: Mode,
    pub root: PaneNode,
}

/// A window's tree of panes as it is now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaneNode {
    /// A pane: the name of the session it shows (empty while it shows none yet), its terminal's
    /// size, and whether it has the window's keys.
    Pane { session: String, cols: u16, rows: u16, focused: bool },
    /// Each child with its share of the split's length, permille.
    Split { dir: Dir, children: Vec<(u16, PaneNode)> },
}

impl SavedLayout {
    /// Each pane's session, in front order.
    pub fn names(&self) -> Vec<&str> {
        let mut out = Vec::new();
        self.root.names(&mut out);
        out
    }

    /// The panes of session `from` show `to`.
    pub fn rename(&mut self, from: &str, to: &str) {
        self.root.rename(from, to);
    }

    /// Only the panes `keep` keeps, asked in front order once each; the others taken out as
    /// closing a pane takes it out. Its siblings share its length in proportion to theirs, except
    /// for the master where the mode has one, whose place and share go to the stack's first pane, and
    /// in even, where the siblings share it evenly. The
    /// focus taken out goes to the nearest pane kept in front order (the earlier of two as near),
    /// and zoom ends. False when no pane is kept, the layout left as it was.
    pub fn retain(&mut self, mut keep: impl FnMut(&str) -> bool) -> bool {
        normalise(&mut self.root);
        let kept: Vec<bool> = self.names().into_iter().map(&mut keep).collect();
        let wanted = self.focus as usize;
        let Some(focus) = (0..kept.len()).filter(|&i| kept[i]).min_by_key(|&i| (i.abs_diff(wanted), i)) else { return false };
        for gone in (0..kept.len()).rev().filter(|&i| !kept[i]) {
            self.close(gone);
        }
        self.focus = kept[..focus].iter().filter(|k| **k).count() as u32;
        self.zoom &= focus == wanted;
        true
    }

    /// Takes out the pane at `at` in front order, the tree left in normal form; not the only one.
    fn close(&mut self, at: usize) {
        let master = matches!(&self.root, SavedNode::Split { children, .. }
            if self.mode.has_master_of(children.len()) && matches!(children[0].1, SavedNode::Pane(_)));
        if master && at == 0 {
            let heir = self.names()[1].to_owned();
            self.root.take(1, false);
            normalise(&mut self.root);
            self.root.set(0, heir);
        } else {
            self.root.take(at, self.mode == Mode::Even);
            normalise(&mut self.root);
        }
    }
}

impl SavedNode {
    fn names<'a>(&'a self, out: &mut Vec<&'a str>) {
        match self {
            Self::Pane(name) => out.push(name),
            Self::Split { children, .. } => children.iter().for_each(|(_, c)| c.names(out)),
        }
    }

    fn count(&self) -> usize {
        match self {
            Self::Pane(_) => 1,
            Self::Split { children, .. } => children.iter().map(|(_, c)| c.count()).sum(),
        }
    }

    fn rename(&mut self, from: &str, to: &str) {
        match self {
            Self::Pane(name) if name == from => to.clone_into(name),
            Self::Pane(_) => {}
            Self::Split { children, .. } => children.iter_mut().for_each(|(_, c)| c.rename(from, to)),
        }
    }

    /// The leaf at `at` in front order out of its split, its siblings even when `even`, leaving
    /// the tree to be put in normal form.
    fn take(&mut self, mut at: usize, even: bool) {
        let Self::Split { children, .. } = self else { return };
        for i in 0..children.len() {
            let count = children[i].1.count();
            if at >= count {
                at -= count;
            } else if let SavedNode::Pane(_) = children[i].1 {
                children.remove(i);
                if even {
                    let shares = permille(&vec![1.0; children.len()]);
                    children.iter_mut().zip(shares).for_each(|((s, _), share)| *s = share);
                }
                return;
            } else {
                return children[i].1.take(at, even);
            }
        }
    }

    /// The leaf at `at` in front order shows `name`.
    fn set(&mut self, mut at: usize, name: String) {
        match self {
            Self::Pane(old) => *old = name,
            Self::Split { children, .. } => {
                for (_, child) in children {
                    let count = child.count();
                    if at < count {
                        return child.set(at, name);
                    }
                    at -= count;
                }
            }
        }
    }
}

impl Tree for SavedNode {
    type Share = u16;

    fn split_mut(&mut self) -> Option<(Dir, &mut Vec<(u16, Self)>)> {
        match self {
            Self::Pane(_) => None,
            Self::Split { dir, children } => Some((*dir, children)),
        }
    }

    /// A share of 0 is taken as 1.
    fn weight(share: u16) -> f64 {
        f64::from(share.max(1))
    }

    /// As they are while each is a whole number, which keeps their proportion exactly; else
    /// permille adding up to 1000.
    fn shares(weights: &[f64]) -> Vec<u16> {
        if weights.iter().all(|w| w.fract() == 0.0 && *w <= f64::from(u16::MAX)) { weights.iter().map(|w| *w as u16).collect() } else { permille(weights) }
    }
}

/// A split's children, each with its share of the split's length.
pub type Children<N> = Vec<(<N as Tree>::Share, N)>;

/// A tree of panes whose splits [`normalise`] puts in normal form: the one handed on here, and
/// the one a window lays its panes out by.
pub trait Tree: Sized {
    /// A child's part of its split's length.
    type Share: Copy;

    /// The split's direction and its children with their shares, when this is a split.
    fn split_mut(&mut self) -> Option<(Dir, &mut Children<Self>)>;

    /// How much of a split `share` is against its siblings', 0 or more.
    fn weight(share: Self::Share) -> f64;

    /// The shares a split's children have for `weights`, in proportion to them.
    fn shares(weights: &[f64]) -> Vec<Self::Share>;
}

/// `node` in normal form: no split without children or with one (that child takes its place),
/// none inside another of its `dir` (the parent takes its children, their shares times its
/// own), and every split's shares as [`Tree::shares`] gives them, in the proportion they were.
pub fn normalise<N: Tree>(node: &mut N) {
    let Some((dir, children)) = node.split_mut() else { return };
    let mut out: Vec<(f64, N)> = Vec::with_capacity(children.len());
    for (share, mut child) in std::mem::take(children) {
        normalise(&mut child);
        let share = N::weight(share);
        match child.split_mut() {
            Some((_, grand)) if grand.is_empty() => {}
            Some((inner, grand)) if inner == dir => {
                let within: f64 = grand.iter().map(|(s, _)| N::weight(*s)).sum();
                out.extend(std::mem::take(grand).into_iter().map(|(s, c)| (share * N::weight(s) / within, c)));
            }
            _ => out.push((share, child)),
        }
    }
    if out.len() == 1 {
        *node = out.pop().expect("one child").1;
    } else {
        let (weights, nodes): (Vec<f64>, Vec<N>) = out.into_iter().unzip();
        *children = N::shares(&weights).into_iter().zip(nodes).collect();
    }
}

/// `weights` as permille adding up to 1000, in proportion: each the difference of the running
/// totals rounded.
pub fn permille(weights: &[f64]) -> Vec<u16> {
    let (mut sum, mut before) = (0.0, 0_u16);
    let total: f64 = weights.iter().sum();
    weights
        .iter()
        .enumerate()
        .map(|(i, weight)| {
            sum += weight / total;
            let upto = if i + 1 == weights.len() { 1000 } else { ((sum * 1000.0).round() as u16).clamp(before, 1000) };
            let part = upto - before;
            before = upto;
            part
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(name: &str) -> SavedNode {
        SavedNode::Pane(name.to_owned())
    }

    fn shape(node: &SavedNode) -> String {
        match node {
            SavedNode::Pane(name) => name.clone(),
            SavedNode::Split { dir, children } => {
                let inner: Vec<String> = children.iter().map(|(s, c)| format!("{s}:{}", shape(c))).collect();
                format!("{}({})", dir.name(), inner.join(" "))
            }
        }
    }

    #[test]
    fn a_place_reads_its_side_and_a_size_whose_unit_is_of_the_sides_split() {
        let place = |side, size| Place::read(side, size);
        assert_eq!(place("right", None), Ok(Place { side: Side::Right, size: None }));
        assert_eq!(place("below", Some("25%")), Ok(Place { side: Side::Below, size: Some(Share::Percent(25)) }));
        assert_eq!(place("above", Some("12r")), Ok(Place { side: Side::Above, size: Some(Share::Cells(12)) }));
        assert_eq!(place("left", Some("40c")), Ok(Place { side: Side::Left, size: Some(Share::Cells(40)) }));
        assert_eq!(place("below", Some("12c")), Err("--size 12c is columns, for --side right or left, not below".into()));
        assert_eq!(place("right", Some("9r")), Err("--size 9r is rows, for --side below or above, not right".into()));
        for size in ["0%", "100%", "0c", "12", "r", "", "-3r", "1.5%", "12x"] {
            assert!(place("right", Some(size)).is_err(), "{size}");
        }
        assert!(place("up", None).is_err());
    }

    /// `a` the master beside a stack of `rest`.
    fn stacked(rest: &[&str], focus: u32) -> SavedLayout {
        let stack = SavedNode::Split { dir: Dir::Column, children: rest.iter().map(|n| (1000 / rest.len() as u16, pane(n))).collect() };
        SavedLayout { mode: Mode::MasterStack, root: SavedNode::Split { dir: Dir::Row, children: vec![(667, pane("a")), (333, stack)] }, focus, zoom: true }
    }

    #[test]
    fn a_pane_taken_out_leaves_its_length_to_its_siblings_and_the_master_to_the_stacks_first() {
        let mut l = stacked(&["b", "c", "d"], 3);
        assert!(l.retain(|n| n != "c"));
        assert_eq!(shape(&l.root), "row(667:a 333:column(333:b 333:d))", "taken in proportion");
        assert_eq!((l.focus, l.zoom), (2, true), "the focus moves along with its pane");
        assert!(l.retain(|n| n != "a"));
        assert_eq!(shape(&l.root), "row(667:b 333:d)", "the stack's first is the master");
        assert!(l.retain(|n| n != "d"));
        assert_eq!((shape(&l.root), l.focus, l.zoom), ("b".to_owned(), 0, false), "the focus gone: the nearest, not zoomed");
        assert!(!l.retain(|_| false), "none kept");
        assert_eq!(l.names(), ["b"], "left as it was");
    }

    #[test]
    fn with_the_stack_below_the_master_taken_out_leaves_its_place_to_the_stacks_first() {
        let stack = SavedNode::Split { dir: Dir::Row, children: ["b", "c", "d"].iter().map(|n| (333, pane(n))).collect() };
        let root = SavedNode::Split { dir: Dir::Column, children: vec![(600, pane("a")), (400, stack)] };
        let mut l = SavedLayout { mode: Mode::MasterStack, root: root.clone(), focus: 0, zoom: false };
        assert!(l.retain(|n| n != "a"));
        assert_eq!(shape(&l.root), "column(600:b 400:row(333:c 333:d))");
        assert!(l.retain(|n| n != "c"));
        assert_eq!(shape(&l.root), "column(600:b 400:d)");
        let mut l = SavedLayout { mode: Mode::Bsp, root, focus: 0, zoom: false };
        assert!(l.retain(|n| n != "a"));
        assert_eq!(shape(&l.root), "row(333:b 333:c 333:d)", "BSP has no master");
    }

    #[test]
    fn in_auto_the_master_is_the_roots_first_pane_whatever_the_number_of_its_children() {
        let column = |names: [&str; 2]| SavedNode::Split { dir: Dir::Column, children: names.iter().map(|n| (500, pane(n))).collect() };
        let root = SavedNode::Split { dir: Dir::Row, children: vec![(400, pane("a")), (300, column(["b", "c"])), (300, column(["d", "e"]))] };
        let mut l = SavedLayout { mode: Mode::Auto, root: root.clone(), focus: 0, zoom: false };
        assert!(l.retain(|n| n != "a"));
        assert_eq!(shape(&l.root), "row(400:b 300:c 300:column(500:d 500:e))", "the first column's first is the master");
        assert!(l.retain(|n| n != "d" && n != "e"));
        assert!(l.retain(|n| n != "b"));
        assert_eq!(shape(&l.root), "c");
        let mut l = SavedLayout { mode: Mode::MasterStack, root: root.clone(), focus: 0, zoom: false };
        assert!(l.retain(|n| n != "a"));
        assert_eq!(shape(&l.root), "row(300:column(500:b 500:c) 300:column(500:d 500:e))", "master stack has none of three");
        let columns = SavedNode::Split { dir: Dir::Row, children: vec![(500, column(["b", "c"])), (500, column(["d", "e"]))] };
        let mut l = SavedLayout { mode: Mode::Auto, root: columns, focus: 0, zoom: false };
        assert!(l.retain(|n| n != "b"));
        assert_eq!(shape(&l.root), "row(500:c 500:column(500:d 500:e))", "a column is no master");
    }

    #[test]
    fn in_even_the_panes_left_share_the_length_evenly() {
        let row = SavedNode::Split { dir: Dir::Row, children: vec![(500, pane("a")), (300, pane("b")), (200, pane("c"))] };
        let mut l = SavedLayout { mode: Mode::Even, root: row, focus: 0, zoom: false };
        assert!(l.retain(|n| n != "a"));
        assert_eq!(shape(&l.root), "row(500:b 500:c)", "not in proportion, and no master");
        assert_eq!(Mode::named("even"), Some(Mode::Even));
    }

    #[test]
    fn out_of_master_stack_a_first_pane_is_taken_out_as_any_other() {
        let mut l = SavedLayout { mode: Mode::Bsp, ..stacked(&["b", "c"], 0) };
        assert!(l.retain(|n| n != "a"));
        assert_eq!(shape(&l.root), "column(500:b 500:c)");
    }

    #[test]
    fn of_the_panes_taken_out_together_the_focus_goes_to_the_nearest_of_those_kept() {
        let mut l = stacked(&["b", "c", "d"], 2);
        assert!(l.retain(|n| n != "b" && n != "c"));
        assert_eq!((l.names(), l.focus), (vec!["a", "d"], 1), "d is one away from c, a two");
        let mut l = stacked(&["b", "c", "d"], 1);
        assert!(l.retain(|n| n != "a" && n != "b"));
        assert_eq!(shape(&l.root), "row(667:c 333:d)", "the master's place to the first kept of the stack");
        assert_eq!(l.focus, 0);
    }

    #[test]
    fn a_split_left_with_one_child_gives_its_place_and_a_parents_dir_its_children() {
        let inner = SavedNode::Split {
            dir: Dir::Column,
            children: vec![(500, pane("b")), (500, SavedNode::Split { dir: Dir::Row, children: vec![(250, pane("c")), (750, pane("d"))] })],
        };
        let mut l =
            SavedLayout { mode: Mode::Bsp, root: SavedNode::Split { dir: Dir::Row, children: vec![(600, pane("a")), (400, inner)] }, focus: 0, zoom: false };
        assert!(l.retain(|n| n != "b"));
        assert_eq!(shape(&l.root), "row(600:a 100:c 300:d)");
    }

    #[test]
    fn shares_merged_into_a_parent_that_are_not_whole_are_permille_of_the_whole_split() {
        let inner = SavedNode::Split { dir: Dir::Row, children: vec![(1, pane("b")), (1, pane("c")), (1, pane("d"))] };
        let mut root = SavedNode::Split { dir: Dir::Row, children: vec![(500, pane("a")), (500, inner)] };
        normalise(&mut root);
        assert_eq!(shape(&root), "row(500:a 167:b 166:c 167:d)");
        assert_eq!(permille(&[1.0, 1.0, 1.0]), [333, 334, 333]);
        assert_eq!(permille(&[0.1, 0.2, 0.3, 0.4]).iter().sum::<u16>(), 1000);
    }

    #[test]
    fn a_session_renamed_is_renamed_in_its_panes() {
        let mut l = stacked(&["b", "c"], 0);
        l.rename("b", "x");
        l.rename("nothing", "y");
        assert_eq!(l.names(), ["a", "x", "c"]);
    }
}
