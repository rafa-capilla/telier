//! Selecting: a box dragged over the drawing selects the items it touches,
//! and the selection is the box around them, which copying takes; dragging
//! inside it moves them.

use crate::drawing::{Bounds, Drawing};
use pixel_canvas::{Canvas, Point};

#[derive(Debug, Clone, PartialEq)]
pub struct Selection {
    /// The box around the items, in pixels at scale 1 of the drawing.
    pub bounds: Bounds,
    /// The items, by their places in the drawing.
    items: Vec<usize>,
}

#[derive(Debug, Default)]
pub struct Selecting {
    pub selection: Option<Selection>,
    /// The box being dragged to select: where it started and where it is.
    band: Option<(Point, Point)>,
    /// Where the pointer was, while the selection moves, and whether it
    /// moved yet.
    moving: Option<(Point, bool)>,
}

fn boxed((from, to): (Point, Point)) -> Bounds {
    (from.0.min(to.0), from.1.min(to.1), from.0.max(to.0), from.1.max(to.1))
}

fn contains((left, top, right, bottom): Bounds, (x, y): Point) -> bool {
    x >= left && x <= right && y >= top && y <= bottom
}

impl Selecting {
    /// Selects the items at `items` of `drawing`.
    pub fn select(&mut self, drawing: &Drawing, items: Vec<usize>) {
        self.selection = drawing.bounds_of(&items).map(|bounds| Selection { bounds, items });
    }

    /// Selects nothing; whether something was.
    pub fn clear(&mut self) -> bool {
        self.band = None;
        self.moving = None;
        self.selection.take().is_some()
    }

    /// Whether `point` is on the selection, where pressing moves it.
    pub fn is_over(&self, point: Point) -> bool {
        self.selection.as_ref().is_some_and(|selection| contains(selection.bounds, point))
    }

    /// The button goes down at `point`: on the selection, it starts moving
    /// it; elsewhere, a new box. Whether something changed.
    pub fn press(&mut self, point: Point) -> bool {
        if self.is_over(point) {
            self.moving = Some((point, false));
            return false;
        }
        self.selection = None;
        self.band = Some((point, point));
        true
    }

    /// The pointer moves to `point` with the button down.
    pub fn drag(&mut self, drawing: &mut Drawing, point: Point) -> bool {
        if let (Some((last, moved)), Some(selection)) = (self.moving, self.selection.as_mut()) {
            let offset = (point.0 - last.0, point.1 - last.1);
            if offset == (0.0, 0.0) {
                return false;
            }
            drawing.shift(&selection.items, offset, !moved);
            let (left, top, right, bottom) = selection.bounds;
            selection.bounds = (left + offset.0, top + offset.1, right + offset.0, bottom + offset.1);
            self.moving = Some((point, true));
            return true;
        }
        match self.band.as_mut() {
            Some(band) => {
                band.1 = point;
                true
            }
            None => false,
        }
    }

    /// The button goes up at `point`: a box selects what it touches.
    pub fn release(&mut self, drawing: &mut Drawing, point: Point) -> bool {
        let moved = self.drag(drawing, point);
        self.moving = None;
        match self.band.take() {
            Some(band) => {
                let items = drawing.touching(boxed(band));
                self.select(drawing, items);
                true
            }
            None => moved,
        }
    }

    /// The box being dragged, or the selection, at `scale`, with the top
    /// left of the drawing at `origin`.
    pub fn paint(&self, canvas: &mut Canvas, scale: f32, origin: Point, color: u32) {
        let Some((left, top, right, bottom)) =
            self.band.map(boxed).or(self.selection.as_ref().map(|selection| selection.bounds))
        else {
            return;
        };
        let place = |value: f32, start: f32| (start + value * scale).round() as i32;
        let (left, right) = (place(left, origin.0), place(right, origin.0));
        let (top, bottom) = (place(top, origin.1), place(bottom, origin.1));
        let line = scale.round().max(1.0) as i32;
        canvas.rect(left, top, right - left, line, color);
        canvas.rect(left, bottom - line, right - left, line, color);
        canvas.rect(left, top, line, bottom - top, color);
        canvas.rect(right - line, top, line, bottom - top, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_a_line() -> Drawing {
        let mut drawing = Drawing::default();
        drawing.press((10.0, 10.0));
        drawing.drag((30.0, 10.0));
        drawing.release();
        drawing
    }

    #[test]
    fn a_box_selects_what_it_touches_and_fits_around_it() {
        let mut drawing = with_a_line();
        let mut selecting = Selecting::default();
        selecting.press((0.0, 0.0));
        selecting.drag(&mut drawing, (15.0, 15.0));
        selecting.release(&mut drawing, (15.0, 15.0));
        assert_eq!(selecting.selection.as_ref().map(|selection| selection.bounds), Some((8.5, 8.5, 31.5, 11.5)));
        selecting.press((50.0, 50.0));
        selecting.release(&mut drawing, (60.0, 60.0));
        assert_eq!(selecting.selection, None);
    }

    #[test]
    fn dragging_the_selection_moves_it_and_what_it_has() {
        let mut drawing = with_a_line();
        let mut selecting = Selecting::default();
        selecting.select(&drawing, vec![0]);
        assert!(!selecting.press((20.0, 10.0)));
        selecting.drag(&mut drawing, (25.0, 30.0));
        selecting.release(&mut drawing, (30.0, 50.0));
        assert_eq!(drawing.bounds_of(&[0]), Some((18.5, 48.5, 41.5, 51.5)));
        assert_eq!(selecting.selection.as_ref().map(|selection| selection.bounds), Some((18.5, 48.5, 41.5, 51.5)));
        // The whole move is one change.
        drawing.undo();
        assert_eq!(drawing.bounds_of(&[0]), Some((8.5, 8.5, 31.5, 11.5)));
    }
}
