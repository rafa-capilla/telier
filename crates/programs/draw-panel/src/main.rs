//! Draw panel: draw with the mouse, the pen always in hand. Above
//! the drawing, a bar of tools (pen, select, undo, redo, smooth, clear);
//! in the pane's bar, copying the drawing, or what is selected, as a PNG,
//! and pasting one into it. The drawing is kept with the pane, and comes
//! back as it was.

mod asked;
mod drawing;
mod image;
mod keeping;
mod picture;
mod selection;
mod toolbar;
mod view;

use asked::Asked;
use drawing::{Bounds, Drawing, Item};
use image::Image;
use panel_protocol::{Clipboard, ToHost};
use panel_toolkit::{
    copying, Bus, DrawContext, KeyInput, MouseAction, MouseButton, MouseInput, Palette, PanelApp, ScrollBarPointer,
    ScrollInput,
};
use pixel_canvas::{Canvas, Point};
use selection::Selecting;
use serde_json::{Map, Value};
use toolbar::{Look, Tool, Toolbar};
use view::{Room, View};

const PNG: &str = "image/png";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Pen,
    Select,
}

struct DrawPanel {
    drawing: Drawing,
    /// The pane, in pixels.
    size: (u32, u32),
    scale: f32,
    mode: Mode,
    selecting: Selecting,
    hovered: Option<Tool>,
    /// How near and from where the drawing is seen.
    view: View,
    /// The scroll bars, vertical and horizontal.
    bars: [ScrollBarPointer; 2],
    /// Where the pointer is in the drawing, if it is over it.
    pointer: Option<Point>,
    /// What it paints with, for the picture it copies.
    palette: Option<Palette>,
    /// What it asks of the host, sent after the events that brought it.
    to_host: Vec<ToHost>,
    /// Its name, for the file of what does not fit in its state.
    id: String,
    /// What it keeps, and after how many changes of the drawing and with
    /// which view.
    kept: Option<(Option<String>, u64, View)>,
}

impl DrawPanel {
    fn toolbar(&self) -> Toolbar {
        Toolbar { scale: self.scale }
    }

    /// Where the drawing starts, in pixels of the pane.
    fn top(&self) -> i32 {
        self.toolbar().bottom()
    }

    /// The pane's room for the drawing, below the toolbar.
    fn room(&self) -> Room {
        let top = self.top() as f32;
        let (width, height) = (self.size.0 as f32, (self.size.1 as f32 - top).max(0.0));
        Room { left: 0.0, top, width, height, scale: self.scale }
    }

    /// The whole drawing: what a pane at scale 1 shows from its corner,
    /// and what is drawn beyond, with `margin` around it.
    fn whole(&self, margin: f32) -> Bounds {
        view::whole(self.room().home(), self.drawing.bounds(margin))
    }

    /// Keeps what is seen within the whole drawing; whether it moved.
    fn keep_view(&mut self) -> bool {
        let (whole, room) = (self.whole(picture::MARGIN), self.room());
        self.view.keep_within(whole, &room)
    }

    /// The part `bounds` of the drawing as a PNG, as it is painted.
    fn picture(&self, bounds: Bounds) -> Option<Vec<u8>> {
        let palette = self.palette?;
        picture::png(&self.drawing, bounds, self.scale, palette.foreground, palette.background)
    }

    /// What copying puts on the clipboard: the selection, or else all that
    /// is drawn, as a PNG.
    fn copying(&self) -> Option<ToHost> {
        let bounds = match &self.selecting.selection {
            Some(selection) => selection.bounds,
            None => self.drawing.bounds(picture::MARGIN)?,
        };
        Some(copying(PNG, &self.picture(bounds)?))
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
            Tool::ZoomIn | Tool::ZoomOut => {
                let room = self.room();
                let zoomed = self.view.zoom(tool == Tool::ZoomIn, &room);
                self.keep_view();
                zoomed
            }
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
            Tool::ZoomIn => (false, self.view.can_zoom(true)),
            Tool::ZoomOut => (false, self.view.can_zoom(false)),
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
    fn resize(&mut self, width: u32, height: u32, scale: f32) {
        (self.size, self.scale) = ((width, height), scale);
        self.keep_view();
    }

    /// The wheel scrolls down, or right with Shift.
    fn wheel(&mut self, wheel: &ScrollInput) -> bool {
        let (right, down) = match wheel.shift {
            true => (wheel.right + wheel.down, 0.0),
            false => (wheel.right, wheel.down),
        };
        let before = self.view;
        let room = self.room();
        self.view.scroll(&room, right as f32, down as f32);
        self.keep_view();
        self.view != before
    }

    /// Does what is asked as its tools do, and says what is seen and the
    /// whole drawing.
    fn operate(&mut self, operation: &str, input: &Value) -> Result<(Map<String, Value>, bool), String> {
        let (changed, done) = match asked::read(operation, input)? {
            Asked::Strokes(strokes) if strokes.is_empty() => (false, None),
            Asked::Strokes(strokes) => {
                self.drawing.add(strokes);
                (true, None)
            }
            Asked::Undo(times) => {
                let done = (0..times).take_while(|_| self.undo()).count();
                (done > 0, Some(done))
            }
            Asked::Redo(times) => {
                let done = (0..times).take_while(|_| self.redo()).count();
                (done > 0, Some(done))
            }
            Asked::Clear => (self.use_tool(Tool::Clear), None),
        };
        Ok((asked::result(self.view.seen(&self.room()), self.whole(0.0), done), changed))
    }

    fn mouse(&mut self, mouse: &MouseInput, _bus: &mut Bus) -> bool {
        let holding = mouse.holds_left();
        let scrolled = self.bars.each_mut().map(|bar| bar.pointer(mouse.x, mouse.y, holding));
        if scrolled.iter().any(Option::is_some) {
            let (whole, room) = (self.whole(picture::MARGIN), self.room());
            for (bar, first) in self.bars.iter().zip(scrolled) {
                if let (Some(bar), Some(first)) = (bar.bar(), first) {
                    self.view.scrolled_to(&bar, first, whole, &room);
                }
            }
            self.keep_view();
            self.pointer = None;
            return true;
        }
        let tool = self.toolbar().hit(mouse.x, mouse.y);
        let hovered_before = std::mem::replace(&mut self.hovered, tool);
        let point = self.view.point_at(&self.room(), mouse.x as f32, mouse.y as f32);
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
        // At the top left of what is seen, selected, to be moved where it goes.
        let (left, top, _, _) = self.view.seen(&self.room());
        match Image::from_png(bytes, (left, top), self.scale) {
            Ok(image) => {
                let added = self.drawing.add(vec![Item::Image(image)]);
                self.mode = Mode::Select;
                self.selecting.select(&self.drawing, added.collect());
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

    /// The whole drawing as a PNG: what is seen, and what is drawn beyond.
    fn give(&mut self, media_type: &str) -> Option<Vec<u8>> {
        if media_type != PNG {
            return None;
        }
        self.picture(self.whole(0.0))
    }

    fn requests(&mut self) -> Vec<ToHost> {
        std::mem::take(&mut self.to_host)
    }

    fn restore(&mut self, state: &str) {
        if let Some((drawing, id, view)) = keeping::restored(state) {
            self.kept = Some((Some(state.to_string()), drawing.changes(), view));
            (self.drawing, self.id, self.view) = (drawing, id, view);
        }
    }

    /// The drawing and its view, kept again only when they changed and no
    /// stroke is being drawn, so that drawing does not write it at each step.
    fn state(&mut self) -> Option<String> {
        let changes = self.drawing.changes();
        let is_due = self.kept.as_ref().is_none_or(|(_, kept_at, view)| *kept_at != changes || *view != self.view);
        if is_due && !self.drawing.pen_is_down() {
            self.kept = Some((keeping::state(&self.drawing, &self.id, self.view), changes, self.view));
        }
        self.kept.as_ref().and_then(|(state, _, _)| state.clone())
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
        self.keep_view();
        let room = self.room();
        let (origin, factor) = (self.view.origin(&room), self.view.factor(&room));
        self.drawing.paint(canvas, factor, origin, palette.foreground);
        self.selecting.paint(canvas, factor, origin, palette.accent);
        let bars = self.view.bars(self.whole(picture::MARGIN), &room);
        for (pointer, bar) in self.bars.iter_mut().zip(bars) {
            pointer.paint(canvas, bar, palette);
        }
        let zoom = self.view.zoom;
        self.toolbar().draw(canvas, context, self.hovered, |tool| self.look(tool), |tool| tool.hint(zoom));
    }
}

fn main() -> anyhow::Result<()> {
    panel_toolkit::run(&mut DrawPanel {
        drawing: Drawing::default(),
        size: (0, 0),
        scale: 1.0,
        mode: Mode::Pen,
        selecting: Selecting::default(),
        hovered: None,
        view: View::default(),
        bars: Default::default(),
        pointer: None,
        palette: None,
        to_host: Vec::new(),
        id: keeping::new_id(),
        kept: None,
    })
}
