//! A minimal canvas over a 0x00RRGGBB pixel buffer.

#![deny(clippy::disallowed_methods, clippy::disallowed_types)]

mod fill;
mod light;
mod mosaic;
mod picture;
mod portable_graphics;
mod rounding;
mod scroll_bar;
mod strokes;
mod tab_row;
mod text;
mod typeface;

pub use fill::{coverage, FillRule};
pub use light::{light_at, Side, ACTIVE_LIGHT};
pub use mosaic::{read_tiles, recolored, Tile};
pub use picture::Picture;
pub use portable_graphics::png;
pub use rounding::{arc_coverage, corner_pixels, Area, Corners};
pub use scroll_bar::{ScrollBar, ScrollBarHit, ScrollBarPointer};
pub use strokes::{vertical_curve, Point};
pub use tab_row::{tab_close, tab_layout, TabRow};
pub use text::{centred_baseline, fit_text, status_bar_height, LineMetrics};
pub use typeface::{Ink, Typeface, VerticalMetrics};

pub struct Canvas<'a> {
    pub pixels: &'a mut [u32],
    pub width: u32,
    pub height: u32,
}

impl Canvas<'_> {
    pub fn fill(&mut self, color: u32) {
        let pixel_count = (self.width * self.height) as usize;
        self.pixels[..pixel_count].fill(color);
    }

    pub fn rect(&mut self, x: i32, y: i32, width: i32, height: i32, color: u32) {
        let (left, top) = (x.clamp(0, self.width as i32), y.max(0));
        let (right, bottom) = ((x + width).min(self.width as i32), (y + height).min(self.height as i32));
        for row in top..bottom {
            let row = (row as u32 * self.width) as usize;
            self.pixels[row + left as usize..row + right.max(left) as usize].fill(color);
        }
    }

    /// Draws `text` with its baseline at `y`. Returns the width drawn.
    pub fn text(&mut self, font: &dyn Typeface, size: f32, x: i32, y: i32, color: u32, text: &str) -> i32 {
        let (width, height) = (self.width as i32, self.height as i32);
        font.ink(text, size, &mut |column, row, alpha, own| {
            let (pixel_x, pixel_y) = (x + column, y + row);
            if pixel_x < 0 || pixel_y < 0 || pixel_x >= width || pixel_y >= height {
                return;
            }
            let index = (pixel_y * width + pixel_x) as usize;
            self.pixels[index] = blend(self.pixels[index], own.unwrap_or(color), u32::from(alpha));
        });
        Canvas::text_width(font, size, text)
    }

    /// Draws `text` one character to a cell `advance` wide, from `x`: so
    /// that a letter from another font, wider or narrower, stays in its
    /// column and does not move the ones after it. A NUL takes a cell and
    /// shows nothing (the second half of a wide character).
    pub fn grid_text(
        &mut self,
        font: &dyn Typeface,
        size: f32,
        (x, y): (i32, i32),
        advance: f32,
        color: u32,
        text: &str,
    ) {
        for (index, character) in text.chars().enumerate() {
            if character == '\0' {
                continue;
            }
            let column = x + (index as f32 * advance).round() as i32;
            self.text(font, size, column, y, color, character.encode_utf8(&mut [0; 4]));
        }
    }

    pub fn text_width(font: &dyn Typeface, size: f32, text: &str) -> i32 {
        font.advance(text, size).round() as i32
    }
}

pub fn blend(destination: u32, source: u32, alpha: u32) -> u32 {
    let channel = |shift: u32| ((source >> shift & 0xff) * alpha + (destination >> shift & 0xff) * (255 - alpha)) / 255;
    channel(16) << 16 | channel(8) << 8 | channel(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rectangle_beyond_a_side_is_not_drawn() {
        let mut pixels = [0; 6];
        let mut canvas = Canvas { pixels: &mut pixels, width: 3, height: 2 };
        // Past the end of the last row.
        canvas.rect(5, 0, 2, 2, 1);
        canvas.rect(-5, 0, 2, 2, 1);
        canvas.rect(2, 1, 9, 9, 1);
        assert_eq!(pixels, [0, 0, 0, 0, 0, 1]);
    }
}
