//! The bar of the tools, above the drawing: the pen and the selection,
//! undo and redo, smooth and clear. Where each button is, and painting them
//! as the bar of the web panel does.

use panel_toolkit::DrawContext;
use pixel_canvas::Canvas;
use web_toolbar::icons::{self, Icon};

const HEIGHT: f32 = 36.0;
const BUTTON: f32 = 34.0;
const ICON: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Pen,
    Select,
    Undo,
    Redo,
    Smooth,
    Clear,
}

const TOOLS: [Tool; 6] = [Tool::Pen, Tool::Select, Tool::Undo, Tool::Redo, Tool::Smooth, Tool::Clear];

/// How a button looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Usable,
    /// Chosen, or turned on.
    Lit,
    /// It would do nothing now.
    Idle,
}

const PEN: Icon = &[
    ((0.2, 0.8), (0.3, 0.55)),
    ((0.3, 0.55), (0.7, 0.15)),
    ((0.7, 0.15), (0.85, 0.3)),
    ((0.85, 0.3), (0.45, 0.7)),
    ((0.45, 0.7), (0.2, 0.8)),
];

const SELECT: Icon = &[
    ((0.15, 0.15), (0.3, 0.15)),
    ((0.45, 0.15), (0.55, 0.15)),
    ((0.7, 0.15), (0.85, 0.15)),
    ((0.85, 0.15), (0.85, 0.3)),
    ((0.85, 0.45), (0.85, 0.55)),
    ((0.85, 0.7), (0.85, 0.85)),
    ((0.85, 0.85), (0.7, 0.85)),
    ((0.55, 0.85), (0.45, 0.85)),
    ((0.3, 0.85), (0.15, 0.85)),
    ((0.15, 0.85), (0.15, 0.7)),
    ((0.15, 0.55), (0.15, 0.45)),
    ((0.15, 0.3), (0.15, 0.15)),
];

const UNDO: Icon = &[
    ((0.15, 0.4), (0.35, 0.2)),
    ((0.15, 0.4), (0.35, 0.6)),
    ((0.15, 0.4), (0.6, 0.4)),
    ((0.6, 0.4), (0.75, 0.47)),
    ((0.75, 0.47), (0.82, 0.62)),
    ((0.82, 0.62), (0.75, 0.77)),
    ((0.75, 0.77), (0.6, 0.83)),
    ((0.6, 0.83), (0.4, 0.83)),
];

const REDO: Icon = &[
    ((0.85, 0.4), (0.65, 0.2)),
    ((0.85, 0.4), (0.65, 0.6)),
    ((0.85, 0.4), (0.4, 0.4)),
    ((0.4, 0.4), (0.25, 0.47)),
    ((0.25, 0.47), (0.18, 0.62)),
    ((0.18, 0.62), (0.25, 0.77)),
    ((0.25, 0.77), (0.4, 0.83)),
    ((0.4, 0.83), (0.6, 0.83)),
];

const CLEAR: Icon = &[
    ((0.2, 0.25), (0.8, 0.25)),
    ((0.4, 0.25), (0.4, 0.13)),
    ((0.4, 0.13), (0.6, 0.13)),
    ((0.6, 0.13), (0.6, 0.25)),
    ((0.28, 0.25), (0.33, 0.87)),
    ((0.33, 0.87), (0.67, 0.87)),
    ((0.67, 0.87), (0.72, 0.25)),
];

const SMOOTH: Icon = &[
    ((0.1, 0.6), (0.22, 0.4)),
    ((0.22, 0.4), (0.36, 0.35)),
    ((0.36, 0.35), (0.5, 0.5)),
    ((0.5, 0.5), (0.64, 0.65)),
    ((0.64, 0.65), (0.78, 0.6)),
    ((0.78, 0.6), (0.9, 0.4)),
];

/// Where the bar is, at a scale.
#[derive(Debug, Clone, Copy)]
pub struct Toolbar {
    pub scale: f32,
}

impl Toolbar {
    fn pixels(&self, units: f32) -> i32 {
        (units * self.scale).round() as i32
    }

    /// Where the bar ends and the drawing starts.
    pub fn bottom(&self) -> i32 {
        self.pixels(HEIGHT)
    }

    /// The tool under `x`, `y`, if any.
    pub fn hit(&self, x: f64, y: f64) -> Option<Tool> {
        if y < 0.0 || y >= f64::from(self.bottom()) || x < 0.0 {
            return None;
        }
        TOOLS.get((x / f64::from(self.pixels(BUTTON))) as usize).copied()
    }

    pub fn draw(&self, canvas: &mut Canvas, context: &DrawContext, hovered: Option<Tool>, look: impl Fn(Tool) -> Look) {
        let palette = context.palette;
        let (button, height, side) = (self.pixels(BUTTON), self.bottom(), self.pixels(ICON));
        canvas.rect(0, 0, canvas.width as i32, height, palette.surface);
        for (index, tool) in TOOLS.into_iter().enumerate() {
            let left = index as i32 * button;
            let look = look(tool);
            if hovered == Some(tool) && look != Look::Idle {
                canvas.rect(left, 0, button, height, palette.selected);
            }
            let icon = match tool {
                Tool::Pen => PEN,
                Tool::Select => SELECT,
                Tool::Undo => UNDO,
                Tool::Redo => REDO,
                Tool::Smooth => SMOOTH,
                Tool::Clear => CLEAR,
            };
            let color = match look {
                Look::Usable => palette.foreground,
                Look::Lit => palette.accent,
                Look::Idle => palette.line,
            };
            icons::draw(canvas, icon, (left + (button - side) / 2, (height - side) / 2), side, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_button_is_hit_across_its_width_at_any_scale() {
        let toolbar = Toolbar { scale: 2.0 };
        assert_eq!(toolbar.bottom(), 72);
        assert_eq!(toolbar.hit(10.0, 10.0), Some(Tool::Pen));
        assert_eq!(toolbar.hit(70.0, 71.0), Some(Tool::Select));
        assert_eq!(toolbar.hit(5.0 * 68.0 + 1.0, 10.0), Some(Tool::Clear));
        assert_eq!(toolbar.hit(6.0 * 68.0, 10.0), None);
        assert_eq!(toolbar.hit(10.0, 72.0), None);
    }
}
