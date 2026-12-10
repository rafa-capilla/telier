//! Pictures with transparency, painted over what there is.

use crate::{blend, coverage, Canvas, FillRule, Point};

/// A picture, whose pixels say how much of what is behind they hide.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    width: usize,
    /// Red, green and blue (by the alpha) and the alpha, from 0 to 1.
    pixels: Vec<[f32; 4]>,
}

impl Picture {
    pub fn new(width: usize, height: usize) -> Self {
        Self { width, pixels: vec![[0.0; 4]; width * height] }
    }

    /// Paints inside of the outlines, over what the picture has.
    pub fn fill(&mut self, outlines: &[Vec<Point>], rule: FillRule, [red, green, blue, alpha]: [u8; 4]) {
        let height = self.pixels.len().checked_div(self.width).unwrap_or(0);
        let covered = coverage(outlines, rule, self.width, height);
        for (pixel, part) in self.pixels.iter_mut().zip(covered) {
            let alpha = f32::from(alpha) / 255.0 * part;
            for (channel, value) in pixel.iter_mut().zip([red, green, blue, 255]) {
                *channel = f32::from(value) / 255.0 * alpha + *channel * (1.0 - alpha);
            }
        }
    }
}

impl Canvas<'_> {
    /// Paints the picture with its corner at (`x`, `y`).
    pub fn picture(&mut self, picture: &Picture, x: i32, y: i32) {
        for (index, &[red, green, blue, alpha]) in picture.pixels.iter().enumerate() {
            let (x, y) = (x + (index % picture.width) as i32, y + (index / picture.width) as i32);
            let is_inside = (0..self.width as i32).contains(&x) && (0..self.height as i32).contains(&y);
            if alpha > 0.0 && is_inside {
                let byte = |value: f32| (value / alpha * 255.0).round().min(255.0) as u32;
                let color = byte(red) << 16 | byte(green) << 8 | byte(blue);
                let place = (y as u32 * self.width + x as u32) as usize;
                self.pixels[place] = blend(self.pixels[place], color, (alpha * 255.0).round() as u32);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: [Point; 4] = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];

    #[test]
    fn what_is_not_filled_lets_see_what_is_behind() {
        let mut picture = Picture::new(2, 1);
        picture.fill(&[SQUARE.to_vec()], FillRule::NonZero, [255, 0, 0, 255]);
        let mut pixels = [0x0000ff; 3];
        Canvas { pixels: &mut pixels, width: 3, height: 1 }.picture(&picture, 1, 0);
        assert_eq!(pixels, [0x0000ff, 0xff0000, 0x0000ff]);
    }

    #[test]
    fn half_transparent_is_half_of_each() {
        let mut picture = Picture::new(1, 1);
        picture.fill(&[SQUARE.to_vec()], FillRule::NonZero, [255, 255, 255, 128]);
        let mut pixels = [0];
        Canvas { pixels: &mut pixels, width: 1, height: 1 }.picture(&picture, 0, 0);
        assert_eq!(pixels, [0x808080]);
    }

    #[test]
    fn what_falls_outside_is_not_painted() {
        let mut picture = Picture::new(2, 2);
        picture.fill(&[SQUARE.map(|(x, y)| (2.0 * x, 2.0 * y)).to_vec()], FillRule::NonZero, [255; 4]);
        let mut pixels = [0; 4];
        let mut canvas = Canvas { pixels: &mut pixels, width: 2, height: 2 };
        canvas.picture(&picture, -1, -1);
        canvas.picture(&picture, 5, 5);
        assert_eq!(pixels, [0xffffff, 0, 0, 0]);
        Canvas { pixels: &mut pixels, width: 2, height: 2 }.picture(&Picture::new(0, 0), 0, 0);
    }
}
