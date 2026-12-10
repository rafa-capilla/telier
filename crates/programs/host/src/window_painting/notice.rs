//! What the window tells the user, at the top of what it shows.

use super::pixels::{centred_text, Pixels};
use color_theme::Palette;
use pixel_canvas::Typeface;
use pixel_canvas::{fit_text, Canvas};
use workbench::geometry::Rect;

/// A box with `text`, in the middle of the top of `area`.
pub(super) fn paint_notice(
    window: &mut Pixels,
    text: &str,
    area: Rect,
    border: u32,
    font: Option<(&dyn Typeface, f32)>,
    palette: &Palette,
) {
    let Some((font, size)) = font else { return };
    let padding = size.round() as u32;
    let height = (size * 2.4).round() as u32;
    if area.width <= 4 * padding || area.height <= height + 2 * padding {
        return;
    }
    let text = fit_text(font, size, text, (area.width - 4 * padding) as i32);
    let width = Canvas::text_width(font, size, &text).max(0) as u32 + 2 * padding;
    let notice = Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + padding,
        width: width.min(area.width),
        height,
    };
    window.fill(notice, palette.surface);
    window.outline(notice, border, palette.error);
    centred_text(&mut window.canvas(), (font, size), notice, palette.foreground, &text);
}
