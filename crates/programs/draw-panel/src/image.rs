//! A pasted image: its pixels and where it is in the drawing.

use pixel_canvas::{blend, Canvas, Point};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    /// Its top left, in pixels at scale 1 of the drawing.
    pub corner: Point,
    /// Its size in the drawing, in pixels at scale 1.
    pub size: Point,
    width: u32,
    height: u32,
    /// 0xAARRGGBB.
    pixels: Vec<u32>,
    /// The PNG it was read from, to keep it.
    pub png: Arc<Vec<u8>>,
}

impl Image {
    /// The image in the PNG `bytes`, with its top left at `corner` and each
    /// of its pixels one of the screen at `scale`.
    pub fn from_png(bytes: &[u8], corner: Point, scale: f32) -> Result<Self, String> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().map_err(|error| error.to_string())?;
        let mut buffer = vec![0; reader.output_buffer_size().ok_or("an image too big")?];
        let frame = reader.next_frame(&mut buffer).map_err(|error| error.to_string())?;
        let channels = frame.color_type.samples();
        let pixels = buffer[..frame.buffer_size()]
            .chunks_exact(channels)
            .map(|pixel| {
                let [red, green, blue, alpha] = match *pixel {
                    [gray] => [gray, gray, gray, 255],
                    [gray, alpha] => [gray, gray, gray, alpha],
                    [red, green, blue] => [red, green, blue, 255],
                    [red, green, blue, alpha] => [red, green, blue, alpha],
                    _ => [0; 4],
                };
                u32::from_be_bytes([alpha, red, green, blue])
            })
            .collect();
        let (width, height) = (frame.width, frame.height);
        let size = (width as f32 / scale, height as f32 / scale);
        Ok(Self { corner, size, width, height, pixels, png: Arc::new(bytes.to_vec()) })
    }

    /// Paints it at `scale`, with the top left of the drawing at `origin`,
    /// each pixel of the canvas taking the nearest of the image.
    pub fn paint(&self, canvas: &mut Canvas, scale: f32, origin: Point) {
        let left = origin.0 + self.corner.0 * scale;
        let top = origin.1 + self.corner.1 * scale;
        let (wide, tall) = (self.size.0 * scale, self.size.1 * scale);
        let columns = (left.max(0.0) as u32)..((left + wide).max(0.0) as u32).min(canvas.width);
        let rows = (top.max(0.0) as u32)..((top + tall).max(0.0) as u32).min(canvas.height);
        for y in rows {
            let source_row = (((y as f32 + 0.5 - top) / tall * self.height as f32) as u32).min(self.height - 1);
            for x in columns.clone() {
                let source_column = (((x as f32 + 0.5 - left) / wide * self.width as f32) as u32).min(self.width - 1);
                let pixel = self.pixels[(source_row * self.width + source_column) as usize];
                let place = (y * canvas.width + x) as usize;
                canvas.pixels[place] = blend(canvas.pixels[place], pixel & 0xffffff, pixel >> 24);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_of(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().unwrap().write_image_data(rgba).unwrap();
        bytes
    }

    #[test]
    fn a_pasted_image_is_painted_where_it_goes_and_at_the_scale() {
        // Red and transparent, side by side.
        let bytes = png_of(2, 1, &[255, 0, 0, 255, 0, 0, 0, 0]);
        let image = Image::from_png(&bytes, (1.0, 0.0), 1.0).unwrap();
        assert_eq!(image.size, (2.0, 1.0));
        let mut pixels = vec![0x0000ff; 8 * 2];
        image.paint(&mut Canvas { pixels: &mut pixels, width: 8, height: 2 }, 2.0, (0.0, 0.0));
        assert_eq!(&pixels[..8], [0x0000ff, 0x0000ff, 0xff0000, 0xff0000, 0x0000ff, 0x0000ff, 0x0000ff, 0x0000ff]);
        assert_eq!(pixels[8 + 3], 0xff0000);
    }

    #[test]
    fn what_is_not_a_png_is_refused() {
        assert!(Image::from_png(b"not a picture", (0.0, 0.0), 1.0).is_err());
    }
}
