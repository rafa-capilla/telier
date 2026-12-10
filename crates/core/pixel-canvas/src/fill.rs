//! How much of each pixel an outline covers.

use crate::Point;

/// What is inside of outlines that cross or hold others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillRule {
    /// Where they go round, in all, some times.
    NonZero,
    /// Where an odd number of them go round.
    EvenOdd,
}

/// The lines of pixels are looked at this many times, from top to bottom;
/// along them, what is covered is exact.
const SAMPLES: usize = 16;

/// How much of each pixel of a picture of `width` by `height` the outlines
/// cover, from 0 to 1, line by line. Each is closed on its own.
pub fn coverage(outlines: &[Vec<Point>], rule: FillRule, width: usize, height: usize) -> Vec<f32> {
    let mut covered = vec![0.0; width * height];
    let edges: Vec<(Point, Point)> = outlines
        .iter()
        .flat_map(|outline| outline.iter().copied().zip(outline.iter().copied().cycle().skip(1)))
        .collect();
    let mut crossings: Vec<(f32, i32)> = Vec::new();
    for sample in 0..height * SAMPLES {
        let y = (sample as f32 + 0.5) / SAMPLES as f32;
        crossings.clear();
        for &(from, to) in &edges {
            if (from.1 <= y) != (to.1 <= y) {
                let x = from.0 + (y - from.1) / (to.1 - from.1) * (to.0 - from.0);
                crossings.push((x, if to.1 > from.1 { 1 } else { -1 }));
            }
        }
        crossings.sort_by(|first, second| first.0.total_cmp(&second.0));
        let start = sample / SAMPLES * width;
        let line = &mut covered[start..start + width];
        let mut turns = 0;
        for pair in crossings.windows(2) {
            turns += pair[0].1;
            let is_inside = match rule {
                FillRule::NonZero => turns != 0,
                FillRule::EvenOdd => turns % 2 != 0,
            };
            if is_inside {
                cover_span(line, pair[0].0, pair[1].0);
            }
        }
    }
    for part in &mut covered {
        *part = (*part / SAMPLES as f32).min(1.0);
    }
    covered
}

fn cover_span(line: &mut [f32], from: f32, to: f32) {
    let (from, to) = (from.max(0.0), to.min(line.len() as f32));
    if from >= to {
        return;
    }
    for (index, part) in line.iter_mut().enumerate().take(to.ceil() as usize).skip(from as usize) {
        *part += (to.min(index as f32 + 1.0) - from.max(index as f32)).max(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(from: f32, to: f32) -> Vec<Point> {
        vec![(from, from), (to, from), (to, to), (from, to)]
    }

    #[test]
    fn a_square_covers_its_pixels_and_part_of_those_it_cuts() {
        let covered = coverage(&[square(0.5, 2.0)], FillRule::NonZero, 3, 3);
        assert_eq!(covered, [0.25, 0.5, 0.0, 0.5, 1.0, 0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn one_inside_another_is_a_hole_by_one_rule_and_not_by_the_other() {
        let outlines = [square(0.0, 3.0), square(1.0, 2.0)];
        assert_eq!(coverage(&outlines, FillRule::EvenOdd, 3, 3)[4], 0.0);
        assert_eq!(coverage(&outlines, FillRule::NonZero, 3, 3)[4], 1.0);
        // Going round the other way, it is a hole by both.
        let mut inside = square(1.0, 2.0);
        inside.reverse();
        assert_eq!(coverage(&[square(0.0, 3.0), inside], FillRule::NonZero, 3, 3)[4], 0.0);
    }

    #[test]
    fn what_is_outside_is_left_out() {
        assert_eq!(coverage(&[square(-5.0, 9.0)], FillRule::NonZero, 2, 2), [1.0; 4]);
        assert_eq!(coverage(&[square(5.0, 9.0)], FillRule::NonZero, 2, 2), [0.0; 4]);
        assert_eq!(coverage(&[vec![], vec![(1.0, 1.0)]], FillRule::NonZero, 1, 1), [0.0]);
    }
}
