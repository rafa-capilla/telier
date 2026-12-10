//! The picture of a page, put together from what CEF paints, and the file
//! where its pane reads it.

use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Bytes per pixel: blue, green, red and the opacity.
const PIXEL: usize = 4;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Layer {
    pub width: usize,
    pub height: usize,
    pub bytes: Vec<u8>,
}

/// The page, and over it the list that is open, if any.
#[derive(Debug, Default)]
pub struct Picture {
    pub page: Layer,
    pub list: Layer,
    /// Where the list is.
    pub corner: (i32, i32),
    pub list_shown: bool,
}

impl Picture {
    /// As it is seen.
    pub fn whole(&self) -> Vec<u8> {
        let mut bytes = self.page.bytes.clone();
        if !self.list_shown || self.list.width == 0 || self.page.width == 0 {
            return bytes;
        }
        let (left, top) = self.corner;
        // What is out of the page is cut.
        let cut = left.min(0).unsigned_abs() as usize;
        let start = left.max(0) as usize;
        let common = self.list.width.saturating_sub(cut).min(self.page.width.saturating_sub(start));
        for (row, from) in self.list.bytes.chunks_exact(self.list.width * PIXEL).enumerate() {
            let Ok(to) = usize::try_from(top + row as i32) else { continue };
            if to >= self.page.height || common == 0 {
                continue;
            }
            let to = (to * self.page.width + start) * PIXEL;
            bytes[to..to + common * PIXEL].copy_from_slice(&from[cut * PIXEL..(cut + common) * PIXEL]);
        }
        bytes
    }
}

/// The file where a pane reads the pictures of a page; it goes with this.
#[derive(Debug)]
pub struct Shared {
    path: PathBuf,
    file: File,
}

impl Shared {
    pub fn new(path: PathBuf) -> std::io::Result<Self> {
        let file = OpenOptions::new().write(true).create_new(true).open(&path)?;
        Ok(Self { path, file })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes over what there was. It never gets shorter: a pane may be
    /// reading it.
    pub fn write(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(bytes)
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(width: usize, height: usize, value: u8) -> Layer {
        Layer { width, height, bytes: vec![value; width * height * PIXEL] }
    }

    fn values(picture: &Picture) -> Vec<u8> {
        picture.whole().as_chunks::<PIXEL>().0.iter().map(|pixel| pixel[0]).collect()
    }

    #[test]
    fn the_list_is_over_the_page() {
        let mut picture = Picture { page: layer(3, 2, 1), list: layer(2, 2, 9), corner: (1, 1), list_shown: true };
        assert_eq!(values(&picture), [1, 1, 1, 1, 9, 9]);
        picture.corner = (-1, -1);
        assert_eq!(values(&picture), [9, 1, 1, 1, 1, 1]);
        for corner in [(3, 0), (0, 2), (-2, 0), (0, -2)] {
            picture.corner = corner;
            assert_eq!(values(&picture), [1; 6], "{corner:?}");
        }
        (picture.corner, picture.list_shown) = ((0, 0), false);
        assert_eq!(values(&picture), [1; 6]);
    }

    #[test]
    fn the_file_goes_with_it() {
        let path = std::env::temp_dir().join(format!("telier-test-picture-{}", std::process::id()));
        let mut shared = Shared::new(path.clone()).unwrap();
        assert!(Shared::new(path.clone()).is_err());
        shared.write(b"long").unwrap();
        shared.write(b"ab").unwrap();
        assert_eq!(std::fs::read(shared.path()).unwrap(), b"abng");
        drop(shared);
        assert!(!path.exists());
    }
}
