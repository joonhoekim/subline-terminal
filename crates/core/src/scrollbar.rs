//! Where the view is in the history, as a thin bar over the window's right edge, with ticks
//! where the prompts and what was found are; and the place a dragged thumb stands for.

use crate::rect::Rect;

/// The track in buffer pixels; `history` lines above the `rows` shown.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bar {
    pub(crate) track: Rect,
    pub(crate) history: usize,
    pub(crate) rows: usize,
    pub(crate) min_thumb: f32,
}

impl Bar {
    fn total(&self) -> f64 {
        (self.history + self.rows).max(1) as f64
    }

    /// The thumb's top and height while the view is `up` lines (maybe part of one) up.
    pub(crate) fn thumb(&self, up: f64) -> (f32, f32) {
        let (y, h) = (self.track.y, self.track.h);
        let height = (h as f64 * self.rows as f64 / self.total()).max(self.min_thumb as f64).min(h as f64);
        let at = if self.history == 0 { 1.0 } else { 1.0 - (up / self.history as f64).clamp(0.0, 1.0) };
        (y + ((h as f64 - height) * at) as f32, height as f32)
    }

    /// Where line `line` (up from the bottom) is on the track.
    pub(crate) fn tick(&self, line: usize) -> f32 {
        let (y, h) = (self.track.y, self.track.h);
        let from_top = self.total() - 1.0 - line as f64;
        y + (h as f64 * (from_top + 0.5) / self.total()) as f32
    }

    /// The lines up the view goes to with the thumb's top at `top`.
    pub(crate) fn up_at(&self, top: f32) -> f64 {
        let (y, h) = (self.track.y, self.track.h);
        let (_, height) = self.thumb(0.0);
        let room = (h - height).max(1.0);
        self.history as f64 * (1.0 - ((top - y) / room).clamp(0.0, 1.0) as f64)
    }
}

/// The bar along the bottom while long lines are shown whole: `total` pixels wide, `view` of
/// them in sight, on `track` (buffer pixels).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Along {
    pub(crate) track: Rect,
    pub(crate) total: f64,
    pub(crate) view: f64,
    pub(crate) min_thumb: f32,
}

impl Along {
    /// The thumb's left and width with the view `at` pixels along.
    pub(crate) fn thumb(&self, at: f64) -> (f32, f32) {
        let (x, w) = (self.track.x, self.track.w);
        let width = (w as f64 * self.view / self.total.max(1.0)).max(self.min_thumb as f64).min(w as f64);
        let room = (self.total - self.view).max(1.0);
        (x + ((w as f64 - width) * (at / room).clamp(0.0, 1.0)) as f32, width as f32)
    }

    /// How far along the view goes with the thumb's left at `left`.
    pub(crate) fn at(&self, left: f32) -> f64 {
        let (x, w) = (self.track.x, self.track.w);
        let (_, width) = self.thumb(0.0);
        let room = (w - width).max(1.0);
        (self.total - self.view).max(0.0) * ((left - x) / room).clamp(0.0, 1.0) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumb_follows_the_view_and_dragging_it_goes_back_there() {
        let bar = Bar { track: Rect::new(100.0, 10.0, 6.0, 400.0), history: 300, rows: 100, min_thumb: 20.0 };
        assert_eq!(bar.thumb(0.0), (310.0, 100.0), "at the bottom, a quarter of the track");
        assert_eq!(bar.thumb(300.0), (10.0, 100.0), "at the top");
        for up in [0.0, 75.0, 150.0, 300.0] {
            assert!((bar.up_at(bar.thumb(up).0) - up).abs() < 1e-3);
        }
        assert!(bar.tick(0) > bar.tick(399));
        assert!(bar.tick(399) < 11.0 && bar.tick(0) > 409.0);
        let long = Bar { history: 100_000, ..bar };
        assert_eq!(long.thumb(0.0).1, 20.0, "never thinner than its least");
    }

    #[test]
    fn the_bar_along_follows_the_view_and_dragging_it_goes_back_there() {
        let bar = Along { track: Rect::new(10.0, 500.0, 400.0, 6.0), total: 4000.0, view: 1000.0, min_thumb: 20.0 };
        assert_eq!(bar.thumb(0.0), (10.0, 100.0));
        assert_eq!(bar.thumb(3000.0), (310.0, 100.0));
        for at in [0.0, 750.0, 3000.0] {
            assert!((bar.at(bar.thumb(at).0) - at).abs() < 1e-3);
        }
    }
}
