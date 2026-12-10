//! Where a pane dragged by its bar would go over another: swapped in its
//! middle, on half of it near an edge, or in a frame along an edge, which
//! splits the panes of a part of its row. Along the frame, the middle zone
//! covers the pane alone, and the zones before and after it reach more of
//! its row the further they are. Its half-disc puts it along the whole row,
//! and the panes beyond the edge give room too.

use super::WindowChrome;
use workbench::arranging::{Arrival, Target};
use workbench::geometry::{Direction, DropPlace, Edge, Rect};
use workbench::open::PaneKey;
use workbench::tiling::{Frame, FrameRow};

/// The parts of a row a frame reaches from where the pointer is `along` it
/// (0 at its start, 1 at its end), on the part `own` of `count`: the frame
/// has a zone for each reach, all as wide, in order; those before the middle
/// one reach that many parts before, and those after, after.
fn reach_along(own: usize, count: usize, along: f64) -> (usize, usize) {
    let (before, after) = (own, count.saturating_sub(own + 1));
    let zones = before + 1 + after;
    let zone = ((along.clamp(0.0, 1.0) * zones as f64) as usize).min(zones - 1);
    match zone.cmp(&before) {
        std::cmp::Ordering::Less => (zone, own),
        std::cmp::Ordering::Equal => (own, own),
        std::cmp::Ordering::Greater => (own, own + zone - before),
    }
}

/// Where a dragged pane would go: to which pane and how, where it would
/// be, to show it, and the place under the pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaneDrop {
    pub target: Target,
    pub arrival: Arrival,
    pub preview: Rect,
    pub place: DropPlace,
    /// The pane or hole under the pointer, and the edges with a half-disc.
    pub over: Rect,
    pub knobs: [bool; 4],
}

impl WindowChrome {
    /// How deep the frames along the edges of a pane are, in pixels: as
    /// tall as the bar of a pane.
    pub fn frame_band(&self) -> f64 {
        self.bar_height() as f64
    }

    /// The row of `target` on `edge` once the pane being dragged has left
    /// its place, as it is when dropped: those beside it may have grown
    /// into that row.
    fn row_without(&self, dragged: PaneKey, target: Target, edge: Edge) -> Option<FrameRow<PaneKey>> {
        let mut left = self.tiling.clone();
        left.remove(dragged);
        left.frame_row(target, edge, self.layout_area())
    }

    /// Whether the frame on `edge` of `target` has a half-disc: with more
    /// panes than it in its row, not counting `dragged`.
    pub fn has_knob(&self, dragged: PaneKey, target: Target, edge: Edge) -> bool {
        self.row_without(dragged, target, edge).is_some_and(|row| row.parts.len() > 1)
    }

    /// The pane or hole under `(x, y)` to drop a pane on, and where it is.
    fn drop_place_under(&self, dragged: PaneKey, x: f64, y: f64) -> Option<(Target, Rect)> {
        match self.pane_at(x, y) {
            Some(pane) if pane.key != dragged && !pane.floating => Some((Target::Pane(pane.key), pane.rect)),
            Some(_) => None,
            None => self
                .hole_at(x, y)
                .and_then(|index| self.holes.get(index))
                .map(|&(hole, rect)| (Target::Hole(hole), rect)),
        }
    }

    /// Where pane `dragged` would go if dropped at `(x, y)`, over another or
    /// over a hole.
    pub fn drop_target(&self, dragged: PaneKey, x: f64, y: f64) -> Option<PaneDrop> {
        let (target, over) = self.drop_place_under(dragged, x, y)?;
        let place = over.drop_place_at(x, y, self.frame_band(), |edge| self.has_knob(dragged, target, edge));
        let arrival = match place {
            DropPlace::Swap => Arrival::Swap,
            DropPlace::Beside(edge) => Arrival::Beside(edge),
            DropPlace::Framed(edge) => {
                let along = match edge.direction() {
                    Direction::Rows => (x - over.x as f64) / over.width.max(1) as f64,
                    Direction::Columns => (y - over.y as f64) / over.height.max(1) as f64,
                };
                let span = |row: &FrameRow<PaneKey>| reach_along(row.own, row.parts.len(), along);
                self.frame(dragged, target, edge, false, span)?
            }
            DropPlace::FramedRow(edge) => self.frame(dragged, target, edge, true, |row| (0, row.parts.len() - 1))?,
        };
        // A new pane in the middle takes the place of the pane, which closes.
        let preview = match (place, self.tiling.contains(dragged)) {
            (DropPlace::Swap, false) => over,
            _ => self.tiling.preview(dragged, target, arrival, self.layout_area())?,
        };
        let knobs = Edge::ALL.map(|edge| self.has_knob(dragged, target, edge));
        Some(PaneDrop { target, arrival, preview, place, over, knobs })
    }

    /// The frame on `edge` of `target` over the parts of its row, without
    /// `dragged`, that `span` chooses; with the half-disc, it `joins`.
    fn frame(
        &self,
        dragged: PaneKey,
        target: Target,
        edge: Edge,
        joins: bool,
        span: impl Fn(&FrameRow<PaneKey>) -> (usize, usize),
    ) -> Option<Arrival> {
        let row = self.row_without(dragged, target, edge)?;
        let (from, to) = span(&row);
        let (from, to) = (from.min(to), from.max(to));
        let parts = row.parts.get(from..=to)?;
        let (first, last) = (parts.first()?.target(), parts.last()?.target());
        Some(Arrival::Framed(Frame { edge, first, last, joins }))
    }
}

#[cfg(test)]
mod tests {
    use super::reach_along;
    use crate::window_chrome::WindowChrome;
    use workbench::arranging::{Arrival, Target};
    use workbench::geometry::{Edge, Rect};
    use workbench::tiling::{Bounds, Frame, Tile, Tiling};

    #[test]
    fn a_frame_reaches_the_panes_that_take_the_place_of_the_dragged_one() {
        // A A B / C D D: once B leaves, A reaches the right edge, so the
        // frame on the right of D reaches A too, and B goes down the whole
        // right side: A A B / C D B.
        let bounds = |left, top, right, bottom| Bounds { left, top, right, bottom };
        let (top_left, top_right, bottom_left, bottom_right) = (1, 2, 3, 4);
        let tiles = vec![
            Tile { leaf: Some(top_left), bounds: bounds(0.0, 0.0, 2.0 / 3.0, 0.5), pinned: None },
            Tile { leaf: Some(top_right), bounds: bounds(2.0 / 3.0, 0.0, 1.0, 0.5), pinned: None },
            Tile { leaf: Some(bottom_left), bounds: bounds(0.0, 0.5, 1.0 / 3.0, 1.0), pinned: None },
            Tile { leaf: Some(bottom_right), bounds: bounds(1.0 / 3.0, 0.5, 1.0, 1.0), pinned: None },
        ];
        let mut chrome = WindowChrome::new(false, Vec::new());
        chrome.tiling = Tiling::from_tiles(tiles, &[]).unwrap();
        chrome.parts.pane_area = Rect { x: 0, y: 0, width: 300, height: 120 };
        let whole = chrome
            .frame(top_right, Target::Pane(bottom_right), Edge::Right, false, |row| (0, row.parts.len() - 1))
            .unwrap();
        let frame =
            Frame { edge: Edge::Right, first: Target::Pane(top_left), last: Target::Pane(bottom_right), joins: false };
        assert_eq!(whole, Arrival::Framed(frame));
        assert!(chrome.tiling.move_to(top_right, Target::Pane(bottom_right), whole));
        let room = chrome.layout_area();
        let rect_of = |leaf| chrome.tiling.rects(room).into_iter().find(|(key, _)| *key == leaf).unwrap().1;
        assert_eq!((rect_of(top_right).y, rect_of(top_right).height), (0, 120));
        // A and D end where it starts; C and D give room in proportion.
        let end_of = |leaf| rect_of(leaf).x + rect_of(leaf).width;
        assert_eq!(end_of(top_left), end_of(bottom_right));
        assert!(end_of(top_left) < rect_of(top_right).x && rect_of(bottom_left).width < 100);
    }

    #[test]
    fn the_further_along_the_frame_the_more_it_reaches() {
        // A B C, on B: thirds.
        assert_eq!(reach_along(1, 3, 0.1), (0, 1));
        assert_eq!(reach_along(1, 3, 0.5), (1, 1));
        assert_eq!(reach_along(1, 3, 0.9), (1, 2));
        // On the first of four: a zone for itself and one for each after.
        assert_eq!(reach_along(0, 4, 0.1), (0, 0));
        assert_eq!(reach_along(0, 4, 0.6), (0, 2));
        assert_eq!(reach_along(0, 4, 1.0), (0, 3));
        assert_eq!(reach_along(0, 1, 0.7), (0, 0));
    }
}
