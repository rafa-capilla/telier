//! Where each pane of a workspace goes: a tiling of its area by rectangles,
//! one for each pane, with their sides as fractions of the area (from 0 to
//! 1 each way), laid out in pixels when shown. Two panes touch where a side
//! of one is at the same place as a side of the other; the changes copy or
//! map places, never add them up again, so that equal places stay equal
//! and no gap or overlap appears. Any arrangement fits, also one that no
//! cut from edge to edge splits. A pinned pane keeps its size in pixels. A
//! rectangle without a pane is a hole, where one can be put.

mod dividers;
mod framing;
mod inserting;
mod layout;
mod neighbours;
mod removing;
#[cfg(test)]
mod tests;

pub use dividers::{Divider, DividerHandle};
pub use framing::{FramePart, FrameRow};
pub use layout::LayoutArea;

use crate::geometry::{Direction, Edge, Rect};

/// A rectangle in fractions of the area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Bounds {
    pub const WHOLE: Bounds = Bounds { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 };

    /// Where it starts and ends along `axis`: across for columns, down for
    /// rows.
    pub fn along(&self, axis: Direction) -> (f64, f64) {
        match axis {
            Direction::Columns => (self.left, self.right),
            Direction::Rows => (self.top, self.bottom),
        }
    }

    fn set_along(&mut self, axis: Direction, (start, end): (f64, f64)) {
        match axis {
            Direction::Columns => (self.left, self.right) = (start, end),
            Direction::Rows => (self.top, self.bottom) = (start, end),
        }
    }

    pub fn length(&self, axis: Direction) -> f64 {
        let (start, end) = self.along(axis);
        end - start
    }

    /// The place of its side on `edge`.
    pub fn side(&self, edge: Edge) -> f64 {
        match edge {
            Edge::Left => self.left,
            Edge::Right => self.right,
            Edge::Top => self.top,
            Edge::Bottom => self.bottom,
        }
    }

    fn set_side(&mut self, edge: Edge, place: f64) {
        match edge {
            Edge::Left => self.left = place,
            Edge::Right => self.right = place,
            Edge::Top => self.top = place,
            Edge::Bottom => self.bottom = place,
        }
    }

    /// Whether both share more than a point along `axis`.
    fn overlaps_along(&self, other: &Bounds, axis: Direction) -> bool {
        let ((start, end), (other_start, other_end)) = (self.along(axis), other.along(axis));
        start < other_end && other_start < end
    }

    fn overlaps(&self, other: &Bounds) -> bool {
        self.overlaps_along(other, Direction::Columns) && self.overlaps_along(other, Direction::Rows)
    }

    fn holds(&self, inner: &Bounds) -> bool {
        self.left <= inner.left && inner.right <= self.right && self.top <= inner.top && inner.bottom <= self.bottom
    }

    fn area(&self) -> f64 {
        self.length(Direction::Columns) * self.length(Direction::Rows)
    }
}

/// The other axis.
fn across(axis: Direction) -> Direction {
    match axis {
        Direction::Columns => Direction::Rows,
        Direction::Rows => Direction::Columns,
    }
}

/// A pane and its place, or a hole without a pane; pinned, its width and
/// height in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tile<Leaf> {
    pub leaf: Option<Leaf>,
    pub bounds: Bounds,
    pub pinned: Option<(u32, u32)>,
}

impl<Leaf> Tile<Leaf> {
    /// The pixels it is pinned at along `axis`.
    fn pinned_along(&self, axis: Direction) -> Option<u32> {
        self.pinned.map(|(width, height)| match axis {
            Direction::Columns => width,
            Direction::Rows => height,
        })
    }
}

/// Where a pane arrives: at another pane, or at a hole, by its place (or the
/// hole that holds the middle of that place, if it changed).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target<Leaf> {
    Pane(Leaf),
    Hole(Bounds),
}

/// A frame on `edge` of a pane: over the part of its row from the pane
/// `first` to the pane `last`, which hold the pane itself between them.
/// Beyond the edge, panes give room only within one pane of the part, or,
/// if it `joins`, also across several (a pane under all of the row).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame<Leaf> {
    pub edge: Edge,
    pub first: Target<Leaf>,
    pub last: Target<Leaf>,
    pub joins: bool,
}

/// How a pane arrives at another: they swap, it takes half of the other on
/// an edge, or it goes in a frame on an edge: over a part of the row of the
/// other, which gives it room in proportion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Arrival<Leaf> {
    Swap,
    Beside(Edge),
    Framed(Frame<Leaf>),
}

/// The panes of a workspace and where they go.
#[derive(Debug, Clone)]
pub struct Tiling<Leaf> {
    tiles: Vec<Tile<Leaf>>,
    /// The fewest pixels wide that some panes keep, more than the room's
    /// minimum: what their bars need. Not saved, and not part of what the
    /// tiling is: who shows the panes says it again.
    least_widths: Vec<(Leaf, u32)>,
}

impl<Leaf: PartialEq> PartialEq for Tiling<Leaf> {
    fn eq(&self, other: &Self) -> bool {
        self.tiles == other.tiles
    }
}

impl<Leaf> Default for Tiling<Leaf> {
    fn default() -> Self {
        Self { tiles: Vec::new(), least_widths: Vec::new() }
    }
}

/// Whether `pieces` cover the whole area, once each.
fn cover_the_area<'piece>(pieces: impl Iterator<Item = &'piece Bounds> + Clone) -> bool {
    let inside = pieces.clone().all(|piece| Bounds::WHOLE.holds(piece) && piece.area() > 0.0);
    let total: f64 = pieces.clone().map(Bounds::area).sum();
    let pieces: Vec<&Bounds> = pieces.collect();
    let apart =
        pieces.iter().enumerate().all(|(index, piece)| pieces[index + 1..].iter().all(|other| !piece.overlaps(other)));
    inside && apart && (total - 1.0).abs() < 1e-9
}

impl<Leaf: Copy + PartialEq> Tiling<Leaf> {
    /// The tiling of `tiles`, with `gaps` given to their neighbours; none
    /// if together they do not cover the area once.
    pub fn from_tiles(tiles: Vec<Tile<Leaf>>, gaps: &[Bounds]) -> Option<Self> {
        let pieces = tiles.iter().map(|tile| &tile.bounds).chain(gaps);
        if !tiles.is_empty() && !cover_the_area(pieces) {
            return None;
        }
        let mut tiling = Self { tiles, least_widths: Vec::new() };
        for gap in gaps {
            tiling.fill(*gap);
        }
        tiling.drop_holes_alone();
        Some(tiling)
    }

    /// With no pane left, the holes go too.
    fn drop_holes_alone(&mut self) {
        if self.tiles.iter().all(|tile| tile.leaf.is_none()) {
            self.tiles.clear();
        }
    }

    pub fn tiles(&self) -> &[Tile<Leaf>] {
        &self.tiles
    }

    /// Keeps `leaf` at least `pixels` wide where the room's minimum is kept
    /// (dragging a divider, or pinned panes taking the room); 0, only that.
    pub fn set_least_width(&mut self, leaf: Leaf, pixels: u32) {
        self.least_widths.retain(|(other, _)| *other != leaf);
        if pixels > 0 {
            self.least_widths.push((leaf, pixels));
        }
    }

    /// The fewest pixels each tile keeps along `axis`, in their order.
    fn floors(&self, axis: Direction, minimum: u32) -> Vec<u32> {
        let least = |leaf: Leaf| self.least_widths.iter().find(|(other, _)| *other == leaf).map(|(_, pixels)| *pixels);
        self.tiles
            .iter()
            .map(|tile| match (axis, tile.leaf) {
                (Direction::Columns, Some(leaf)) => minimum.max(least(leaf).unwrap_or(0)),
                _ => minimum,
            })
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }

    /// The tiles in reading order: from the top, and from the left.
    fn in_reading_order(&self) -> Vec<&Tile<Leaf>> {
        let mut tiles: Vec<&Tile<Leaf>> = self.tiles.iter().collect();
        tiles.sort_by(|first, second| {
            (first.bounds.top, first.bounds.left)
                .partial_cmp(&(second.bounds.top, second.bounds.left))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        tiles
    }

    /// The panes, in reading order.
    pub fn leaves(&self) -> Vec<Leaf> {
        self.in_reading_order().into_iter().filter_map(|tile| tile.leaf).collect()
    }

    pub fn contains(&self, leaf: Leaf) -> bool {
        self.index_of(leaf).is_some()
    }

    fn index_of(&self, leaf: Leaf) -> Option<usize> {
        self.tiles.iter().position(|tile| tile.leaf == Some(leaf))
    }

    /// The tile of `target`.
    pub(super) fn target_index(&self, target: Target<Leaf>) -> Option<usize> {
        match target {
            Target::Pane(leaf) => self.index_of(leaf),
            Target::Hole(bounds) => {
                let is_hole = |index: &usize| self.tiles[*index].leaf.is_none();
                let middle = (
                    bounds.left + bounds.length(Direction::Columns) / 2.0,
                    bounds.top + bounds.length(Direction::Rows) / 2.0,
                );
                let holds_middle = |index: &usize| {
                    let tile = &self.tiles[*index].bounds;
                    tile.left <= middle.0 && middle.0 < tile.right && tile.top <= middle.1 && middle.1 < tile.bottom
                };
                let exact = (0..self.tiles.len()).filter(is_hole).find(|&index| self.tiles[index].bounds == bounds);
                exact.or_else(|| (0..self.tiles.len()).filter(is_hole).find(holds_middle))
            }
        }
    }

    pub fn bounds_of(&self, leaf: Leaf) -> Option<Bounds> {
        Some(self.tiles[self.index_of(leaf)?].bounds)
    }

    /// Swaps two panes; one may be missing, and the other takes its place.
    /// A pin stays with the place.
    pub fn swap(&mut self, first: Leaf, second: Leaf) {
        for tile in &mut self.tiles {
            if tile.leaf == Some(first) {
                tile.leaf = Some(second);
            } else if tile.leaf == Some(second) {
                tile.leaf = Some(first);
            }
        }
    }

    /// The width and height `leaf` is pinned at, in pixels.
    pub fn pinned(&self, leaf: Leaf) -> Option<(u32, u32)> {
        self.tiles[self.index_of(leaf)?].pinned
    }

    /// Pins `leaf` at a width and height in pixels, or unpins it. Returns
    /// false if it is not here.
    pub fn set_pinned(&mut self, leaf: Leaf, pixels: Option<(u32, u32)>) -> bool {
        let Some(index) = self.index_of(leaf) else { return false };
        self.tiles[index].pinned = pixels.map(|(width, height)| (width.max(1), height.max(1)));
        true
    }

    /// Each pane's share of the area: (width, height), from 0 to 1.
    pub fn shares(&self) -> Vec<(Leaf, f64, f64)> {
        let share = |tile: &Tile<Leaf>| {
            Some((tile.leaf?, tile.bounds.length(Direction::Columns), tile.bounds.length(Direction::Rows)))
        };
        self.in_reading_order().into_iter().filter_map(share).collect()
    }

    /// The holes, where a pane can be put.
    pub fn holes(&self) -> Vec<Bounds> {
        self.tiles.iter().filter(|tile| tile.leaf.is_none()).map(|tile| tile.bounds).collect()
    }

    /// The hole at `bounds`, or the one that holds their middle if they
    /// changed, as it is now.
    pub fn hole_at(&self, bounds: Bounds) -> Option<Bounds> {
        Some(self.tiles[self.target_index(Target::Hole(bounds))?].bounds)
    }

    /// Puts `leaf`, which is not here, at `target` as `arrival` says (a
    /// swap, coming from elsewhere, takes the right half of a pane, or the
    /// whole of a hole). Returns false, leaving the tiling as it was, if it
    /// cannot.
    pub fn insert_at(&mut self, leaf: Leaf, target: Target<Leaf>, arrival: Arrival<Leaf>) -> bool {
        let Some(index) = self.target_index(target).filter(|_| !self.contains(leaf)) else { return false };
        match (arrival, target) {
            (Arrival::Swap, Target::Hole(_)) => {
                self.tiles[index].leaf = Some(leaf);
                true
            }
            (Arrival::Swap, Target::Pane(_)) => self.insert_beside_index(leaf, index, Edge::Right),
            (Arrival::Beside(edge), _) => self.insert_beside_index(leaf, index, edge),
            (Arrival::Framed(frame), _) => self.insert_framed(leaf, index, frame),
        }
    }

    /// Moves `leaf` to `target` as `arrival` says; swapped with a hole, the
    /// hole goes where it was. Returns false, leaving the tiling as it was,
    /// if it cannot.
    pub fn move_to(&mut self, leaf: Leaf, target: Target<Leaf>, arrival: Arrival<Leaf>) -> bool {
        let (Some(from), Some(to)) = (self.index_of(leaf), self.target_index(target)) else { return false };
        if from == to {
            return false;
        }
        if arrival == Arrival::Swap {
            let moved = self.tiles[from].leaf;
            self.tiles[from].leaf = self.tiles[to].leaf;
            self.tiles[to].leaf = moved;
            return true;
        }
        // Where it already is, nothing changes.
        if let Arrival::Framed(frame) = arrival {
            if self.holds_framed(leaf, to, frame) {
                return true;
            }
        }
        let mut moved = self.clone();
        if !(moved.remove(leaf) && moved.insert_at(leaf, target, arrival)) {
            return false;
        }
        *self = moved;
        true
    }

    /// The tiling after `leaf` arrives at `target` as `arrival` says: moved
    /// if it is here, put in if it is not.
    pub fn arrived(&self, leaf: Leaf, target: Target<Leaf>, arrival: Arrival<Leaf>) -> Option<Self> {
        let mut moved = self.clone();
        let done = match self.contains(leaf) {
            true => moved.move_to(leaf, target, arrival),
            false => moved.insert_at(leaf, target, arrival),
        };
        done.then_some(moved)
    }

    /// Where `leaf` would be, in pixels, after moving it to `target` as
    /// `arrival` says, in a tiling laid out in `room`.
    pub fn preview(&self, leaf: Leaf, target: Target<Leaf>, arrival: Arrival<Leaf>, room: LayoutArea) -> Option<Rect> {
        let moved = self.arrived(leaf, target, arrival)?;
        moved.rects(room).into_iter().find(|(key, _)| *key == leaf).map(|(_, rect)| rect)
    }
}
