//! Pixels as a PNG, for what leaves a panel or the host as an image.

/// The PNG of `width`×`height` pixels of 0x00RRGGBB, row by row; none if
/// there are fewer pixels than that, or none at all.
pub fn png(pixels: &[u32], width: u32, height: u32) -> Option<Vec<u8>> {
    let count = (width as usize).checked_mul(height as usize).filter(|&count| count > 0 && count <= pixels.len())?;
    let rgb: Vec<u8> =
        pixels[..count].iter().flat_map(|pixel| [(pixel >> 16) as u8, (pixel >> 8) as u8, *pixel as u8]).collect();
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().and_then(|mut writer| writer.write_image_data(&rgb)).ok()?;
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_and_back() {
        let bytes = png(&[0x112233, 0x445566, 0x778899, 0xaabbcc, 0xffffff], 2, 2).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().unwrap();
        let mut rgb = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut rgb).unwrap();
        assert_eq!((info.width, info.height), (2, 2));
        assert_eq!(&rgb[..12], &[0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc]);
    }

    #[test]
    fn too_few_pixels_or_none() {
        assert_eq!(png(&[0; 3], 2, 2), None);
        assert_eq!(png(&[], 0, 0), None);
    }
}
