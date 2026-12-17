//! The panes arranged by what each is for (`Mode::Auto`): the main one at the left, the agents
//! in a grid at its right, and the rest in a low strip under the grid. Knows nothing of
//! sessions: it is told which pane is what.

use super::*;

/// The main pane's length to a column of the grid's 1, or in an area taller than wide to a row's:
/// it is the one worked in.
const MAIN_SHARE: f32 = 1.25;

/// The strip's part of the height: enough for its panes' last lines.
const STRIP: f32 = 0.2;

/// The columns and rows that are enough for the main pane, which is read closely and typed in:
/// code and diffs are written for 80 columns.
const MAIN_GOAL: (u16, u16) = (80, 24);

/// Those enough for a pane of the grid, which is glanced at: an agent's input box and a question
/// it asks fit in the rows, with the end of its last answer above them.
const GRID_GOAL: (u16, u16) = (40, 18);

/// Those the main pane leaves each column, or row, of the grid as it grows to `MAIN_GOAL`: a
/// little under the grid's goal, as 80 columns are worth that.
const GRID_KEEP: (u16, u16) = (36, 12);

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

    /// The tree with the number of columns in the grid that ranks highest (`Rank`), the fewest of
    /// those as high; none when no number leaves every open pane room.
    fn best(&self, main: T, grid: &[T], strip: &[T], room: Room) -> Option<Node<T>> {
        let shut = self.shut();
        let mut best: Option<(Rank, Node<T>)> = None;
        for columns in 1..=grid.len() {
            let mut root = tree(main, grid, strip, columns, room);
            root.normalise();
            let rank = Rank::of(&arranged(&root, &shut, room), main, strip, without_gaps(grid.len(), columns));
            if let Some(rank) = rank
                && best.as_ref().is_none_or(|(most, _)| rank > *most)
            {
                best = Some((rank, root));
            }
        }
        best.map(|(_, root)| root)
    }
}

/// How good an arrangement is, what counts most first.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
struct Rank {
    /// How near the worst pane is to what is enough for its purpose.
    purpose: f32,
    /// The grid has no gaps.
    even: bool,
    /// How near the worst pane is to what is enough for the main one: of arrangements that are
    /// enough, the roomier.
    roomy: f32,
}

impl Rank {
    /// None when an open pane is smaller than `MIN_COLS` × `MIN_ROWS`, which is all the panes of
    /// the strip have to be: it is low by design.
    fn of<T: Copy + PartialEq>(a: &Arranged<T>, main: T, strip: &[T], even: bool) -> Option<Self> {
        let mut rank = Self { purpose: 1.0, even, roomy: 1.0 };
        for (pane, t) in a.tiles.iter().filter(|(_, t)| !t.folded) {
            if t.cols < MIN_COLS || t.rows < MIN_ROWS {
                return None;
            }
            if !strip.contains(pane) {
                let goal = if *pane == main { MAIN_GOAL } else { GRID_GOAL };
                rank.purpose = rank.purpose.min(nearness(t, goal));
                rank.roomy = rank.roomy.min(nearness(t, MAIN_GOAL));
            }
        }
        Some(rank)
    }
}

/// The least of what part of the columns and of the rows of `goal` a pane has, at most 1: being
/// larger than enough is no better.
fn nearness(t: &Tile, goal: (u16, u16)) -> f32 {
    let part = |have: u16, goal: u16| f32::from(have) / f32::from(goal);
    part(t.cols, goal.0).min(part(t.rows, goal.1)).min(1.0)
}

/// Whether so many `panes` fill so many `columns` with no pane longer than another, as a grid: one
/// row of several makes panes tall and narrow, and one column of three or more low and wide.
pub(super) fn without_gaps(panes: usize, columns: usize) -> bool {
    panes.is_multiple_of(columns) && (panes <= 2 && columns == 1 || columns > 1 && panes > columns)
}

/// The main pane's length of `length` pixels, beside `parts` columns, or above so many rows, of
/// the grid: `MAIN_SHARE` of it, and more up to `goal` cells as long as each part keeps `keep`.
/// A cell is `unit` long, and a pane `over` longer than its cells.
fn main_length(length: f32, parts: usize, (goal, keep): (u16, u16), (unit, over): (f32, f32)) -> f32 {
    let parts = parts as f32;
    let of_cells = |cells: u16| f32::from(cells) * unit + over;
    let share = length * MAIN_SHARE / (MAIN_SHARE + parts);
    let hold = of_cells(goal).min(length - parts * of_cells(keep));
    share.max(hold)
}

/// The tree of `main`, `grid` in so many `columns` and `strip`, to be put in normal form. The
/// grid is a row of columns, so that a folded pane leaves the others of its column its room.
fn tree<T: Copy>(main: T, grid: &[T], strip: &[T], columns: usize, room: Room) -> Node<T> {
    let Room { area, cell, pad, header } = room;
    let rows = grid.len().div_ceil(columns);
    let parts = columns_of(grid, columns).into_iter().map(|part| line(part, Dir::Column)).collect();
    let (main, grid) = (Node::Pane(main), evenly(parts, Dir::Row));
    let strip = (!strip.is_empty()).then(|| line(strip, Dir::Row));
    if area.w < area.h {
        let above = if strip.is_some() { area.h * (1.0 - STRIP) } else { area.h };
        let length = main_length(above, rows, (MAIN_GOAL.1, GRID_KEEP.1), (cell.1, 2.0 * pad + header));
        let mut children = vec![(length, main), (above - length, grid)];
        children.extend(strip.map(|strip| (area.h - above, strip)));
        return Node::Split { dir: Dir::Column, children };
    }
    let length = main_length(area.w, columns, (MAIN_GOAL.0, GRID_KEEP.0), (cell.0, 2.0 * pad));
    let right = match strip {
        Some(strip) => Node::Split { dir: Dir::Column, children: vec![(1.0 - STRIP, grid), (STRIP, strip)] },
        None => grid,
    };
    Node::Split { dir: Dir::Row, children: vec![(length, main), (area.w - length, right)] }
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
