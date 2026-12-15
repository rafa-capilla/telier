//! The pointer on the text panel: the scroll bar, the buttons of the notice
//! of a change on disk, and placing the cursor and selecting in the text.

use crate::Text;
use panel_protocol::ToHost;
use panel_toolkit::{Bus, Clipboard, MouseAction, MouseButton, MouseInput};
use std::time::{Duration, Instant};
use text_core::editing::Position;
use text_core::layout::Layout;

/// Two presses closer in time than this, at the same place, select a word.
const DOUBLE_PRESS: Duration = Duration::from_millis(400);

impl Text {
    /// Does what `input` does. Returns true if a redraw is needed.
    pub fn pointer(&mut self, input: &MouseInput, bus: &mut Bus) -> bool {
        if let Some(first) = self.scroll_bar.pointer(input.x, input.y, input.holds_left()) {
            if self.formatted {
                self.formatted_view.top = first;
                return true;
            }
            self.top = first;
            self.follow_cursor = false;
            self.pointer_off_text = true;
            return true;
        }
        let on_button =
            self.disk_buttons.iter().find(|(_, area)| inside(*area, input.x, input.y)).map(|(choice, _)| *choice);
        let off_text = on_button.is_some() || f64::from(self.view.top) > input.y;
        let shape_changed = std::mem::replace(&mut self.pointer_off_text, off_text) != off_text;
        if self.formatted {
            return shape_changed;
        }
        let left = input.button == Some(MouseButton::Left);
        match input.action {
            MouseAction::Press if left => {
                if let Some(choice) = on_button {
                    self.choose(choice);
                    return true;
                }
                let position = self.position_at(input.x, input.y);
                let now = Instant::now();
                let again = self.last_press.is_some_and(|(when, at)| at == position && now - when < DOUBLE_PRESS);
                if again {
                    self.editor.select_word(position);
                    self.last_press = None;
                } else {
                    self.editor.place(position, input.shift);
                    self.last_press = Some((now, position));
                }
                self.selecting = !again;
                self.follow_cursor = true;
                true
            }
            MouseAction::Move if left && self.selecting => {
                let position = self.position_at(input.x, input.y);
                self.editor.place(position, true);
                self.follow_cursor = true;
                true
            }
            MouseAction::Release if left => {
                self.selecting = false;
                self.copy(Clipboard::Primary, bus);
                shape_changed
            }
            MouseAction::Press if input.button == Some(MouseButton::Middle) && self.editable() => {
                let position = self.position_at(input.x, input.y);
                self.editor.place(position, false);
                bus.ask(&ToHost::ClipboardGet { which: Clipboard::Primary, types: vec![] });
                true
            }
            _ => shape_changed,
        }
    }

    /// The place in the text at `(x, y)` in the panel: above or below the
    /// text, the row past its edge.
    fn position_at(&self, x: f64, y: f64) -> Position {
        let view = self.view;
        let layout = Layout::new(self.editor.lines(), view.columns);
        let row = ((y - f64::from(view.top)) / f64::from(view.line_height.max(1))).floor() as isize;
        let column = ((x - f64::from(view.left)) / f64::from(view.advance.max(1.0))).round().max(0.0) as usize;
        layout.position_at(self.editor.lines(), self.top.saturating_add_signed(row), column)
    }
}

fn inside((left, top, width, height): (i32, i32, i32, i32), x: f64, y: f64) -> bool {
    x >= f64::from(left) && x < f64::from(left + width) && y >= f64::from(top) && y < f64::from(top + height)
}
