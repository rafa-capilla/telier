//! What is seen of the drawing: how near (`zoom`) and from which point
//! (`corner`), within the whole of it, which is what a pane at scale 1
//! shows from the drawing's corner and all that is drawn beyond. The
//! scroll bars move the view over that whole.

use crate::drawing::{union, Bounds};
use pixel_canvas::{Point, ScrollBar};
use serde::{Deserialize, Serialize};

/// The steps of zooming in and out.
const ZOOMS: [f32; 9] = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0];

/// How thick the scroll bars are, in pixels at scale 1.
const BAR: f32 = 10.0;

/// The pane's room for the drawing: its corner and size in pixels of the
/// pane, at `scale`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub scale: f32,
}

impl Room {
    /// What a pane at scale 1 shows from the drawing's corner, in pixels
    /// at scale 1.
    pub fn home(&self) -> Bounds {
        (0.0, 0.0, self.width / self.scale, self.height / self.scale)
    }
}

/// The whole drawing: `home` and what is drawn, `drawn`.
pub fn whole(home: Bounds, drawn: Option<Bounds>) -> Bounds {
    drawn.map_or(home, |drawn| union(home, drawn))
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct View {
    /// Pixels seen for each one of the drawing at scale 1.
    pub zoom: f32,
    /// The point of the drawing at the top left of what is seen.
    pub corner: Point,
}

impl Default for View {
    fn default() -> Self {
        Self { zoom: 1.0, corner: (0.0, 0.0) }
    }
}

impl View {
    /// Pixels of the pane for each one of the drawing.
    pub fn factor(&self, room: &Room) -> f32 {
        room.scale * self.zoom
    }

    /// Where the drawing's corner is, in pixels of the pane.
    pub fn origin(&self, room: &Room) -> Point {
        let factor = self.factor(room);
        (room.left - self.corner.0 * factor, room.top - self.corner.1 * factor)
    }

    /// The point of the drawing at `(x, y)`, in pixels of the pane.
    pub fn point_at(&self, room: &Room, x: f32, y: f32) -> Point {
        let (origin, factor) = (self.origin(room), self.factor(room));
        ((x - origin.0) / factor, (y - origin.1) / factor)
    }

    /// What is seen of the drawing.
    pub fn seen(&self, room: &Room) -> Bounds {
        let factor = self.factor(room);
        let (left, top) = self.corner;
        (left, top, left + room.width / factor, top + room.height / factor)
    }

    /// The step of zoom nearer, or further if not `inwards`, if there is one.
    fn next_zoom(&self, inwards: bool) -> Option<f32> {
        match inwards {
            true => ZOOMS.iter().copied().find(|zoom| *zoom > self.zoom + 0.001),
            false => ZOOMS.iter().rev().copied().find(|zoom| *zoom < self.zoom - 0.001),
        }
    }

    pub fn can_zoom(&self, inwards: bool) -> bool {
        self.next_zoom(inwards).is_some()
    }

    /// Zooms a step in, or out if not `inwards`, with the middle of what is
    /// seen where it was; whether it could.
    pub fn zoom(&mut self, inwards: bool, room: &Room) -> bool {
        let Some(zoom) = self.next_zoom(inwards) else { return false };
        let (left, top, right, bottom) = self.seen(room);
        let middle = ((left + right) / 2.0, (top + bottom) / 2.0);
        self.zoom = zoom;
        let (half_width, half_height) = (room.width / self.factor(room) / 2.0, room.height / self.factor(room) / 2.0);
        self.corner = (middle.0 - half_width, middle.1 - half_height);
        true
    }

    /// Moves what is seen `right` and `down`, in pixels of the pane.
    pub fn scroll(&mut self, room: &Room, right: f32, down: f32) {
        let factor = self.factor(room);
        self.corner = (self.corner.0 + right / factor, self.corner.1 + down / factor);
    }

    /// Keeps what is seen within `whole`, or at its top left if it is
    /// larger; whether it moved.
    pub fn keep_within(&mut self, whole: Bounds, room: &Room) -> bool {
        let (left, top, right, bottom) = self.seen(room);
        let within = |corner: f32, start: f32, end: f32, length: f32| corner.min(end - length).max(start);
        let corner = (
            within(self.corner.0, whole.0, whole.2, right - left),
            within(self.corner.1, whole.1, whole.3, bottom - top),
        );
        std::mem::replace(&mut self.corner, corner) != corner
    }

    /// The scroll bars over `whole`, vertical and horizontal, in pixels of
    /// the pane, at the right and the bottom of `room`.
    pub fn bars(&self, whole: Bounds, room: &Room) -> [ScrollBar; 2] {
        let (factor, seen) = (self.factor(room), self.seen(room));
        let (left, top, right, bottom) = union(whole, seen);
        let thickness = (BAR * room.scale).round() as i32;
        let (room_left, room_top) = (room.left.round() as i32, room.top.round() as i32);
        let (width, height) = (room.width.round() as i32, room.height.round() as i32);
        let lines = |start: f32, end: f32| ((end - start) * factor).round().max(0.0) as usize;
        let vertical = ScrollBar {
            strip: (room_left + width - thickness, room_top, thickness, height - thickness),
            total: lines(top, bottom),
            visible: height as usize,
            first: lines(top, seen.1),
            horizontal: false,
        };
        let horizontal = ScrollBar {
            strip: (room_left, room_top + height - thickness, width - thickness, thickness),
            total: lines(left, right),
            visible: width as usize,
            first: lines(left, seen.0),
            horizontal: true,
        };
        [vertical, horizontal]
    }

    /// Shows from line `first` of `bar`, one of [`View::bars`].
    pub fn scrolled_to(&mut self, bar: &ScrollBar, first: usize, whole: Bounds, room: &Room) {
        let (left, top, _, _) = union(whole, self.seen(room));
        let at = first as f32 / self.factor(room);
        match bar.horizontal {
            true => self.corner.0 = left + at,
            false => self.corner.1 = top + at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Room = Room { left: 0.0, top: 72.0, width: 1000.0, height: 600.0, scale: 2.0 };

    #[test]
    fn points_are_where_they_are_seen() {
        let view = View { zoom: 2.0, corner: (100.0, 50.0) };
        assert_eq!(view.origin(&ROOM), (-400.0, -128.0));
        assert_eq!(view.point_at(&ROOM, 0.0, 72.0), (100.0, 50.0));
        assert_eq!(view.point_at(&ROOM, 40.0, 112.0), (110.0, 60.0));
        assert_eq!(view.seen(&ROOM), (100.0, 50.0, 350.0, 200.0));
        assert_eq!(ROOM.home(), (0.0, 0.0, 500.0, 300.0));
    }

    #[test]
    fn zooming_keeps_the_middle_and_stops_at_the_ends() {
        let mut view = View::default();
        assert!(view.zoom(true, &ROOM));
        assert_eq!((view.zoom, view.corner), (1.25, (50.0, 30.0)));
        assert!(view.zoom(false, &ROOM) && view.zoom(false, &ROOM));
        assert_eq!(view.zoom, 0.75);
        let mut far = View { zoom: 0.25, ..View::default() };
        assert!(!far.can_zoom(false) && !far.zoom(false, &ROOM) && far.can_zoom(true));
        assert!(!View { zoom: 4.0, ..View::default() }.can_zoom(true));
    }

    #[test]
    fn what_is_seen_stays_within_the_whole() {
        let whole = whole(ROOM.home(), Some((-100.0, 0.0, 400.0, 900.0)));
        assert_eq!(whole, (-100.0, 0.0, 500.0, 900.0));
        let mut view = View { zoom: 1.0, corner: (300.0, -50.0) };
        assert!(view.keep_within(whole, &ROOM));
        assert_eq!(view.corner, (0.0, 0.0));
        view.corner = (-500.0, 800.0);
        view.keep_within(whole, &ROOM);
        assert_eq!(view.corner, (-100.0, 600.0));
        // Further than the whole: at its top left.
        let mut far = View { zoom: 0.25, corner: (50.0, 50.0) };
        far.keep_within(whole, &ROOM);
        assert_eq!(far.corner, (-100.0, 0.0));
    }

    #[test]
    fn the_bars_scroll_over_the_whole() {
        let whole = (-100.0, 0.0, 500.0, 900.0);
        let mut view = View { zoom: 1.0, corner: (0.0, 300.0) };
        let [vertical, horizontal] = view.bars(whole, &ROOM);
        assert_eq!(
            (vertical.strip, vertical.total, vertical.visible, vertical.first),
            ((980, 72, 20, 580), 1800, 600, 600)
        );
        assert_eq!((horizontal.strip, horizontal.total, horizontal.first), ((0, 652, 980, 20), 1200, 200));
        assert!(horizontal.horizontal && !vertical.horizontal);
        view.scrolled_to(&vertical, 1200, whole, &ROOM);
        view.scrolled_to(&horizontal, 0, whole, &ROOM);
        assert_eq!(view.corner, (-100.0, 600.0));
        view.scroll(&ROOM, 20.0, -40.0);
        assert_eq!(view.corner, (-90.0, 580.0));
    }
}
