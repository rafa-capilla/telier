//! The PNG decoder libghostty asks for to show PNG images (Kitty
//! graphics): the `png` crate, installed once for the process.

use std::ffi::c_void;
use std::sync::Once;

/// `GhosttySysImage`.
#[repr(C)]
struct SysImage {
    width: u32,
    height: u32,
    data: *mut u8,
    data_length: usize,
}

type Decode = extern "C" fn(*mut c_void, *const c_void, *const u8, usize, *mut SysImage) -> bool;

extern "C" {
    fn mz_set_png_decoder(decode: Decode);
    fn ghostty_alloc(allocator: *const c_void, length: usize) -> *mut u8;
}

/// Installs the decoder, the first time.
pub fn install() {
    static ONCE: Once = Once::new();
    // SAFETY: done once, before the terminal that would use it exists.
    ONCE.call_once(|| unsafe { mz_set_png_decoder(decode) });
}

/// A PNG as 8-bit RGBA, row by row.
pub fn rgba(png_bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    let pixels = &buffer[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => pixels.to_vec(),
        png::ColorType::Rgb => pixels.chunks(3).flat_map(|pixel| [pixel[0], pixel[1], pixel[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => {
            pixels.chunks(2).flat_map(|pixel| [pixel[0], pixel[0], pixel[0], pixel[1]]).collect()
        }
        png::ColorType::Grayscale => pixels.iter().flat_map(|&gray| [gray, gray, gray, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    Some((info.width, info.height, rgba))
}

extern "C" fn decode(
    _: *mut c_void,
    allocator: *const c_void,
    data: *const u8,
    length: usize,
    out: *mut SysImage,
) -> bool {
    // SAFETY: libghostty passes `len` valid bytes at `data`.
    let bytes = unsafe { std::slice::from_raw_parts(data, length) };
    let Some((width, height, pixels)) = rgba(bytes) else { return false };
    // SAFETY: the buffer comes from the allocator libghostty gave, which
    // then owns it; `out` is valid for this call.
    unsafe {
        let buffer = ghostty_alloc(allocator, pixels.len());
        if buffer.is_null() {
            return false;
        }
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), buffer, pixels.len());
        *out = SysImage { width, height, data: buffer, data_length: pixels.len() };
    }
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn decodes() {
        // A 1×1 red PNG.
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header().unwrap().write_image_data(&[255, 0, 0]).unwrap();
        }
        assert_eq!(super::rgba(&bytes), Some((1, 1, vec![255, 0, 0, 255])));
    }
}
