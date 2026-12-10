//! Putting a pane in: in a region made of whole panes, on one of its edges,
//! with the panes of the region squeezed into the rest in proportion (the
//! pinned ones keep their length while the others can give). Half of a
//! pane and a column are such regions; frames are in [`super::framing`].

use super::{Bounds, Tile, Tiling};
use crate::geometry::{Direction, Edge};

/// Whether a pane on `edge` goes at the start of its axis (left, top).
pub(super) fn at_the_start(edge: Edge) -> bool {
    matches!(edge, Edge::Left | Edge::Top)
}

impl<Leaf: Copy + PartialEq> Tiling<Leaf> {
    /// The tiles inside `region`, the places of their sides along `axis`
    /// with the region's ends, in order, and each stretch between two: its
    /// length, and whether a pinned tile holds it.
    fn stretches(&self, region: Bounds, axis: Direction) -> (Vec<usize>, Vec<f64>, Vec<(f64, bool)>) {
        let (start, end) = region.along(axis);
        let inside: Vec<usize> =
            (0..self.tiles.len()).filter(|&index| region.holds(&self.tiles[index].bounds)).collect();
        let mut places: Vec<f64> = inside
            .iter()
            .flat_map(|&index| {
                let (tile_start, tile_end) = self.tiles[index].bounds.along(axis);
                [tile_start, tile_end]
            })
            .chain([start, end])
            .collect();
        places.sort_by(f64::total_cmp);
        places.dedup();
        let is_rigid = |from: f64, to: f64| {
            inside.iter().any(|&index| {
                let tile = &self.tiles[index];
                let (tile_start, tile_end) = tile.bounds.along(axis);
                tile.pinned_along(axis).is_some() && tile_start <= from && to <= tile_end
            })
        };
        let stretches = places.windows(2).map(|pair| (pair[1] - pair[0], is_rigid(pair[0], pair[1]))).collect();
        (inside, places, stretches)
    }

    /// How much of `region` along `axis` no pinned tile holds.
    pub(super) fn free_length(&self, region: Bounds, axis: Direction) -> f64 {
        self.stretches(region, axis).2.iter().filter(|(_, rigid)| !rigid).map(|(stretch, _)| stretch).sum()
    }

    /// Moves the tiles of `region`, made of whole tiles, from where the
    /// region is along `axis` to `to`, in proportion; the stretches inside
    /// pinned tiles keep their length if the others can make up the change.
    /// The ends go exactly to `to`, so that they stay equal to places
    /// outside.
    pub(super) fn remap(&mut self, region: Bounds, axis: Direction, to: (f64, f64)) {
        let (start, end) = region.along(axis);
        let (inside, places, stretches) = self.stretches(region, axis);
        let free: f64 = stretches.iter().filter(|(_, rigid)| !rigid).map(|(stretch, _)| stretch).sum();
        let change = (end - start) - (to.1 - to.0);
        let keeps_pinned = free > change;
        let factor = match keeps_pinned {
            true => (free - change) / free,
            false => (to.1 - to.0) / (end - start),
        };
        let mut moved = Vec::with_capacity(places.len());
        let mut so_far = to.0;
        for (index, place) in places.iter().enumerate() {
            let new_place = match index {
                0 => to.0,
                _ if index + 1 == places.len() => to.1,
                _ => so_far,
            };
            moved.push((*place, new_place));
            if let Some((stretch, rigid)) = stretches.get(index) {
                so_far += stretch * if *rigid && keeps_pinned { 1.0 } else { factor };
            }
        }
        let move_place = |place: f64| moved.iter().find(|(from, _)| *from == place).map_or(place, |(_, to)| *to);
        for &index in &inside {
            let (tile_start, tile_end) = self.tiles[index].bounds.along(axis);
            self.tiles[index].bounds.set_along(axis, (move_place(tile_start), move_place(tile_end)));
        }
    }

    /// Squeezes the tiles of `region`, made of whole tiles, away from `edge`
    /// to leave `length` free along the edge's axis there. Returns where the
    /// free part is along that axis.
    pub(super) fn squeeze(&mut self, region: Bounds, edge: Edge, length: f64) -> (f64, f64) {
        let axis = edge.direction();
        let (start, end) = region.along(axis);
        let (free, squeezed) = match at_the_start(edge) {
            true => ((start, start + length), (start + length, end)),
            false => ((end - length, end), (start, end - length)),
        };
        self.remap(region, axis, squeezed);
        free
    }

    /// Puts `leaf` in `region`, made of whole tiles, on `edge`, `length`
    /// long along the edge's axis, and squeezes the tiles of the region into
    /// the rest.
    fn insert_in_region(&mut self, leaf: Leaf, region: Bounds, edge: Edge, length: f64) {
        let free = self.squeeze(region, edge, length);
        let mut bounds = region;
        bounds.set_along(edge.direction(), free);
        self.tiles.push(Tile { leaf: Some(leaf), bounds, pinned: None });
    }

    /// Puts `leaf` on `edge` of the pane `target`, taking half of it. A pin
    /// of the target along that way is halved. Returns false if there is no
    /// `target`.
    pub fn insert_beside(&mut self, leaf: Leaf, target: Leaf, edge: Edge) -> bool {
        match self.index_of(target) {
            Some(index) => self.insert_beside_index(leaf, index, edge),
            None => false,
        }
    }

    /// [`Tiling::insert_beside`] the tile at `index`, a pane or a hole.
    pub(super) fn insert_beside_index(&mut self, leaf: Leaf, index: usize, edge: Edge) -> bool {
        if self.contains(leaf) {
            return false;
        }
        let axis = edge.direction();
        let tile = &mut self.tiles[index];
        let region = tile.bounds;
        if let Some((width, height)) = &mut tile.pinned {
            match axis {
                Direction::Columns => *width = (*width / 2).max(1),
                Direction::Rows => *height = (*height / 2).max(1),
            }
        }
        self.insert_in_region(leaf, region, edge, region.length(axis) / 2.0);
        true
    }

    /// The columns of the tiling: the places across where no pane is cut.
    fn columns(&self) -> Vec<(f64, f64)> {
        let mut cuts: Vec<f64> = self.tiles.iter().flat_map(|tile| [tile.bounds.left, tile.bounds.right]).collect();
        cuts.sort_by(f64::total_cmp);
        cuts.dedup();
        cuts.retain(|&cut| !self.tiles.iter().any(|tile| tile.bounds.left < cut && cut < tile.bounds.right));
        cuts.windows(2).map(|pair| (pair[0], pair[1])).collect()
    }

    /// Puts `leaf` at column `position` (clamped to the end), the columns
    /// being where no pane is cut from top to bottom. It takes half of the
    /// column that was there, or of the last one.
    pub fn insert_column(&mut self, leaf: Leaf, position: usize) {
        if self.contains(leaf) {
            return;
        }
        let columns = self.columns();
        let Some(&last) = columns.last() else {
            self.tiles.push(Tile { leaf: Some(leaf), bounds: Bounds::WHOLE, pinned: None });
            return;
        };
        let ((left, right), edge) = match columns.get(position) {
            Some(&column) => (column, Edge::Left),
            None => (last, Edge::Right),
        };
        let region = Bounds { left, right, top: 0.0, bottom: 1.0 };
        self.insert_in_region(leaf, region, edge, (right - left) / 2.0);
    }
}
