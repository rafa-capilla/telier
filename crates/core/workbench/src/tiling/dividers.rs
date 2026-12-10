//! The dividers between panes: the runs of sides at the same place, one
//! after the other; dragging one, and evening out the panes along it.

mod pieces;
mod sides;

use super::{across, Bounds, LayoutArea, Tile, Tiling};
use crate::geometry::{Direction, Rect};

/// A divider, by two tiles (panes or holes) it has at its sides along
/// `axis`, `before` and `after` it, by their place in the tiling, which
/// stays while it moves; `alone`, only its piece of the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DividerHandle {
    axis: Direction,
    before: usize,
    after: usize,
    alone: bool,
}

/// The run of a divider: where it goes across,
/// and the tiles that end and start there along it.
struct DividerRun {
    across: (f64, f64),
    before: Vec<usize>,
    after: Vec<usize>,
}

/// A divider as it is on screen; `direction` is the way it moves.
#[derive(Debug, Clone, PartialEq)]
pub struct Divider {
    pub handle: DividerHandle,
    pub direction: Direction,
    pub rect: Rect,
}

impl DividerHandle {
    /// The way the divider moves.
    pub fn direction(&self) -> Direction {
        self.axis
    }
}

impl<Leaf: Copy + PartialEq> Tiling<Leaf> {
    /// Where the tiles at the sides of a divider are.
    fn sides_of(&self, handle: &DividerHandle) -> (Option<Bounds>, Option<Bounds>) {
        let bounds = |index: usize| self.tiles.get(index).map(|tile| tile.bounds);
        (bounds(handle.before), bounds(handle.after))
    }

    /// The runs of sides at each place inside the area along `axis`: the
    /// place, and where each run starts and ends across it.
    fn runs(&self, axis: Direction) -> Vec<(f64, f64, f64)> {
        let mut places: Vec<f64> =
            self.tiles.iter().map(|tile| tile.bounds.along(axis).1).filter(|place| *place < 1.0).collect();
        places.sort_by(f64::total_cmp);
        places.dedup();
        let mut runs = Vec::new();
        for place in places {
            let mut ranges: Vec<(f64, f64)> = self
                .tiles
                .iter()
                .filter(|tile| tile.bounds.along(axis).1 == place)
                .map(|tile| tile.bounds.along(across(axis)))
                .collect();
            ranges.sort_by(|first, second| first.0.total_cmp(&second.0));
            let mut merged: Vec<(f64, f64)> = Vec::new();
            for (start, end) in ranges {
                match merged.last_mut() {
                    Some(last) if last.1 == start => last.1 = end,
                    _ => merged.push((start, end)),
                }
            }
            runs.extend(merged.into_iter().map(|(from, to)| (place, from, to)));
        }
        runs
    }

    /// Two panes at the sides of the run at `place` along `axis` from `from`
    /// to `to` across it, touching each other.
    fn sides_of_run(&self, axis: Direction, place: f64, (from, to): (f64, f64)) -> Option<(usize, usize)> {
        let in_run = |tile: &&Tile<Leaf>| {
            let (start, end) = tile.bounds.along(across(axis));
            start < to && from < end
        };
        let tiles = || (0..self.tiles.len()).filter(|&index| in_run(&&self.tiles[index]));
        let before = tiles().find(|&index| self.tiles[index].bounds.along(axis).1 == place)?;
        let after = tiles().find(|&index| {
            let bounds = &self.tiles[index].bounds;
            bounds.along(axis).0 == place && bounds.overlaps_along(&self.tiles[before].bounds, across(axis))
        })?;
        Some((before, after))
    }

    /// The dividers as they are in `room`.
    pub fn dividers(&self, room: LayoutArea) -> Vec<Divider> {
        let (columns, rows) = self.axis_layouts(room);
        let (area, divider) = (room.area, room.divider);
        let before = divider / 2;
        let mut dividers = Vec::new();
        for (axis, along, other) in [(Direction::Columns, &columns, &rows), (Direction::Rows, &rows, &columns)] {
            for (place, from, to) in self.runs(axis) {
                let at = (along.pixel(place).round() as u32).saturating_sub(before);
                let (start, end) = (other.pixel(from).round() as u32, other.pixel(to).round() as u32);
                let rect = match axis {
                    Direction::Columns => {
                        Rect { x: area.x + at, y: area.y + start, width: divider, height: end - start }
                    }
                    Direction::Rows => Rect { x: area.x + start, y: area.y + at, width: end - start, height: divider },
                };
                let Some((before, after)) = self.sides_of_run(axis, place, (from, to)) else { continue };
                dividers.push(Divider {
                    handle: DividerHandle { axis, before, after, alone: false },
                    direction: axis,
                    rect,
                });
            }
        }
        dividers
    }

    /// Makes the panes of the row (or column) of the divider `handle` as long
    /// as each other along its axis, in a tiling laid out in `room`: those
    /// between the places where no pane along the divider is cut, as far as
    /// the panes stay along it. Pinned ones keep their size, and the others
    /// share the rest alike.
    pub fn equalize(&mut self, handle: &DividerHandle, room: LayoutArea) {
        self.rebase(room);
        let axis = handle.axis;
        let other = across(axis);
        let (Some(before), Some(after)) = self.sides_of(handle) else { return };
        let place = before.along(axis).1;
        let meeting =
            (before.along(other).0.max(after.along(other).0), before.along(other).1.min(after.along(other).1));
        let Some((_, from, to)) = self
            .runs(axis)
            .into_iter()
            .find(|&(run_place, from, to)| run_place == place && from < meeting.1 && meeting.0 < to)
        else {
            return;
        };
        let along_run = |bounds: &Bounds| {
            let (start, end) = bounds.along(other);
            start < to && from < end
        };
        // The places along the axis no pane along the run cuts.
        let mut cuts: Vec<f64> = self
            .tiles
            .iter()
            .filter(|tile| along_run(&tile.bounds))
            .flat_map(|tile| {
                let (start, end) = tile.bounds.along(axis);
                [start, end]
            })
            .collect();
        cuts.sort_by(f64::total_cmp);
        cuts.dedup();
        cuts.retain(|&cut| {
            !self.tiles.iter().any(|tile| {
                let (start, end) = tile.bounds.along(axis);
                along_run(&tile.bounds) && start < cut && cut < end
            })
        });
        // From the divider out, while the panes between two cuts stay along
        // the run.
        let stays = |(start, end): (f64, f64)| {
            self.tiles.iter().all(|tile| {
                let (tile_start, tile_end) = tile.bounds.along(axis);
                let (across_start, across_end) = tile.bounds.along(other);
                !(along_run(&tile.bounds) && tile_start < end && start < tile_end)
                    || (from <= across_start && across_end <= to)
            })
        };
        let Some(at) = cuts.iter().position(|&cut| cut == place) else { return };
        let (mut first, mut last) = (at, at);
        while first > 0 && stays((cuts[first - 1], cuts[first])) {
            first -= 1;
        }
        while last + 1 < cuts.len() && stays((cuts[last], cuts[last + 1])) {
            last += 1;
        }
        let pieces: Vec<(f64, f64)> = cuts[first..=last].windows(2).map(|pair| (pair[0], pair[1])).collect();
        if pieces.len() < 2 {
            return;
        }
        let piece_region = |(start, end): (f64, f64)| {
            let mut region = Bounds::WHOLE;
            region.set_along(axis, (start, end));
            region.set_along(other, (from, to));
            region
        };
        // A piece with a pinned pane across all of it keeps its length.
        let keeps = |piece: (f64, f64)| self.free_length(piece_region(piece), axis) == 0.0;
        let kept: f64 = pieces.iter().filter(|&&piece| keeps(piece)).map(|(start, end)| end - start).sum();
        let shared = pieces.iter().filter(|&&piece| !keeps(piece)).count();
        let (start, end) = (cuts[first], cuts[last]);
        if shared == 0 {
            return;
        }
        let each = (end - start - kept) / shared as f64;
        let mut places = vec![start];
        for (index, &piece) in pieces.iter().enumerate() {
            let length = if keeps(piece) { piece.1 - piece.0 } else { each };
            places.push(if index + 1 == pieces.len() { end } else { places[index] + length });
        }
        let moves: Vec<(Bounds, (f64, f64))> = pieces
            .iter()
            .enumerate()
            .map(|(index, &piece)| (piece_region(piece), (places[index], places[index + 1])))
            .collect();
        // Which panes each piece holds, before any moves.
        let insides: Vec<Vec<usize>> = moves
            .iter()
            .map(|(region, _)| (0..self.tiles.len()).filter(|&index| region.holds(&self.tiles[index].bounds)).collect())
            .collect();
        for (inside, (region, (new_start, new_end))) in insides.into_iter().zip(moves) {
            let (old_start, old_end) = region.along(axis);
            let scale = (new_end - new_start) / (old_end - old_start);
            let map = |place: f64| match place {
                _ if place == old_start => new_start,
                _ if place == old_end => new_end,
                _ => new_start + (place - old_start) * scale,
            };
            for index in inside {
                let (tile_start, tile_end) = self.tiles[index].bounds.along(axis);
                self.tiles[index].bounds.set_along(axis, (map(tile_start), map(tile_end)));
            }
        }
    }

    /// The run of the divider `handle`.
    fn run_of(&self, handle: &DividerHandle) -> Option<DividerRun> {
        let axis = handle.axis;
        let (Some(before), Some(after)) = self.sides_of(handle) else { return None };
        let place = before.along(axis).1;
        if after.along(axis).0 != place || !before.overlaps_along(&after, across(axis)) {
            return None;
        }
        let (meeting_from, meeting_to) = (
            before.along(across(axis)).0.max(after.along(across(axis)).0),
            before.along(across(axis)).1.min(after.along(across(axis)).1),
        );
        let (_, from, to) = self
            .runs(axis)
            .into_iter()
            .find(|&(run_place, from, to)| run_place == place && from < meeting_to && meeting_from < to)?;
        let in_run = |tile: &Tile<Leaf>| {
            let (start, end) = tile.bounds.along(across(axis));
            start < to && from < end
        };
        let ending = |index: &usize| self.tiles[*index].bounds.along(axis).1 == place;
        let starting = |index: &usize| self.tiles[*index].bounds.along(axis).0 == place;
        let along_run = |index: &usize| in_run(&self.tiles[*index]);
        let before: Vec<usize> = (0..self.tiles.len()).filter(ending).filter(along_run).collect();
        let after: Vec<usize> = (0..self.tiles.len()).filter(starting).filter(along_run).collect();
        let (from, to, before, after) = match handle.alone {
            true => self.piece(axis, (handle.before, handle.after), (&before, &after)),
            false => (from, to, before, after),
        };
        (!before.is_empty() && !after.is_empty()).then_some(DividerRun { across: (from, to), before, after })
    }

    /// How far the divider of `before` and `after` can go along `axis`,
    /// keeping each at least its floor of pixels (`minimum`, or more for
    /// some) out of `length`.
    fn reach(&self, axis: Direction, (before, after): (&[usize], &[usize]), minimum: u32, length: f64) -> (f64, f64) {
        let floors = self.floors(axis, minimum);
        let margin = |index: usize| floors[index] as f64 / length;
        let lowest =
            before.iter().map(|&index| self.tiles[index].bounds.along(axis).0 + margin(index)).fold(0.0, f64::max);
        let highest =
            after.iter().map(|&index| self.tiles[index].bounds.along(axis).1 - margin(index)).fold(1.0, f64::min);
        (lowest, highest)
    }

    /// The length of `room` along `axis`, and where it starts.
    fn extent(room: LayoutArea, axis: Direction) -> (f64, f64) {
        match axis {
            Direction::Columns => (room.area.x as f64, room.area.width as f64),
            Direction::Rows => (room.area.y as f64, room.area.height as f64),
        }
    }

    /// Moves the divider `handle` to `position` pixels along its axis, in a
    /// tiling laid out in `room`, keeping the panes at its sides at least
    /// its minimum; if a line that goes on from it at either end is within
    /// `snap_below` pixels of there, onto that line, and from then on they
    /// are one divider. The places along that axis become what is shown,
    /// so that only the panes at its sides change; a pinned one among them
    /// is pinned at its new size.
    pub fn drag(&mut self, handle: &DividerHandle, room: LayoutArea, position: f64, snap_below: f64) {
        let axis = handle.axis;
        let (origin, length) = Self::extent(room, axis);
        if length <= 0.0 {
            return;
        }
        self.rebase_along(axis, room);
        let Some(DividerRun { across: (from, to), before, after, .. }) = self.run_of(handle) else { return };
        let (lowest, highest) = self.reach(axis, (&before, &after), room.minimum, length);
        if lowest > highest {
            return;
        }
        let wanted = ((position - origin) / length).clamp(lowest, highest);
        let reach = snap_below / length;
        let new_place = self
            .runs(axis)
            .into_iter()
            .filter(|&(_, other_from, other_to)| other_to == from || other_from == to)
            .map(|(other, _, _)| other)
            .filter(|&other| (other - wanted).abs() <= reach && (lowest..=highest).contains(&other))
            .min_by(|first, second| (first - wanted).abs().total_cmp(&(second - wanted).abs()))
            .unwrap_or(wanted);
        self.set_divider(axis, (&before, &after), new_place, length);
    }

    /// Moves the sides at a divider of the tiles `before` and `after` it to
    /// `new_place`, in a tiling `length` pixels long along its axis; a
    /// pinned one among them is pinned at its new size.
    fn set_divider(&mut self, axis: Direction, (before, after): (&[usize], &[usize]), new_place: f64, length: f64) {
        for &index in before {
            let start = self.tiles[index].bounds.along(axis).0;
            self.tiles[index].bounds.set_along(axis, (start, new_place));
        }
        for &index in after {
            let end = self.tiles[index].bounds.along(axis).1;
            self.tiles[index].bounds.set_along(axis, (new_place, end));
        }
        for &index in before.iter().chain(after) {
            let tile = &mut self.tiles[index];
            let pixels = (tile.bounds.length(axis) * length).round().max(1.0) as u32;
            if let Some((width, height)) = &mut tile.pinned {
                match axis {
                    Direction::Columns => *width = pixels,
                    Direction::Rows => *height = pixels,
                }
            }
        }
    }
}
