//! A layout as it is handed on and kept (`proto::SavedLayout`), as the words of a command line
//! (`restore MODE NODE …`), and as a client that asks for it sees it (`layout::WindowLayout`).

use super::*;

/// A layout made again from a `proto::SavedLayout`.
#[derive(Debug, Clone)]
pub(crate) struct Restored<T> {
    pub(crate) layout: Layout<T>,
    pub(crate) focus: T,
    pub(crate) zoom: bool,
}

impl<T: Copy + PartialEq> Layout<T> {
    /// The layout as it is handed on, each pane by the name of its session.
    pub(crate) fn to_saved(&self, focus: T, zoom: bool, name: impl Fn(T) -> String) -> proto::SavedLayout {
        let focus = self.panes().iter().position(|p| *p == focus).unwrap_or_default();
        proto::SavedLayout { mode: self.mode, root: self.root.to_saved(&name), focus: focus as u32, zoom }
    }

    /// The layout `saved` was made from; none when no pane is left. `open` gives each session's
    /// pane, in front order, or none for one not to be shown: that pane is taken out as
    /// `proto::SavedLayout::retain` takes it out (as `close` closes it), as is a session's second pane.
    pub(crate) fn from_saved(saved: &proto::SavedLayout, mut open: impl FnMut(&str) -> Option<T>) -> Option<Restored<T>> {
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

    /// The layout as a client that asked sees it, each pane as `pane` tells it.
    pub(crate) fn to_window(&self, pane: impl Fn(T) -> layout::PaneNode) -> layout::WindowLayout {
        layout::WindowLayout { mode: self.mode, root: self.root.to_window(&pane) }
    }
}

impl<T: Copy + PartialEq> Node<T> {
    fn to_saved(&self, name: &impl Fn(T) -> String) -> layout::SavedNode {
        match self {
            Self::Pane(pane) => layout::SavedNode::Pane(name(*pane)),
            Self::Split { dir, children } => layout::SavedNode::Split {
                dir: *dir,
                children: permille(children).into_iter().zip(children).map(|(p, (_, c))| (p, c.to_saved(name))).collect(),
            },
        }
    }

    fn to_window(&self, pane: &impl Fn(T) -> layout::PaneNode) -> layout::PaneNode {
        match self {
            Self::Pane(p) => pane(*p),
            Self::Split { dir, children } => layout::PaneNode::Split {
                dir: *dir,
                children: permille(children).into_iter().zip(children).map(|(p, (_, c))| (p, c.to_window(pane))).collect(),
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
fn indexed(node: &layout::SavedNode, names: &mut Vec<String>) -> Option<Node<usize>> {
    match node {
        layout::SavedNode::Pane(name) => {
            names.push(name.clone());
            Some(Node::Pane(names.len() - 1))
        }
        layout::SavedNode::Split { dir, children } => {
            let children: Vec<_> = children.iter().filter_map(|(p, c)| Some((f32::from((*p).max(1)), indexed(c, names)?))).collect();
            (!children.is_empty()).then_some(Node::Split { dir: *dir, children })
        }
    }
}

/// A split's shares as permille adding up to 1000.
pub(super) fn permille<T>(children: &[(f32, Node<T>)]) -> Vec<u16> {
    layout::permille(&children.iter().map(|(share, _)| f64::from(*share)).collect::<Vec<_>>())
}

/// Sessions `names`, one at least, in even in that order along `dir`, the first focused.
pub(crate) fn even_of(names: &[String], dir: Dir) -> proto::SavedLayout {
    let panes: Vec<usize> = (0..names.len()).collect();
    let layout = Layout { mode: Mode::Even, root: line(&panes, dir) };
    layout.to_saved(0, false, |i| names[i].clone())
}

/// `restore MODE NODE [focus N] [zoom]`: a node is `pane NAME`, or a split's `row` or `column`,
/// the count of its children, and each child's share in permille before it. A name is always
/// one word, whatever is in it.
pub(crate) fn write_args(saved: &proto::SavedLayout) -> Vec<String> {
    write_views(saved, &[])
}

/// `write_args`' words for the layout shown, each layout of `left` after them as `view MODE NODE
/// [focus N] [zoom]`.
pub(crate) fn write_views(shown: &proto::SavedLayout, left: &[proto::SavedLayout]) -> Vec<String> {
    let mut out = vec!["restore".to_owned()];
    write_layout(shown, &mut out);
    for view in left {
        out.push("view".to_owned());
        write_layout(view, &mut out);
    }
    out
}

fn write_layout(saved: &proto::SavedLayout, out: &mut Vec<String>) {
    out.push(saved.mode.name().to_owned());
    write_node(&saved.root, out);
    if saved.focus != 0 {
        out.extend(["focus".to_owned(), saved.focus.to_string()]);
    }
    if saved.zoom {
        out.push("zoom".to_owned());
    }
}

fn write_node(node: &layout::SavedNode, out: &mut Vec<String>) {
    match node {
        layout::SavedNode::Pane(name) => out.extend(["pane".to_owned(), name.clone()]),
        layout::SavedNode::Split { dir, children } => {
            out.extend([dir.name().to_owned(), children.len().to_string()]);
            for (share, child) in children {
                out.push(share.to_string());
                write_node(child, out);
            }
        }
    }
}

/// The word after a window's layouts that has the window lay its panes out again at its own
/// size once they are open, as `retile-panes` does.
pub(crate) const RETILE: &str = "retile";

/// What `write_views` wrote: the layout shown and the views left, which words written before
/// there were views have none of, and whether `RETILE` follows them; none when the words are
/// not all of them.
pub(crate) fn read_args(words: &[&str]) -> Option<(proto::SavedLayout, Vec<proto::SavedLayout>, bool)> {
    let ["restore", rest @ ..] = words else { return None };
    let (shown, mut rest) = read_layout(rest)?;
    let mut left = Vec::new();
    while let ["view", more @ ..] = rest {
        let (view, more) = read_layout(more)?;
        left.push(view);
        rest = more;
    }
    match rest {
        [] => Some((shown, left, false)),
        [word] if *word == RETILE => Some((shown, left, true)),
        _ => None,
    }
}

/// A layout's `MODE NODE [focus N] [zoom]`, and the words after it.
fn read_layout<'a, 'w>(words: &'a [&'w str]) -> Option<(proto::SavedLayout, &'a [&'w str])> {
    let [mode, rest @ ..] = words else { return None };
    let mode = Mode::named(mode)?;
    let (root, rest) = read_node(rest)?;
    let (focus, rest) = match rest {
        ["focus", n, rest @ ..] => (n.parse().ok()?, rest),
        _ => (0, rest),
    };
    let (zoom, rest) = match rest {
        ["zoom", rest @ ..] => (true, rest),
        _ => (false, rest),
    };
    Some((proto::SavedLayout { mode, root, focus, zoom }, rest))
}

fn read_node<'a, 'w>(words: &'a [&'w str]) -> Option<(layout::SavedNode, &'a [&'w str])> {
    match words {
        ["pane", name, rest @ ..] => Some((layout::SavedNode::Pane(name.to_string()), rest)),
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
            Some((layout::SavedNode::Split { dir, children }, rest))
        }
        _ => None,
    }
}
