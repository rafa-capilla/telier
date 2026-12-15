//! Lines, curves and discs with smooth edges.

use crate::{blend, Canvas};

pub type Point = (f32, f32);

/// A curve that leaves `from` and reaches `to` vertically, as points.
pub fn vertical_curve(from: Point, to: Point) -> Vec<Point> {
    const STEPS: usize = 12;
    let middle = (from.1 + to.1) / 2.0;
    (0..=STEPS)
        .map(|step| {
            let part = step as f32 / STEPS as f32;
            let rest = 1.0 - part;
            let bezier = |start: f32, near_start: f32, near_end: f32, end: f32| {
                rest.powi(3) * start
                    + 3.0 * rest * rest * part * near_start
                    + 3.0 * rest * part * part * near_end
                    + part.powi(3) * end
            };
            (bezier(from.0, from.0, to.0, to.0), bezier(from.1, middle, middle, to.1))
        })
        .collect()
}

impl Canvas<'_> {
    /// A line through `points`, with round ends. Each pixel is painted
    /// once, as much as the nearest piece covers it, so that the joints do
    /// not show; each piece looks only at the pixels near it, so that a long
    /// line costs what its pieces do.
    pub fn stroke(&mut self, points: &[Point], width: f32, color: u32) {
        let half = width / 2.0;
        let (left, top, right, bottom) = self.reach(points, half);
        if points.len() < 2 || left >= right || top >= bottom {
            return;
        }
        let columns = (right - left) as usize;
        let mut covered = vec![0.0f32; columns * (bottom - top) as usize];
        for ends in points.windows(2) {
            let (piece_left, piece_top, piece_right, piece_bottom) = self.reach(ends, half);
            for y in piece_top..piece_bottom {
                for x in piece_left..piece_right {
                    let coverage = half + 0.5 - distance_to((x as f32 + 0.5, y as f32 + 0.5), ends[0], ends[1]);
                    let place = (y - top) as usize * columns + (x - left) as usize;
                    covered[place] = covered[place].max(coverage);
                }
            }
        }
        for (index, coverage) in covered.into_iter().enumerate() {
            let alpha = (coverage.clamp(0.0, 1.0) * 255.0) as u32;
            if alpha > 0 {
                let (x, y) = (left + (index % columns) as u32, top + (index / columns) as u32);
                let place = (y * self.width + x) as usize;
                self.pixels[place] = blend(self.pixels[place], color, alpha);
            }
        }
    }

    pub fn disc(&mut self, centre: Point, radius: f32, color: u32) {
        let (left, top, right, bottom) = self.reach(&[centre], radius);
        for y in top..bottom {
            for x in left..right {
                let coverage = radius + 0.5 - distance_to((x as f32 + 0.5, y as f32 + 0.5), centre, centre);
                let alpha = (coverage.clamp(0.0, 1.0) * 255.0) as u32;
                if alpha > 0 {
                    let index = (y * self.width + x) as usize;
                    self.pixels[index] = blend(self.pixels[index], color, alpha);
                }
            }
        }
    }

    /// The pixels at most `reach` from the box of `points`, inside the
    /// canvas: left, top, right and bottom, the last two past the end.
    fn reach(&self, points: &[Point], reach: f32) -> (u32, u32, u32, u32) {
        let smallest = |side: fn(&Point) -> f32| points.iter().map(side).fold(f32::INFINITY, f32::min) - reach - 1.0;
        let biggest = |side: fn(&Point) -> f32| points.iter().map(side).fold(f32::NEG_INFINITY, f32::max) + reach + 1.0;
        let (left, top) = (smallest(|point| point.0).max(0.0) as u32, smallest(|point| point.1).max(0.0) as u32);
        let right = (biggest(|point| point.0).max(0.0) as u32).min(self.width);
        let bottom = (biggest(|point| point.1).max(0.0) as u32).min(self.height);
        (left.min(right), top.min(bottom), right, bottom)
    }
}

fn distance_to(point: Point, start: Point, end: Point) -> f32 {
    let (along_x, along_y) = (end.0 - start.0, end.1 - start.1);
    let length_squared = along_x * along_x + along_y * along_y;
    let (from_x, from_y) = (point.0 - start.0, point.1 - start.1);
    let part = if length_squared == 0.0 {
        0.0
    } else {
        ((from_x * along_x + from_y * along_y) / length_squared).clamp(0.0, 1.0)
    };
    (from_x - part * along_x).hypot(from_y - part * along_y)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn painted(paint: impl Fn(&mut Canvas)) -> Vec<u32> {
        let mut pixels = vec![0; 100];
        paint(&mut Canvas { pixels: &mut pixels, width: 10, height: 10 });
        pixels
    }

    #[test]
    fn a_straight_line_covers_its_pixels() {
        let pixels = painted(|canvas| canvas.stroke(&[(5.0, 0.0), (5.0, 10.0)], 2.0, 0xffffff));
        for row in pixels.chunks(10) {
            assert_eq!(row, [0, 0, 0, 0, 0xffffff, 0xffffff, 0, 0, 0, 0]);
        }
    }

    #[test]
    fn a_disc_is_whole_inside_and_smooth_at_its_edge() {
        let pixels = painted(|canvas| canvas.disc((5.0, 5.0), 3.0, 0xffffff));
        assert_eq!((pixels[44], pixels[0]), (0xffffff, 0));
        assert!(pixels.iter().any(|pixel| *pixel != 0 && *pixel != 0xffffff));
    }

    #[test]
    fn outside_nothing_is_painted() {
        for points in [[(-50.0, -50.0), (-20.0, -20.0)], [(50.0, 50.0), (90.0, 90.0)]] {
            assert!(painted(|canvas| canvas.stroke(&points, 2.0, 1)).iter().all(|pixel| *pixel == 0));
        }
        painted(|canvas| canvas.stroke(&[(-5.0, 5.0), (50.0, 5.0)], 2.0, 1));
        painted(|canvas| canvas.stroke(&[], 2.0, 1));
    }

    #[test]
    fn the_joints_of_a_line_are_painted_once() {
        let whole = painted(|canvas| canvas.stroke(&[(0.0, 5.0), (10.0, 5.0)], 2.0, 0x808080));
        let pieces = painted(|canvas| canvas.stroke(&[(0.0, 5.0), (3.0, 5.0), (6.0, 5.0), (10.0, 5.0)], 2.0, 0x808080));
        assert_eq!(whole, pieces);
    }

    #[test]
    fn a_curve_goes_from_end_to_end() {
        let points = vertical_curve((0.0, 0.0), (8.0, 10.0));
        assert_eq!((points[0], *points.last().unwrap()), ((0.0, 0.0), (8.0, 10.0)));
    }
}
