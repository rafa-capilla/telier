//! A font of the system for text, by cosmic-text: shaped, with other fonts
//! of the system for what it lacks (symbols, emoji, other scripts),
//! rasterized by swash. The fonts are read once for all of a process's.

use cosmic_text::{
    Attrs, Buffer, CacheKey, Family, FontSystem, Metrics, Shaping, Style, SwashCache, SwashContent, Weight,
};
use pixel_canvas::{Ink, Typeface, VerticalMetrics};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Shaped texts kept before they are all forgotten.
const MOST_KEPT: usize = 4096;

/// The system's fonts, and their glyphs once drawn.
struct Fonts {
    fonts: FontSystem,
    swash: SwashCache,
}

thread_local! {
    static FONTS: RefCell<Option<Rc<RefCell<Fonts>>>> = const { RefCell::new(None) };
}

/// The system's fonts, read the first time.
fn shared_fonts() -> Option<Rc<RefCell<Fonts>>> {
    FONTS.with(|kept| {
        let mut kept = kept.borrow_mut();
        if kept.is_none() {
            let fonts = FontSystem::new();
            if fonts.db().is_empty() {
                return None;
            }
            *kept = Some(Rc::new(RefCell::new(Fonts { fonts, swash: SwashCache::new() })));
        }
        kept.clone()
    })
}

/// Which font is asked for first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Face {
    pub family: String,
    pub bold: bool,
    pub italic: bool,
}

pub struct SystemTypeface {
    shaper: RefCell<Shaper>,
}

struct Shaper {
    shared: Rc<RefCell<Fonts>>,
    face: Face,
    /// Each text at a size: how far it goes, and its glyphs.
    shaped: HashMap<(String, u32), Shaped>,
    metrics: HashMap<u32, VerticalMetrics>,
}

#[derive(Clone)]
struct Shaped {
    advance: f32,
    /// Each glyph, and where it goes from the pen on the baseline.
    glyphs: Vec<(CacheKey, i32, i32)>,
}

impl SystemTypeface {
    /// The system's fonts, `face` first; `None` if it has none.
    pub fn new(face: Face) -> Option<SystemTypeface> {
        let shaper = Shaper { shared: shared_fonts()?, face, shaped: HashMap::new(), metrics: HashMap::new() };
        Some(SystemTypeface { shaper: RefCell::new(shaper) })
    }
}

impl Shaper {
    /// `text` laid out on one line in the face asked for.
    fn buffer(&self, fonts: &mut FontSystem, text: &str, size: f32) -> Buffer {
        let mut buffer = Buffer::new(fonts, Metrics::new(size, size * 1.5));
        let attrs = Attrs::new()
            .family(Family::Name(&self.face.family))
            .weight(if self.face.bold { Weight::BOLD } else { Weight::NORMAL })
            .style(if self.face.italic { Style::Italic } else { Style::Normal });
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(fonts, false);
        buffer
    }

    fn shape(&mut self, text: &str, size: f32) -> Shaped {
        let key = (text.to_string(), size.to_bits());
        if let Some(shaped) = self.shaped.get(&key) {
            return shaped.clone();
        }
        let shared = self.shared.clone();
        let buffer = self.buffer(&mut shared.borrow_mut().fonts, text, size);
        let mut shaped = Shaped { advance: 0.0, glyphs: Vec::new() };
        for run in buffer.layout_runs() {
            shaped.advance += run.line_w;
            for glyph in run.glyphs {
                let physical = glyph.physical((0.0, 0.0), 1.0);
                shaped.glyphs.push((physical.cache_key, physical.x, physical.y));
            }
        }
        if self.shaped.len() >= MOST_KEPT {
            self.shaped.clear();
        }
        self.shaped.insert(key, shaped.clone());
        shaped
    }

    /// The pixels of `text`'s ink, as [`Typeface::ink`] gives them.
    fn ink(&mut self, text: &str, size: f32, ink: &mut Ink) {
        let shaped = self.shape(text, size);
        let mut shared = self.shared.borrow_mut();
        let Fonts { fonts, swash } = &mut *shared;
        for (key, glyph_x, glyph_y) in shaped.glyphs {
            let Some(image) = swash.get_image(fonts, key) else { continue };
            let (width, height) = (image.placement.width as usize, image.placement.height as usize);
            let (left, top) = (glyph_x + image.placement.left, glyph_y - image.placement.top);
            for row in 0..height {
                for column in 0..width {
                    let index = row * width + column;
                    let (alpha, own) = match image.content {
                        SwashContent::Mask => (image.data[index], None),
                        SwashContent::Color => {
                            let pixel = &image.data[index * 4..index * 4 + 4];
                            (pixel[3], Some(u32::from_be_bytes([0, pixel[0], pixel[1], pixel[2]])))
                        }
                        SwashContent::SubpixelMask => {
                            let channels = &image.data[index * 4..index * 4 + 3];
                            ((channels.iter().map(|&value| u32::from(value)).sum::<u32>() / 3) as u8, None)
                        }
                    };
                    if alpha > 0 {
                        ink(left + column as i32, top + row as i32, alpha, own);
                    }
                }
            }
        }
    }

    /// The measures of the font that writes an `M`: the one asked for.
    fn line_metrics(&mut self, size: f32) -> VerticalMetrics {
        if let Some(metrics) = self.metrics.get(&size.to_bits()) {
            return *metrics;
        }
        let shared = self.shared.clone();
        let fonts = &mut shared.borrow_mut().fonts;
        let buffer = self.buffer(fonts, "M", size);
        let font_id = buffer.layout_runs().flat_map(|run| run.glyphs.first()).map(|glyph| glyph.font_id).next();
        let metrics = font_id
            .and_then(|id| fonts.get_font(id, Weight::NORMAL))
            .map(|font| {
                let metrics = font.as_swash().metrics(&[]);
                let scale = size / f32::from(metrics.units_per_em.max(1));
                VerticalMetrics {
                    ascent: metrics.ascent * scale,
                    descent: -metrics.descent * scale,
                    line_gap: metrics.leading * scale,
                }
            })
            .unwrap_or(VerticalMetrics { ascent: size * 0.8, descent: -size * 0.2, line_gap: 0.0 });
        self.metrics.insert(size.to_bits(), metrics);
        metrics
    }
}

impl Typeface for SystemTypeface {
    fn line_metrics(&self, size: f32) -> VerticalMetrics {
        self.shaper.borrow_mut().line_metrics(size)
    }

    fn advance(&self, text: &str, size: f32) -> f32 {
        self.shaper.borrow_mut().shape(text, size).advance
    }

    fn letter_height(&self, letter: char, size: f32) -> f32 {
        let (mut top, mut bottom) = (i32::MAX, i32::MIN);
        self.ink(letter.encode_utf8(&mut [0; 4]), size, &mut |_, row, _, _| {
            (top, bottom) = (top.min(row), bottom.max(row + 1));
        });
        (bottom - top).max(0) as f32
    }

    fn ink(&self, text: &str, size: f32, ink: &mut Ink) {
        self.shaper.borrow_mut().ink(text, size, ink);
    }
}
