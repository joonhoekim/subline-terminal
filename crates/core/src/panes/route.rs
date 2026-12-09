//! The way from one pane to another along the lines between the panes: what a mark that shows
//! something passing from the one to the other moves along. It is worked out from the
//! rectangles and the borders alone, whatever tree they came of.

use super::*;

/// How far a pane's side may be from a border's line and still lie on it: the line is drawn on
/// whole pixels, the side is where the shares put it.
const NEAR: f32 = 1.5;

/// A line a mark can go along, across or down: from `a` to `b`, the lesser first.
#[derive(Clone, Copy)]
struct Line {
    a: (f32, f32),
    b: (f32, f32),
}

impl Line {
    fn down(&self) -> bool {
        self.a.0 == self.b.0
    }

    /// Where `at` is along the line.
    fn along(&self, at: (f32, f32)) -> f32 {
        if self.down() { at.1 } else { at.0 }
    }
}

/// Where a pane meets a line: the middle of a side of it that lies on a border.
struct Meeting {
    at: (f32, f32),
    line: usize,
    /// The way into the pane from there, a step of 1.
    into: (f32, f32),
    /// The pane's length that way.
    depth: f32,
    /// Where that side begins and ends along the line.
    side: (f32, f32),
}

impl Meeting {
    /// Where the way's end inside the pane is when the way leaves or comes to the line at `at`.
    fn end(&self, at: (f32, f32), spur: f32) -> (f32, f32) {
        let far = spur.min(self.depth / 4.0);
        (at.0 + self.into.0 * far, at.1 + self.into.1 * far)
    }

    /// Whether a way that turns at `turn` goes into the pane from there, not from the side's
    /// middle: `turn` is on this side, less than `spur` from its middle.
    fn straight_from(&self, turn: (f32, f32), spur: f32) -> bool {
        let down = self.into.1 == 0.0;
        let (across, along, middle) = if down { (turn.0 - self.at.0, turn.1, self.at.1) } else { (turn.1 - self.at.1, turn.0, self.at.0) };
        across.abs() < 0.01 && (along - middle).abs() < spur && along > self.side.0 && along < self.side.1
    }
}

/// The lines, the places on them where two meet or a pane meets one, and which places follow
/// which along a line.
#[derive(Default)]
struct Web {
    lines: Vec<Line>,
    places: Vec<(f32, f32)>,
    /// For each line, the places on it.
    on: Vec<Vec<usize>>,
}

impl Web {
    fn line(&mut self, a: (f32, f32), b: (f32, f32)) {
        self.lines.push(Line { a, b });
        self.on.push(Vec::new());
    }

    /// The place `at` on line `line`, one made when no place is there yet.
    fn place(&mut self, at: (f32, f32), line: usize) -> usize {
        let same = |p: &(f32, f32)| (p.0 - at.0).abs() < 0.01 && (p.1 - at.1).abs() < 0.01;
        let place = self.places.iter().position(same).unwrap_or_else(|| {
            self.places.push(at);
            self.places.len() - 1
        });
        if !self.on[line].contains(&place) {
            self.on[line].push(place);
        }
        place
    }

    /// A place wherever a line down and a line across come within `reach` of each other.
    fn cross(&mut self, reach: f32) {
        for i in 0..self.lines.len() {
            for j in 0..self.lines.len() {
                let (down, across) = (self.lines[i], self.lines[j]);
                if !down.down() || across.down() {
                    continue;
                }
                let (x, y) = (down.a.0, across.a.1);
                if x >= across.a.0 - reach && x <= across.b.0 + reach && y >= down.a.1 - reach && y <= down.b.1 + reach {
                    self.place((x, y), i);
                    self.place((x, y), j);
                }
            }
        }
    }

    /// The places next to each place along the lines, and how far each is.
    fn steps(&self) -> Vec<Vec<(usize, f32)>> {
        let mut steps = vec![Vec::new(); self.places.len()];
        for (line, on) in self.lines.iter().zip(&self.on) {
            let mut on = on.clone();
            on.sort_by(|a, b| line.along(self.places[*a]).total_cmp(&line.along(self.places[*b])));
            for pair in on.windows(2) {
                let far = (line.along(self.places[pair[1]]) - line.along(self.places[pair[0]])).abs();
                steps[pair[0]].push((pair[1], far));
                steps[pair[1]].push((pair[0], far));
            }
        }
        steps
    }

    /// The shortest way along the lines from one of `from` to one of `to`: its places, in order.
    fn shortest(&self, from: &[usize], to: &[usize]) -> Option<Vec<usize>> {
        let steps = self.steps();
        let mut far = vec![f32::INFINITY; self.places.len()];
        let mut before: Vec<Option<usize>> = vec![None; self.places.len()];
        let mut done = vec![false; self.places.len()];
        for &place in from {
            far[place] = 0.0;
        }
        while let Some(next) = (0..far.len()).filter(|&p| !done[p] && far[p].is_finite()).min_by(|a, b| far[*a].total_cmp(&far[*b])) {
            done[next] = true;
            for &(other, length) in &steps[next] {
                if far[next] + length < far[other] {
                    (far[other], before[other]) = (far[next] + length, Some(next));
                }
            }
        }
        let end = *to.iter().filter(|&&p| far[p].is_finite()).min_by(|a, b| far[**a].total_cmp(&far[**b]))?;
        let mut way = vec![end];
        while let Some(place) = before[*way.last().expect("begun with the end")] {
            way.push(place);
        }
        way.reverse();
        Some(way)
    }
}

impl<T: Copy + PartialEq> Arranged<T> {
    /// The way from pane `from` to pane `to`, buffer pixels: from `spur` inside `from` (a
    /// quarter of the pane where that is less) to the middle of one of its sides, along the
    /// borders and the sides of the area the panes share (`inset` in from them) by the shortest
    /// way to the middle of a side of `to`, and `spur` into it. Only a side that lies on a
    /// border is left or come to. Where the way turns on such a side less than `spur` from its
    /// middle, it goes into the pane from the turn, with no step along the side. Two panes that
    /// face each other over a border with their middles less than `spur` apart are joined
    /// straight across it. None when one of the two is not shown, they are the same, or neither
    /// has a side on a border.
    pub(crate) fn route(&self, from: T, to: T, spur: f32, inset: f32) -> Option<Vec<(f32, f32)>> {
        let shown = |pane: T| self.tiles.iter().find(|(p, _)| *p == pane).map(|(_, t)| t.rect);
        let (from, to) = (shown(from).filter(|_| from != to)?, shown(to)?);
        let mut web = Web::default();
        for border in &self.borders {
            let l = border.line;
            if l.h > l.w {
                web.line((l.x + 0.5, l.y), (l.x + 0.5, l.bottom()));
            } else {
                web.line((l.x, l.y + 0.5), (l.right(), l.y + 0.5));
            }
        }
        let borders = web.lines.len();
        let area = self.area()?.inset(inset);
        let (left, top, right, bottom) = (area.x, area.y, area.right(), area.bottom());
        for (a, b) in [((left, top), (right, top)), ((left, bottom), (right, bottom)), ((left, top), (left, bottom)), ((right, top), (right, bottom))] {
            web.line(a, b);
        }
        web.cross(NEAR + inset);
        if let Some(way) = facing(&web.lines[..borders], from, to, spur) {
            return Some(way);
        }
        let mut meet = |pane: Rect| -> Vec<(usize, Meeting)> {
            let met = meetings(&web.lines[..borders], pane);
            met.into_iter().map(|m| (web.place(m.at, m.line), m)).collect()
        };
        let (leaving, coming) = (meet(from), meet(to));
        let places = |met: &[(usize, Meeting)]| met.iter().map(|(place, _)| *place).collect::<Vec<_>>();
        let way = web.shortest(&places(&leaving), &places(&coming))?;
        let mut on: Vec<(f32, f32)> = way.iter().map(|p| web.places[*p]).collect();
        let (first, last) = (way[0], way[way.len() - 1]);
        let out = &leaving.iter().find(|(p, _)| *p == first).expect("the way begins at a meeting").1;
        let into = &coming.iter().find(|(p, _)| *p == last).expect("the way ends at a meeting").1;
        if on.len() > 1 && out.straight_from(on[1], spur) {
            on.remove(0);
        }
        if on.len() > 1 && into.straight_from(on[on.len() - 2], spur) {
            on.pop();
        }
        let (start, end) = (out.end(on[0], spur), into.end(on[on.len() - 1], spur));
        Some(straightened(std::iter::once(start).chain(on).chain([end])))
    }

    /// The rectangle the panes shown take together.
    fn area(&self) -> Option<Rect> {
        self.tiles.iter().map(|(_, t)| t.rect).reduce(|r, t| {
            let (x, y) = (r.x.min(t.x), r.y.min(t.y));
            Rect { x, y, w: r.right().max(t.right()) - x, h: r.bottom().max(t.bottom()) - y }
        })
    }
}

/// Where `pane` meets `lines`: for each of its sides that lies on one, that side's middle.
fn meetings(lines: &[Line], pane: Rect) -> Vec<Meeting> {
    let middle = (pane.x + pane.w / 2.0, pane.y + pane.h / 2.0);
    let mut met = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let (sides, at, across): ([(f32, f32); 2], f32, f32) = if line.down() {
            ([(pane.x, 1.0), (pane.right(), -1.0)], middle.1, line.a.0)
        } else {
            ([(pane.y, 1.0), (pane.bottom(), -1.0)], middle.0, line.a.1)
        };
        let side = if line.down() { (pane.y, pane.bottom()) } else { (pane.x, pane.right()) };
        if at < line.along(line.a) - NEAR || at > line.along(line.b) + NEAR {
            continue;
        }
        for (edge, into) in sides {
            if (edge - across).abs() <= NEAR {
                met.push(if line.down() {
                    Meeting { at: (across, at), line: i, into: (into, 0.0), depth: pane.w, side }
                } else {
                    Meeting { at: (at, across), line: i, into: (0.0, into), depth: pane.h, side }
                });
            }
        }
    }
    met
}

/// The way straight across the border `from` and `to` face each other over, for two whose
/// middles are less than `spur` apart along it: at the point between the two middles, so that
/// the way has no short step along the border. None for other panes.
fn facing(lines: &[Line], from: Rect, to: Rect, spur: f32) -> Option<Vec<(f32, f32)>> {
    let (leaving, coming) = (meetings(lines, from), meetings(lines, to));
    let (a, b) = leaving.iter().flat_map(|a| coming.iter().map(move |b| (a, b))).find(|(a, b)| a.line == b.line && a.into != b.into)?;
    let line = lines[a.line];
    let (one, other) = (line.along(a.at), line.along(b.at));
    if (one - other).abs() >= spur {
        return None;
    }
    let between = (one + other) / 2.0;
    let at = if line.down() { (a.at.0, between) } else { (between, a.at.1) };
    Some(vec![a.end(at, spur), b.end(at, spur)])
}

/// `points` without those that repeat the one before, and without those on a straight line
/// between their neighbours.
fn straightened(points: impl Iterator<Item = (f32, f32)>) -> Vec<(f32, f32)> {
    let mut out: Vec<(f32, f32)> = Vec::new();
    for p in points {
        if out.last() == Some(&p) {
            continue;
        }
        if let [.., a, b] = out[..] {
            let between = |a: f32, b: f32, c: f32| (a <= b && b <= c) || (a >= b && b >= c);
            if (a.0 == b.0 && b.0 == p.0 && between(a.1, b.1, p.1)) || (a.1 == b.1 && b.1 == p.1 && between(a.0, b.0, p.0)) {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}
