//! The menu of a project or workspace, under its ⋮: deleting what is saved, which is
//! then asked in a dialog.

use panel_toolkit::{DrawContext, OpenChoice};
use pixel_canvas::Canvas;
use web_toolbar::menu::Menu;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Item {
    Delete,
}

impl Item {
    fn label(self) -> &'static str {
        match self {
            Item::Delete => "Delete…",
        }
    }
}

/// What the pointer did in the menu.
#[derive(Debug, PartialEq, Eq)]
pub enum Chosen {
    Nothing,
    Close,
    Delete(OpenChoice),
}

pub struct RowMenu {
    choice: OpenChoice,
    menu: Menu<Item>,
}

fn menu_at(items: &[Item], corner: (i32, i32), (width, height, scale): (u32, u32, f32)) -> Menu<Item> {
    let group = items.iter().map(|item| (*item, true)).collect();
    Menu::new(&[group], Item::label, corner, (width, height), scale)
}

impl RowMenu {
    /// With its right side and its top at a point.
    pub fn new(choice: OpenChoice, (right, bottom): (i32, i32), slot: (u32, u32, f32)) -> Self {
        let corner = ((right - (web_toolbar::menu::WIDTH * slot.2).round() as i32).max(0), bottom);
        Self { choice, menu: menu_at(&[Item::Delete], corner, slot) }
    }

    pub fn mouse(&mut self, x: f64, y: f64, is_press: bool, is_left: bool) -> Chosen {
        self.menu.point(x, y);
        if !is_press {
            return Chosen::Nothing;
        }
        if !self.menu.contains(x, y) {
            return Chosen::Close;
        }
        match self.menu.item().filter(|_| is_left) {
            None => Chosen::Nothing,
            Some(Item::Delete) => Chosen::Delete(self.choice.clone()),
        }
    }

    pub fn draw(&self, canvas: &mut Canvas, context: &DrawContext) {
        self.menu.draw(canvas, context);
    }
}

/// The ⋮ of a row, around a point.
pub fn draw_dots(canvas: &mut Canvas, x: i32, y: i32, scale: f32, color: u32) {
    let side = (2.0 * scale).round().max(2.0) as i32;
    let step = (5.0 * scale).round() as i32;
    for offset in [-step, 0, step] {
        canvas.rect(x - side / 2, y + offset - side / 2, side, side, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use panel_toolkit::ChoiceKind;

    const SLOT: (u32, u32, f32) = (800, 600, 1.0);

    #[test]
    fn its_row_is_to_delete() {
        let choice = OpenChoice { name: "a".into(), kind: ChoiceKind::Project };
        let mut menu = RowMenu::new(choice.clone(), (600, 100), SLOT);
        assert_eq!(menu.mouse(400.0, 110.0, false, false), Chosen::Nothing);
        assert_eq!(menu.mouse(400.0, 110.0, true, false), Chosen::Nothing);
        assert_eq!(menu.mouse(400.0, 110.0, true, true), Chosen::Delete(choice));
    }

    #[test]
    fn a_click_out_of_it_closes_it() {
        let choice = OpenChoice { name: "a".into(), kind: ChoiceKind::Template };
        let mut menu = RowMenu::new(choice, (600, 100), SLOT);
        assert_eq!(menu.mouse(10.0, 10.0, true, true), Chosen::Close);
    }
}
