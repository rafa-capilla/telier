//! Draw panel: draw with the mouse, the pen always in hand. Above
//! the drawing, a bar of tools (pen, select, undo, redo, smooth, clear);
//! in the pane's bar, copying the drawing, or what is selected, as a PNG,
//! and pasting one into it. The drawing is kept with the pane, and comes
//! back as it was.

mod drawing;
mod image;
mod keeping;
mod picture;
mod selection;
mod toolbar;

use drawing::Drawing;
use image::Image;
use panel_protocol::{Clipboard, ToHost};
use panel_toolkit::{copying, Bus, DrawContext, KeyInput, MouseAction, MouseButton, MouseInput, Palette, PanelApp};
use pixel_canvas::{Canvas, Point};
use selection::Selecting;
use toolbar::{Look, Tool, Toolbar};

const PNG: &str = "image/png";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Pen,
    Select,
}

struct DrawPanel {
    drawing: Drawing,
    scale: f32,
    mode: Mode,
    selecting: Selecting,
    hovered: Option<Tool>,
    /// Where the pointer is in the drawing, if it is over it.
    pointer: Option<Point>,
    /// What it paints with, for the picture it copies.
    palette: Option<Palette>,
    /// What it asks of the host, sent after the events that brought it.
    to_host: Vec<ToHost>,
    /// Its name, for the file of what does not fit in its state.
    id: String,
    /// What it keeps, and after how many changes of the drawing.
    kept: Option<(Option<String>, u64)>,
}

impl DrawPanel {
    fn toolbar(&self) -> Toolbar {
        Toolbar { scale: self.scale }
    }

    /// Where the drawing starts, in pixels of the pane.
    fn top(&self) -> i32 {
        self.toolbar().bottom()
    }

    /// What copying puts on the clipboard: what it gives as a PNG.
    fn copying(&mut self) -> Option<ToHost> {
        Some(copying(PNG, &self.give(PNG)?))
    }

    fn pasting() -> ToHost {
        ToHost::ClipboardGet { which: Clipboard::Clipboard, types: vec![PNG.into()] }
    }

    fn use_tool(&mut self, tool: Tool) -> bool {
        match tool {
            Tool::Pen => {
                self.mode = Mode::Pen;
                self.selecting.clear();
                true
            }
            Tool::Select => {
                self.mode = Mode::Select;
                true
            }
            Tool::Undo => self.undo(),
            Tool::Redo => self.redo(),
            Tool::Smooth => {
                self.drawing.smooths = !self.drawing.smooths;
                self.kept = None;
                true
            }
            Tool::Clear => self.selecting.clear() | self.drawing.clear(),
        }
    }

    fn look(&self, tool: Tool) -> Look {
        let (on, usable) = match tool {
            Tool::Pen => (self.mode == Mode::Pen, true),
            Tool::Select => (self.mode == Mode::Select, true),
            Tool::Undo => (false, self.drawing.can_undo()),
            Tool::Redo => (false, self.drawing.can_redo()),
            Tool::Smooth => (self.drawing.smooths, true),
            Tool::Clear => (false, true),
        };
        match (on, usable) {
            (true, _) => Look::Lit,
            (false, true) => Look::Usable,
            (false, false) => Look::Idle,
        }
    }

    /// The pointer is pressed, moved or let go over the drawing, at `point`.
    fn pointer_in_drawing(&mut self, mouse: &MouseInput, point: Point) -> bool {
        match (self.mode, mouse.action, mouse.button) {
            (Mode::Pen, MouseAction::Press, Some(MouseButton::Left)) => {
                self.drawing.press(point);
                true
            }
            (Mode::Pen, MouseAction::Move, _) if mouse.holds_left() => self.drawing.drag(point),
            (Mode::Pen, MouseAction::Release, Some(MouseButton::Left)) => {
                let moved = self.drawing.drag(point);
                self.drawing.release();
                moved
            }
            (Mode::Select, MouseAction::Press, Some(MouseButton::Left)) => self.selecting.press(point),
            (Mode::Select, MouseAction::Move, _) if mouse.holds_left() => self.selecting.drag(&mut self.drawing, point),
            (Mode::Select, MouseAction::Release, Some(MouseButton::Left)) => {
                self.selecting.release(&mut self.drawing, point)
            }
            _ => false,
        }
    }

    /// Undoing and redoing leave nothing selected: the places of the items
    /// change.
    fn undo(&mut self) -> bool {
        self.selecting.clear();
        self.drawing.undo()
    }

    fn redo(&mut self) -> bool {
        self.selecting.clear();
        self.drawing.redo()
    }
}

impl PanelApp for DrawPanel {
    fn resize(&mut self, _width: u32, _height: u32, scale: f32) {
        self.scale = scale;
    }

    fn mouse(&mut self, mouse: &MouseInput, _bus: &mut Bus) -> bool {
        let tool = self.toolbar().hit(mouse.x, mouse.y);
        let hovered_before = std::mem::replace(&mut self.hovered, tool);
        let point = (mouse.x as f32 / self.scale, (mouse.y as f32 - self.top() as f32) / self.scale);
        self.pointer = (mouse.y >= f64::from(self.top())).then_some(point);
        let changed = match tool {
            Some(tool) if mouse.action == MouseAction::Press && mouse.button == Some(MouseButton::Left) => {
                self.use_tool(tool)
            }
            _ => self.pointer_in_drawing(mouse, point),
        };
        changed || hovered_before != self.hovered
    }

    fn key(&mut self, key: &KeyInput, bus: &mut Bus) -> bool {
        match (key.ctrl, key.shift, key.code.as_deref(), key.key.as_deref()) {
            (true, false, Some("KeyZ"), _) => self.undo(),
            (true, true, Some("KeyZ"), _) | (true, false, Some("KeyY"), _) => self.redo(),
            (true, false, Some("KeyC"), _) => {
                if let Some(copying) = self.copying() {
                    bus.ask(&copying);
                }
                false
            }
            (true, false, Some("KeyV"), _) => {
                bus.ask(&Self::pasting());
                false
            }
            (false, false, _, Some("Escape")) => self.selecting.clear(),
            _ => false,
        }
    }

    fn pasted(&mut self, media_type: &str, bytes: &[u8]) -> bool {
        if media_type != PNG {
            return false;
        }
        // At the top left, selected, to be moved where it goes.
        match Image::from_png(bytes, (0.0, 0.0), self.scale) {
            Ok(image) => {
                let index = self.drawing.add_image(image);
                self.mode = Mode::Select;
                self.selecting.select(&self.drawing, vec![index]);
                true
            }
            Err(error) => {
                eprintln!("telier-draw: cannot paste the image: {error}");
                false
            }
        }
    }

    fn control(&mut self, name: &str) -> bool {
        match name {
            "copy" => {
                let copying = self.copying();
                self.to_host.extend(copying);
                false
            }
            "paste" => {
                self.to_host.push(Self::pasting());
                false
            }
            _ => false,
        }
    }

    fn gives(&self) -> Vec<&'static str> {
        vec![PNG]
    }

    /// The selection, or else all that is drawn, as a PNG.
    fn give(&mut self, media_type: &str) -> Option<Vec<u8>> {
        let palette = self.palette.filter(|_| media_type == PNG)?;
        let bounds = match &self.selecting.selection {
            Some(selection) => selection.bounds,
            None => self.drawing.bounds(picture::MARGIN)?,
        };
        picture::png(&self.drawing, bounds, self.scale, palette.foreground, palette.background)
    }

    fn requests(&mut self) -> Vec<ToHost> {
        std::mem::take(&mut self.to_host)
    }

    fn restore(&mut self, state: &str) {
        if let Some((drawing, id)) = keeping::restored(state) {
            self.kept = Some((Some(state.to_string()), drawing.changes()));
            (self.drawing, self.id) = (drawing, id);
        }
    }

    /// The drawing, kept again only when it changed and no stroke is being
    /// drawn, so that drawing does not write it at each step.
    fn state(&mut self) -> Option<String> {
        let changes = self.drawing.changes();
        let is_due = self.kept.as_ref().is_none_or(|(_, kept_at)| *kept_at != changes);
        if is_due && !self.drawing.pen_is_down() {
            self.kept = Some((keeping::state(&self.drawing, &self.id), changes));
        }
        self.kept.as_ref().and_then(|(state, _)| state.clone())
    }

    fn pointer_shape(&self) -> Option<String> {
        let shape = match self.pointer {
            Some(point) if self.mode == Mode::Select && self.selecting.is_over(point) => "move",
            Some(_) => "crosshair",
            None => "default",
        };
        Some(shape.into())
    }

    fn draw(&mut self, canvas: &mut Canvas, context: &DrawContext) {
        let palette = context.palette;
        self.palette = Some(*palette);
        canvas.fill(palette.background);
        let origin = (0.0, self.top() as f32);
        self.drawing.paint(canvas, context.scale, origin, palette.foreground);
        self.selecting.paint(canvas, context.scale, origin, palette.accent);
        self.toolbar().draw(canvas, context, self.hovered, |tool| self.look(tool));
    }
}

fn main() -> anyhow::Result<()> {
    panel_toolkit::run(&mut DrawPanel {
        drawing: Drawing::default(),
        scale: 1.0,
        mode: Mode::Pen,
        selecting: Selecting::default(),
        hovered: None,
        pointer: None,
        palette: None,
        to_host: Vec::new(),
        id: keeping::new_id(),
        kept: None,
    })
}
