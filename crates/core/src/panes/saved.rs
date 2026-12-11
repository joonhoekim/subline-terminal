//! A layout as it is handed on and kept (`proto::SavedLayout`), as the words of a command line
//! (`restore MODE NODE …`), and as a client that asks for it sees it (`layout::WindowLayout`).

use super::*;

/// A window's panes as the window itself hands them on: the layout, which are folded, and which
/// are agents'.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Kept {
    pub(crate) layout: proto::SavedLayout,
    /// The sessions of the panes folded.
    pub(crate) folded: Vec<String>,
    /// A new pane is folded too (`view-panes`).
    pub(crate) fold_new: bool,
    /// The sessions taken as agents, whose programs may have ended since.
    pub(crate) agents: Vec<String>,
}

impl From<proto::SavedLayout> for Kept {
    fn from(layout: proto::SavedLayout) -> Self {
        Self { layout, folded: Vec::new(), fold_new: false, agents: Vec::new() }
    }
}

impl Kept {
    /// As `proto::SavedLayout::retain`.
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(&str) -> bool) -> bool {
        self.folded.retain(|name| keep(name));
        self.agents.retain(|name| keep(name));
        self.layout.retain(keep)
    }

    /// The panes of session `from` show `to`.
    pub(crate) fn rename(&mut self, from: &str, to: &str) {
        self.layout.rename(from, to);
        self.folded.iter_mut().chain(&mut self.agents).filter(|name| *name == from).for_each(|name| to.clone_into(name));
    }
}

/// What a window is opened on by `restore`.
#[derive(Debug, Clone, PartialEq)]
pub struct Restore {
    /// The view shown.
    pub(crate) shown: Kept,
    /// The views left, the latest first.
    pub(crate) left: Vec<Kept>,
    /// The panes laid out again at the window's size (`RETILE`).
    pub(crate) retile: bool,
    /// The session whose tree's other sessions the window shows as they come and go
    /// (`FOLLOW`).
    pub(crate) follow: Option<Follow>,
}

/// The tree of sessions a window follows.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Follow {
    /// The session whose tree it is.
    pub(crate) name: String,
    /// The sessions of the tree that were shown and are not in the window: not opened again.
    pub(crate) known: Vec<String>,
}

impl Restore {
    /// The words of the command line that `read_args` reads.
    pub(crate) fn words(&self) -> Vec<String> {
        let mut out = write_views(&self.shown, &self.left);
        if self.retile {
            out.push(RETILE.to_owned());
        }
        if let Some(Follow { name, known }) = &self.follow {
            out.extend([FOLLOW.to_owned(), name.clone()]);
            out.extend(known.iter().cloned());
        }
        out
    }
}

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
        Some(Restored {
            layout: Layout { mode: saved.mode, root: root.map(&pane), folded: Vec::new(), awake: None },
            focus: pane(saved.focus as usize),
            zoom: saved.zoom,
        })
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
    let layout = Layout { mode: Mode::Even, root: line(&panes, dir), folded: Vec::new(), awake: None };
    layout.to_saved(0, false, |i| names[i].clone())
}

/// `restore MODE NODE [focus N] [zoom] [fold COUNT NAME…] [fold-new] [agents COUNT NAME…]`: a node is `pane NAME`, or a split's `row` or `column`,
/// the count of its children, and each child's share in permille before it. A name is always
/// one word, whatever is in it.
pub(crate) fn write_args(saved: &proto::SavedLayout) -> Vec<String> {
    write_views(&saved.clone().into(), &[])
}

/// `write_args`' words for the layout shown, each layout of `left` after them as `view MODE NODE
/// …`.
fn write_views(shown: &Kept, left: &[Kept]) -> Vec<String> {
    let mut out = vec!["restore".to_owned()];
    write_layout(shown, &mut out);
    for view in left {
        out.push("view".to_owned());
        write_layout(view, &mut out);
    }
    out
}

fn write_layout(kept: &Kept, out: &mut Vec<String>) {
    let saved = &kept.layout;
    out.push(saved.mode.name().to_owned());
    write_node(&saved.root, out);
    if saved.focus != 0 {
        out.extend(["focus".to_owned(), saved.focus.to_string()]);
    }
    if saved.zoom {
        out.push("zoom".to_owned());
    }
    if !kept.folded.is_empty() {
        out.extend(["fold".to_owned(), kept.folded.len().to_string()]);
        out.extend(kept.folded.iter().cloned());
    }
    if kept.fold_new {
        out.push(FOLD_NEW.to_owned());
    }
    if !kept.agents.is_empty() {
        out.extend([AGENTS.to_owned(), kept.agents.len().to_string()]);
        out.extend(kept.agents.iter().cloned());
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
const RETILE: &str = "retile";

/// The word before the name of a session whose tree's other sessions the window follows, and the
/// names of those it does not open.
const FOLLOW: &str = "follow";

/// The word after a layout whose new panes are folded.
const FOLD_NEW: &str = "fold-new";

/// The word before the count of a layout's agents and their sessions' names.
const AGENTS: &str = "agents";

/// What `Restore::words` wrote: words written before there were views, folded panes, windows
/// that follow or agents have none of them. None when the words are not all of it.
pub(crate) fn read_args(words: &[&str]) -> Option<Restore> {
    let ["restore", rest @ ..] = words else { return None };
    let (shown, mut rest) = read_layout(rest)?;
    let mut left = Vec::new();
    while let ["view", more @ ..] = rest {
        let (view, more) = read_layout(more)?;
        left.push(view);
        rest = more;
    }
    let (retile, rest) = match rest {
        [word, rest @ ..] if *word == RETILE => (true, rest),
        _ => (false, rest),
    };
    let follow = match rest {
        [] => None,
        [word, name, known @ ..] if *word == FOLLOW => Some(Follow { name: (*name).to_owned(), known: known.iter().map(|n| (*n).to_owned()).collect() }),
        _ => return None,
    };
    Some(Restore { shown, left, retile, follow })
}

/// A layout's `MODE NODE [focus N] [zoom] [fold COUNT NAME…] [fold-new] [agents COUNT NAME…]`,
/// and the words after it.
fn read_layout<'a, 'w>(words: &'a [&'w str]) -> Option<(Kept, &'a [&'w str])> {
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
    let (folded, rest) = read_names("fold", rest)?;
    let (fold_new, rest) = match rest {
        [word, rest @ ..] if *word == FOLD_NEW => (true, rest),
        _ => (false, rest),
    };
    let (agents, rest) = read_names(AGENTS, rest)?;
    Some((Kept { layout: proto::SavedLayout { mode, root, focus, zoom }, folded, fold_new, agents }, rest))
}

/// The names after `word` and their count, none where `word` is not next, and the words after
/// them.
fn read_names<'a, 'w>(word: &str, words: &'a [&'w str]) -> Option<(Vec<String>, &'a [&'w str])> {
    match words {
        [first, count, rest @ ..] if *first == word => {
            let (names, rest) = rest.split_at_checked(count.parse().ok()?)?;
            Some((names.iter().map(|name| (*name).to_owned()).collect(), rest))
        }
        _ => Some((Vec::new(), words)),
    }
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
