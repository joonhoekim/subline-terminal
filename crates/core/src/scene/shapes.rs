//! Small ornaments use the same flat triangles as the terminal's box characters.
//! Vertices stay within the supplied bounds, including on a clipped last row.

use crate::{rect::Rect, style::Shape};
use std::f32::consts::{FRAC_PI_2, TAU};

type Point = (f32, f32);

pub(super) fn draw(shape: Shape, r: Rect, mut emit: impl FnMut([Point; 3])) {
    let radius = r.w.min(r.h) * 0.5;
    if radius <= 0.0 {
        return;
    }
    let centre = (r.x + r.w * 0.5, r.y + r.h * 0.5);
    let segments = ((radius.sqrt() * 8.0).ceil() as usize).clamp(16, 64).next_multiple_of(4);
    let polar = |theta: f32, radius: f32| (centre.0 + radius * theta.sin(), centre.1 - radius * theta.cos());
    if let Shape::Dial(fraction) = shape {
        let end = fraction.clamp(0.0, 1.0) * segments as f32;
        let ring = |i: usize| {
            let angle = TAU * (i as f32).min(end) / segments as f32;
            (polar(angle, radius), polar(angle, radius * 0.75))
        };
        let (mut a, mut b) = ring(0);
        for i in 1..=end.ceil() as usize {
            let (c, d) = ring(i);
            emit([a, c, b]);
            emit([b, c, d]);
            (a, b) = (c, d);
        }
        return;
    }
    let mut fan = |n: usize, point: &dyn Fn(usize) -> Point| {
        let first = point(0);
        let mut prev = first;
        for i in 1..n {
            let next = point(i);
            emit([centre, prev, next]);
            prev = next;
        }
        emit([centre, prev, first]);
    };
    match shape {
        Shape::Leaf => fan(segments, &|i| {
            let half = segments / 2;
            let t = (i % half) as f32 / half as f32;
            let (u, v) = (2.0 * t - t * t, t * t);
            if i < half { (r.x + u * r.w, r.y + v * r.h) } else { (r.right() - u * r.w, r.bottom() - v * r.h) }
        }),
        Shape::Capsule => {
            let per = segments / 4 + 1;
            fan(4 * per, &|i| {
                let corner = i / per;
                let theta = (corner as f32 + (i % per) as f32 / (per - 1) as f32) * FRAC_PI_2;
                let x = if corner < 2 { r.right() - radius } else { r.x + radius };
                let y = if corner == 0 || corner == 3 { r.y + radius } else { r.bottom() - radius };
                (x + theta.sin() * radius, y - theta.cos() * radius)
            });
        }
        Shape::Disc => fan(segments, &|i| polar(i as f32 * TAU / segments as f32, radius)),
        Shape::Dial(_) => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ornaments_fit_a_narrow_or_fractional_box() {
        for (w, h) in [(2.0, 22.0), (114.75, 18.5), (9.0, 9.0)] {
            let r = Rect::new(12.25, 31.0, w, h);
            for shape in [Shape::Disc, Shape::Leaf, Shape::Capsule, Shape::Dial(0.58)] {
                let mut count = 0;
                draw(shape, r, |points| {
                    count += 1;
                    for (x, y) in points {
                        assert!(x >= r.x && x <= r.right() && y >= r.y && y <= r.bottom(), "{shape:?}: {x} {y}");
                    }
                });
                assert!(count > 0);
            }
        }
    }

    #[test]
    fn a_quarter_turn_fills_only_the_top_right_and_zero_draws_nothing() {
        let r = Rect::new(0.0, 0.0, 32.0, 32.0);
        draw(Shape::Dial(0.0), r, |_| panic!());
        draw(Shape::Dial(0.25), r, |points| assert!(points.iter().all(|&(x, y)| x >= 16.0 && y <= 16.001)));
    }
}
