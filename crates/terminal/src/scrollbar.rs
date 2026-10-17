//! Where the view is in the history, as a thin bar over the window's right edge, with ticks
//! where the prompts and what was found are; and the place a dragged thumb stands for.

/// The track, x, y, width, height in buffer pixels; `history` lines above the `rows` shown.
#[derive(Debug, Clone, Copy)]
pub struct Bar {
    pub track: (f32, f32, f32, f32),
    pub history: usize,
    pub rows: usize,
    pub min_thumb: f32,
}

impl Bar {
    fn total(&self) -> f64 {
        (self.history + self.rows).max(1) as f64
    }

    /// The thumb's top and height while the view is `up` lines (maybe part of one) up.
    pub fn thumb(&self, up: f64) -> (f32, f32) {
        let (_, y, _, h) = self.track;
        let height = (h as f64 * self.rows as f64 / self.total()).max(self.min_thumb as f64).min(h as f64);
        let at = if self.history == 0 { 1.0 } else { 1.0 - (up / self.history as f64).clamp(0.0, 1.0) };
        (y + ((h as f64 - height) * at) as f32, height as f32)
    }

    /// Where line `line` (up from the bottom) is on the track.
    pub fn tick(&self, line: usize) -> f32 {
        let (_, y, _, h) = self.track;
        let from_top = self.total() - 1.0 - line as f64;
        y + (h as f64 * (from_top + 0.5) / self.total()) as f32
    }

    /// The lines up the view goes to with the thumb's top at `top`.
    pub fn up_at(&self, top: f32) -> f64 {
        let (_, y, _, h) = self.track;
        let (_, height) = self.thumb(0.0);
        let room = (h - height).max(1.0);
        self.history as f64 * (1.0 - ((top - y) / room).clamp(0.0, 1.0) as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumb_follows_the_view_and_dragging_it_goes_back_there() {
        let bar = Bar { track: (100.0, 10.0, 6.0, 400.0), history: 300, rows: 100, min_thumb: 20.0 };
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
}
