//! A window's panes as the window hands them on: to the daemon when it closes, and to the
//! program that takes its place on a hot restart.

use serde::{Deserialize, Serialize};

/// Where a new pane goes, and the shape the panes are tiled back into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Mode {
    /// A big pane at the left, the others stacked at its right.
    #[default]
    MasterStack,
    /// The focused pane halved along its longer side.
    Bsp,
}

impl Mode {
    pub const ALL: [Self; 2] = [Self::MasterStack, Self::Bsp];

    pub fn name(self) -> &'static str {
        match self {
            Self::MasterStack => "master-stack",
            Self::Bsp => "bsp",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.name() == name)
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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Node {
    /// A pane, by the name of the session it shows.
    Pane(String),
    /// Each child with its share of the split's length, permille; shares that do not add up to
    /// 1000 are taken in proportion.
    Split { dir: Dir, children: Vec<(u16, Node)> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layout {
    pub mode: Mode,
    pub root: Node,
    /// The focused pane, its place in front order (left to right and top to bottom through
    /// the tree) from 0.
    pub focus: u32,
    /// The focused pane alone fills the terminal area.
    pub zoom: bool,
}

impl Layout {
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
    /// for the master in master stack, whose place and share go to the stack's first pane. The
    /// focus taken out goes to the nearest pane kept in front order (the earlier of two as near),
    /// and zoom ends. False when no pane is kept, the layout left as it was.
    pub fn retain(&mut self, mut keep: impl FnMut(&str) -> bool) -> bool {
        self.root.normalise();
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
        let master = self.mode == Mode::MasterStack
            && matches!(&self.root, Node::Split { dir: Dir::Row, children } if children.len() == 2 && matches!(children[0].1, Node::Pane(_)));
        if master && at == 0 {
            let heir = self.names()[1].to_owned();
            self.root.take(1);
            self.root.normalise();
            self.root.set(0, heir);
        } else {
            self.root.take(at);
            self.root.normalise();
        }
    }
}

impl Node {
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

    /// The leaf at `at` in front order out of its split, leaving the tree to be put in normal
    /// form.
    fn take(&mut self, mut at: usize) {
        let Self::Split { children, .. } = self else { return };
        for i in 0..children.len() {
            let count = children[i].1.count();
            if at >= count {
                at -= count;
            } else if let Node::Pane(_) = children[i].1 {
                children.remove(i);
                return;
            } else {
                return children[i].1.take(at);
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

    /// As a window keeps its tree: no split without children or with one (that child takes its
    /// place), and none inside another of its `dir` (the parent takes its children, their shares
    /// times its own, and its shares are made to add up to 1000 again). A share of 0 is taken as
    /// 1; shares are otherwise left as they are, taken in proportion.
    fn normalise(&mut self) {
        let Self::Split { dir, children } = self else { return };
        let dir = *dir;
        let mut merged = false;
        let mut out: Vec<(f64, Node)> = Vec::with_capacity(children.len());
        for (share, mut child) in std::mem::take(children) {
            child.normalise();
            let share = f64::from(share.max(1));
            match child {
                Self::Split { children: grand, .. } if grand.is_empty() => {}
                Self::Split { dir: inner, children: grand } if inner == dir => {
                    merged = true;
                    let within: f64 = grand.iter().map(|(s, _)| f64::from((*s).max(1))).sum();
                    out.extend(grand.into_iter().map(|(s, c)| (share * f64::from(s.max(1)) / within, c)));
                }
                child => out.push((share, child)),
            }
        }
        if out.len() == 1 {
            *self = out.pop().expect("one child").1;
        } else if merged {
            *children = permille(&out).into_iter().zip(out).map(|(p, (_, c))| (p, c)).collect();
        } else {
            *children = out.into_iter().map(|(s, c)| (s as u16, c)).collect();
        }
    }
}

/// Shares as permille adding up to 1000: each the difference of the running totals
/// rounded.
fn permille(shares: &[(f64, Node)]) -> Vec<u16> {
    let (mut sum, mut before) = (0.0, 0_u16);
    let total: f64 = shares.iter().map(|(s, _)| s).sum();
    shares
        .iter()
        .enumerate()
        .map(|(i, (share, _))| {
            sum += share / total;
            let upto = if i + 1 == shares.len() { 1000 } else { ((sum * 1000.0).round() as u16).clamp(before, 1000) };
            let part = upto - before;
            before = upto;
            part
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(name: &str) -> Node {
        Node::Pane(name.to_owned())
    }

    fn shape(node: &Node) -> String {
        match node {
            Node::Pane(name) => name.clone(),
            Node::Split { dir, children } => {
                let inner: Vec<String> = children.iter().map(|(s, c)| format!("{s}:{}", shape(c))).collect();
                format!("{}({})", dir.name(), inner.join(" "))
            }
        }
    }

    /// `a` the master beside a stack of `rest`.
    fn stacked(rest: &[&str], focus: u32) -> Layout {
        let stack = Node::Split { dir: Dir::Column, children: rest.iter().map(|n| (1000 / rest.len() as u16, pane(n))).collect() };
        Layout { mode: Mode::MasterStack, root: Node::Split { dir: Dir::Row, children: vec![(667, pane("a")), (333, stack)] }, focus, zoom: true }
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
    fn out_of_master_stack_a_first_pane_is_taken_out_as_any_other() {
        let mut l = Layout { mode: Mode::Bsp, ..stacked(&["b", "c"], 0) };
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
        let inner = Node::Split {
            dir: Dir::Column,
            children: vec![(500, pane("b")), (500, Node::Split { dir: Dir::Row, children: vec![(250, pane("c")), (750, pane("d"))] })],
        };
        let mut l = Layout { mode: Mode::Bsp, root: Node::Split { dir: Dir::Row, children: vec![(600, pane("a")), (400, inner)] }, focus: 0, zoom: false };
        assert!(l.retain(|n| n != "b"));
        assert_eq!(shape(&l.root), "row(600:a 100:c 300:d)");
    }

    #[test]
    fn a_session_renamed_is_renamed_in_its_panes() {
        let mut l = stacked(&["b", "c"], 0);
        l.rename("b", "x");
        l.rename("nothing", "y");
        assert_eq!(l.names(), ["a", "x", "c"]);
    }
}
