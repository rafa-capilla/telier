//! The pointer on the bar: its buttons, and the address being edited.

use super::{Held, Web};
use crate::launching::open_outside;
use panel_toolkit::{MouseAction, MouseButton, MouseInput};
use std::collections::HashMap;

use web_core::address::Address;
use web_engine_protocol::ToEngine;
use web_toolbar::bar::Part;
use web_toolbar::field::Field;

impl Web {
    pub(super) fn edit_address(&mut self) {
        let field = Field::selecting(&self.view().front().url);
        self.stop_typing();
        self.typing = Some(field);
    }

    /// A click on a part of the bar.
    fn press_bar(&mut self, part: Part) {
        match part {
            Part::Back => self.travel(false),
            Part::Forward => self.travel(true),
            Part::Reload => {
                let loading = self.view().front().loading;
                match self.current().filter(|_| loading) {
                    Some(current) => current.send(ToEngine::Stop { page: current.page }),
                    None => self.reload(),
                }
            }
            Part::Outside => {
                let url = self.view().front().url.clone();
                if let Ok(Address::Web(url)) = Address::of_url(&url) {
                    self.mistake = open_outside(&url).err().map(|error| format!("cannot open it outside: {error}"));
                }
            }
            Part::Address => {}
        }
    }

    /// The pointer over the bar, or held since it was.
    pub(super) fn mouse_on_bar(&mut self, mouse: &MouseInput) {
        let part = self.bar.hit(mouse.x, mouse.y);
        match mouse.action {
            MouseAction::Press if mouse.button == Some(MouseButton::Left) => {
                self.held = Some(Held::Bar(part));
                if part == Some(Part::Address) {
                    self.place_caret(mouse);
                }
            }
            MouseAction::Press => {}
            MouseAction::Move => {
                if let (Some(Held::Bar(Some(Part::Address))), Some(field)) = (self.held, &mut self.typing) {
                    let index =
                        self.bar.character_at(mouse.x, field, |character| advance_of(&self.advances.1, character));
                    field.place(index, true);
                }
            }
            MouseAction::Release => {
                if let (Some(Held::Bar(Some(pressed))), true) = (self.held.take(), part.is_some()) {
                    if part == Some(pressed) {
                        self.press_bar(pressed);
                    }
                }
            }
        }
    }

    /// A press on the address: the first one selects it all.
    fn place_caret(&mut self, mouse: &MouseInput) {
        match &mut self.typing {
            Some(field) => {
                let index = self.bar.character_at(mouse.x, field, |character| advance_of(&self.advances.1, character));
                field.place(index, mouse.shift);
            }
            _ => {
                self.edit_address();
                // What is dragged from here does not change the selection.
                self.held = Some(Held::Bar(None));
            }
        }
    }
}

/// How far `character` goes, as last painted; one not painted yet, as a
/// space.
fn advance_of(advances: &HashMap<char, f32>, character: char) -> f32 {
    advances.get(&character).or_else(|| advances.get(&' ')).copied().unwrap_or(0.0)
}
