//! A question the window asks over everything, in its middle: a title, a
//! line on what it means, and buttons in a row, the last one chosen; until
//! one is pressed nothing else takes the pointer or the keys. From the
//! keyboard, Tab and the arrows choose, Enter or Space press the chosen
//! one and Escape is the first, which does nothing.
//! Pure: what it asks, the button chosen, the keys and where its parts go.

use crate::commands::Command;
use workbench::geometry::Rect;

/// A button of an alert: what pressing it does, nothing for the one that
/// cancels.
#[derive(Clone, Debug, PartialEq)]
pub struct AlertButton {
    pub label: String,
    pub action: Option<Command>,
}

impl AlertButton {
    pub fn cancel() -> Self {
        Self { label: "Cancel".into(), action: None }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Alert {
    pub title: String,
    pub detail: String,
    /// The first cancels.
    pub buttons: Vec<AlertButton>,
    pub chosen: usize,
}

/// A key the alert takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertKey {
    Previous,
    Next,
    Press,
    Cancel,
}

/// What a key or a click does to the alert.
#[derive(Clone, Debug, PartialEq)]
pub enum AlertAnswer {
    /// It stays, maybe with another button chosen.
    Stays,
    /// It closes, and does this, if anything.
    Closes(Option<Command>),
}

impl Alert {
    /// An alert with a button to cancel before `buttons`, the last chosen.
    pub fn new(title: String, detail: String, buttons: Vec<AlertButton>) -> Self {
        let buttons: Vec<AlertButton> = std::iter::once(AlertButton::cancel()).chain(buttons).collect();
        Self { title, detail, chosen: buttons.len() - 1, buttons }
    }

    pub fn press(&mut self, key: AlertKey) -> AlertAnswer {
        let count = self.buttons.len();
        match key {
            AlertKey::Previous => self.chosen = (self.chosen + count - 1) % count,
            AlertKey::Next => self.chosen = (self.chosen + 1) % count,
            AlertKey::Press => return self.click(self.chosen),
            AlertKey::Cancel => return AlertAnswer::Closes(None),
        }
        AlertAnswer::Stays
    }

    /// Pressing the button at `index`.
    pub fn click(&self, index: usize) -> AlertAnswer {
        AlertAnswer::Closes(self.buttons.get(index).and_then(|button| button.action.clone()))
    }
}

/// Where the parts of an alert go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlertPlace {
    pub rect: Rect,
    pub title: Rect,
    pub detail: Rect,
    pub buttons: Vec<Rect>,
}

/// The parts of an alert of `count` buttons in the middle of `area`, by a
/// row of `row_height`: as wide as `width` if it fits, the buttons at the
/// right, of `button_width` each.
pub fn place(area: Rect, count: usize, row_height: u32, width: u32, button_width: u32) -> AlertPlace {
    let padding = row_height * 3 / 4;
    let gap = row_height / 3;
    let width = width.min(area.width);
    let height = (padding * 3 + row_height * 3).min(area.height);
    let rect = Rect { x: area.x + (area.width - width) / 2, y: area.y + (area.height - height) / 2, width, height };
    let inner = width.saturating_sub(2 * padding);
    let title = Rect { x: rect.x + padding, y: rect.y + padding, width: inner, height: row_height };
    let detail = Rect { y: title.bottom(), ..title };
    let button_width =
        button_width.min(inner.saturating_sub(gap * count.saturating_sub(1) as u32) / count.max(1) as u32);
    let row_width = button_width * count as u32 + gap * count.saturating_sub(1) as u32;
    let top = rect.bottom().saturating_sub(padding + row_height);
    let buttons = (0..count as u32)
        .map(|index| Rect {
            x: rect.x + padding + inner.saturating_sub(row_width) + index * (button_width + gap),
            y: top,
            width: button_width,
            height: row_height,
        })
        .collect();
    AlertPlace { rect, title, detail, buttons }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::WindowCommand;

    fn quitting() -> Alert {
        let quit = AlertButton { label: "Quit anyway".into(), action: Some(WindowCommand::Minimize.into()) };
        Alert::new("Quit telier?".into(), "htop is running".into(), vec![quit])
    }

    #[test]
    fn the_last_is_chosen_and_escape_cancels() {
        let mut alert = quitting();
        assert_eq!(alert.buttons[0], AlertButton::cancel());
        assert_eq!(alert.chosen, 1);
        assert_eq!(alert.press(AlertKey::Cancel), AlertAnswer::Closes(None));
        assert_eq!(alert.press(AlertKey::Press), AlertAnswer::Closes(Some(WindowCommand::Minimize.into())));
    }

    #[test]
    fn the_keys_go_round_the_buttons() {
        let mut alert = quitting();
        assert_eq!(alert.press(AlertKey::Next), AlertAnswer::Stays);
        assert_eq!(alert.chosen, 0);
        assert_eq!(alert.press(AlertKey::Previous), AlertAnswer::Stays);
        assert_eq!(alert.chosen, 1);
        alert.press(AlertKey::Previous);
        assert_eq!(alert.press(AlertKey::Press), AlertAnswer::Closes(None));
    }

    #[test]
    fn it_goes_in_the_middle_with_the_buttons_at_the_right() {
        let area = Rect { x: 0, y: 0, width: 1000, height: 600 };
        let place = place(area, 2, 32, 400, 120);
        assert_eq!(place.rect, Rect { x: 300, y: 216, width: 400, height: 168 });
        assert_eq!(place.title, Rect { x: 324, y: 240, width: 352, height: 32 });
        assert_eq!(place.detail.y, 272);
        let last = place.buttons[1];
        assert_eq!((last.right(), last.bottom(), last.width), (676, 360, 120));
        assert_eq!(place.buttons[0].right() + 10, last.x);
    }

    #[test]
    fn in_a_narrow_window_it_narrows() {
        let place = place(Rect { x: 0, y: 0, width: 200, height: 100 }, 3, 32, 400, 120);
        assert_eq!(place.rect.width, 200);
        assert!(place.buttons.iter().all(|button| button.x >= 24 && button.right() <= 176));
    }
}
