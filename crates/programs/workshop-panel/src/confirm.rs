//! The dialog that asks before deleting something saved: yes or no.

use crate::gallery::Area;
use crate::painting::{button, outline, tint};
use panel_toolkit::{ChoiceKind, DrawContext, OpenChoice};
use pixel_canvas::{fit_text, Canvas};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Delete,
    Keep,
}

pub struct Confirm {
    pub choice: OpenChoice,
    dialog: Area,
    delete: Area,
    keep: Area,
}

impl Confirm {
    /// In the middle of the panel.
    pub fn new(choice: OpenChoice, (width, height, scale): (u32, u32, f32)) -> Self {
        let pixels = |length: f32| (length * scale).round() as i32;
        let (panel_width, panel_height) = (width as i32, height as i32);
        let (dialog_width, dialog_height) = (pixels(380.0).min(panel_width), pixels(150.0).min(panel_height));
        let (x, y) = ((panel_width - dialog_width) / 2, (panel_height - dialog_height) / 2);
        let dialog = Area { x, y, width: dialog_width, height: dialog_height };
        let (padding, gap, button_height) = (pixels(20.0), pixels(10.0), pixels(32.0));
        let button_width = pixels(110.0).min((dialog_width - 2 * padding - gap) / 2);
        let delete = Area {
            x: x + dialog_width - padding - button_width,
            y: y + dialog_height - padding - button_height,
            width: button_width,
            height: button_height,
        };
        let keep = Area { x: delete.x - gap - button_width, ..delete };
        Self { choice, dialog, delete, keep }
    }

    /// What a click at a point answers; out of the dialog, no.
    pub fn answer(&self, x: f64, y: f64) -> Option<Answer> {
        let at = |area: &Area| area.contains(x as i32, y as i32);
        match (at(&self.delete), at(&self.keep) || !at(&self.dialog)) {
            (true, _) => Some(Answer::Delete),
            (_, true) => Some(Answer::Keep),
            _ => None,
        }
    }

    pub fn draw(&self, canvas: &mut Canvas, context: &DrawContext, pointer: Option<(f64, f64)>) {
        let DrawContext { palette, font, scale, .. } = *context;
        let pixels = |length: f32| (length * scale).round() as i32;
        let whole = Area { x: 0, y: 0, width: canvas.width as i32, height: canvas.height as i32 };
        tint(canvas, whole, 0, 120);
        let Area { x, y, width, height } = self.dialog;
        canvas.rect(x, y, width, height, palette.surface);
        outline(canvas, self.dialog, pixels(1.0).max(1), palette.line);
        let (size, small, padding) = ((16.0 * scale).round(), (12.0 * scale).round(), pixels(20.0));
        let question = format!("Delete “{}”?", self.choice.name);
        let question = fit_text(font, size, &question, width - 2 * padding);
        canvas.text(font, size, x + padding, y + pixels(36.0), palette.foreground, &question);
        let detail = match self.choice.kind {
            ChoiceKind::Project => "Its folders are not touched. It cannot be undone.",
            ChoiceKind::Workspace | ChoiceKind::Template => "It cannot be undone.",
        };
        let detail = fit_text(font, small, detail, width - 2 * padding);
        canvas.text(font, small, x + padding, y + pixels(60.0), palette.dim, &detail);
        for (area, label, color) in [(self.keep, "No", palette.accent), (self.delete, "Yes", palette.error)] {
            let is_hovered = pointer.is_some_and(|(x, y)| area.contains(x as i32, y as i32));
            button(canvas, context, area, label, if is_hovered { color } else { palette.line });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yes_is_only_its_button() {
        let choice = OpenChoice { name: "a".into(), kind: ChoiceKind::Project };
        for slot in [(1200, 800, 1.0), (300, 200, 1.0), (900, 700, 2.0)] {
            let confirm = Confirm::new(choice.clone(), slot);
            let at = |area: Area| confirm.answer(f64::from(area.x + 1), f64::from(area.y + 1));
            assert_eq!((at(confirm.delete), at(confirm.keep)), (Some(Answer::Delete), Some(Answer::Keep)));
            assert_eq!(at(confirm.dialog), None);
            assert_eq!(confirm.answer(-5.0, -5.0), Some(Answer::Keep));
        }
    }
}
