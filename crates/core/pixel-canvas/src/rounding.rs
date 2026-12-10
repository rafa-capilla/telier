//! Round corners: what is under them is kept before painting a rectangle
//! and put back outside its arcs after, softened along them.

use crate::{blend, Canvas, Side};

/// A rectangle in pixels: its left, top, width and height.
pub type Area = (i32, i32, i32, i32);

/// Which corners of a rectangle are round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Corners {
    pub top_left: bool,
    pub top_right: bool,
    pub bottom_left: bool,
    pub bottom_right: bool,
}

impl Corners {
    pub const ALL: Corners = Corners { top_left: true, top_right: true, bottom_left: true, bottom_right: true };

    /// Those away from `side`: the top ones for the bottom side, the bottom
    /// ones for the top side, and all for a side at the left or the right.
    pub fn away_from(side: Side) -> Corners {
        let (top, bottom) = (side != Side::Top, side != Side::Bottom);
        Corners { top_left: top, top_right: top, bottom_left: bottom, bottom_right: bottom }
    }

    /// Whether the corner at the top or the bottom, at the left or the
    /// right, is one of them.
    fn has(&self, is_top: bool, is_left: bool) -> bool {
        match (is_top, is_left) {
            (true, true) => self.top_left,
            (true, false) => self.top_right,
            (false, true) => self.bottom_left,
            (false, false) => self.bottom_right,
        }
    }
}

/// How much of a pixel, 0 to 255, is on the inner side of a line `depth`
/// pixels away from its centre, out to the inner side.
pub fn arc_coverage(depth: f64) -> u32 {
    ((depth + 0.5).clamp(0.0, 1.0) * 255.0).round() as u32
}

/// The pixels of the chosen corners of `area`, each a square `radius` wide,
/// in pixels `width` by `height`: their index, and how far their centre is
/// from that of the corner's arc. Always in the same order.
pub fn corner_pixels(
    (x, y, area_width, area_height): Area,
    radius: i32,
    which: Corners,
    width: usize,
    height: usize,
) -> impl Iterator<Item = (usize, f64)> {
    let radius = radius.min(area_width / 2).min(area_height / 2).max(0);
    let (right, bottom) = (x + area_width, y + area_height);
    let all = [(true, true), (true, false), (false, true), (false, false)];
    all.into_iter().filter(move |&(is_top, is_left)| which.has(is_top, is_left)).flat_map(move |(is_top, is_left)| {
        let left = if is_left { x } else { right - radius };
        let top = if is_top { y } else { bottom - radius };
        let centre_x = f64::from(if is_left { x + radius } else { right - radius });
        let centre_y = f64::from(if is_top { y + radius } else { bottom - radius });
        (top..top + radius).flat_map(move |row| {
            (left..left + radius).filter_map(move |column| {
                if column < 0 || row < 0 || column as usize >= width || row as usize >= height {
                    return None;
                }
                let distance = (f64::from(column) + 0.5 - centre_x).hypot(f64::from(row) + 0.5 - centre_y);
                Some((row as usize * width + column as usize, distance))
            })
        })
    })
}

impl Canvas<'_> {
    /// What is under the `which` corners of `area`, to put back with
    /// [`Canvas::round_corners`] once it is painted.
    pub fn corners(&self, area: Area, radius: i32, which: Corners) -> Vec<u32> {
        corner_pixels(area, radius, which, self.width as usize, self.height as usize)
            .map(|(index, _)| self.pixels[index])
            .collect()
    }

    /// Puts `under`, what [`Canvas::corners`] kept, back outside the round
    /// corners of `area`, softened along the arcs.
    pub fn round_corners(&mut self, area: Area, radius: i32, which: Corners, under: &[u32]) {
        let pixels = corner_pixels(area, radius, which, self.width as usize, self.height as usize);
        for ((index, centre_distance), &color) in pixels.zip(under) {
            let outside = arc_coverage(centre_distance - f64::from(radius));
            self.pixels[index] = blend(self.pixels[index], color, outside);
        }
    }

    /// `area` painted in `color` with its `which` corners round.
    pub fn rounded_rect(&mut self, area: Area, radius: i32, which: Corners, color: u32) {
        let under = self.corners(area, radius, which);
        self.rect(area.0, area.1, area.2, area.3, color);
        self.round_corners(area, radius, which, &under);
    }

    /// A line across `area`, from `line` at its left into `background` at
    /// its right.
    pub fn fading_line(&mut self, (x, y, width, height): Area, line: u32, background: u32) {
        for step in 0..width.max(0) {
            let color = blend(line, background, (step * 255 / width) as u32);
            self.rect(x + step, y, 1, height, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_corners_asked_for_are_round() {
        let mut pixels = vec![0u32; 100];
        let mut canvas = Canvas { pixels: &mut pixels, width: 10, height: 10 };
        canvas.rounded_rect((0, 0, 10, 10), 4, Corners::away_from(Side::Bottom), 0xffffff);
        assert_eq!((pixels[0], pixels[9]), (0, 0));
        assert_eq!((pixels[90], pixels[99], pixels[55]), (0xffffff, 0xffffff, 0xffffff));
    }
}
