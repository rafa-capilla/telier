//! Input methods (what writes what has no key): offered to the pane with the
//! focus while it says that it writes text, and what they compose and write,
//! given to it. Without that, the keys are only keys.

use super::App;
use crate::window_chrome::ShownPane;
use panel_protocol::{TextArea, ToPanel};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::Ime;
use winit::window::Window;
use workbench::open::PaneKey;

impl App {
    /// Allows them in each window, or not, by the pane that has its keys.
    pub(super) fn offer_input_method(&self) {
        let front = self.pane_with_the_keys();
        let pane = front.and_then(|key| self.chrome.panes.iter().find(|pane| pane.key == key));
        if let Some(window) = &self.window {
            offer(window, pane.zip(front.and_then(|key| self.text_areas.get(&key))));
        }
        for separate in &self.separate_windows {
            let slot = separate.slot();
            offer(&separate.window, self.text_areas.get(&separate.key).map(|area| (&slot, area)));
        }
    }

    /// What one does, for pane `key`.
    pub(super) fn input_method_event(&mut self, event: Ime, key: PaneKey) {
        let message = match event {
            Ime::Preedit(text, cursor) => {
                let caret = caret_of(&text, cursor);
                ToPanel::Compose { text, caret }
            }
            Ime::Commit(text) => ToPanel::Commit { text },
            Ime::Disabled => ToPanel::Compose { text: String::new(), caret: 0 },
            Ime::Enabled => return,
        };
        self.panels.send_to(key, &message);
    }
}

fn offer(window: &Window, place: Option<(&ShownPane, &TextArea)>) {
    window.set_ime_allowed(place.is_some());
    if let Some((pane, area)) = place {
        let (x, y) = (f64::from(pane.rect.x), pane.content_top());
        let corner = PhysicalPosition::new(x + f64::from(area.x), y + f64::from(area.y));
        window.set_ime_cursor_area(corner, PhysicalSize::new(area.width, area.height));
    }
}

/// The caret in characters, which winit gives in bytes; at the end, if it
/// does not say.
fn caret_of(text: &str, cursor: Option<(usize, usize)>) -> usize {
    let end = cursor.map_or(text.len(), |(_, end)| end);
    text.char_indices().take_while(|(index, _)| *index < end).count()
}

#[cfg(test)]
mod tests {
    use super::caret_of;

    #[test]
    fn the_caret_in_characters() {
        assert_eq!(caret_of("日本語", Some((3, 6))), 2);
        assert_eq!(caret_of("日本語", None), 3);
        assert_eq!(caret_of("", Some((0, 0))), 0);
    }
}
