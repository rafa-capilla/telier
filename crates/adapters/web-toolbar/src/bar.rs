//! The bar above the page: back, forward, reload (or stop), the address, and
//! opening it in the user's browser. Where each part is, and painting it.

use crate::field::Field;
use crate::icons;
use panel_toolkit::DrawContext;
use pixel_canvas::{centred_baseline, fit_text, Canvas};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Back,
    Forward,
    /// Reload, or stop while it loads.
    Reload,
    Address,
    Outside,
}

impl Part {
    /// What it does, for the one that points at it.
    pub fn hint(self, loading: bool) -> Option<&'static str> {
        Some(match self {
            Part::Back => "Back",
            Part::Forward => "Forward",
            Part::Reload if loading => "Stop",
            Part::Reload => "Reload",
            Part::Address => return None,
            Part::Outside => "Open in your browser",
        })
    }
}

const HEIGHT: f32 = 36.0;
const BUTTON: f32 = 34.0;
const MARGIN: f32 = 5.0;
const TEXT_MARGIN: f32 = 8.0;
const TEXT_SIZE: f32 = 14.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Where the bar's parts are, in a pane of some width.
#[derive(Debug, Clone, Copy, Default)]
pub struct Bar {
    /// What is above it: the tabs.
    top: i32,
    width: i32,
    scale: f32,
}

/// What the bar shows.
pub struct Content<'a> {
    pub url: &'a str,
    /// The address being edited, if it is.
    pub field: Option<&'a Field>,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub loading: bool,
    pub can_go_outside: bool,
    pub hovered: Option<Part>,
}

impl Bar {
    pub fn new(width: u32, scale: f32, top: i32) -> Self {
        Self { top, width: width as i32, scale }
    }

    fn pixels(&self, units: f32) -> i32 {
        (units * self.scale).round() as i32
    }

    fn height(&self) -> i32 {
        self.pixels(HEIGHT)
    }

    /// Where it ends and the page starts.
    pub fn bottom(&self) -> i32 {
        self.top + self.height()
    }

    pub fn place(&self, part: Part) -> Place {
        let (button, margin, height) = (self.pixels(BUTTON), self.pixels(MARGIN), self.height());
        let at = |x: i32| Place { x, y: self.top, width: button, height };
        match part {
            Part::Back => at(0),
            Part::Forward => at(button),
            Part::Reload => at(2 * button),
            Part::Outside => at((self.width - button).max(3 * button)),
            Part::Address => {
                let start = 3 * button + margin;
                let end = self.width - button - margin;
                Place { x: start, y: self.top + margin, width: (end - start).max(0), height: height - 2 * margin }
            }
        }
    }

    pub fn hit(&self, x: f64, y: f64) -> Option<Part> {
        [Part::Back, Part::Forward, Part::Reload, Part::Address, Part::Outside].into_iter().find(|part| {
            let place = self.place(*part);
            let inside = |value: f64, start: i32, length: i32| {
                value >= f64::from(start) && value < f64::from(start + length) && value < f64::from(self.width)
            };
            inside(x, place.x, place.width) && inside(y, place.y, place.height.max(0))
        })
    }

    /// The size of the address's letters.
    pub fn text_size(&self) -> f32 {
        (TEXT_SIZE * self.scale).round()
    }

    /// The character whose left side is nearest to `x`, with each going as
    /// far as `advance` says at [`Bar::text_size`].
    pub fn character_at(&self, x: f64, field: &Field, advance: impl Fn(char) -> f32) -> usize {
        let start = (self.place(Part::Address).x + self.pixels(TEXT_MARGIN)) as f32
            - shift(field, self.place(Part::Address).width - 2 * self.pixels(TEXT_MARGIN), &advance);
        let mut pen = start;
        for (index, character) in field.text().chars().enumerate() {
            let width = advance(character);
            if (x as f32) < pen + width / 2.0 {
                return index;
            }
            pen += width;
        }
        field.text().chars().count()
    }

    pub fn draw(&self, canvas: &mut Canvas, context: &DrawContext, content: &Content) {
        let palette = context.palette;
        canvas.rect(0, self.top, self.width, self.height(), palette.surface);
        let buttons = [
            (Part::Back, icons::BACK, content.can_go_back),
            (Part::Forward, icons::FORWARD, content.can_go_forward),
            (Part::Reload, if content.loading { icons::STOP } else { icons::RELOAD }, true),
            (Part::Outside, icons::OUTSIDE, content.can_go_outside),
        ];
        for (part, icon, enabled) in buttons {
            let place = self.place(part);
            if enabled && content.hovered == Some(part) {
                canvas.rect(place.x, place.y, place.width, place.height, palette.selected);
            }
            let color = if enabled { palette.foreground } else { palette.line };
            let side = self.pixels(16.0);
            let corner = (place.x + (place.width - side) / 2, place.y + (place.height - side) / 2);
            icons::draw(canvas, icon, corner, side, color);
        }
        self.draw_address(canvas, context, content);
    }

    fn draw_address(&self, canvas: &mut Canvas, context: &DrawContext, content: &Content) {
        let (palette, font, size) = (context.palette, context.font, self.text_size());
        let place = self.place(Part::Address);
        let margin = self.pixels(TEXT_MARGIN);
        let room = place.width - 2 * margin;
        if room <= 0 {
            return;
        }
        match content.field {
            Some(field) => draw_field(canvas, context, place, field),
            None => {
                canvas.rect(place.x, place.y, place.width, place.height, palette.background);
                let baseline = place.y + centred_baseline(font, size, place.height);
                let shown = fit_text(font, size, content.url, room);
                canvas.text(font, size, place.x + margin, baseline, palette.foreground, &shown);
            }
        }
    }
}

/// How far the text being edited is moved left, so that the caret shows.
fn shift(field: &Field, room: i32, advance: impl Fn(char) -> f32) -> f32 {
    let before: f32 = field.text().chars().take(field.caret()).map(advance).sum();
    (before - room as f32).max(0.0)
}

/// Paints a field that is being edited, in its box.
pub fn draw_field(canvas: &mut Canvas, context: &DrawContext, place: Place, field: &Field) {
    let (palette, font, scale) = (context.palette, context.font, context.scale);
    let pixels = |units: f32| (units * scale).round() as i32;
    let (size, margin, border) = ((TEXT_SIZE * scale).round(), pixels(TEXT_MARGIN), pixels(1.0).max(1));
    canvas.rect(place.x - border, place.y - border, place.width + 2 * border, place.height + 2 * border, palette.focus);
    canvas.rect(place.x, place.y, place.width, place.height, palette.background);
    let baseline = place.y + centred_baseline(font, size, place.height);
    let advance = |character| font.character_advance(character, size);
    let (left, right) = ((place.x + margin) as f32, (place.x + place.width) as f32);
    let mut pen = left - shift(field, place.width - 2 * margin, advance);
    let (selection, caret) = (field.selection(), field.caret());
    let line_height = place.height - pixels(6.0);
    let line_top = place.y + pixels(3.0);
    for (index, character) in field.text().chars().chain([' ']).enumerate() {
        let width = advance(character);
        if pen >= left - 0.5 && pen + width <= right {
            if selection.contains(&index) {
                canvas.rect(pen.round() as i32, line_top, width.ceil() as i32, line_height, palette.selected);
            }
            let mut letter = [0; 4];
            let letter = character.encode_utf8(&mut letter);
            canvas.text(font, size, pen.round() as i32, baseline, palette.foreground, letter);
        }
        if index == caret && selection.is_empty() {
            canvas.rect(pen.round() as i32, line_top, border, line_height, palette.foreground);
        }
        pen += width;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_parts_do_not_overlap() {
        let bar = Bar::new(400, 1.0, 0);
        assert_eq!(bar.height(), 36);
        let at = |x: f64| bar.hit(x, 18.0);
        assert_eq!([at(5.0), at(40.0), at(80.0)], [Some(Part::Back), Some(Part::Forward), Some(Part::Reload)]);
        assert_eq!([at(200.0), at(390.0)], [Some(Part::Address), Some(Part::Outside)]);
        assert_eq!([at(104.0), at(400.0), at(-1.0)], [None, None, None]);
        assert_eq!(bar.hit(200.0, 36.0), None);
        let lower = Bar::new(400, 1.0, 30);
        assert_eq!((lower.hit(5.0, 29.0), lower.hit(5.0, 30.0), lower.bottom()), (None, Some(Part::Back), 66));
        assert_eq!(Bar::new(400, 2.0, 0).hit(100.0, 60.0), Some(Part::Forward));
    }

    #[test]
    fn a_narrow_pane() {
        let bar = Bar::new(60, 1.0, 0);
        assert_eq!(bar.place(Part::Address).width, 0);
        assert_eq!((bar.hit(50.0, 5.0), bar.hit(70.0, 5.0)), (Some(Part::Forward), None));
        assert_eq!(Bar::default().hit(0.0, 0.0), None);
    }

    #[test]
    fn the_character_under_the_pointer() {
        let bar = Bar::new(400, 1.0, 0);
        let start = f64::from(bar.place(Part::Address).x) + 8.0;
        let mut field = Field::selecting("abcdef");
        let nearest = |x: f64, field: &Field| bar.character_at(x, field, |_| 10.0);
        assert_eq!(
            [nearest(start - 50.0, &field), nearest(start + 14.0, &field), nearest(start + 16.0, &field)],
            [0, 1, 2]
        );
        assert_eq!(nearest(1000.0, &field), 6);
        // Longer than the field: it is moved so that the caret shows.
        field = Field::selecting(&"x".repeat(100));
        let room = f64::from(bar.place(Part::Address).width) - 16.0;
        assert_eq!(nearest(start + room, &field), 100);
        field.place(0, false);
        assert_eq!(nearest(start, &field), 0);
    }
}
