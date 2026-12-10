//! What text is written with: a font's measures and the ink of its
//! letters, whatever gives them. One font of fontdue gives them as it is;
//! the system's, with other fonts for what it lacks, is an adapter's.

use fontdue::Font;

/// A font's measures at a size, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerticalMetrics {
    /// Above the baseline.
    pub ascent: f32,
    /// Below the baseline: negative.
    pub descent: f32,
    pub line_gap: f32,
}

impl VerticalMetrics {
    /// From one line's baseline to the next.
    pub fn new_line_size(&self) -> f32 {
        self.ascent - self.descent + self.line_gap
    }
}

/// The ink of a pixel of a letter: where, from the pen on the baseline,
/// how covered, out of 255, and its own colour if it has one (an emoji).
pub type Ink<'a> = dyn FnMut(i32, i32, u8, Option<u32>) + 'a;

pub trait Typeface {
    fn line_metrics(&self, size: f32) -> VerticalMetrics;
    /// How far the pen goes writing `text`.
    fn advance(&self, text: &str, size: f32) -> f32;
    /// How tall the ink of `letter` is.
    fn letter_height(&self, letter: char, size: f32) -> f32;
    /// Gives `ink` each pixel of `text` written from a pen at the origin.
    fn ink(&self, text: &str, size: f32, ink: &mut Ink);

    /// How far the pen goes writing `character`.
    fn character_advance(&self, character: char, size: f32) -> f32 {
        self.advance(character.encode_utf8(&mut [0; 4]), size)
    }
}

impl Typeface for Font {
    fn line_metrics(&self, size: f32) -> VerticalMetrics {
        let metrics = self.horizontal_line_metrics(size).expect("line metrics");
        VerticalMetrics { ascent: metrics.ascent, descent: metrics.descent, line_gap: metrics.line_gap }
    }

    fn advance(&self, text: &str, size: f32) -> f32 {
        text.chars().map(|character| self.metrics(character, size).advance_width).sum()
    }

    fn letter_height(&self, letter: char, size: f32) -> f32 {
        self.metrics(letter, size).height as f32
    }

    fn ink(&self, text: &str, size: f32, ink: &mut Ink) {
        let mut pen = 0.0f32;
        for character in text.chars() {
            let (metrics, coverage) = self.rasterize(character, size);
            let glyph_x = pen.round() as i32 + metrics.xmin;
            let glyph_y = -(metrics.height as i32) - metrics.ymin;
            for row in 0..metrics.height {
                for column in 0..metrics.width {
                    let alpha = coverage[row * metrics.width + column];
                    if alpha > 0 {
                        ink(glyph_x + column as i32, glyph_y + row as i32, alpha, None);
                    }
                }
            }
            pen += metrics.advance_width;
        }
    }
}
