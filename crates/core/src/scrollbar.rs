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
    pub(crate) fn vertical(&self) -> crate::scroll::Bar {
        crate::scroll::Bar { top: self.track.y, height: self.track.h, history: self.history, rows: self.rows, min_thumb: self.min_thumb }
    }

    pub(crate) fn thumb(&self, up: f64) -> (f32, f32) {
        self.vertical().thumb(up)
    }

    pub(crate) fn tick(&self, line: usize) -> f32 {
        self.vertical().tick(line)
    }

    pub(crate) fn up_at(&self, top: f32) -> f64 {
        self.vertical().up_at(top)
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
    fn the_bar_along_follows_the_view_and_dragging_it_goes_back_there() {
        let bar = Along { track: Rect::new(10.0, 500.0, 400.0, 6.0), total: 4000.0, view: 1000.0, min_thumb: 20.0 };
        assert_eq!(bar.thumb(0.0), (10.0, 100.0));
        assert_eq!(bar.thumb(3000.0), (310.0, 100.0));
        for at in [0.0, 750.0, 3000.0] {
            assert!((bar.at(bar.thumb(at).0) - at).abs() < 1e-3);
        }
    }
}
