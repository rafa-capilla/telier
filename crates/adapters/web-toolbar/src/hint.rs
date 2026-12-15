//! A hint: a few words in a box, for what the pointer is over.

use panel_toolkit::DrawContext;
use pixel_canvas::{fit_text, Canvas, LineMetrics};

const TEXT_SIZE: f32 = 14.0;
const PADDING: f32 = 10.0;

fn measures(context: &DrawContext) -> (f32, LineMetrics, i32) {
    let size = (TEXT_SIZE * context.scale).round();
    (size, LineMetrics::measure(context.font, size), (PADDING * context.scale).round() as i32)
}

/// How tall a hint is.
pub fn height(context: &DrawContext) -> i32 {
    let (_, metrics, padding) = measures(context);
    metrics.line_height + padding
}

/// Paints `text` in a box with its top left at `(x, top)`, moved left to
/// fit in the canvas, and cut to fit in its width.
pub fn draw(canvas: &mut Canvas, context: &DrawContext, x: i32, top: i32, text: &str) {
    let (size, metrics, padding) = measures(context);
    let width = canvas.width as i32;
    let shown = fit_text(context.font, size, text, width - 2 * padding);
    let box_width = Canvas::text_width(context.font, size, &shown) + 2 * padding;
    let x = x.min(width - box_width).max(0);
    canvas.rect(x, top, box_width, height(context), context.palette.selected);
    let baseline = top + padding / 2 + metrics.ascent;
    canvas.text(context.font, size, x + padding, baseline, context.palette.foreground, &shown);
}
