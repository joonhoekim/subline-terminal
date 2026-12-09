//! What passes between the sessions of two panes, shown as marks that move along the lines
//! between the panes: a head and a fading tail, from inside the pane it came from into the one
//! it went to.

use std::time::Instant;

use proto::MessageKind;

use super::*;

/// How far along its way a mark is before another of the same panes and kind may follow it:
/// one that comes sooner is taken as part of it. So no more than three such are on their way.
const APART: f32 = 1.0 / 3.0;
/// The part of its time a mark's head takes to go the way; in the rest its tail follows it in.
const TRAVEL: f32 = 0.7;
/// How far a mark's way goes into and comes out of a pane, cells across.
const SPUR: f32 = 6.0;
/// The most of its way a mark's tail takes, so that on a short way the head still shows apart.
const TAIL_SHARE: f32 = 0.6;
/// The pieces a tail is drawn in, each fainter than the one before.
const PIECES: usize = 14;

/// A mark on its way from one pane to another.
struct Mark {
    from: PaneId,
    to: PaneId,
    kind: MessageKind,
    /// When the frame that first drew it was drawn; none until then.
    began: Option<Instant>,
}

/// A mark as it is drawn: the panes it goes between, its kind, how far along it is (0 to 1), and
/// its way in buffer pixels (empty while the panes have no way between them).
pub(super) struct Shown {
    pub(super) from: PaneId,
    pub(super) to: PaneId,
    pub(super) kind: MessageKind,
    pub(super) far: f32,
    pub(super) way: Vec<(f32, f32)>,
}

/// The marks on their way, and the time they are drawn at.
#[derive(Default)]
pub(super) struct Flows {
    marks: Vec<Mark>,
    /// The time of the frame that last moved them.
    now: Option<Instant>,
    /// Their time is held (the probe's): every mark is drawn this far along, and none ends.
    held: Option<f32>,
}

impl Flows {
    /// How far along its way `mark` is, 0 to 1, when they take `time`.
    fn far(&self, mark: &Mark, time: Duration) -> f32 {
        match (self.held, mark.began, self.now) {
            (Some(held), ..) => held,
            (None, Some(began), Some(now)) => (now.saturating_duration_since(began).as_secs_f32() / time.as_secs_f32().max(0.001)).min(1.0),
            _ => 0.0,
        }
    }

    /// Something passed from pane `from` to pane `to`: whether a new mark shows it. None does
    /// while a mark of the same panes and kind is not yet [`APART`] along, or is held.
    fn take(&mut self, from: PaneId, to: PaneId, kind: MessageKind, time: Duration) -> bool {
        let mut same = self.marks.iter().filter(|m| (m.from, m.to, m.kind) == (from, to, kind));
        if same.any(|m| self.held.is_some() || self.far(m, time) < APART) {
            return false;
        }
        self.marks.push(Mark { from, to, kind, began: None });
        true
    }

    /// The marks moved on to `now`: those drawn for the first time begin, and those that took
    /// `time` or whose pane is no longer `there` end. Whether a frame is wanted: there were
    /// marks to move or to take away.
    fn step(&mut self, now: Instant, time: Duration, there: impl Fn(PaneId) -> bool) -> bool {
        if self.marks.is_empty() {
            return false;
        }
        self.now = Some(now);
        if self.held.is_some() {
            return false;
        }
        for mark in &mut self.marks {
            mark.began.get_or_insert(now);
        }
        self.marks.retain(|m| there(m.from) && there(m.to) && m.began.is_some_and(|began| now.saturating_duration_since(began) < time));
        true
    }

    /// Whether marks are on their way, wanting frames until they end.
    pub(super) fn moving(&self) -> bool {
        !self.marks.is_empty() && self.held.is_none()
    }
}

impl View {
    /// How long a mark takes.
    fn flow_time(&self) -> Duration {
        Duration::from_secs_f32(self.shared.config.flow_duration / 1000.0)
    }

    /// How thick a mark is, whole buffer pixels.
    fn flow_width(&self) -> f32 {
        (self.shared.config.flow_width * self.shared.scale as f32).round().max(1.0)
    }

    /// The daemon told pane `to`'s connection that something passed to its session from session
    /// `from`: shown when a pane of this window shows that one too, and the panes are in sight.
    pub(super) fn message(&mut self, to: PaneId, from: &str, kind: MessageKind) {
        let config = &self.shared.config;
        if !config.flow || (kind == MessageKind::Read && !config.flow_reads) || self.page.is_some() || self.alone() {
            return;
        }
        let Some(from) = self.pane_showing(from).filter(|from| *from != to) else { return };
        let time = self.flow_time();
        if self.flows.take(from, to, kind, time) {
            self.changed();
        }
    }

    /// The marks moved on to `now`; whether a frame is wanted for them.
    pub(super) fn flows_step(&mut self, now: Instant) -> bool {
        let time = self.flow_time();
        let panes = &self.panes.all;
        self.flows.step(now, time, |id| panes.contains_key(&id))
    }

    /// The marks' time held with every mark `far` along its way (0 to 1), for a picture of them
    /// there; none lets it go on, each mark from its start.
    pub(crate) fn hold_flows(&mut self, far: Option<f32>) {
        self.flows.held = far.map(|far| far.clamp(0.0, 1.0));
        for mark in &mut self.flows.marks {
            mark.began = None;
        }
        self.changed();
    }

    /// The marks on their way as they are drawn now. A mark whose pane was closed since the
    /// frame that last moved the marks is not one: no frame moves them while their time is held.
    pub(super) fn flows_shown(&self, a: &Arrangement) -> Vec<Shown> {
        let time = self.flow_time();
        let (spur, inset) = (SPUR * self.shared.fonts.cell_width, self.flow_width() / 2.0);
        let way = |m: &Mark| a.tiles.route(m.from, m.to, spur, inset).unwrap_or_default();
        let there = |m: &&Mark| self.panes.all.contains_key(&m.from) && self.panes.all.contains_key(&m.to);
        self.flows.marks.iter().filter(there).map(|m| Shown { from: m.from, to: m.to, kind: m.kind, far: self.flows.far(m, time), way: way(m) }).collect()
    }

    /// The marks, drawn over the panes and their borders.
    pub(super) fn flow_labels(&self, a: &Arrangement) -> Vec<Label> {
        let (p, config) = (&self.shared.palette, &self.shared.config);
        let width = self.flow_width();
        let tail = config.flow_tail * self.shared.fonts.cell_width;
        let mut out = Vec::new();
        for Shown { kind, far, way, .. } in self.flows_shown(a) {
            let named = match kind {
                MessageKind::Typed => config.flow_typed_color,
                MessageKind::Read => config.flow_read_color,
            };
            let color = p.rgb(named.color());
            out.extend(drawn(&way, far, width, tail).into_iter().map(|(rect, alpha)| Label {
                text: String::new(),
                rect,
                bg: color,
                fg: color,
                bold: false,
                alpha,
            }));
        }
        out
    }
}

/// Slow at both ends and fast between: 0 to 1 over 0 to 1.
fn eased(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// A mark `far` along `way` (0 to 1 of its time), `width` across with a tail of up to `tail`:
/// the rectangles it is drawn as and how opaque each is, from its head back. The head goes the
/// way in the first [`TRAVEL`] of the time; then it rests at the end while the tail follows it
/// in and fades.
fn drawn(way: &[(f32, f32)], far: f32, width: f32, tail: f32) -> Vec<(Rect, f32)> {
    // Each line of the way where a mark `width` across it lies on whole pixels: the stretches
    // that meet at a corner then have the same edges there.
    let whole = |at: f32| (at - width / 2.0).round() + width / 2.0;
    let way: Vec<(f32, f32)> = way.iter().map(|(x, y)| (whole(*x), whole(*y))).collect();
    let way = &way[..];
    let length: f32 = way.windows(2).map(|s| (s[1].0 - s[0].0).abs() + (s[1].1 - s[0].1).abs()).sum();
    if length <= 0.0 {
        return Vec::new();
    }
    let gone = eased((far / TRAVEL).min(1.0));
    let ending = ((far - TRAVEL) / (1.0 - TRAVEL)).clamp(0.0, 1.0);
    // The head a little ahead of its width, so that it shows from the first frame.
    let head = (width + gone * (length - width)).min(length);
    let tail = (tail.min(length * TAIL_SHARE) * (1.0 - ending)).min(head);
    let strength = 1.0 - ending * ending;
    let mut out = Vec::new();
    // The head: as long as the mark is wide, and solid.
    let front = (head - width).max(0.0);
    out.extend(stretch(way, front, head, width).into_iter().map(|rect| (rect, strength)));
    let piece = (tail - width).max(0.0) / PIECES as f32;
    for i in 0..PIECES {
        let (to, from) = (front - i as f32 * piece, front - (i + 1) as f32 * piece);
        if piece <= 0.0 || to <= 0.0 {
            break;
        }
        let faint = 1.0 - (i as f32 + 0.5) / PIECES as f32;
        out.extend(stretch(way, from.max(0.0), to, width).into_iter().map(|rect| (rect, strength * 0.85 * faint * faint)));
    }
    out
}

/// The part of `way` from `from` to `to` along it, `width` across, as rectangles: one for each
/// straight stretch. At a corner the stretch that comes to it takes the corner's square, and
/// the one that leaves it begins past the square, so that no two rectangles overlap. `way`'s
/// lines are where a mark that wide lies on whole pixels.
fn stretch(way: &[(f32, f32)], from: f32, to: f32, width: f32) -> Vec<Rect> {
    let (half, last) = (width / 2.0, way.len().saturating_sub(2));
    let mut out = Vec::new();
    let mut begins = 0.0;
    for (i, s) in way.windows(2).enumerate() {
        let ((ax, ay), (bx, by)) = (s[0], s[1]);
        let long = (bx - ax).abs() + (by - ay).abs();
        let (ends, step) = (begins + long, if ay == by { ((bx - ax).signum(), 0.0) } else { (0.0, (by - ay).signum()) });
        let (a, b) = (from.max(begins), to.min(ends));
        if a < b && long > 0.0 {
            // Along this stretch, from its start.
            let p = if i > 0 { (a - begins).max(half) } else { a - begins };
            let q = if b == ends && i < last { b - begins + half } else { b - begins };
            if p < q {
                let (x0, y0, x1, y1) = (ax + step.0 * p, ay + step.1 * p, ax + step.0 * q, ay + step.1 * q);
                out.push(if ay == by {
                    Rect::new(x0.min(x1), ay - half, (x1 - x0).abs(), width)
                } else {
                    Rect::new(ax - half, y0.min(y1), width, (y1 - y0).abs())
                });
            }
        }
        begins = ends;
    }
    out
}
