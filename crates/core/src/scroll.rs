//! Scrolling the history like paper: it follows the finger, slides on with the speed it was
//! let go at, and springs back when pulled past either end.

use std::time::Instant;

/// How quickly a slide slows, per second.
const FRICTION: f64 = 3.5;
/// The spring at the ends: its frequency, critically damped.
const SPRING: f64 = 16.0;
/// Past an end the paper moves this much of the finger.
const RESIST: f64 = 0.35;
/// Below this speed (pixels a second) a slide stops.
const REST: f64 = 12.0;

#[derive(Debug)]
pub(crate) struct Scroller {
    /// Buffer pixels up from the live screen; below 0 or past the history while pulled or
    /// springing back.
    pub(crate) px: f64,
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
    pub(crate) fn is_moving(&self) -> bool {
        self.moving.is_some()
    }

    /// The finger moved `dy` buffer pixels down (the page with it), at the input's time `t`
    /// in seconds.
    pub(crate) fn drag(&mut self, dy: f64, max: f64, t: f64) {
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
    pub(crate) fn release(&mut self, t: f64, now: Instant) {
        if self.dragging.take().is_some_and(|last| t - last > 0.08) {
            self.velocity = 0.0;
        }
        self.moving = Some(now);
    }

    /// A jump, as a wheel's notch: no sliding.
    pub(crate) fn jump(&mut self, by: f64, max: f64) {
        self.px = (self.px + by).clamp(0.0, max);
        self.velocity = 0.0;
        self.moving = None;
    }

    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    /// Moves on to `now`; false once at rest.
    pub(crate) fn step(&mut self, max: f64, now: Instant) -> bool {
        let Some(last) = self.moving else { return false };
        let dt = now.duration_since(last).as_secs_f64().min(0.05);
        self.moving = Some(now);
        let bound = self.px.clamp(0.0, max);
        if self.px != bound {
            let x = self.px - bound;
            let a = -SPRING * SPRING * x - 2.0 * SPRING * self.velocity;
            self.velocity += a * dt;
            self.px += self.velocity * dt;
            if (self.px - bound).abs() < 0.5 && self.velocity.abs() < REST {
                self.px = bound;
                self.velocity = 0.0;
                self.moving = None;
            }
        } else {
            self.velocity *= (-FRICTION * dt).exp();
            self.px += self.velocity * dt;
            if self.velocity.abs() < REST && self.px == self.px.clamp(0.0, max) {
                self.velocity = 0.0;
                self.moving = None;
            }
        }
        self.moving.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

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
}
