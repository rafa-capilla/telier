//! A menu over the page: where its rows are, choosing one and painting them.

use crate::bar::Place;
use panel_toolkit::DrawContext;
use pixel_canvas::{centred_baseline, fit_text, Canvas};

const ROW: f32 = 26.0;
const GAP: f32 = 7.0;
const MARGIN: f32 = 12.0;
const TEXT_SIZE: f32 = 14.0;
pub const WIDTH: f32 = 230.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row<Item> {
    pub item: Item,
    pub label: &'static str,
    pub enabled: bool,
    /// The first of its group.
    begins: bool,
    top: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Menu<Item> {
    rows: Vec<Row<Item>>,
    place: Place,
    row_height: i32,
    pub chosen: Option<usize>,
}

impl<Item: Copy> Menu<Item> {
    /// With the `groups`, at a corner of a pane of some size: it moves so
    /// that it fits in it.
    pub fn new(
        groups: &[Vec<(Item, bool)>],
        label: fn(Item) -> &'static str,
        corner: (i32, i32),
        pane: (u32, u32),
        scale: f32,
    ) -> Self {
        let pixels = |units: f32| (units * scale).round() as i32;
        let (row_height, gap) = (pixels(ROW), pixels(GAP));
        let mut rows: Vec<Row<Item>> = Vec::new();
        let mut top = gap / 2;
        for group in groups {
            for (index, (item, enabled)) in group.iter().enumerate() {
                let begins = index == 0 && !rows.is_empty();
                top += if begins { gap } else { 0 };
                rows.push(Row { item: *item, label: label(*item), enabled: *enabled, begins, top });
                top += row_height;
            }
        }
        let (width, height) = (pixels(WIDTH), top + gap / 2);
        let x = corner.0.min(pane.0 as i32 - width).max(0);
        let y = corner.1.min(pane.1 as i32 - height).max(0);
        Self { rows, place: Place { x, y, width, height }, row_height, chosen: None }
    }

    /// Whether a point is on it.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        let place = self.place;
        let inside =
            |value: f64, start: i32, length: i32| value >= f64::from(start) && value < f64::from(start + length);
        inside(x, place.x, place.width) && inside(y, place.y, place.height)
    }

    /// Chooses the row under a point, if it can be.
    pub fn point(&mut self, x: f64, y: f64) {
        let below = y - f64::from(self.place.y);
        let is_there = |row: &Row<Item>| below >= f64::from(row.top) && below < f64::from(row.top + self.row_height);
        let under = self.rows.iter().position(|row| row.enabled && is_there(row));
        self.chosen = under.filter(|_| self.contains(x, y));
    }

    /// Chooses the next row that can be, or the one before, going around.
    pub fn step(&mut self, forward: bool) {
        let count = self.rows.len();
        let start = match (self.chosen, forward) {
            (Some(index), _) => index,
            (None, true) => count.saturating_sub(1),
            (None, false) => 0,
        };
        let order = (1..=count).map(|step| if forward { start + step } else { start + count - step } % count);
        self.chosen = order.into_iter().find(|index| self.rows[*index].enabled);
    }

    pub fn item(&self) -> Option<Item> {
        self.chosen.and_then(|index| self.rows.get(index)).map(|row| row.item)
    }

    pub fn draw(&self, canvas: &mut Canvas, context: &DrawContext) {
        let palette = context.palette;
        let pixels = |units: f32| (units * context.scale).round() as i32;
        let (size, margin, line) = ((TEXT_SIZE * context.scale).round(), pixels(MARGIN), pixels(1.0).max(1));
        let Place { x, y, width, height } = self.place;
        canvas.rect(x, y, width, height, palette.line);
        canvas.rect(x + line, y + line, width - 2 * line, height - 2 * line, palette.surface);
        for (index, row) in self.rows.iter().enumerate() {
            let top = y + row.top;
            if row.begins {
                canvas.rect(x + margin, top - pixels(GAP) / 2, width - 2 * margin, line, palette.line);
            }
            if self.chosen == Some(index) {
                canvas.rect(x + line, top, width - 2 * line, self.row_height, palette.selected);
            }
            let color = if row.enabled { palette.foreground } else { palette.dim };
            let baseline = top + centred_baseline(context.font, size, self.row_height);
            let shown = fit_text(context.font, size, row.label, width - 2 * margin);
            canvas.text(context.font, size, x + margin, baseline, color, &shown);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu(corner: (i32, i32)) -> Menu<u8> {
        Menu::new(&[vec![(1, true), (2, false)], vec![(3, true)]], |_| "a", corner, (400, 300), 1.0)
    }

    #[test]
    fn the_row_under_the_pointer() {
        let mut menu = menu((10, 20));
        let mut at = |y: f64| {
            menu.point(50.0, y);
            menu.item()
        };
        // Margin of 3; rows of 26, and 7 between the groups.
        assert_eq!([at(22.0), at(23.0), at(48.0), at(49.0)], [None, Some(1), Some(1), None]);
        assert_eq!([at(76.0), at(82.0), at(108.0)], [None, Some(3), None]);
        menu.point(5.0, 30.0);
        assert_eq!(menu.item(), None);
    }

    #[test]
    fn it_fits_in_the_pane() {
        assert_eq!((menu((390, 290)).place.x, menu((390, 290)).place.y), (170, 209));
        let small = Menu::new(&[vec![(1, true)]], |_| "a", (5, 5), (50, 10), 1.0);
        assert_eq!((small.place.x, small.place.y), (0, 0));
    }

    #[test]
    fn choosing_with_the_keys() {
        let mut menu = menu((0, 0));
        let mut step = |forward: bool| {
            menu.step(forward);
            menu.item()
        };
        assert_eq!([step(true), step(true), step(true), step(false)], [Some(1), Some(3), Some(1), Some(3)]);
        let mut none = Menu::new(&[vec![(1, false)]], |_| "a", (0, 0), (50, 50), 1.0);
        none.step(true);
        assert_eq!(none.item(), None);
        let mut empty = Menu::<u8>::new(&[], |_| "a", (0, 0), (50, 50), 1.0);
        empty.step(false);
        assert_eq!(empty.item(), None);
    }
}
