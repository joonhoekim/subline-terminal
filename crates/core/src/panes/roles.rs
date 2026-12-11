//! The panes arranged by what each is for (`Mode::Auto`): the main one at the left, the agents
//! in a grid at its right, and the rest in a low strip under the grid. Knows nothing of
//! sessions: it is told which pane is what.

use super::*;

/// The main pane's width to a column of the grid's 1; in an area taller than wide, its height to
/// a row's.
const MAIN: f32 = 1.25;

/// The strip's part of the height.
const STRIP: f32 = 0.2;

/// The size at which a pane of the main one and the grid is big enough: none is taken as better
/// for being larger.
const ENOUGH: (f32, f32) = (80.0, 24.0);

impl<T: Copy + PartialEq> Layout<T> {
    /// `main` at the left over the whole height, the panes `agent` names in a grid at its right,
    /// and the others in a strip under the grid; with no agent, or no room for the strip, the
    /// others are in the grid too. In an area taller than wide `main` is at the top, the grid
    /// under it and the strip at the bottom. Front order is kept among the agents and among the
    /// others. A folded pane takes its header's room; the folded panes stay so.
    pub(crate) fn arrange_by_role(&mut self, main: T, agent: impl Fn(T) -> bool, room: Room) -> Result<(), Refusal> {
        self.holds(main)?;
        let (agents, rest): (Vec<T>, Vec<T>) = self.panes().into_iter().filter(|p| *p != main).partition(|p| agent(*p));
        if agents.is_empty() && rest.is_empty() {
            return Ok(());
        }
        let apart = if agents.is_empty() { None } else { self.best(main, &agents, &rest, room) };
        let root = apart.or_else(|| self.best(main, &[agents, rest].concat(), &[], room));
        self.root = root.ok_or(Refusal::TooSmall)?;
        Ok(())
    }

    /// The tree with the number of columns in the grid whose worst pane is nearest `ENOUGH`, the
    /// fewest of those as good; none when no number leaves every pane room.
    fn best(&self, main: T, grid: &[T], strip: &[T], room: Room) -> Option<Node<T>> {
        let shut = self.shut();
        let mut best: Option<(f32, Node<T>)> = None;
        for columns in 1..=grid.len() {
            let mut root = tree(main, grid, strip, columns, room.area);
            root.normalise();
            if let Some(worth) = worth(&arranged(&root, &shut, room), strip)
                && best.as_ref().is_none_or(|(most, _)| worth > *most)
            {
                best = Some((worth, root));
            }
        }
        best.map(|(_, root)| root)
    }
}

/// How near the worst open pane comes to `ENOUGH`, at most 1; none when an open pane is smaller
/// than `MIN_COLS` × `MIN_ROWS`. The strip is low by design, and only has to leave its panes
/// that.
fn worth<T: Copy + PartialEq>(a: &Arranged<T>, strip: &[T]) -> Option<f32> {
    let mut worst = 1.0_f32;
    for (pane, t) in a.tiles.iter().filter(|(_, t)| !t.folded) {
        if t.cols < MIN_COLS || t.rows < MIN_ROWS {
            return None;
        }
        if !strip.contains(pane) {
            worst = worst.min(f32::from(t.cols) / ENOUGH.0).min(f32::from(t.rows) / ENOUGH.1);
        }
    }
    Some(worst)
}

/// The tree of `main`, `grid` in so many `columns` and `strip`, to be put in normal form. The
/// grid is a row of columns, so that a folded pane leaves the others of its column its room.
fn tree<T: Copy>(main: T, grid: &[T], strip: &[T], columns: usize, area: Rect) -> Node<T> {
    let rows = grid.len().div_ceil(columns);
    let parts = columns_of(grid, columns).into_iter().map(|part| line(part, Dir::Column)).collect();
    let (main, grid) = (Node::Pane(main), evenly(parts, Dir::Row));
    let strip = (!strip.is_empty()).then(|| line(strip, Dir::Row));
    if area.w < area.h {
        let mut children = vec![(MAIN, main), (rows as f32, grid)];
        if let Some(strip) = strip {
            children.push(((MAIN + rows as f32) * STRIP / (1.0 - STRIP), strip));
        }
        return Node::Split { dir: Dir::Column, children };
    }
    let right = match strip {
        Some(strip) => Node::Split { dir: Dir::Column, children: vec![(1.0 - STRIP, grid), (STRIP, strip)] },
        None => grid,
    };
    Node::Split { dir: Dir::Row, children: vec![(MAIN, main), (columns as f32, right)] }
}

/// `panes` in order in so many `columns`, the later ones a pane longer when uneven.
fn columns_of<T>(panes: &[T], columns: usize) -> Vec<&[T]> {
    let (least, more) = (panes.len() / columns, panes.len() % columns);
    let mut left = panes;
    (0..columns)
        .map(|i| {
            let (part, rest) = left.split_at(least + usize::from(i >= columns - more));
            left = rest;
            part
        })
        .collect()
}
