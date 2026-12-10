//! A divider alone: the shortest piece of its line, around the two tiles
//! under the pointer, that leaves no hole when it moves.

use super::{DividerHandle, DividerRun};
use crate::geometry::Direction;
use crate::tiling::{across, LayoutArea, Tiling};

impl<Leaf: Copy + PartialEq> Tiling<Leaf> {
    /// The divider `handle`, in a tiling laid out in `room`, moving only the
    /// shortest piece of its line around the two tiles at `across` pixels
    /// of the window across it, whose sides start and end together on both
    /// sides, so that it leaves no hole.
    pub fn alone_at(&self, handle: &DividerHandle, room: LayoutArea, across: f64) -> DividerHandle {
        let alone = DividerHandle { alone: true, ..handle.clone() };
        let Some(DividerRun { before, after, .. }) = self.run_of(handle) else { return alone };
        let (columns, rows) = self.axis_layouts(room);
        let (layout, origin) = match handle.axis {
            Direction::Columns => (rows, room.area.y as f64),
            Direction::Rows => (columns, room.area.x as f64),
        };
        let other = super::across(handle.axis);
        let under = |side: &[usize]| {
            side.iter().copied().find(|&index| {
                let (start, end) = self.tiles[index].bounds.along(other);
                (layout.pixel(start)..=layout.pixel(end)).contains(&(across - origin))
            })
        };
        match (under(&before), under(&after)) {
            (Some(before), Some(after)) => DividerHandle { before, after, ..alone },
            _ => alone,
        }
    }

    /// The shortest piece of a run around the tiles `pair`, one at each
    /// side, whose sides along it start and end together: from the pair,
    /// the tiles of the run on either side (`sides`) that overlap what the
    /// piece covers so far join it, until no more do. Where it starts and
    /// ends across, and its tiles before and after.
    pub(super) fn piece(
        &self,
        axis: Direction,
        pair: (usize, usize),
        (before, after): (&[usize], &[usize]),
    ) -> (f64, f64, Vec<usize>, Vec<usize>) {
        let along = |index: usize| self.tiles[index].bounds.along(across(axis));
        let (first, second) = (along(pair.0), along(pair.1));
        let (mut from, mut to) = (first.0.min(second.0), first.1.max(second.1));
        loop {
            let overlapping = |index: &&usize| {
                let (start, end) = along(**index);
                start < to && from < end
            };
            let joined: Vec<usize> = before.iter().chain(after).filter(overlapping).copied().collect();
            let (new_from, new_to) = joined
                .iter()
                .map(|&index| along(index))
                .fold((from, to), |(low, high), (start, end)| (low.min(start), high.max(end)));
            if (new_from, new_to) == (from, to) {
                let keep = |side: &[usize]| side.iter().filter(|index| joined.contains(index)).copied().collect();
                return (from, to, keep(before), keep(after));
            }
            (from, to) = (new_from, new_to);
        }
    }
}
