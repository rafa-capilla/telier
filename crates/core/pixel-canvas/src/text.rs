//! Laying out text: the metrics of a font for rows of text, the baseline
//! that centres text in a row, and text cut to fit.

use crate::Canvas;
use crate::Typeface;

/// A font at a size, for rows of text.
#[derive(Debug, Clone, Copy)]
pub struct LineMetrics {
    pub line_height: i32,
    /// From the top of a row to its baseline.
    pub ascent: i32,
    /// The width of an `M`, for monospaced text.
    pub advance: f32,
}

impl LineMetrics {
    pub fn measure(font: &dyn Typeface, size: f32) -> LineMetrics {
        let metrics = font.line_metrics(size);
        LineMetrics {
            line_height: (metrics.ascent - metrics.descent + metrics.line_gap).ceil().max(1.0) as i32,
            ascent: metrics.ascent.ceil() as i32,
            advance: font.character_advance('M', size).max(1.0),
        }
    }
}

/// Where the baseline of text of `size` goes, from the top of a row
/// `row_height` high, to centre it.
pub fn centred_baseline(font: &dyn Typeface, size: f32, row_height: i32) -> i32 {
    let metrics = font.line_metrics(size);
    ((row_height as f32 + metrics.ascent + metrics.descent) / 2.0).round() as i32
}

/// `text` cut with an ellipsis so that it is at most `maximum` pixels wide.
pub fn fit_text(font: &dyn Typeface, size: f32, text: &str, maximum: i32) -> String {
    if Canvas::text_width(font, size, text) <= maximum {
        return text.to_string();
    }
    let mut characters: Vec<char> = text.chars().collect();
    while characters.pop().is_some() {
        let shortened: String = characters.iter().collect::<String>() + "…";
        if Canvas::text_width(font, size, &shortened) <= maximum {
            return shortened;
        }
    }
    String::new()
}

/// The bar at the bottom of a panel that says where it is: its height.
pub fn status_bar_height(metrics: &LineMetrics, padding: i32) -> i32 {
    metrics.line_height + padding / 2
}

impl Canvas<'_> {
    /// Paints `text` centred across `area`.
    pub fn centred_text(
        &mut self,
        font: &dyn Typeface,
        size: f32,
        (x, y, width, height): crate::Area,
        color: u32,
        text: &str,
    ) {
        let text_x = x + (width - Canvas::text_width(font, size, text)) / 2;
        self.text(font, size, text_x, y + centred_baseline(font, size, height), color, text);
    }

    /// Paints the bar at the bottom of a panel, with `text` at its right.
    pub fn status_bar(
        &mut self,
        font: &dyn Typeface,
        size: f32,
        padding: i32,
        (background, ink): (u32, u32),
        text: &str,
    ) {
        let metrics = LineMetrics::measure(font, size);
        let height = status_bar_height(&metrics, padding);
        let top = self.height as i32 - height;
        self.rect(0, top, self.width as i32, height, background);
        let x = self.width as i32 - padding - Canvas::text_width(font, size, text);
        self.text(font, size, x, top + padding / 4 + metrics.ascent, ink, text);
    }
}
