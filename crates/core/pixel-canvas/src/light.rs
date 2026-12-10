//! Light coming into a rectangle from one of its sides and fading across
//! it: how what is active is marked.

use crate::{blend, Canvas};

/// How strong the light is, out of 255, at the side it comes from and at
/// the other.
pub const ACTIVE_LIGHT: (u32, u32) = (60, 20);

/// A side of a rectangle: the one light comes in from, the one tabs face…
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

/// How strong `light` is `step` lines in from its side of `depth`: by
/// smoothstep, slow at both ends, so it holds near the side and settles
/// without a seam.
pub fn light_at((near, far): (u32, u32), step: u32, depth: u32) -> u32 {
    let position = (f64::from(step) / f64::from(depth.max(1))).clamp(0.0, 1.0);
    let left = 1.0 - position * position * (3.0 - 2.0 * position);
    (f64::from(far) + (f64::from(near) - f64::from(far)) * left).round() as u32
}

impl Canvas<'_> {
    /// `color` coming into the rectangle at `(x, y)`, `width` by `height`,
    /// from `side`, as strong as `light` says.
    pub fn light(&mut self, (x, y, width, height): (i32, i32, i32, i32), side: Side, color: u32, light: (u32, u32)) {
        let depth = match side {
            Side::Top | Side::Bottom => height,
            Side::Left | Side::Right => width,
        }
        .max(0);
        for step in 0..depth {
            let alpha = light_at(light, step as u32, depth as u32);
            let line = match side {
                Side::Top => (x, y + step, width, 1),
                Side::Bottom => (x, y + height - 1 - step, width, 1),
                Side::Left => (x + step, y, 1, height),
                Side::Right => (x + width - 1 - step, y, 1, height),
            };
            self.tint(line, color, alpha);
        }
    }

    /// `color` laid over the rectangle at `(x, y)`, `width` by `height`,
    /// `alpha` out of 255 of it.
    pub fn tint(&mut self, (x, y, width, height): (i32, i32, i32, i32), color: u32, alpha: u32) {
        let (left, top) = (x.clamp(0, self.width as i32), y.max(0));
        let (right, bottom) = ((x + width).min(self.width as i32), (y + height).min(self.height as i32));
        for row in top..bottom {
            let row = (row as u32 * self.width) as usize;
            for pixel in &mut self.pixels[row + left as usize..row + right.max(left) as usize] {
                *pixel = blend(*pixel, color, alpha);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_goes_from_its_side_to_the_other() {
        assert_eq!(light_at(ACTIVE_LIGHT, 0, 10), ACTIVE_LIGHT.0);
        assert_eq!(light_at(ACTIVE_LIGHT, 10, 10), ACTIVE_LIGHT.1);
        let mut pixels = vec![0; 4];
        let mut canvas = Canvas { pixels: &mut pixels, width: 1, height: 4 };
        canvas.light((0, 0, 1, 4), Side::Bottom, 0xffffff, (255, 0));
        assert!(pixels.windows(2).all(|pair| pair[0] <= pair[1]), "{pixels:x?}");
        assert_eq!(pixels[3], 0xffffff);
    }
}
