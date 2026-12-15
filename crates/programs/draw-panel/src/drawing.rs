//! The drawing: strokes of the pen and pasted images, in the order they
//! were made, kept in pixels at scale 1 from the top left of where it is
//! drawn, so that a change of scale or of what is above leaves them where
//! they were. What it was before each change is kept, to undo it.

use crate::image::Image;
use pixel_canvas::{Canvas, Point};
use std::sync::Arc;

/// How wide the pen draws, in pixels at scale 1.
pub const PEN_WIDTH: f32 = 3.0;

/// How much of the way to the pointer the pen goes at each step when it
/// smooths: less, steadier and further behind.
const FOLLOW: f32 = 0.3;

/// How many changes can be undone.
const UNDO_LIMIT: usize = 200;

/// A box in the drawing: left, top, right and bottom.
pub type Bounds = (f32, f32, f32, f32);

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Stroke(Vec<Point>),
    Image(Image),
}

/// The items, shared between the drawing and what it was before, so that
/// remembering it copies no strokes.
type Items = Vec<Arc<Item>>;

#[derive(Debug, Default)]
pub struct Drawing {
    items: Items,
    /// What it was before each change, the last the latest.
    before: Vec<Items>,
    /// What undoing took away, to do it again.
    undone: Vec<Items>,
    /// Whether the pen is down, adding to the last stroke.
    pen_down: bool,
    /// Whether the pen follows the pointer slowly, so that a shaking hand
    /// draws a steady line.
    pub smooths: bool,
    /// How many times it changed, to know when to keep it again.
    changes: u64,
}

impl Drawing {
    /// Keeps what it is now, before it changes.
    fn remember(&mut self) {
        self.changes += 1;
        self.before.push(self.items.clone());
        if self.before.len() > UNDO_LIMIT {
            self.before.remove(0);
        }
        self.undone.clear();
    }

    /// The pen goes down at `point`, starting a stroke.
    pub fn press(&mut self, point: Point) {
        self.remember();
        self.items.push(Arc::new(Item::Stroke(vec![point])));
        self.pen_down = true;
    }

    /// The pen moves towards `point`; whether the drawing changed.
    pub fn drag(&mut self, point: Point) -> bool {
        let Some(item) = self.items.last_mut().filter(|_| self.pen_down) else { return false };
        let Item::Stroke(stroke) = Arc::make_mut(item) else { return false };
        let last = *stroke.last().expect("a stroke starts with a point");
        let next = match self.smooths {
            true => (last.0 + (point.0 - last.0) * FOLLOW, last.1 + (point.1 - last.1) * FOLLOW),
            false => point,
        };
        if next == last {
            return false;
        }
        stroke.push(next);
        self.changes += 1;
        true
    }

    /// The pen goes up.
    pub fn release(&mut self) {
        self.pen_down = false;
    }

    /// Adds `items` on top, in one change, and lifts the pen; their places
    /// among the items.
    pub fn add(&mut self, items: Vec<Item>) -> std::ops::Range<usize> {
        self.remember();
        self.pen_down = false;
        let first = self.items.len();
        self.items.extend(items.into_iter().map(Arc::new));
        first..self.items.len()
    }

    /// Moves the items at `indexes` by `offset`, remembering first what it was
    /// if this starts a move.
    pub fn shift(&mut self, indexes: &[usize], offset: Point, starts: bool) {
        if starts {
            self.remember();
        }
        self.changes += 1;
        for (_, item) in self.items.iter_mut().enumerate().filter(|(index, _)| indexes.contains(index)) {
            match Arc::make_mut(item) {
                Item::Stroke(points) => {
                    points.iter_mut().for_each(|point| *point = (point.0 + offset.0, point.1 + offset.1))
                }
                Item::Image(image) => image.corner = (image.corner.0 + offset.0, image.corner.1 + offset.1),
            }
        }
    }

    /// The items that something of is inside `bounds`, by their places.
    pub fn touching(&self, bounds: Bounds) -> Vec<usize> {
        let (left, top, right, bottom) = bounds;
        let inside = |&(x, y): &Point| x >= left && x <= right && y >= top && y <= bottom;
        let touches = |item: &Item| match item {
            Item::Stroke(points) => {
                // Along each piece, so that a long one crossing the box counts.
                points.windows(2).any(|ends| (0..=8).any(|step| inside(&along(ends[0], ends[1], step as f32 / 8.0))))
                    || points.iter().any(inside)
            }
            Item::Image(image) => {
                let (x, y) = image.corner;
                x <= right && x + image.size.0 >= left && y <= bottom && y + image.size.1 >= top
            }
        };
        (0..self.items.len()).filter(|&index| touches(&self.items[index])).collect()
    }

    /// The box around the items at `indexes`; none if there are none.
    pub fn bounds_of(&self, indexes: &[usize]) -> Option<Bounds> {
        indexes.iter().filter_map(|&index| self.items.get(index)).map(|item| bounds_of_item(item, 0.0)).reduce(union)
    }

    /// Takes every item away; whether there was any.
    pub fn clear(&mut self) -> bool {
        self.pen_down = false;
        if self.items.is_empty() {
            return false;
        }
        self.remember();
        self.items.clear();
        true
    }

    /// A drawing with `items`, as it was kept.
    pub fn with_items(items: Vec<Item>, smooths: bool) -> Self {
        Self { items: items.into_iter().map(Arc::new).collect(), smooths, ..Self::default() }
    }

    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().map(Arc::as_ref)
    }

    /// How many times it changed so far.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// Whether a stroke is being drawn.
    pub fn pen_is_down(&self) -> bool {
        self.pen_down
    }

    pub fn can_undo(&self) -> bool {
        !self.before.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// Goes back to before the last change; whether there was one.
    pub fn undo(&mut self) -> bool {
        let Some(before) = self.before.pop() else { return false };
        self.pen_down = false;
        self.changes += 1;
        self.undone.push(std::mem::replace(&mut self.items, before));
        true
    }

    /// Makes again the last change undone; whether there was one.
    pub fn redo(&mut self) -> bool {
        let Some(after) = self.undone.pop() else { return false };
        self.pen_down = false;
        self.changes += 1;
        self.before.push(std::mem::replace(&mut self.items, after));
        true
    }

    /// The box around what there is, with `margin` around it; none if
    /// there is nothing.
    pub fn bounds(&self, margin: f32) -> Option<Bounds> {
        self.items.iter().map(|item| bounds_of_item(item, margin)).reduce(union)
    }

    /// Paints the items at `scale`, with the top left of the drawing at
    /// `origin`.
    pub fn paint(&self, canvas: &mut Canvas, scale: f32, origin: Point, ink: u32) {
        let width = PEN_WIDTH * scale;
        for item in &self.items {
            match item.as_ref() {
                Item::Image(image) => image.paint(canvas, scale, origin),
                Item::Stroke(stroke) => {
                    let points: Vec<Point> =
                        stroke.iter().map(|&(x, y)| (origin.0 + x * scale, origin.1 + y * scale)).collect();
                    match points.as_slice() {
                        [single] => canvas.disc(*single, width / 2.0, ink),
                        _ => canvas.stroke(&points, width, ink),
                    }
                }
            }
        }
    }
}

/// The box around `item`, with `margin` around it.
fn bounds_of_item(item: &Item, margin: f32) -> Bounds {
    match item {
        Item::Stroke(stroke) => {
            let reach = PEN_WIDTH / 2.0 + margin;
            let boxes = stroke.iter().map(|&(x, y)| (x - reach, y - reach, x + reach, y + reach));
            boxes.reduce(union).expect("a stroke starts with a point")
        }
        Item::Image(image) => {
            let (x, y) = image.corner;
            (x - margin, y - margin, x + image.size.0 + margin, y + image.size.1 + margin)
        }
    }
}

/// The box around both.
pub fn union(one: Bounds, other: Bounds) -> Bounds {
    (one.0.min(other.0), one.1.min(other.1), one.2.max(other.2), one.3.max(other.3))
}

/// The point `part` of the way from `start` to `end`.
fn along(start: Point, end: Point, part: f32) -> Point {
    (start.0 + (end.0 - start.0) * part, start.1 + (end.1 - start.1) * part)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INK: u32 = 0xffffff;

    fn painted(drawing: &Drawing, scale: f32, origin: Point) -> Vec<u32> {
        let mut pixels = vec![0; 40 * 40];
        drawing.paint(&mut Canvas { pixels: &mut pixels, width: 40, height: 40 }, scale, origin, INK);
        pixels
    }

    fn line(drawing: &mut Drawing, from: Point, to: Point) {
        drawing.press(from);
        drawing.drag(to);
        drawing.release();
    }

    #[test]
    fn a_stroke_paints_along_its_way_and_nowhere_else() {
        let mut drawing = Drawing::default();
        drawing.press((5.0, 10.0));
        assert!(drawing.drag((30.0, 10.0)));
        assert!(!drawing.drag((30.0, 10.0)));
        drawing.release();
        let pixels = painted(&drawing, 1.0, (0.0, 0.0));
        assert!([5, 17, 30].iter().all(|x| pixels[10 * 40 + x] == INK));
        assert_eq!(pixels[30 * 40 + 17], 0);
    }

    #[test]
    fn the_pen_draws_only_while_it_is_down() {
        let mut drawing = Drawing::default();
        assert!(!drawing.drag((3.0, 3.0)));
        drawing.press((3.0, 3.0));
        drawing.release();
        assert!(!drawing.drag((20.0, 20.0)));
        let pixels = painted(&drawing, 1.0, (0.0, 0.0));
        assert_eq!(pixels[3 * 40 + 3], INK);
        assert_eq!(pixels[20 * 40 + 20], 0);
    }

    #[test]
    fn the_scale_and_the_origin_move_the_strokes_with_them() {
        let mut drawing = Drawing::default();
        drawing.press((5.0, 5.0));
        let pixels = painted(&drawing, 2.0, (0.0, 10.0));
        assert_eq!(pixels[20 * 40 + 10], INK);
        assert_eq!(pixels[10 * 40 + 10], 0);
    }

    #[test]
    fn smoothing_takes_the_shake_out_of_a_line() {
        let shaky = [(10.0, 12.0), (15.0, 8.0), (20.0, 12.0), (25.0, 8.0), (30.0, 12.0)];
        let spread = |smooths: bool| {
            let mut drawing = Drawing { smooths, ..Drawing::default() };
            drawing.press((5.0, 10.0));
            shaky.iter().for_each(|&point| _ = drawing.drag(point));
            let (_, top, _, bottom) = drawing.bounds(0.0).unwrap();
            bottom - top - PEN_WIDTH
        };
        assert!(spread(true) < spread(false) / 2.0);
    }

    #[test]
    fn clearing_leaves_nothing_drawn_until_it_is_undone() {
        let mut drawing = Drawing::default();
        assert!(!drawing.clear());
        drawing.press((5.0, 5.0));
        assert_eq!(drawing.bounds(1.0), Some((2.5, 2.5, 7.5, 7.5)));
        assert!(drawing.clear());
        assert_eq!(drawing.bounds(1.0), None);
        assert!(drawing.undo());
        assert_eq!(drawing.bounds(1.0), Some((2.5, 2.5, 7.5, 7.5)));
    }

    #[test]
    fn undo_and_redo_go_back_and_forth_and_a_new_stroke_forgets_what_was_undone() {
        let mut drawing = Drawing::default();
        assert!(!drawing.undo() && !drawing.redo());
        line(&mut drawing, (5.0, 5.0), (10.0, 5.0));
        line(&mut drawing, (5.0, 20.0), (10.0, 20.0));
        assert!(drawing.undo());
        assert_eq!(drawing.bounds(0.0).map(|bounds| bounds.3), Some(6.5));
        assert!(drawing.can_redo());
        assert!(drawing.redo());
        assert_eq!(drawing.bounds(0.0).map(|bounds| bounds.3), Some(21.5));
        drawing.undo();
        line(&mut drawing, (5.0, 30.0), (10.0, 30.0));
        assert!(!drawing.can_redo());
        assert_eq!(drawing.bounds(0.0).map(|bounds| bounds.3), Some(31.5));
    }

    #[test]
    fn what_a_box_touches_is_found_and_moved_in_one_change() {
        let mut drawing = Drawing::default();
        line(&mut drawing, (0.0, 10.0), (100.0, 10.0));
        line(&mut drawing, (0.0, 50.0), (10.0, 50.0));
        // Only the middle of the long line is in the box.
        assert_eq!(drawing.touching((40.0, 0.0, 60.0, 20.0)), [0]);
        assert_eq!(drawing.touching((0.0, 0.0, 20.0, 60.0)), [0, 1]);
        assert_eq!(drawing.bounds_of(&[1]), Some((-1.5, 48.5, 11.5, 51.5)));
        drawing.shift(&[1], (5.0, 0.0), true);
        drawing.shift(&[1], (5.0, 1.0), false);
        assert_eq!(drawing.bounds_of(&[1]), Some((8.5, 49.5, 21.5, 52.5)));
        drawing.undo();
        assert_eq!(drawing.bounds_of(&[1]), Some((-1.5, 48.5, 11.5, 51.5)));
    }

    #[test]
    fn only_so_many_changes_are_undone() {
        let mut drawing = Drawing::default();
        for step in 0..UNDO_LIMIT + 10 {
            drawing.press((step as f32, 0.0));
        }
        let undone = std::iter::from_fn(|| drawing.undo().then_some(())).count();
        assert_eq!(undone, UNDO_LIMIT);
        // The ten first strokes are left, the oldest drawing it remembers.
        assert_eq!(drawing.bounds(0.0).map(|bounds| bounds.2), Some(9.0 + PEN_WIDTH / 2.0));
    }
}
