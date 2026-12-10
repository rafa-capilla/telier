//! Frames: a pane put on an edge of another, along a part of its row (the
//! panes with that side at the same place, one after the other), with room
//! made in proportion by the panes on both sides of the edge, each as far as
//! they stay along the part.

use super::inserting::at_the_start;
use super::{across, Bounds, Frame, LayoutArea, Target, Tile, Tiling};
use crate::geometry::{Direction, Edge, Rect};

/// A pane of a row a frame can cover, or a hole, and where it is.
#[derive(Debug, Clone, PartialEq)]
pub struct FramePart<Leaf> {
    pub leaf: Option<Leaf>,
    pub bounds: Bounds,
    pub rect: Rect,
}

impl<Leaf: Copy> FramePart<Leaf> {
    /// The part as a place to arrive at.
    pub fn target(&self) -> Target<Leaf> {
        match self.leaf {
            Some(leaf) => Target::Pane(leaf),
            None => Target::Hole(self.bounds),
        }
    }
}

/// The row of a pane on an edge: the panes with that side at the same
/// place, one after the other along it, in order, and which is the pane.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameRow<Leaf> {
    pub parts: Vec<FramePart<Leaf>>,
    pub own: usize,
}

impl<Leaf> FrameRow<Leaf> {
    /// Where the parts from `from` to `to`, either way, are together.
    pub fn span_rect(&self, from: usize, to: usize) -> Option<Rect> {
        let (from, to) = (from.min(to), from.max(to));
        self.parts.get(from..=to)?.iter().map(|part| part.rect).reduce(Rect::union)
    }
}

impl<Leaf: Copy + PartialEq> Tiling<Leaf> {
    /// The tiles of the row of the tile `start` on `edge`, in order along
    /// it.
    fn row_of(&self, start: usize, edge: Edge) -> Option<Vec<usize>> {
        let line = self.tiles[start].bounds.side(edge);
        let along = across(edge.direction());
        let on_the_line = |index: usize| self.tiles[index].bounds.side(edge) == line;
        let mut row = vec![start];
        while let Some(next) = (0..self.tiles.len()).find(|&index| {
            on_the_line(index)
                && self.tiles[index].bounds.along(along).0
                    == self.tiles[*row.last().expect("one")].bounds.along(along).1
        }) {
            row.push(next);
        }
        while let Some(previous) = (0..self.tiles.len()).find(|&index| {
            on_the_line(index) && self.tiles[index].bounds.along(along).1 == self.tiles[row[0]].bounds.along(along).0
        }) {
            row.insert(0, previous);
        }
        Some(row)
    }

    /// The part of the row `row` of the tile `target` that `frame` covers:
    /// where in the row it starts and ends, and where the target is.
    fn framed_part(&self, row: &[usize], target: usize, frame: &Frame<Leaf>) -> Option<(usize, usize, usize)> {
        let position = |wanted| self.target_index(wanted).and_then(|index| row.iter().position(|&tile| tile == index));
        let own = row.iter().position(|&tile| tile == target)?;
        let ends = [position(frame.first).unwrap_or(own), position(frame.last).unwrap_or(own), own];
        Some((ends.iter().copied().min().unwrap_or(own), ends.iter().copied().max().unwrap_or(own), own))
    }

    /// Whether `leaf` is already where `frame` on an edge of the tile
    /// `target` would put it: beyond that edge, along just the part the
    /// frame covers.
    pub(super) fn holds_framed(&self, leaf: Leaf, target: usize, frame: Frame<Leaf>) -> bool {
        let (Some(moved), Some(row)) = (self.bounds_of(leaf), self.row_of(target, frame.edge)) else { return false };
        let Some((from, to, own)) = self.framed_part(&row, target, &frame) else { return false };
        let along = across(frame.edge.direction());
        let span = (self.tiles[row[from]].bounds.along(along).0, self.tiles[row[to]].bounds.along(along).1);
        let line = self.tiles[row[own]].bounds.side(frame.edge);
        moved.side(frame.edge.opposite()) == line && moved.along(along) == span
    }

    /// The row of `target` on `edge`, in a tiling laid out in `room`.
    pub fn frame_row(&self, target: Target<Leaf>, edge: Edge, room: LayoutArea) -> Option<FrameRow<Leaf>> {
        let start = self.target_index(target)?;
        let row = self.row_of(start, edge)?;
        let (rects, holes) = (self.rects(room), self.hole_rects(room));
        let rect_of = |tile: &Tile<Leaf>| match tile.leaf {
            Some(leaf) => rects.iter().find(|(key, _)| *key == leaf).map(|(_, rect)| *rect),
            None => holes.iter().find(|(bounds, _)| *bounds == tile.bounds).map(|(_, rect)| *rect),
        };
        let parts: Vec<FramePart<Leaf>> = row
            .iter()
            .map(|&index| {
                let tile = &self.tiles[index];
                FramePart { leaf: tile.leaf, bounds: tile.bounds, rect: rect_of(tile).unwrap_or_default() }
            })
            .collect();
        let own = row.iter().position(|&index| index == start)?;
        Some(FrameRow { parts, own })
    }

    /// Puts `leaf` in `frame` on an edge of `target`: along the part of its
    /// row the frame covers. On both sides of the edge, in each column of
    /// panes of that part, as far as those panes stay inside it, they give
    /// it room in proportion; it ends as long as the target. Returns false
    /// if there is no room.
    pub(super) fn insert_framed(&mut self, leaf: Leaf, target: usize, frame: Frame<Leaf>) -> bool {
        let Some(row) = self.row_of(target, frame.edge) else { return false };
        let Some((from, to, own)) = self.framed_part(&row, target, &frame) else { return false };
        let edge = frame.edge;
        let target_bounds = self.tiles[row[own]].bounds;
        // The target's side of the edge, and the other one.
        let near = Reach {
            axis: edge.direction(),
            along: across(edge.direction()),
            line: target_bounds.side(edge),
            inward: at_the_start(edge),
        };
        let far = Reach { inward: !near.inward, ..near };
        let parts: Vec<(f64, f64)> =
            row[from..=to].iter().map(|&index| self.tiles[index].bounds.along(near.along)).collect();
        let span = (parts[0].0, parts[parts.len() - 1].1);
        let (near_columns, far_columns) =
            (self.columns_reached(&parts, span, &near, true), self.columns_reached(&parts, span, &far, frame.joins));
        let room =
            |columns: &[((f64, f64), f64)]| columns.iter().map(|(_, depth)| *depth).fold(f64::INFINITY, f64::min);
        let (near_room, far_room) = (room(&near_columns), room(&far_columns));
        if near_room <= 0.0 && far_room <= 0.0 {
            return false;
        }
        // As long as the target ends up, from what both sides of its column
        // give, each in proportion to its depth.
        let holding = |columns: &[((f64, f64), f64)]| {
            let (start, end) = target_bounds.along(near.along);
            columns
                .iter()
                .find(|((column_start, column_end), _)| *column_start <= start && end <= *column_end)
                .map_or(0.0, |(_, depth)| *depth)
        };
        let (near_depth, far_depth) = (holding(&near_columns), holding(&far_columns));
        let target_length = target_bounds.length(near.axis);
        let whole = near_depth + far_depth;
        let length = target_length * whole / (whole + target_length);
        let mut from_near = if far_room <= 0.0 {
            length
        } else if near_room <= 0.0 {
            0.0
        } else {
            length * near_depth / whole
        };
        let mut from_far = length - from_near;
        from_near = from_near.min(near_room / 2.0);
        from_far = from_far.min(far_room / 2.0);
        let mut free = (near.line, near.line);
        let sides = [(&near, &near_columns, from_near, edge), (&far, &far_columns, from_far, edge.opposite())];
        for (reach, columns, given, squeezed_edge) in sides {
            if given <= 0.0 {
                continue;
            }
            for &(column, _) in columns {
                let mut region = Bounds::WHOLE;
                region.set_along(reach.along, column);
                let far_place = self.depth(column, reach);
                region.set_along(
                    reach.axis,
                    if reach.inward { (reach.line, far_place) } else { (far_place, reach.line) },
                );
                let (start, end) = self.squeeze(region, squeezed_edge, given);
                // The free part, from the line out on this side.
                if reach.inward {
                    free.1 = end;
                } else {
                    free.0 = start;
                }
            }
        }
        let mut bounds = Bounds::WHOLE;
        bounds.set_along(near.along, span);
        bounds.set_along(near.axis, free);
        self.tiles.push(Tile { leaf: Some(leaf), bounds, pinned: None });
        true
    }

    /// The columns of panes on the side of `reach` along `parts` of a row
    /// (their places across the edge), each with how deep it goes: as far as
    /// its panes stay inside it. If it `joins`, a pane in two of them, inside
    /// the span of the parts, joins them.
    pub(super) fn columns_reached(
        &self,
        parts: &[(f64, f64)],
        span: (f64, f64),
        reach: &Reach,
        joins: bool,
    ) -> Vec<((f64, f64), f64)> {
        let mut columns = parts.to_vec();
        loop {
            if !joins {
                break;
            }
            let depths: Vec<f64> = columns.iter().map(|&column| self.depth(column, reach)).collect();
            let joining = self.tiles.iter().find_map(|tile| {
                let (start, end) = tile.bounds.along(reach.along);
                if !reach.beyond(tile) || start < span.0 || end > span.1 {
                    return None;
                }
                let under: Vec<usize> =
                    (0..columns.len()).filter(|&column| start < columns[column].1 && columns[column].0 < end).collect();
                let within = under.iter().any(|&column| reach.reaches(reach.near_side(tile), depths[column]));
                (under.len() > 1 && within).then(|| (under[0], under[under.len() - 1]))
            });
            let Some((first, last)) = joining else { break };
            let joined = (columns[first].0, columns[last].1);
            columns.splice(first..=last, [joined]);
        }
        columns.into_iter().map(|column| (column, (self.depth(column, reach) - reach.line).abs())).collect()
    }

    /// How far from the edge the panes under `column` stay inside it.
    pub(super) fn depth(&self, (start, end): (f64, f64), reach: &Reach) -> f64 {
        let under = |tile: &Tile<Leaf>| {
            let (tile_start, tile_end) = tile.bounds.along(reach.along);
            tile_start < end && start < tile_end && reach.beyond(tile)
        };
        let mut far = if reach.inward { 1.0 } else { 0.0 };
        for tile in self.tiles.iter().filter(|tile| under(tile)) {
            let (tile_start, tile_end) = tile.bounds.along(reach.along);
            if tile_start < start || tile_end > end {
                far = reach.closer(far, reach.near_side(tile));
            }
        }
        // No pane under the column may be cut where it ends.
        while let Some(cut) = self.tiles.iter().find(|tile| {
            let (tile_start, tile_end) = tile.bounds.along(reach.axis);
            under(tile) && tile_start < far && far < tile_end
        }) {
            far = reach.near_side(cut);
        }
        far
    }
}

/// Which way a frame reaches: its axis, the other one, the place of its
/// edge, and whether it goes into growing places (from the left or top).
pub(super) struct Reach {
    pub(super) axis: Direction,
    pub(super) along: Direction,
    pub(super) line: f64,
    pub(super) inward: bool,
}

impl Reach {
    pub(super) fn beyond<Leaf>(&self, tile: &Tile<Leaf>) -> bool {
        let (start, end) = tile.bounds.along(self.axis);
        if self.inward {
            start >= self.line
        } else {
            end <= self.line
        }
    }

    /// The side of a tile closer to the edge.
    pub(super) fn near_side<Leaf>(&self, tile: &Tile<Leaf>) -> f64 {
        let (start, end) = tile.bounds.along(self.axis);
        if self.inward {
            start
        } else {
            end
        }
    }

    fn closer(&self, first: f64, second: f64) -> f64 {
        if self.inward {
            first.min(second)
        } else {
            first.max(second)
        }
    }

    /// Whether `place` is not farther from the edge than `depth`.
    fn reaches(&self, place: f64, depth: f64) -> bool {
        if self.inward {
            place <= depth
        } else {
            place >= depth
        }
    }
}
