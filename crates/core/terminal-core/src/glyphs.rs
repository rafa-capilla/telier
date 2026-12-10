//! The type: what turns a cell's character into pixels, and how big a cell
//! is. Each one is listed in the terminal panel; the user picks one in
//! the configuration, with the font and its size.

use crate::engine::Grapheme;
use fontdue::Font;
use std::collections::HashMap;

/// The size of a cell, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellSize {
    pub width: u32,
    pub height: u32,
    /// From the top of the cell.
    pub baseline: i32,
}

/// A character drawn: its pixels, placed from the top left of its cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Glyph {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub pixels: Pixels,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pixels {
    /// Coverage, to paint with the cell's colour.
    Alpha(Vec<u8>),
    /// Its own colours (emoji), as 0xAARRGGBB, not premultiplied, over
    /// coverage in the cell's colour (for glyphs without colour of their
    /// own in the same image).
    Color { argb: Vec<u32>, alpha: Vec<u8> },
}

pub trait Glyphs {
    /// The font is now `px` pixels; returns the cell it gives.
    fn set_size(&mut self, pixel_size: f32) -> CellSize;
    /// The glyph of `text`, `None` if there is nothing to draw.
    fn glyph(&mut self, text: &Grapheme, bold: bool, italic: bool) -> Option<&Glyph>;
    /// A run of characters drawn together, one per cell, joined where the
    /// font has ligatures; placed from the top left of its first cell.
    /// `None` if this type cannot.
    fn run(&mut self, _text: &str, _bold: bool, _italic: bool) -> Option<&Glyph> {
        None
    }
}

/// What a type needs to start: the font family.
pub type Open = fn(family: &str) -> Result<Box<dyn Glyphs>, String>;

/// Starts a [`Fontdue`] with the font of each style; the regular one is
/// used for the styles without one.
pub fn fontdue(regular: Font, bold: Option<Font>, italic: Option<Font>, bold_italic: Option<Font>) -> Fontdue {
    Fontdue { regular, bold, italic, bold_italic, size: 14.0, ascent: 12, cache: HashMap::new() }
}

/// fontdue: one font file per style, one character per cell (the first of
/// a grapheme), no fallback for what the font lacks.
pub struct Fontdue {
    regular: Font,
    bold: Option<Font>,
    italic: Option<Font>,
    bold_italic: Option<Font>,
    size: f32,
    ascent: i32,
    cache: HashMap<(char, bool, bool), Option<Glyph>>,
}

impl Glyphs for Fontdue {
    fn set_size(&mut self, pixel_size: f32) -> CellSize {
        self.size = pixel_size;
        self.cache.clear();
        let advance = self.regular.metrics('M', pixel_size).advance_width.ceil() as u32;
        let line_metrics = self.regular.horizontal_line_metrics(pixel_size).expect("line metrics");
        self.ascent = line_metrics.ascent.ceil() as i32;
        let height = (line_metrics.ascent - line_metrics.descent + line_metrics.line_gap).ceil().max(1.0) as u32;
        CellSize { width: advance.max(1), height, baseline: self.ascent }
    }

    fn glyph(&mut self, text: &Grapheme, bold: bool, italic: bool) -> Option<&Glyph> {
        let character = *text.chars().first()?;
        let font = match (bold, italic) {
            (true, true) => self.bold_italic.as_ref().or(self.bold.as_ref()),
            (true, false) => self.bold.as_ref(),
            (false, true) => self.italic.as_ref(),
            (false, false) => None,
        }
        .unwrap_or(&self.regular);
        let (size, ascent) = (self.size, self.ascent);
        self.cache
            .entry((character, bold, italic))
            .or_insert_with(|| {
                let (metrics, coverage) = font.rasterize(character, size);
                (metrics.width > 0 && metrics.height > 0).then(|| Glyph {
                    x: metrics.xmin,
                    y: ascent - metrics.height as i32 - metrics.ymin,
                    width: metrics.width as u32,
                    height: metrics.height as u32,
                    pixels: Pixels::Alpha(coverage),
                })
            })
            .as_ref()
    }
}
