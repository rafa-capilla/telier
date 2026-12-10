//! Taking a pane out: its neighbours on one side grow over the hole. On
//! each side, the run of sides at its place that holds the hole's side
//! slides over the hole: the panes beyond it grow, and those along the hole
//! with the same side there shrink. The side chosen touches no pinned pane
//! if it can, shrinks none if it can, grows the fewest panes, then the
//! longest side, then right, bottom, left and top. Holes neither grow nor
//! shrink. A pane taken out is filled by the sides that meet it edge to
//! edge, shrinking none and touching no pinned pane: one alone takes it all,
//! and two opposite ones take half each; otherwise it is left as a hole.

use super::framing::Reach;
use super::LayoutArea;
use super::{across, Bounds, Tiling};
use crate::geometry::{Direction, Edge};

/// A side of a hole whose panes can grow over it, and the regions of whole
/// panes on that side that stretch.
struct Growth {
    edge: Edge,
    regions: Vec<Bounds>,
    /// How deep the regions are on average, along the hole's side.
    depth: f64,
}

/// Sliding a side of a hole over it: the panes that grow and shrink, and
/// what decides among the sides.
struct Slide {
    edge: Edge,
    growing: Vec<usize>,
    shrinking: Vec<usize>,
    rank: (bool, bool, usize, f64, usize),
}

impl<Leaf: Copy + PartialEq> Tiling<Leaf> {
    /// Takes the pane `leaf` out. The sides of its place whose panes meet
    /// it edge to edge grow over it, each with the panes behind them as far
    /// as they stay along the hole, in proportion (pinned ones keep their
    /// size): one side alone takes it all, two opposite ones half each, the
    /// longer pair if both are. Otherwise, it is left as a hole.
    pub fn remove(&mut self, leaf: Leaf) -> bool {
        let Some(index) = self.index_of(leaf) else { return false };
        let hole = self.tiles.remove(index).bounds;
        let growths: Vec<Growth> = Self::SIDES.into_iter().filter_map(|edge| self.growth(hole, edge, true)).collect();
        let has = |edge: Edge| growths.iter().any(|growth| growth.edge == edge);
        let pairs = [(Edge::Left, Edge::Right), (Edge::Top, Edge::Bottom)];
        let pair = pairs.into_iter().filter(|&(first, second)| has(first) && has(second)).max_by(|first, second| {
            let length = |edge: Edge| hole.length(across(edge.direction()));
            length(first.0).total_cmp(&length(second.0))
        });
        match (pair, growths.len()) {
            (Some((first, _)), _) => {
                let axis = first.direction();
                let (start, end) = hole.along(axis);
                // Each side takes a share as deep as it is, so that all its
                // panes grow alike.
                let pair: Vec<Growth> = growths.into_iter().filter(|growth| growth.edge.direction() == axis).collect();
                let depth_at =
                    |edge: Edge| pair.iter().find(|growth| growth.edge == edge).map_or(0.0, |growth| growth.depth);
                let (at_start, at_end) = match axis {
                    Direction::Columns => (depth_at(Edge::Left), depth_at(Edge::Right)),
                    Direction::Rows => (depth_at(Edge::Top), depth_at(Edge::Bottom)),
                };
                let meeting = start + (end - start) * at_start / (at_start + at_end).max(f64::MIN_POSITIVE);
                for growth in pair {
                    self.grow(growth, meeting, None);
                }
            }
            (None, 1) => {
                let growth = growths.into_iter().next().expect("one");
                let target = hole.side(growth.edge.opposite());
                self.grow(growth, target, None);
            }
            _ => self.tiles.push(super::Tile { leaf: None, bounds: hole, pinned: None }),
        }
        self.drop_holes_alone();
        true
    }

    /// How the panes on the side `edge` of `hole` can grow over it: those
    /// meeting it edge to edge, none a hole, and the columns of panes behind
    /// them as far as they stay along it; with `rigid_pins`, each with some
    /// room not pinned.
    fn growth(&self, hole: Bounds, edge: Edge, rigid_pins: bool) -> Option<Growth> {
        let (axis, line) = (edge.direction(), hole.side(edge));
        let along = across(axis);
        let reach = Reach { axis, along, line, inward: matches!(edge, Edge::Right | Edge::Bottom) };
        let span = hole.along(along);
        let mut parts: Vec<(f64, f64)> = Vec::new();
        for tile in self.tiles.iter().filter(|tile| reach.beyond(tile) && reach.near_side(*tile) == line) {
            let (start, end) = tile.bounds.along(along);
            if start < span.1 && span.0 < end {
                if start < span.0 || end > span.1 || tile.leaf.is_none() {
                    return None;
                }
                parts.push((start, end));
            }
        }
        if parts.is_empty() {
            return None;
        }
        parts.sort_by(|first, second| first.0.total_cmp(&second.0));
        let columns: Vec<((f64, f64), f64)> = self
            .columns_reached(&parts, span, &reach, true)
            .into_iter()
            .map(|(column, _)| (column, self.depth(column, &reach)))
            .collect();
        let region = |(column, far): ((f64, f64), f64)| {
            let mut region = Bounds::WHOLE;
            region.set_along(along, column);
            region.set_along(axis, if reach.inward { (line, far) } else { (far, line) });
            region
        };
        let can_grow = columns
            .iter()
            .all(|&(column, far)| far != line && (!rigid_pins || self.free_length(region((column, far)), axis) > 0.0));
        let regions: Vec<Bounds> = columns.into_iter().map(region).collect();
        let width: f64 = regions.iter().map(|region| region.length(along)).sum();
        let depth = regions.iter().map(|region| region.length(axis) * region.length(along)).sum::<f64>()
            / width.max(f64::MIN_POSITIVE);
        can_grow.then_some(Growth { edge, regions, depth })
    }

    /// Grows the panes of `growth` to `target`, over the hole. With the
    /// pixels of the axis in `stretching_pins`, a region that is all pinned
    /// grows too, and its pinned panes are pinned at their new size.
    fn grow(&mut self, growth: Growth, target: f64, stretching_pins: Option<u32>) {
        let axis = growth.edge.direction();
        let towards_start = matches!(growth.edge, Edge::Left | Edge::Top);
        for region in growth.regions {
            let (start, end) = region.along(axis);
            let to = if towards_start { (start, target) } else { (target, end) };
            let unpinned: Vec<(usize, (u32, u32))> = match stretching_pins {
                Some(_) if self.free_length(region, axis) <= 0.0 => self
                    .tiles
                    .iter_mut()
                    .enumerate()
                    .filter(|(_, tile)| region.holds(&tile.bounds))
                    .filter_map(|(index, tile)| Some((index, tile.pinned.take()?)))
                    .collect(),
                _ => Vec::new(),
            };
            self.remap(region, axis, to);
            let length = stretching_pins.unwrap_or(0) as f64;
            for (index, (width, height)) in unpinned {
                let tile = &mut self.tiles[index];
                let pixels = (tile.bounds.length(axis) * length).round().max(1.0) as u32;
                tile.pinned = Some(match axis {
                    Direction::Columns => (pixels, height),
                    Direction::Rows => (width, pixels),
                });
            }
        }
    }

    const SIDES: [Edge; 4] = [Edge::Right, Edge::Bottom, Edge::Left, Edge::Top];

    /// The sides of the hole at `hole` whose panes meet all of it edge to
    /// edge and can grow over it, pinned or not.
    pub fn hole_sides(&self, hole: Bounds) -> Vec<Edge> {
        let Some(index) = self.target_index(super::Target::Hole(hole)) else { return Vec::new() };
        let mut without = self.clone();
        let hole = without.tiles.remove(index).bounds;
        Edge::ALL.into_iter().filter(|&edge| without.growth(hole, edge, false).is_some()).collect()
    }

    /// The panes on the side `edge` of the hole at `hole`, in a tiling laid
    /// out in `room`, grow over it, in proportion: the places become what
    /// is shown first, the pinned ones keep their size while others can
    /// grow, and otherwise are pinned at their new size. Returns false,
    /// leaving it as it was, if they cannot.
    pub fn fill_hole_from(&mut self, hole: Bounds, edge: Edge, room: LayoutArea) -> bool {
        let Some(index) = self.target_index(super::Target::Hole(hole)) else { return false };
        let mut filled = self.clone();
        filled.rebase(room);
        let hole = filled.tiles.remove(index).bounds;
        let Some(growth) = filled.growth(hole, edge, false) else { return false };
        let target = hole.side(edge.opposite());
        let length = match edge.direction() {
            Direction::Columns => room.area.width,
            Direction::Rows => room.area.height,
        };
        filled.grow(growth, target, Some(length));
        *self = filled;
        true
    }

    /// The slide of the side `edge` of `hole` over it, if it can be done.
    fn slide(&self, hole: Bounds, edge: Edge, order: usize) -> Option<Slide> {
        let (axis, line) = (edge.direction(), hole.side(edge));
        let along = across(axis);
        let inner = edge.opposite();
        let target = hole.side(inner);
        // The run at `line` that holds the hole's side, from corner to
        // corner, on either side of it.
        let (mut from, mut to) = hole.along(along);
        let at_the_line = |index: usize| {
            let bounds = &self.tiles[index].bounds;
            bounds.side(edge) == line || bounds.side(inner) == line
        };
        loop {
            let (mut new_from, mut new_to) = (from, to);
            for index in (0..self.tiles.len()).filter(|&index| at_the_line(index)) {
                let (start, end) = self.tiles[index].bounds.along(along);
                if start < to && from < end {
                    (new_from, new_to) = (new_from.min(start), new_to.max(end));
                }
            }
            if (new_from, new_to) == (from, to) {
                break;
            }
            (from, to) = (new_from, new_to);
        }
        let in_run = |index: usize| {
            let (start, end) = self.tiles[index].bounds.along(along);
            start < to && from < end
        };
        let growing: Vec<usize> = (0..self.tiles.len())
            .filter(|&index| in_run(index) && self.tiles[index].bounds.side(inner) == line)
            .collect();
        let shrinking: Vec<usize> = (0..self.tiles.len())
            .filter(|&index| in_run(index) && self.tiles[index].bounds.side(edge) == line)
            .collect();
        // A shrinking pane must still have room past the hole's far side.
        let has_room = |index: usize| {
            let far = self.tiles[index].bounds.side(inner);
            match edge {
                Edge::Right | Edge::Bottom => far < target,
                Edge::Left | Edge::Top => far > target,
            }
        };
        let has_a_hole = growing.iter().chain(&shrinking).any(|&index| self.tiles[index].leaf.is_none());
        if growing.is_empty() || has_a_hole || !shrinking.iter().all(|&index| has_room(index)) {
            return None;
        }
        let touches_pinned =
            growing.iter().chain(&shrinking).any(|&index| self.tiles[index].pinned_along(axis).is_some());
        let rank = (touches_pinned, !shrinking.is_empty(), growing.len(), -hole.length(along), order);
        Some(Slide { edge, growing, shrinking, rank })
    }

    /// Gives `hole`, which is not a tile, to the neighbours on the best of
    /// its sides; it stays a hole if none can take it.
    pub(super) fn fill(&mut self, hole: Bounds) {
        let slides = Self::SIDES.into_iter().enumerate().filter_map(|(order, edge)| self.slide(hole, edge, order));
        let Some(slide) =
            slides.min_by(|first, second| first.rank.partial_cmp(&second.rank).unwrap_or(std::cmp::Ordering::Equal))
        else {
            self.tiles.push(super::Tile { leaf: None, bounds: hole, pinned: None });
            return;
        };
        let target = hole.side(slide.edge.opposite());
        self.apply(slide, target);
    }

    /// Slides the side of the slide to `target`: its panes beyond grow to
    /// there, and those along the hole shrink to there.
    fn apply(&mut self, slide: Slide, target: f64) {
        let inner = slide.edge.opposite();
        for index in slide.growing {
            self.tiles[index].bounds.set_side(inner, target);
        }
        for index in slide.shrinking {
            self.tiles[index].bounds.set_side(slide.edge, target);
        }
    }
}
