//! What is suggested under the address while it is typed: choosing with the
//! keys or the pointer.

use super::{Held, Web};
use panel_toolkit::{KeyInput, MouseAction, MouseButton, MouseInput};
use web_core::visited::Place;

#[derive(Default)]
pub struct Suggestions {
    pub places: Vec<Place>,
    /// The one chosen, if one is.
    pub chosen: Option<usize>,
    /// How tall each is, as of the last draw.
    pub row_height: i32,
}

impl Suggestions {
    /// The one at `y` pixels under the bar.
    fn at(&self, y: f64) -> Option<usize> {
        if y < 0.0 || self.row_height <= 0 {
            return None;
        }
        Some((y / f64::from(self.row_height)) as usize).filter(|index| *index < self.places.len())
    }

    /// Chooses the next one or the one before; past the ends, none.
    fn choose(&mut self, forward: bool) {
        let count = self.places.len();
        self.chosen = match (self.chosen, forward) {
            (None, true) => Some(0),
            (None, false) => count.checked_sub(1),
            (Some(index), true) => Some(index + 1),
            (Some(index), false) => index.checked_sub(1),
        }
        .filter(|index| *index < count);
    }
}

impl Web {
    /// After what is typed changed.
    pub(super) fn suggest(&mut self) {
        let typed = self.typing.as_ref().map(|field| field.text()).unwrap_or_default();
        let places = self.view().visited().suggestions(&typed);
        self.suggestions.places = places;
        self.suggestions.chosen = None;
    }

    /// Those shown: only while an address is typed.
    pub(super) fn suggested(&self) -> &[Place] {
        if self.typing.is_some() {
            &self.suggestions.places
        } else {
            &[]
        }
    }

    /// Stops typing an address.
    pub(super) fn stop_typing(&mut self) {
        (self.typing, self.mistake) = (None, None);
        self.suggestions.places.clear();
        self.suggestions.chosen = None;
    }

    /// The keys that choose a suggestion. Returns whether it was one.
    pub(super) fn suggestion_key(&mut self, key: &KeyInput) -> bool {
        if self.suggested().is_empty() {
            return false;
        }
        match key.key.as_deref() {
            Some("ArrowDown") => self.suggestions.choose(true),
            Some("ArrowUp") => self.suggestions.choose(false),
            Some("Enter") => match self.suggestions.chosen {
                Some(index) => self.open_suggestion(index),
                None => return false,
            },
            _ => return false,
        }
        true
    }

    fn open_suggestion(&mut self, index: usize) {
        if let Some(url) = self.suggestions.places.get(index).map(|place| place.url.clone()) {
            self.open(&url);
        }
    }

    /// The pointer on the suggestions, or held since it was. Returns
    /// whether it was theirs.
    pub(super) fn mouse_on_suggestions(&mut self, mouse: &MouseInput) -> bool {
        let top = f64::from(self.bar.bottom());
        let under = match self.suggested().is_empty() {
            true => None,
            false => self.suggestions.at(mouse.y - top),
        };
        let is_theirs = match self.held {
            Some(held) => matches!(held, Held::Suggestion(_)),
            None => under.is_some(),
        };
        if !is_theirs {
            return false;
        }
        match mouse.action {
            MouseAction::Move => self.suggestions.chosen = under,
            MouseAction::Press => {
                let pressed = under.filter(|_| mouse.button == Some(MouseButton::Left));
                self.held = Some(Held::Suggestion(pressed));
            }
            MouseAction::Release => {
                if let Some(Held::Suggestion(Some(pressed))) = self.held.take() {
                    if under == Some(pressed) {
                        self.open_suggestion(pressed);
                    }
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn three() -> Suggestions {
        let place = Place { url: "https://a.b/".into(), title: String::new(), visits: 1 };
        Suggestions { places: vec![place; 3], chosen: None, row_height: 20 }
    }

    #[test]
    fn choosing_goes_around_through_none() {
        let mut suggestions = three();
        let mut seen = Vec::new();
        for _ in 0..4 {
            suggestions.choose(true);
            seen.push(suggestions.chosen);
        }
        assert_eq!(seen, [Some(0), Some(1), Some(2), None]);
        suggestions.choose(false);
        assert_eq!(suggestions.chosen, Some(2));
        let mut none = Suggestions::default();
        none.choose(false);
        assert_eq!(none.chosen, None);
    }

    #[test]
    fn the_one_at_a_point() {
        let suggestions = three();
        assert_eq!([suggestions.at(-1.0), suggestions.at(0.0)], [None, Some(0)]);
        assert_eq!([suggestions.at(59.9), suggestions.at(60.0)], [Some(2), None]);
        assert_eq!(Suggestions::default().at(0.0), None);
    }
}
