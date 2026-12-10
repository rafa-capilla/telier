//! Painting into the window's pixels: rectangles, tints, outlines, the
//! small icons, and text centred or cut to fit.

use pixel_canvas::Typeface;
use pixel_canvas::{arc_coverage, corner_pixels, Area, Canvas, Corners, Side, ACTIVE_LIGHT};
use workbench::geometry::{Edge, Rect};

/// The pixels of a window, row after row.
pub(super) struct Pixels<'a> {
    pub(super) pixels: &'a mut [u32],
    pub(super) width: usize,
    pub(super) height: usize,
}

impl Pixels<'_> {
    /// Whether a rectangle is inside the window, as a function that does
    /// not hold on to the pixels.
    pub(super) fn fits(&self) -> impl Fn(&Rect) -> bool {
        let (width, height) = (self.width, self.height);
        move |rect: &Rect| rect.right() as usize <= width && rect.bottom() as usize <= height
    }

    pub(super) fn fill(&mut self, rect: Rect, color: u32) {
        let (left, right) = ((rect.x as usize).min(self.width), (rect.right() as usize).min(self.width));
        for row in rect.y as usize..rect.bottom() as usize {
            if (row + 1) * self.width > self.pixels.len() {
                break;
            }
            self.pixels[row * self.width + left..row * self.width + right].fill(color);
        }
    }

    pub(super) fn tint(&mut self, rect: Rect, color: u32, alpha: u32) {
        let (left, right) = ((rect.x as usize).min(self.width), (rect.right() as usize).min(self.width));
        for row in rect.y as usize..rect.bottom() as usize {
            if (row + 1) * self.width > self.pixels.len() {
                break;
            }
            for pixel in &mut self.pixels[row * self.width + left..row * self.width + right] {
                *pixel = pixel_canvas::blend(*pixel, color, alpha);
            }
        }
    }

    /// `color` coming into `rect` from `edge`, as what is active is lit.
    pub(super) fn light(&mut self, rect: Rect, edge: Edge, color: u32) {
        self.canvas().light(area(rect), side_of(edge), color, ACTIVE_LIGHT);
    }

    /// The half of the disc at `centre` of `radius` away from `edge`, the
    /// side its flat part looks to, tinted.
    pub(super) fn tint_half_disc(
        &mut self,
        (centre_x, centre_y): (f64, f64),
        radius: f64,
        edge: Edge,
        color: u32,
        alpha: u32,
    ) {
        let (left, right) =
            ((centre_x - radius).floor().max(0.0) as usize, ((centre_x + radius).ceil() as usize).min(self.width));
        let (top, bottom) =
            ((centre_y - radius).floor().max(0.0) as usize, ((centre_y + radius).ceil() as usize).min(self.height));
        for row in top..bottom {
            for column in left..right {
                let (x, y) = (column as f64 + 0.5 - centre_x, row as f64 + 0.5 - centre_y);
                let away_from_edge = match edge {
                    Edge::Top => y >= 0.0,
                    Edge::Bottom => y <= 0.0,
                    Edge::Left => x >= 0.0,
                    Edge::Right => x <= 0.0,
                };
                if away_from_edge && x.hypot(y) <= radius {
                    let pixel = &mut self.pixels[row * self.width + column];
                    *pixel = pixel_canvas::blend(*pixel, color, alpha);
                }
            }
        }
    }

    /// The four sides of `rect`, `thickness` wide.
    pub(super) fn outline(&mut self, rect: Rect, thickness: u32, color: u32) {
        let thickness = thickness.min(rect.width / 2).min(rect.height / 2);
        self.fill(Rect { height: thickness, ..rect }, color);
        self.fill(Rect { y: rect.bottom() - thickness, height: thickness, ..rect }, color);
        self.fill(Rect { width: thickness, ..rect }, color);
        self.fill(Rect { x: rect.right() - thickness, width: thickness, ..rect }, color);
    }

    /// The four sides of `rect`, `thickness` wide, in dashes `dash` long
    /// with gaps as long between them.
    pub(super) fn dashed_outline(&mut self, rect: Rect, thickness: u32, dash: u32, color: u32) {
        let thickness = thickness.min(rect.width / 2).min(rect.height / 2).max(1);
        let dash = dash.max(1);
        let mut along = |horizontal: bool, fixed: u32, from: u32, length: u32| {
            let mut step = 0;
            while step < length {
                let piece = dash.min(length - step);
                let rect = match horizontal {
                    true => Rect { x: from + step, y: fixed, width: piece, height: thickness },
                    false => Rect { x: fixed, y: from + step, width: thickness, height: piece },
                };
                self.fill(rect, color);
                step += 2 * dash;
            }
        };
        along(true, rect.y, rect.x, rect.width);
        along(true, rect.bottom() - thickness, rect.x, rect.width);
        along(false, rect.x, rect.y, rect.height);
        along(false, rect.right() - thickness, rect.y, rect.height);
    }

    /// An outlined square at `(x, y)` with sides `side` long.
    pub(super) fn square(&mut self, (x, y): (u32, u32), side: u32, thickness: u32, color: u32) {
        self.outline(Rect { x, y, width: side, height: side }, thickness, color);
    }

    /// A cross at `(x, y)` with sides `side` long, its strokes too: they
    /// end `thickness` before the far side, so it is as much to the right
    /// and below as to the left and above.
    pub(super) fn cross(&mut self, (x, y): (u32, u32), side: u32, thickness: u32, color: u32) {
        let reach = side.saturating_sub(thickness);
        for step in 0..=reach {
            for (cross_x, cross_y) in [(x + step, y + step), (x + reach - step, y + step)] {
                self.fill(Rect { x: cross_x, y: cross_y, width: thickness, height: thickness }, color);
            }
        }
    }

    /// The pixels in the corners of `rect` that `which` chooses, before a
    /// rounded thing is painted over them, to put back outside its corners.
    pub(super) fn corners(&self, rect: Rect, radius: u32, which: Corners) -> Vec<u32> {
        corner_pixels(area(rect), radius as i32, which, self.width, self.height)
            .map(|(index, _)| self.pixels[index])
            .collect()
    }

    /// Puts `under`, what [`Pixels::corners`] kept, back outside the round
    /// corners of `rect`, softened along the arcs.
    pub(super) fn round_corners(&mut self, rect: Rect, radius: u32, which: Corners, under: &[u32]) {
        self.canvas().round_corners(area(rect), radius as i32, which, under);
    }

    /// The four sides of `rect`, `thickness` wide, with round corners;
    /// each row in the colour `color` gives it.
    pub(super) fn rounded_outline(&mut self, rect: Rect, thickness: u32, radius: u32, color: impl Fn(u32) -> u32) {
        let radius = radius.min(rect.width / 2).min(rect.height / 2);
        let thickness = thickness.min(rect.width / 2).min(rect.height / 2);
        for row in rect.y..rect.bottom() {
            let line = Rect { y: row, height: 1, ..rect };
            if row < rect.y + thickness || row >= rect.bottom() - thickness {
                self.fill(Rect { x: rect.x + radius, width: rect.width - 2 * radius, ..line }, color(row));
            }
            if row >= rect.y + radius && row < rect.bottom() - radius {
                self.fill(Rect { width: thickness, ..line }, color(row));
                self.fill(Rect { x: rect.right() - thickness, width: thickness, ..line }, color(row));
            }
        }
        let (outer, inner) = (f64::from(radius), f64::from(radius) - f64::from(thickness));
        for (index, centre_distance) in corner_pixels(area(rect), radius as i32, Corners::ALL, self.width, self.height)
        {
            let alpha = arc_coverage(outer - centre_distance).saturating_sub(arc_coverage(inner - centre_distance));
            let row = (index / self.width) as u32;
            self.pixels[index] = pixel_canvas::blend(self.pixels[index], color(row), alpha);
        }
    }

    pub(super) fn canvas(&mut self) -> Canvas<'_> {
        Canvas { pixels: self.pixels, width: self.width as u32, height: self.height as u32 }
    }
}

/// Paints `text` centred across `rect`.
pub(super) fn centred_text(
    canvas: &mut Canvas,
    (font, size): (&dyn Typeface, f32),
    rect: Rect,
    color: u32,
    text: &str,
) {
    canvas.centred_text(font, size, area(rect), color, text);
}

/// A rectangle of the window as the canvas takes it.
pub(super) fn area(rect: Rect) -> Area {
    (rect.x as i32, rect.y as i32, rect.width as i32, rect.height as i32)
}

/// A side of the window's geometry as the canvas takes it.
pub(super) fn side_of(edge: Edge) -> Side {
    match edge {
        Edge::Top => Side::Top,
        Edge::Bottom => Side::Bottom,
        Edge::Left => Side::Left,
        Edge::Right => Side::Right,
    }
}
