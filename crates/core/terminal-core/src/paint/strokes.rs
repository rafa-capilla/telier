//! What is painted inside a cell besides backgrounds: glyphs, the lines
//! of a cell (underline, strikethrough, overline) and images.

use super::Look;
use crate::engine::{Cell, Image, Layer, Placement, Underline};
use crate::glyphs::Pixels;
use pixel_canvas::{blend, Canvas};

/// The images of a layer, lowest z first, scaled to their size and clipped
/// to the grid.
pub(super) fn images(canvas: &mut Canvas, list: &[(Placement, &Image)], layer: Layer, look: &Look) {
    let mut these: Vec<&(Placement, &Image)> = list.iter().filter(|(placement, _)| placement.layer == layer).collect();
    these.sort_by_key(|(placement, _)| placement.z_index);
    let (cell_width, cell_height) = (look.cell.width as i32, look.cell.height as i32);
    let clip = (
        look.padding,
        look.padding,
        look.padding + look.columns as i32 * cell_width,
        look.padding + look.rows as i32 * cell_height,
    );
    for (placement, image) in these {
        let x = look.padding + placement.column * cell_width + placement.offset.0 as i32;
        let y = look.padding + placement.row * cell_height + placement.offset.1 as i32;
        let (width, height) = (placement.size.0 as i32, placement.size.1 as i32);
        let (source_x, source_y, source_width, source_height) = placement.source;
        if width <= 0 || height <= 0 || source_width == 0 || source_height == 0 {
            continue;
        }
        for offset_y in 0..height {
            let canvas_y = y + offset_y;
            if canvas_y < clip.1 || canvas_y >= clip.3.min(canvas.height as i32) {
                continue;
            }
            let image_y =
                (source_y + (offset_y as u32 * source_height) / height as u32).min(image.height.saturating_sub(1));
            for offset_x in 0..width {
                let canvas_x = x + offset_x;
                if canvas_x < clip.0 || canvas_x >= clip.2.min(canvas.width as i32) {
                    continue;
                }
                let image_x =
                    (source_x + (offset_x as u32 * source_width) / width as u32).min(image.width.saturating_sub(1));
                let index = ((image_y * image.width + image_x) * 4) as usize;
                let Some(pixel) = image.rgba.get(index..index + 4) else { continue };
                if pixel[3] > 0 {
                    let at = (canvas_y * canvas.width as i32 + canvas_x) as usize;
                    let rgb = (pixel[0] as u32) << 16 | (pixel[1] as u32) << 8 | pixel[2] as u32;
                    canvas.pixels[at] = blend(canvas.pixels[at], rgb, pixel[3] as u32);
                }
            }
        }
    }
}

/// Underline, strikethrough and overline, `thickness` pixels thick.
#[allow(clippy::too_many_arguments)]
pub(super) fn lines(
    canvas: &mut Canvas,
    cell: &Cell,
    left: i32,
    top: i32,
    width: i32,
    look: &Look,
    thickness: i32,
    foreground: u32,
) {
    let cell_height = look.cell.height as i32;
    let base = look.cell.baseline;
    let under = (top + base + thickness).min(top + cell_height - thickness);
    match cell.underline {
        Underline::None => {}
        Underline::Single => canvas.rect(left, under, width, thickness, foreground),
        Underline::Double => {
            let second = (under + 2 * thickness).min(top + cell_height - thickness);
            let first = (second - 2 * thickness).max(top);
            canvas.rect(left, first, width, thickness, foreground);
            canvas.rect(left, second, width, thickness, foreground);
        }
        Underline::Curly => {
            let amp = thickness as f32;
            for offset in 0..width {
                let phase = (left + offset) as f32 / look.cell.width as f32 * std::f32::consts::TAU;
                let y = (under as f32 - amp + phase.sin() * amp).round() as i32;
                canvas.rect(left + offset, y.clamp(top, top + cell_height - thickness), 1, thickness, foreground);
            }
        }
        Underline::Dotted => {
            for offset in (0..width).step_by((2 * thickness) as usize) {
                canvas.rect(left + offset, under, thickness.min(width - offset), thickness, foreground);
            }
        }
        Underline::Dashed => {
            let dash = (look.cell.width as i32 / 2).max(2);
            for offset in (0..width).step_by((dash * 2) as usize) {
                canvas.rect(left + offset, under, dash.min(width - offset), thickness, foreground);
            }
        }
    }
    if cell.strike {
        canvas.rect(left, top + base * 2 / 3, width, thickness, foreground);
    }
    if cell.overline {
        canvas.rect(left, top, width, thickness, foreground);
    }
}

/// Paints a glyph at `(x, y)`, kept within the rows `band`.
#[allow(clippy::too_many_arguments)]
pub(super) fn blit(
    canvas: &mut Canvas,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    pixels: &Pixels,
    foreground: u32,
    band: (i32, i32),
) {
    let (canvas_width, canvas_height) = (canvas.width as i32, canvas.height as i32);
    for row in 0..height {
        let canvas_y = y + row;
        if canvas_y < band.0.max(0) || canvas_y >= band.1.min(canvas_height) {
            continue;
        }
        for column in 0..width {
            let canvas_x = x + column;
            if canvas_x < 0 || canvas_x >= canvas_width {
                continue;
            }
            let index = (row * width + column) as usize;
            let at = (canvas_y * canvas_width + canvas_x) as usize;
            match pixels {
                Pixels::Alpha(alpha) => {
                    if alpha[index] > 0 {
                        canvas.pixels[at] = blend(canvas.pixels[at], foreground, alpha[index] as u32);
                    }
                }
                Pixels::Color { argb, alpha } => {
                    if alpha[index] > 0 {
                        canvas.pixels[at] = blend(canvas.pixels[at], foreground, alpha[index] as u32);
                    }
                    let color_alpha = argb[index] >> 24;
                    if color_alpha > 0 {
                        canvas.pixels[at] = blend(canvas.pixels[at], argb[index] & 0xff_ffff, color_alpha);
                    }
                }
            }
        }
    }
}
