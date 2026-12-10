//! Where text is written in the pane, and the input methods there.

use super::Web;
use panel_toolkit::TextArea;
use web_engine_protocol::ToEngine;
use web_toolbar::bar::{Part, Place};

/// How tall a line is where the page does not say.
const LINE: f32 = 20.0;

fn area(place: Place) -> TextArea {
    let length = |pixels: i32| u32::try_from(pixels).unwrap_or_default();
    TextArea { x: place.x, y: place.y, width: length(place.width), height: length(place.height) }
}

impl Web {
    /// Where it is, if text can be written now.
    pub(super) fn written_area(&self) -> Option<TextArea> {
        if self.prompt.is_some() {
            return Some(area(self.prompt_place));
        }
        if self.typing.is_some() {
            return Some(area(self.bar.place(Part::Address)));
        }
        let view = self.view();
        let front = view.front();
        if front.current.is_none() || front.dialog.is_some() || !front.editing {
            return None;
        }
        let bars = self.bar.bottom();
        Some(match front.composing {
            Some((x, y, width, height)) => TextArea { x, y: y + bars, width, height },
            // Until something is composed, where it was pressed last.
            None => {
                let (x, y) = self.pressed;
                TextArea { x, y, width: 1, height: (LINE * self.slot.2) as u32 }
            }
        })
    }

    /// What is being composed: only the page shows it.
    pub(super) fn compose_in_page(&mut self, text: &str, caret: usize) {
        if self.prompt.is_some() || self.typing.is_some() {
            return;
        }
        if let Some(current) = self.current() {
            current.send(ToEngine::Compose { page: current.page, text: text.to_string(), caret });
        }
        if text.is_empty() {
            self.view().front_mut().composing = None;
        }
    }

    /// Writes text wherever it is written now.
    pub(super) fn write(&mut self, text: &str) {
        if let Some((_, field)) = &mut self.prompt {
            field.insert(text);
        } else if let Some(field) = &mut self.typing {
            field.insert(text);
            self.suggest();
        } else if let Some(current) = self.current().filter(|_| self.view().front().dialog.is_none()) {
            current.send(ToEngine::Insert { page: current.page, text: text.to_string() });
        }
    }
}
