//! cosmic-text: shaping, fallback to other fonts for what the font lacks,
//! whole graphemes and colour emoji, rasterized by swash.

use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Style, SwashCache, SwashContent, Weight};
use std::collections::HashMap;
use terminal_core::engine::Grapheme;
use terminal_core::glyphs::{CellSize, Glyph, Glyphs, Pixels};

struct Cosmic {
    fonts: FontSystem,
    swash: SwashCache,
    family: String,
    size: f32,
    cell: CellSize,
    cache: HashMap<(Grapheme, bool, bool), Option<Glyph>>,
    /// Runs drawn together (ligatures); emptied when it grows too big.
    runs: HashMap<(String, bool, bool), Option<Glyph>>,
}

pub fn open(family: &str) -> Result<Box<dyn Glyphs>, String> {
    let mut fonts = FontSystem::new();
    if let Some(family) = system_fonts::monospace_family() {
        fonts.db_mut().set_monospace_family(family);
    }
    if fonts.db().is_empty() {
        return Err("no fonts in the system".into());
    }
    Ok(Box::new(Cosmic {
        fonts,
        swash: SwashCache::new(),
        family: family.to_string(),
        size: 14.0,
        cell: CellSize { width: 8, height: 16, baseline: 12 },
        cache: HashMap::new(),
        runs: HashMap::new(),
    }))
}

fn attrs(family: &str, bold: bool, italic: bool) -> Attrs<'_> {
    let family = match family {
        "monospace" | "" => Family::Monospace,
        name => Family::Name(name),
    };
    Attrs::new().family(family).weight(if bold { Weight::BOLD } else { Weight::NORMAL }).style(if italic {
        Style::Italic
    } else {
        Style::Normal
    })
}

impl Cosmic {
    /// Shapes `text` on one line as tall as a cell.
    fn shape(&mut self, text: &str, bold: bool, italic: bool) -> Buffer {
        let metrics = Metrics::new(self.size, self.cell.height as f32);
        let mut buffer = Buffer::new(&mut self.fonts, metrics);
        let family = self.family.clone();
        let attrs = attrs(&family, bold, italic);
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        buffer
    }
}

impl Glyphs for Cosmic {
    fn set_size(&mut self, pixel_size: f32) -> CellSize {
        self.size = pixel_size;
        self.cache.clear();
        self.runs.clear();
        // The cell: the advance of M, and the font's own line height.
        let probe = self.shape("M", false, false);
        let (width, font_id) = probe
            .layout_runs()
            .flat_map(|run| run.glyphs.first())
            .next()
            .map(|glyph| (glyph.w, Some(glyph.font_id)))
            .unwrap_or((pixel_size * 0.6, None));
        let height = font_id
            .and_then(|id| self.fonts.get_font(id, Weight::NORMAL))
            .map(|font| {
                let metrics = font.as_swash().metrics(&[]);
                let scale = pixel_size / metrics.units_per_em as f32;
                (metrics.ascent + metrics.descent + metrics.leading) * scale
            })
            .unwrap_or(pixel_size * 1.25);
        self.cell =
            CellSize { width: (width.ceil() as u32).max(1), height: (height.ceil() as u32).max(1), baseline: 0 };
        // Where a line of that height puts the baseline.
        let probe = self.shape("M", false, false);
        let baseline = probe.layout_runs().next().map_or(height * 0.8, |run| run.line_y);
        self.cell.baseline = baseline.round() as i32;
        self.cell
    }

    fn glyph(&mut self, text: &Grapheme, bold: bool, italic: bool) -> Option<&Glyph> {
        if !self.cache.contains_key(&(*text, bold, italic)) {
            let glyph = self.render(&text.string(), bold, italic);
            self.cache.insert((*text, bold, italic), glyph);
        }
        self.cache.get(&(*text, bold, italic)).and_then(Option::as_ref)
    }

    fn run(&mut self, text: &str, bold: bool, italic: bool) -> Option<&Glyph> {
        let key = (text.to_string(), bold, italic);
        if !self.runs.contains_key(&key) {
            if self.runs.len() > 4096 {
                self.runs.clear();
            }
            let glyph = self.render(text, bold, italic);
            self.runs.insert(key.clone(), glyph);
        }
        self.runs.get(&key).and_then(Option::as_ref)
    }
}

impl Cosmic {
    /// Every glyph of `text` (one, unless the fonts split it), put together
    /// in one image.
    fn render(&mut self, text: &str, bold: bool, italic: bool) -> Option<Glyph> {
        let buffer = self.shape(text, bold, italic);
        let mut parts = Vec::new();
        for run in buffer.layout_runs() {
            for glyph in run.glyphs {
                let physical = glyph.physical((0.0, 0.0), 1.0);
                let Some(image) = self.swash.get_image_uncached(&mut self.fonts, physical.cache_key) else { continue };
                if image.placement.width == 0 || image.placement.height == 0 {
                    continue;
                }
                let x = physical.x + image.placement.left;
                let y = run.line_y as i32 + physical.y - image.placement.top;
                parts.push((x, y, image));
            }
        }
        let left = parts.iter().map(|(x, _, _)| *x).min()?;
        let top = parts.iter().map(|(_, y, _)| *y).min()?;
        let right = parts.iter().map(|(x, _, image)| x + image.placement.width as i32).max()?;
        let bottom = parts.iter().map(|(_, y, image)| y + image.placement.height as i32).max()?;
        let (width, height) = ((right - left) as u32, (bottom - top) as u32);
        let color = parts.iter().any(|(_, _, image)| image.content == SwashContent::Color);
        let mut alpha = vec![0u8; (width * height) as usize];
        let mut argb = vec![0u32; (width * height) as usize];
        for (x, y, image) in &parts {
            let (image_width, image_height) = (image.placement.width as usize, image.placement.height as usize);
            for row in 0..image_height {
                for column in 0..image_width {
                    let at = ((y - top) as usize + row) * width as usize + (x - left) as usize + column;
                    let index = row * image_width + column;
                    match image.content {
                        SwashContent::Mask => alpha[at] = alpha[at].max(image.data[index]),
                        SwashContent::Color => {
                            let pixel = &image.data[index * 4..index * 4 + 4];
                            argb[at] = u32::from_be_bytes([pixel[3], pixel[0], pixel[1], pixel[2]]);
                        }
                        SwashContent::SubpixelMask => {
                            let average =
                                image.data[index * 4..index * 4 + 3].iter().map(|&value| value as u32).sum::<u32>() / 3;
                            alpha[at] = alpha[at].max(average as u8);
                        }
                    }
                }
            }
        }
        let pixels = if color { Pixels::Color { argb, alpha } } else { Pixels::Alpha(alpha) };
        Some(Glyph { x: left, y: top, width, height, pixels })
    }
}
