//! The pictures of a page that its engine gives.

/// A picture of the page, as the pane's buffer wants it.
#[derive(Default)]
pub struct Frame {
    pub width: usize,
    pub pixels: Vec<u32>,
}

impl Frame {
    /// Copies it to the top left of `pixels`, `width` wide, what fits of it.
    pub fn copy_to(&self, pixels: &mut [u32], width: usize) {
        if self.width == 0 || width == 0 {
            return;
        }
        let common = self.width.min(width);
        for (to, from) in pixels.chunks_exact_mut(width).zip(self.pixels.chunks_exact(self.width)) {
            to[..common].copy_from_slice(&from[..common]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_of_another_size_are_cut() {
        let frame = Frame { width: 2, pixels: vec![1, 2, 3, 4] };
        let mut wider = vec![0; 9];
        frame.copy_to(&mut wider, 3);
        assert_eq!(wider, [1, 2, 0, 3, 4, 0, 0, 0, 0]);
        let mut narrower = vec![0; 3];
        frame.copy_to(&mut narrower, 1);
        assert_eq!(narrower, [1, 3, 0]);
        Frame::default().copy_to(&mut narrower, 1);
        assert_eq!(narrower, [1, 3, 0]);
    }
}
