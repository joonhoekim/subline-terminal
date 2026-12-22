//! Scroll motion in buffer pixels and vertical scrollbar geometry.

use std::time::Instant;

/// How long the scrollbar stays after the view stops.
pub const BAR_LINGER: std::time::Duration = std::time::Duration::from_millis(1200);

/// The requested viewport, independent of the screen last received. A reply can
/// arrive after several more gestures and must not rewind their accumulated motion.
#[derive(Default, Debug)]
pub struct History {
    pub motion: Scroller,
    offset: usize,
    until: Option<Instant>,
}

impl History {
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// Displacement of the first visible row, including any outstanding scroll requests.
    /// A host draws the extra rows above that origin, not as part of the viewport.
    pub fn shift(&self, shown: usize, cell: f64) -> f64 {
        self.motion.px - shown as f64 * cell
    }

    /// Fractional rows above the live screen. Both distances use the same pixel scale.
    pub fn lines_up(&self, max: f64, cell: f64) -> f64 {
        self.motion.px.clamp(0.0, max) / cell
    }

    /// After moving, true if the host needs to request a different row.
    pub fn follow(&mut self, max: f64, cell: f64, now: Instant) -> bool {
        self.until = Some(now + BAR_LINGER);
        let next = self.lines_up(max, cell).floor() as usize;
        std::mem::replace(&mut self.offset, next) != next
    }

    /// Only new output shifts a request. The daemon already moves the view with it.
    pub fn output(&mut self, scrolled: usize, cell: f64) -> bool {
        if self.offset == 0 || scrolled == 0 {
            return false;
        }
        self.motion.px += scrolled as f64 * cell;
        self.offset += scrolled;
        true
    }

    pub fn shows_bar(&self, held: bool, now: Instant) -> bool {
        self.offset > 0 || self.motion.is_moving() || held || self.until.is_some_and(|t| t > now)
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.until
    }

    /// True once when the host needs to redraw after the linger period.
    pub fn expire(&mut self, now: Instant) -> bool {
        self.until.take_if(|t| *t <= now).is_some()
    }
}

/// How quickly a slide slows, per second.
const FRICTION: f64 = 3.5;
/// The spring at the ends: its frequency, critically damped.
const SPRING: f64 = 16.0;
/// Past an end the paper moves this much of the finger.
const RESIST: f64 = 0.35;
/// Below this speed (pixels a second) a slide stops.
const REST: f64 = 12.0;
/// The longest step the motion is worked out in, seconds. Worked out in steps longer than
/// 1/(2·[`SPRING`]) the spring swings past its end instead of coming to rest there.
const STEP: f64 = 0.008;

/// A scroll offset with inertia and a spring at either end.
#[derive(Debug)]
pub struct Scroller {
    /// Buffer pixels up from the live screen; below 0 or past the history while pulled or
    /// springing back.
    pub px: f64,
    velocity: f64,
    /// The input's time of the finger's last move, seconds.
    dragging: Option<f64>,
    moving: Option<Instant>,
}

impl Default for Scroller {
    fn default() -> Self {
        Self { px: 0.0, velocity: 0.0, dragging: None, moving: None }
    }
}

impl Scroller {
    pub fn is_moving(&self) -> bool {
        self.moving.is_some()
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging.is_some()
    }

    /// Cancel any gesture or slide without losing the fractional position.
    pub fn stop(&mut self) {
        *self = Self { px: self.px, ..Self::default() };
    }

    /// The finger moved `dy` buffer pixels down (the page with it), at the input's time `t`
    /// in seconds.
    pub fn drag(&mut self, dy: f64, max: f64, t: f64) {
        self.moving = None;
        let over = self.px < 0.0 || self.px > max;
        let moved = if over { dy * RESIST } else { dy };
        if let Some(last) = self.dragging {
            let dt = (t - last).max(0.001);
            self.velocity = 0.6 * (dy / dt) + 0.4 * self.velocity;
        }
        self.dragging = Some(t);
        self.px += moved;
    }

    /// Let go at the input's time `t`; it moves on from `now`.
    pub fn release(&mut self, t: f64, now: Instant) {
        if self.dragging.take().is_some_and(|last| t - last > 0.08) {
            self.velocity = 0.0;
        }
        self.moving = Some(now);
    }

    /// A jump, as a wheel's notch: no sliding.
    pub fn jump(&mut self, by: f64, max: f64) {
        self.px = (self.px + by).clamp(0.0, max);
        self.velocity = 0.0;
        self.moving = None;
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Moves on to `now`; false once at rest. However far apart the frames are, it goes the
    /// same way.
    pub fn step(&mut self, max: f64, now: Instant) -> bool {
        let Some(last) = self.moving else { return false };
        let time = now.duration_since(last).as_secs_f64().min(0.05);
        self.moving = Some(now);
        let steps = (time / STEP).ceil().max(1.0);
        for _ in 0..steps as u32 {
            if !self.advance(max, time / steps) {
                self.velocity = 0.0;
                self.moving = None;
                break;
            }
        }
        self.moving.is_some()
    }

    /// Moves on by `dt` seconds, at most [`STEP`]; false once at rest.
    fn advance(&mut self, max: f64, dt: f64) -> bool {
        let bound = self.px.clamp(0.0, max);
        if self.px != bound {
            let x = self.px - bound;
            let a = -SPRING * SPRING * x - 2.0 * SPRING * self.velocity;
            self.velocity += a * dt;
            self.px += self.velocity * dt;
            if (self.px - bound).abs() < 0.5 && self.velocity.abs() < REST {
                self.px = bound;
                return false;
            }
            return true;
        }
        self.velocity *= (-FRICTION * dt).exp();
        self.px += self.velocity * dt;
        self.velocity.abs() >= REST || self.px != self.px.clamp(0.0, max)
    }
}

/// The track in buffer pixels; `history` lines above the `rows` shown.
#[derive(Debug, Clone, Copy)]
pub struct Bar {
    /// Absolute top of the track in buffer pixels.
    pub top: f32,
    /// Track height in buffer pixels.
    pub height: f32,
    pub history: usize,
    pub rows: usize,
    pub min_thumb: f32,
}

impl Bar {
    fn total(&self) -> f64 {
        (self.history + self.rows).max(1) as f64
    }

    /// The thumb's absolute top and height in buffer pixels at `up` rows above the live screen.
    pub fn thumb(&self, up: f64) -> (f32, f32) {
        let (y, h) = (self.top, self.height);
        let height = (h as f64 * self.rows as f64 / self.total()).max(self.min_thumb as f64).min(h as f64);
        let at = if self.history == 0 { 1.0 } else { 1.0 - (up / self.history as f64).clamp(0.0, 1.0) };
        (y + ((h as f64 - height) * at) as f32, height as f32)
    }

    /// Keep the pressed point under the pointer; a track press takes the middle.
    pub fn grab(&self, up: f64, y: f32) -> f32 {
        let (top, height) = self.thumb(up);
        if (top..=top + height).contains(&y) { y - top } else { height / 2.0 }
    }

    /// Where line `line` (up from the bottom) is on the track.
    pub fn tick(&self, line: usize) -> f32 {
        let (y, h) = (self.top, self.height);
        let from_top = self.total() - 1.0 - line as f64;
        y + (h as f64 * (from_top + 0.5) / self.total()) as f32
    }

    /// The offset in rows above the live screen for an absolute thumb top in buffer pixels.
    pub fn up_at(&self, top: f32) -> f64 {
        let (y, h) = (self.top, self.height);
        let (_, height) = self.thumb(0.0);
        let room = (h - height).max(1.0);
        self.history as f64 * (1.0 - ((top - y) / room).clamp(0.0, 1.0) as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn new_output_preserves_partial_motion_but_does_not_pull_a_live_view_back() {
        let mut h = History::default();
        let now = Instant::now();
        h.motion.jump(17.0, 500.0);
        assert!(h.follow(500.0, 10.0, now));
        h.motion.jump(22.0, 500.0);
        assert!(h.follow(500.0, 10.0, now));
        assert!(!h.output(0, 10.0));
        assert!(h.output(4, 10.0));
        assert_eq!(h.offset(), 7);
        assert_eq!(h.motion.px, 79.0);
        assert!(!h.follow(500.0, 10.0, now));
        h.motion.reset();
        assert!(h.follow(500.0, 10.0, now));
        assert!(!h.output(5, 10.0));
        assert_eq!(h.offset(), 0);
    }

    #[test]
    fn a_held_bar_stays_visible_after_its_deadline() {
        let mut h = History::default();
        let now = Instant::now();
        h.follow(500.0, 10.0, now);
        assert!(h.shows_bar(false, now));
        let later = now + BAR_LINGER;
        assert!(h.expire(later));
        assert!(!h.expire(later));
        assert!(!h.shows_bar(false, later));
        assert!(h.shows_bar(true, later));
    }

    #[test]
    fn fractional_motion_stays_continuous_across_a_screen_reply() {
        let mut history = History::default();
        history.motion.drag(4.0, 200.0, 1.0);
        assert!(!history.follow(200.0, 17.0, Instant::now()));
        assert_eq!(history.shift(0, 17.0), 4.0);
        history.motion.drag(16.0, 200.0, 1.01);
        assert!(history.follow(200.0, 17.0, Instant::now()));
        assert_eq!(history.shift(0, 17.0), 20.0);
        assert_eq!(history.shift(1, 17.0), 3.0);
        assert!(history.motion.is_dragging());
        history.motion.stop();
        assert!(!history.motion.is_dragging());
        assert_eq!(history.shift(1, 17.0), 3.0);
    }

    fn run(s: &mut Scroller, max: f64, mut now: Instant) -> Instant {
        for _ in 0..2000 {
            now += Duration::from_millis(8);
            if !s.step(max, now) {
                break;
            }
        }
        now
    }

    #[test]
    fn a_flick_slides_on_and_stops_inside() {
        let mut s = Scroller::default();
        let t = Instant::now();
        for i in 1..=5 {
            s.drag(20.0, 10_000.0, 0.008 * i as f64);
        }
        let at = s.px;
        s.release(0.048, t + Duration::from_millis(48));
        run(&mut s, 10_000.0, t + Duration::from_millis(48));
        assert!(s.px > at + 50.0, "slid on: {at} → {}", s.px);
        assert!(!s.is_moving());
    }

    #[test]
    fn pulled_past_the_end_it_resists_and_springs_back() {
        let mut s = Scroller::default();
        let t = Instant::now();
        s.drag(-100.0, 500.0, 0.0);
        s.drag(-100.0, 500.0, 0.2);
        assert!(s.px > -200.0, "resisted: {}", s.px);
        s.release(0.4, t + Duration::from_millis(400));
        run(&mut s, 500.0, t + Duration::from_millis(400));
        assert_eq!(s.px, 0.0);
    }

    #[test]
    fn thrown_past_the_top_it_comes_to_rest_there_however_far_apart_the_frames_are() {
        for apart in [4, 8, 16, 33, 50, 200] {
            let mut s = Scroller::default();
            let mut now = Instant::now();
            for i in 1..=10 {
                s.drag(40.0, 630.0, 0.008 * i as f64);
            }
            s.release(0.088, now);
            let mut highest = s.px;
            for _ in 0..4000 {
                now += Duration::from_millis(apart);
                let moving = s.step(630.0, now);
                assert!(s.px >= highest.min(630.0), "{apart} ms: back from the top to {}", s.px);
                highest = highest.max(s.px);
                if !moving {
                    break;
                }
            }
            assert!(highest > 630.0, "{apart} ms: thrown past it");
            assert_eq!((s.px, s.is_moving()), (630.0, false), "{apart} ms");
        }
    }

    #[test]
    fn the_thumb_follows_the_view_and_dragging_it_goes_back_there() {
        let bar = Bar { top: 10.0, height: 400.0, history: 300, rows: 100, min_thumb: 20.0 };
        assert_eq!(bar.thumb(0.0), (310.0, 100.0), "at the bottom, a quarter of the track");
        assert_eq!(bar.thumb(300.0), (10.0, 100.0), "at the top");
        assert_eq!(bar.grab(0.0, 315.0), 5.0);
        assert_eq!(bar.grab(0.0, 15.0), 50.0);
        for up in [0.0, 75.5, 150.0, 300.0] {
            assert!((bar.up_at(bar.thumb(up).0) - up).abs() < 1e-3);
        }
        assert!(bar.tick(0) > bar.tick(399));
        assert!(bar.tick(399) < 11.0 && bar.tick(0) > 409.0);
        let long = Bar { history: 100_000, ..bar };
        assert_eq!(long.thumb(0.0).1, 20.0, "never thinner than its least");
    }
}
