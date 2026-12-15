//! A part of the drawing as a PNG, for the clipboard and for whoever reads
//! the pane.

use crate::drawing::{Bounds, Drawing};
use pixel_canvas::Canvas;

/// Space around what is drawn when all of it is copied, in pixels at
/// scale 1.
pub const MARGIN: f32 = 16.0;

/// The PNG of the part `bounds` of `drawing` at `scale`, in `ink` on
/// `paper`; none if it is empty.
pub fn png(drawing: &Drawing, bounds: Bounds, scale: f32, ink: u32, paper: u32) -> Option<Vec<u8>> {
    let (left, top, right, bottom) = bounds;
    let (width, height) = (((right - left) * scale).ceil() as u32, ((bottom - top) * scale).ceil() as u32);
    let mut pixels = vec![paper; (width * height) as usize];
    let mut canvas = Canvas { pixels: &mut pixels, width, height };
    drawing.paint(&mut canvas, scale, (-left * scale, -top * scale), ink);
    pixel_canvas::png(&pixels, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::Image;

    #[test]
    fn the_picture_is_the_part_asked_for_and_reads_back_as_it_was() {
        let mut drawing = Drawing::default();
        drawing.press((100.0, 100.0));
        drawing.drag((140.0, 100.0));
        assert_eq!(png(&drawing, (0.0, 0.0, 0.0, 10.0), 1.0, 0xffffff, 0), None);
        let bounds = drawing.bounds(MARGIN).unwrap();
        let bytes = png(&drawing, bounds, 2.0, 0xffffff, 0).unwrap();
        let image = Image::from_png(&bytes, (0.0, 0.0), 2.0).unwrap();
        // 40 long and 3 wide, with 16 around it.
        assert_eq!(image.size, (40.0 + 3.0 + 32.0, 3.0 + 32.0));
        let mut pixels = vec![0; 3];
        let mut canvas = Canvas { pixels: &mut pixels, width: 3, height: 1 };
        // The middle of the line, and a corner.
        image.paint(&mut canvas, 1.0, (-37.0, -17.0));
        assert_eq!(pixels[0], 0xffffff);
        let part = png(&drawing, (90.0, 90.0, 95.0, 95.0), 1.0, 0xffffff, 0).unwrap();
        assert_eq!(Image::from_png(&part, (0.0, 0.0), 1.0).unwrap().size, (5.0, 5.0));
    }
}
