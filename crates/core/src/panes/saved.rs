//! A layout as it is handed on and kept (`proto::Layout`), and as the words of a command line
//! (`restore MODE NODE …`).

use super::*;

/// A layout made again from a `proto::Layout`.
#[derive(Debug, Clone)]
pub(crate) struct Restored<T> {
    pub(crate) layout: Layout<T>,
    pub(crate) focus: T,
    pub(crate) zoom: bool,
}

impl<T: Copy + PartialEq> Layout<T> {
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

/// Shares adding up to 1 as permille adding up to 1000: each the difference of the running
/// totals rounded.
pub(super) fn permille(shares: impl ExactSizeIterator<Item = f32>) -> Vec<u16> {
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
