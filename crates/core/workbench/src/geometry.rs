//! Rectangles in pixels, the sides of a pane and what dropping a pane on
//! another does.

/// How a split lays out its children.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Side by side, left to right.
    Columns,
    /// One above the other, top to bottom.
    Rows,
}

/// A side of a pane, where another one goes next to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

impl Edge {
    pub const ALL: [Edge; 4] = [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right];

    /// The direction of the split that puts a pane on this side.
    pub fn direction(self) -> Direction {
        match self {
            Edge::Left | Edge::Right => Direction::Columns,
            Edge::Top | Edge::Bottom => Direction::Rows,
        }
    }

    /// The side opposite this one.
    pub fn opposite(self) -> Edge {
        match self {
            Edge::Left => Edge::Right,
            Edge::Right => Edge::Left,
            Edge::Top => Edge::Bottom,
            Edge::Bottom => Edge::Top,
        }
    }

    /// Whether a pane on this side goes after the other one.
    pub fn goes_after(self) -> bool {
        matches!(self, Edge::Right | Edge::Bottom)
    }
}

/// What dropping a pane on another does: swap them, put it on an edge with
/// half of the other, or frame it on an edge (over the other, a run of its
/// row, or the whole row), taking its own share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropPlace {
    Swap,
    Beside(Edge),
    /// On the frame along an edge.
    Framed(Edge),
    /// On the half-disc hanging from the middle of a frame.
    FramedRow(Edge),
}

/// A rectangle in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn right(&self) -> u32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> u32 {
        self.y + self.height
    }

    /// How long it is along `direction`: its width for columns, its
    /// height for rows.
    pub fn length_along(&self, direction: Direction) -> u32 {
        match direction {
            Direction::Columns => self.width,
            Direction::Rows => self.height,
        }
    }

    /// The smallest rectangle holding this one and `other`.
    pub fn union(self, other: Rect) -> Rect {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let (right, bottom) = (self.right().max(other.right()), self.bottom().max(other.bottom()));
        Rect { x, y, width: right - x, height: bottom - y }
    }

    /// This rectangle with `margin` taken off each side, as far as it has.
    pub fn inset(self, margin: u32) -> Rect {
        let (across, down) = (margin.min(self.width / 2), margin.min(self.height / 2));
        Rect { x: self.x + across, y: self.y + down, width: self.width - 2 * across, height: self.height - 2 * down }
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        self.contains_within(x, y, 0.0)
    }

    /// Whether `(x, y)` is in this rectangle grown by `margin` on each side.
    pub fn contains_within(&self, x: f64, y: f64, margin: f64) -> bool {
        x >= self.x as f64 - margin
            && x < self.right() as f64 + margin
            && y >= self.y as f64 - margin
            && y < self.bottom() as f64 + margin
    }

    /// Where `(x, y)` is across this rectangle, from 0 to 1 each way.
    fn fraction_at(&self, x: f64, y: f64) -> (f64, f64) {
        ((x - self.x as f64) / self.width.max(1) as f64, (y - self.y as f64) / self.height.max(1) as f64)
    }

    /// The edge of this rectangle closest to `(x, y)`, as a share of its
    /// size, so that it does not depend on its shape.
    pub fn nearest_edge(&self, x: f64, y: f64) -> Edge {
        let (across, down) = self.fraction_at(x, y);
        [(across, Edge::Left), (1.0 - across, Edge::Right), (down, Edge::Top), (1.0 - down, Edge::Bottom)]
            .into_iter()
            .min_by(|first, second| first.0.total_cmp(&second.0))
            .map_or(Edge::Right, |(_, edge)| edge)
    }

    /// How deep the frame along `edge` is: `band` pixels, or less in a
    /// small pane, so that its halves are still easy to reach.
    pub fn frame_depth(&self, edge: Edge, band: f64) -> f64 {
        band.min(self.length_along(edge.direction()) as f64 / 4.0)
    }

    /// The half-disc hanging from the middle of the frame along `edge`:
    /// its centre and its radius.
    pub fn frame_knob(&self, edge: Edge, band: f64) -> ((f64, f64), f64) {
        let depth = self.frame_depth(edge, band);
        let (middle_x, middle_y) = (self.x as f64 + self.width as f64 / 2.0, self.y as f64 + self.height as f64 / 2.0);
        let centre = match edge {
            Edge::Top => (middle_x, self.y as f64 + depth),
            Edge::Bottom => (middle_x, self.bottom() as f64 - depth),
            Edge::Left => (self.x as f64 + depth, middle_y),
            Edge::Right => (self.right() as f64 - depth, middle_y),
        };
        (centre, depth)
    }

    /// What dropping a pane at `(x, y)` over this one does, with frames
    /// `band` pixels deep and half-discs on the edges `has_knob` says: on a
    /// frame or its half-disc, frame it; in the middle, swap; elsewhere, go
    /// to the closest edge.
    pub fn drop_place_at(&self, x: f64, y: f64, band: f64, has_knob: impl Fn(Edge) -> bool) -> DropPlace {
        let distances = [
            (x - self.x as f64, Edge::Left),
            (self.right() as f64 - x, Edge::Right),
            (y - self.y as f64, Edge::Top),
            (self.bottom() as f64 - y, Edge::Bottom),
        ];
        let closest = distances.into_iter().min_by(|first, second| first.0.total_cmp(&second.0));
        if let Some((_, edge)) = closest.filter(|(distance, edge)| *distance < self.frame_depth(*edge, band)) {
            return DropPlace::Framed(edge);
        }
        let on_a_knob = Edge::ALL.into_iter().filter(|&edge| has_knob(edge)).find(|&edge| {
            let ((centre_x, centre_y), radius) = self.frame_knob(edge, band);
            (x - centre_x).hypot(y - centre_y) <= radius
        });
        if let Some(edge) = on_a_knob {
            return DropPlace::FramedRow(edge);
        }
        let (across, down) = self.fraction_at(x, y);
        let in_the_middle = |fraction: f64| (0.3..=0.7).contains(&fraction);
        if in_the_middle(across) && in_the_middle(down) {
            DropPlace::Swap
        } else {
            DropPlace::Beside(self.nearest_edge(x, y))
        }
    }

    /// The part of this rectangle on `edge`, `share` of its length across.
    pub fn part_on(&self, edge: Edge, share: f64) -> Rect {
        let length = (self.length_along(edge.direction()) as f64 * share.clamp(0.0, 1.0)).round() as u32;
        self.strip_on(edge, length)
    }

    /// The strip of this rectangle on `edge`, `thickness` thick or as
    /// thick as the rectangle.
    pub fn strip_on(&self, edge: Edge, thickness: u32) -> Rect {
        let thickness = thickness.min(self.length_along(edge.direction()));
        match edge {
            Edge::Left => Rect { width: thickness, ..*self },
            Edge::Right => Rect { x: self.right() - thickness, width: thickness, ..*self },
            Edge::Top => Rect { height: thickness, ..*self },
            Edge::Bottom => Rect { y: self.bottom() - thickness, height: thickness, ..*self },
        }
    }

    /// The half of this rectangle on `edge`.
    pub fn half(&self, edge: Edge) -> Rect {
        self.strip_on(edge, self.length_along(edge.direction()) / 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect { x: 0, y: 0, width: 100, height: 100 };

    fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
        Rect { x, y, width, height }
    }

    #[test]
    fn an_inset_takes_off_each_side_as_far_as_it_has() {
        assert_eq!(rect(10, 20, 100, 50).inset(6), rect(16, 26, 88, 38));
        assert_eq!(rect(10, 20, 8, 50).inset(6), rect(14, 26, 0, 38));
    }

    #[test]
    fn edges_and_drops() {
        assert_eq!(AREA.nearest_edge(5.0, 50.0), Edge::Left);
        assert_eq!(AREA.nearest_edge(50.0, 95.0), Edge::Bottom);
        assert_eq!(AREA.half(Edge::Right), rect(50, 0, 50, 100));
        assert_eq!(AREA.drop_place_at(50.0, 50.0, 0.0, |_| true), DropPlace::Swap);
        assert_eq!(AREA.drop_place_at(50.0, 10.0, 0.0, |_| true), DropPlace::Beside(Edge::Top));
        assert_eq!(AREA.part_on(Edge::Bottom, 0.25), rect(0, 75, 100, 25));
    }

    #[test]
    fn strips_on_each_side_as_thick_as_the_rectangle_at_most() {
        let tab = rect(10, 20, 40, 8);
        assert_eq!(tab.strip_on(Edge::Top, 2), rect(10, 20, 40, 2));
        assert_eq!(tab.strip_on(Edge::Bottom, 2), rect(10, 26, 40, 2));
        assert_eq!(tab.strip_on(Edge::Right, 5), rect(45, 20, 5, 8));
        assert_eq!(tab.strip_on(Edge::Bottom, 30), tab);
    }

    #[test]
    fn frames_and_their_half_discs() {
        // Frames 10 deep: the edges, then the half-discs, then the halves.
        assert_eq!(AREA.drop_place_at(50.0, 4.0, 10.0, |_| true), DropPlace::Framed(Edge::Top));
        assert_eq!(AREA.drop_place_at(97.0, 30.0, 10.0, |_| true), DropPlace::Framed(Edge::Right));
        assert_eq!(AREA.drop_place_at(50.0, 15.0, 10.0, |_| true), DropPlace::FramedRow(Edge::Top));
        assert_ne!(AREA.drop_place_at(50.0, 15.0, 10.0, |_| false), DropPlace::FramedRow(Edge::Top));
        assert_eq!(AREA.drop_place_at(15.0, 25.0, 10.0, |_| true), DropPlace::Beside(Edge::Left));
        // A small pane keeps its halves: the frame is a quarter at most.
        let small = rect(0, 0, 100, 20);
        assert_eq!(small.frame_depth(Edge::Top, 10.0), 5.0);
        assert!(!matches!(small.drop_place_at(20.0, 7.0, 10.0, |_| true), DropPlace::Framed(_)));
    }

    #[test]
    fn unions() {
        assert_eq!(rect(0, 0, 10, 10).union(rect(5, 20, 10, 10)), rect(0, 0, 15, 30));
    }
}
