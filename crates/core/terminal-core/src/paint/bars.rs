//! The bars over the bottom of the panel: the search bar, and the exit
//! line once the program has ended.

use crate::engine::Found;
use pixel_canvas::Canvas;
use pixel_canvas::Typeface;

/// What the bars are painted with.
pub struct BarLook<'a> {
    pub font: &'a dyn Typeface,
    pub scale: f32,
    pub palette: &'a color_theme::Palette,
}

/// Where a bar's text goes: its size, top, baseline and side padding.
struct BarPlace {
    size: f32,
    top: i32,
    height: i32,
    base: i32,
    padding: i32,
}

/// Paints the bar's background and its top edge.
fn bar(canvas: &mut Canvas, look: &BarLook) -> BarPlace {
    let size = (13.0 * look.scale).round();
    let height = (size * 1.9).round() as i32;
    let top = canvas.height as i32 - height;
    canvas.rect(0, top, canvas.width as i32, height, look.palette.surface);
    canvas.rect(0, top, canvas.width as i32, look.scale.round().max(1.0) as i32, look.palette.focus);
    let padding = (8.0 * look.scale).round() as i32;
    BarPlace { size, top, height, base: top + (height as f32 * 0.68) as i32, padding }
}

/// The text cursor after what is typed.
fn text_cursor(canvas: &mut Canvas, look: &BarLook, place: &BarPlace, x: i32) {
    let width = look.scale.round().max(1.0) as i32;
    canvas.rect(x + 1, place.top + place.height / 5, width, place.height * 3 / 5, look.palette.accent);
}

/// The search bar: what is searched and where in the matches.
pub fn search_bar(canvas: &mut Canvas, look: &BarLook, query: &str, found: &Found) {
    let place = bar(canvas, look);
    let (size, base, padding) = (place.size, place.base, place.padding);
    let x = padding + canvas.text(look.font, size, padding, base, look.palette.dim, "Find: ");
    let x = x + canvas.text(look.font, size, x, base, look.palette.foreground, query);
    text_cursor(canvas, look, &place, x);
    let count = match (found.total, found.index) {
        (0, _) if query.is_empty() => String::new(),
        (0, _) => "no matches".into(),
        (total, Some(index)) => format!("{} of {total}", index + 1),
        (total, None) => format!("{total} matches"),
    };
    let hint = format!("{count}   Enter older · Shift+Enter newer · Esc");
    let hint_width = Canvas::text_width(look.font, size, &hint);
    canvas.text(look.font, size, canvas.width as i32 - padding - hint_width, base, look.palette.dim, &hint);
}

/// A button of the exit line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitButton {
    /// Runs what is typed, or a new shell.
    Enter,
    Close,
}

/// Where the exit line's buttons were painted: from `left` to `right`, below
/// `top`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExitButtons {
    pub top: i32,
    pub enter: (i32, i32),
    pub close: (i32, i32),
}

impl ExitButtons {
    pub fn at(&self, x: f64, y: f64) -> Option<ExitButton> {
        let x = x as i32;
        let within = |(left, right): (i32, i32)| (left..right).contains(&x);
        if (y as i32) < self.top {
            None
        } else if within(self.enter) {
            Some(ExitButton::Enter)
        } else if within(self.close) {
            Some(ExitButton::Close)
        } else {
            None
        }
    }
}

/// The exit line: how the program ended, the command being typed, and its
/// buttons, which it returns.
pub fn exit_bar(canvas: &mut Canvas, look: &BarLook, ended: &str, command: &str) -> ExitButtons {
    let place = bar(canvas, look);
    let (size, base, padding) = (place.size, place.base, place.padding);
    let gap = Canvas::text_width(look.font, size, "   ");
    let enter = if command.trim().is_empty() { "Enter new shell" } else { "Enter run" };
    let right = canvas.width as i32 - padding;
    let width = |text: &str| Canvas::text_width(look.font, size, text);
    // Short buttons when the long ones leave too little room to type.
    let long = width(enter) + gap + width("Esc close") + gap + width("$ command…");
    let (enter, close) = if long <= right - padding { (enter, "Esc close") } else { ("Enter", "Esc") };
    let close_left = right - width(close);
    let enter_left = close_left - gap - width(enter);
    // How it ended, if it fits whole in half the room left (it is also in
    // the scrollback); what is typed, the rest.
    let room = enter_left - gap - padding;
    let prompt = " · $ ";
    let ended = if width(ended) + width(prompt) <= room / 2 { ended } else { "" };
    let x = padding + canvas.text(look.font, size, padding, base, look.palette.dim, ended);
    let x = x + canvas.text(look.font, size, x, base, look.palette.dim, if ended.is_empty() { "$ " } else { prompt });
    let shown = fit_end(look.font, size, command, enter_left - gap - x);
    let x = x + canvas.text(look.font, size, x, base, look.palette.foreground, &shown);
    text_cursor(canvas, look, &place, x);
    canvas.text(look.font, size, enter_left, base, look.palette.accent, enter);
    canvas.text(look.font, size, close_left, base, look.palette.accent, close);
    ExitButtons { top: place.top, enter: (enter_left, close_left - gap), close: (close_left, right) }
}

/// The end of `text` that fits in `maximum`, after an ellipsis if cut: what
/// is being typed stays in sight.
fn fit_end(font: &dyn Typeface, size: f32, text: &str, maximum: i32) -> String {
    let mut characters: Vec<char> = text.chars().collect();
    let mut shown = text.to_string();
    while Canvas::text_width(font, size, &shown) > maximum && !characters.is_empty() {
        characters.remove(0);
        shown = format!("…{}", characters.iter().collect::<String>());
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_finds_the_exit_button_under_it() {
        let buttons = ExitButtons { top: 100, enter: (10, 50), close: (60, 90) };
        assert_eq!(buttons.at(20.0, 110.0), Some(ExitButton::Enter));
        assert_eq!(buttons.at(60.0, 100.0), Some(ExitButton::Close));
        assert_eq!(buttons.at(55.0, 110.0), None);
        assert_eq!(buttons.at(20.0, 99.0), None);
    }
}
