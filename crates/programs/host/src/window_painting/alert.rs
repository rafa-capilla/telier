//! A question over everything: the window veiled, and in its middle a box
//! with a title, a line on what it means and its buttons, the chosen one
//! filled with the accent.

use super::pixels::{centred_text, Pixels};
use crate::alert::AlertPlace;
use color_theme::Palette;
use pixel_canvas::{centred_baseline, fit_text, Typeface};
use workbench::geometry::Rect;

/// What to paint of an alert.
pub struct AlertView<'a> {
    pub place: AlertPlace,
    pub title: &'a str,
    pub detail: &'a str,
    pub buttons: Vec<&'a str>,
    pub chosen: usize,
}

pub(super) fn paint_alert(
    window: &mut Pixels,
    alert: &AlertView,
    whole: Rect,
    border: u32,
    font: Option<(&dyn Typeface, f32)>,
    palette: &Palette,
) {
    window.tint(whole, palette.window, 170);
    let place = &alert.place;
    window.fill(place.rect, palette.surface);
    window.outline(place.rect, border, palette.line);
    for (index, (&button, label)) in place.buttons.iter().zip(&alert.buttons).enumerate() {
        let chosen = index == alert.chosen;
        if chosen {
            window.fill(button, palette.accent);
        } else {
            window.outline(button, border, palette.line);
        }
        let Some((font, size)) = font else { continue };
        let color = if chosen { palette.background } else { palette.foreground };
        let label = fit_text(font, size, label, button.width as i32 - 8);
        centred_text(&mut window.canvas(), (font, size), button, color, &label);
    }
    let Some((font, size)) = font else { return };
    for (rect, text, size, color) in
        [(place.title, alert.title, size * 1.15, palette.foreground), (place.detail, alert.detail, size, palette.dim)]
    {
        let text = fit_text(font, size, text, rect.width as i32);
        let baseline = rect.y as i32 + centred_baseline(font, size, rect.height as i32);
        window.canvas().text(font, size, rect.x as i32, baseline, color, &text);
    }
}
