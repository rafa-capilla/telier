//! What the page asks (`alert`, `confirm`, `prompt`…), answered with keys.

use super::Web;
use panel_protocol::{Copied, ToHost};
use panel_toolkit::{Bus, Clipboard, KeyInput};
use web_engine_protocol::ToEngine;
use web_toolbar::field::{Field, Outcome};

impl Web {
    /// The text of the answer, while the page in front asks for one.
    pub(super) fn follow_prompt(&mut self) {
        let asked = {
            let view = self.view();
            let front = view.front();
            let dialog = front.dialog.as_ref().filter(|dialog| dialog.is_prompt);
            dialog.map(|dialog| (front.id, dialog.proposed.clone()))
        };
        self.prompt = match (asked, self.prompt.take()) {
            (Some((id, _)), Some((tab, field))) if tab == id => Some((tab, field)),
            (Some((id, proposed)), _) => Some((id, Field::selecting(&proposed))),
            (None, _) => None,
        };
    }

    /// Answers the page's question. Returns whether there was one.
    pub(super) fn answer_dialog(&mut self, key: &KeyInput, bus: &mut Bus) -> bool {
        self.follow_prompt();
        let is_question = match &self.view().front().dialog {
            Some(dialog) => dialog.is_question,
            None => return false,
        };
        let accepted = match (key.key.as_deref(), &mut self.prompt) {
            (Some("Enter"), _) => true,
            (Some("Escape"), _) => !is_question,
            (_, Some((_, field))) => {
                match field.key(key) {
                    Outcome::Paste => bus.ask(&ToHost::ClipboardGet { which: Clipboard::Clipboard, types: vec![] }),
                    Outcome::Copy(text) if !text.is_empty() => {
                        bus.ask(&ToHost::ClipboardSet { content: Copied::Text { text }, which: Clipboard::Clipboard });
                    }
                    _ => {}
                }
                return true;
            }
            _ => return true,
        };
        let text = self.prompt.take().map(|(_, field)| field.text()).unwrap_or_default();
        if let Some(current) = self.current() {
            current.send(ToEngine::Answer { page: current.page, accepted, text });
        }
        self.view().front_mut().dialog = None;
        true
    }
}
