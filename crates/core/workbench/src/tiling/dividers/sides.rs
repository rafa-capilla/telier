//! The divider at a side of a pane, to move it with the keyboard.

use super::DividerHandle;
use crate::geometry::{Direction, Edge};
use crate::tiling::{across, LayoutArea, Tiling};

impl<Leaf: Copy + PartialEq> Tiling<Leaf> {
    /// The divider at side `edge` of `leaf`, or, at the border of the area,
    /// at the other side, and where it is in pixels of the window along its
    /// axis, in a tiling laid out in `room`; with `alone`, only its piece of
    /// the line around `leaf`, as with Shift and the mouse.
    pub fn divider_beside(
        &self,
        leaf: Leaf,
        edge: Edge,
        alone: bool,
        room: LayoutArea,
    ) -> Option<(DividerHandle, f64)> {
        let index = self.index_of(leaf)?;
        let handle =
            self.handle_beside(index, edge, alone).or_else(|| self.handle_beside(index, edge.opposite(), alone))?;
        let place = self.tiles[handle.before].bounds.along(handle.axis).1;
        let (columns, rows) = self.axis_layouts(room);
        let position = match handle.axis {
            Direction::Columns => room.area.x as f64 + columns.pixel(place),
            Direction::Rows => room.area.y as f64 + rows.pixel(place),
        };
        Some((handle, position))
    }

    /// The divider on side `edge` of tile `index`, by the tile beyond it
    /// that shares most of that side.
    fn handle_beside(&self, index: usize, edge: Edge, alone: bool) -> Option<DividerHandle> {
        let axis = edge.direction();
        let other = across(axis);
        let bounds = self.tiles[index].bounds;
        let place = bounds.side(edge);
        let (start, end) = bounds.along(other);
        let shared = |beyond: usize| {
            let (other_start, other_end) = self.tiles[beyond].bounds.along(other);
            other_end.min(end) - other_start.max(start)
        };
        let beyond = (0..self.tiles.len())
            .filter(|&beyond| beyond != index && self.tiles[beyond].bounds.side(edge.opposite()) == place)
            .filter(|&beyond| shared(beyond) > 0.0)
            .max_by(|&first, &second| shared(first).total_cmp(&shared(second)))?;
        let (before, after) = if edge.goes_after() { (index, beyond) } else { (beyond, index) };
        Some(DividerHandle { axis, before, after, alone })
    }
}
